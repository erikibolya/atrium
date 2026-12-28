//! Read-only Gitea push observer. Credentials go only to the configured Actions
//! repository. The evidence service signs facts about the registry and runtime;
//! it never receives a signing key or the Gitea token. No provider-supplied URL
//! is followed, and no diagnostic text from another service is persisted.

use super::{
    EnvironmentProviderRegistry, HttpRequestTemplate, ProviderError, ProviderHttpTransport,
    ProviderSecretBinding, ProviderSecretBindingRequirement, env_var_name_for_reference,
    is_allowed_secret_reference, looks_like_raw_secret, resolve_bound_provider_secret,
    sanitize_provider_url, verify_signature,
};
use atrium_contracts::environments::{PushObservationStage as Stage, PushObserverConfig};
use atrium_contracts::updates::valid_gitea_repository;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

pub(crate) fn enabled(config: &Value) -> bool {
    config.get("observe_push").is_some()
}

/// Only validated addresses and repository paths may reach the HTTP client.
pub(crate) struct Config(PushObserverConfig);

impl std::ops::Deref for Config {
    type Target = PushObserverConfig;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

fn endpoint(raw: &str) -> Option<Url> {
    if raw != raw.trim() || raw.contains(['@', '?', '#', '%', '\\']) || raw.len() > 1024 {
        return None;
    }
    let url = Url::parse(&sanitize_provider_url(raw)?).ok()?;
    if url.scheme() != "https" && !matches!(url.host_str(), Some("127.0.0.1" | "[::1]")) {
        return None;
    }
    (url.as_str().trim_end_matches('/') == raw.trim_end_matches('/')).then_some(url)
}

// Secret references can be aliases (e.g. punctuation in secret:// maps to
// underscores). Compare resolver names, without resolving the PR credential.
fn same_reference(left: &str, right: &str) -> bool {
    left == right
        || env_var_name_for_reference(left)
            .zip(env_var_name_for_reference(right))
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b))
}

fn image_repository(raw: &str) -> bool {
    let Some((registry, path)) = raw.split_once('/') else {
        return false;
    };
    let Ok(url) = Url::parse(&format!("https://{registry}")) else {
        return false;
    };
    raw.len() <= 512
        && !registry.is_empty()
        && registry.contains(['.', ':'])
        && url.host_str().is_some()
        && url.as_str() == format!("https://{registry}/")
        && registry
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b".-:".contains(&c))
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && !segment.contains("..")
                && segment.as_bytes()[0].is_ascii_alphanumeric()
                && segment.as_bytes()[segment.len() - 1].is_ascii_alphanumeric()
                && segment
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
        })
}

impl Config {
    pub(crate) fn parse(value: &Value) -> Result<Self, ProviderError> {
        let invalid = ProviderError::InvalidConfig("observe_push");
        let config: PushObserverConfig =
            serde_json::from_value(value.clone()).map_err(|_| invalid.clone())?;
        let source = &config.observe_push;
        if config.provider != "gitea_actions"
            || config.branch != "dev"
            || !valid_gitea_repository(&config.repository)
            || endpoint(&config.base_url).is_none()
            || config.base_url.ends_with('/')
            || endpoint(&source.evidence_url).is_none()
            || source.evidence_url.ends_with('/')
            || endpoint(&source.readiness_url).is_none()
            || source.evidence_url == source.readiness_url
            || !image_repository(&config.image_repository)
            || config.workflow.len() > 128
            || config.workflow.contains("..")
            || config.workflow.starts_with(['.', '-'])
            || !matches!(config.workflow.rsplit_once('.'), Some((_, "yml" | "yaml")))
            || !config
                .workflow
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || config.candidate_workflow.as_ref().is_some_and(|path| {
                path.is_empty()
                    || path.len() > 256
                    || path.contains("..")
                    || path.starts_with('/')
                    || !path
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
            })
            || source.publish_job.is_empty()
            || source.publish_job.len() > 200
            || source.publish_job != source.publish_job.trim()
            || source.publish_job.chars().any(char::is_control)
            || same_reference(&config.secret_ref, &source.secret_ref)
            || [&config.secret_ref, &source.secret_ref]
                .iter()
                .any(|reference| {
                    !is_allowed_secret_reference(reference)
                        || looks_like_raw_secret(reference)
                        || reference.trim() != reference.as_str()
                })
        {
            return Err(invalid);
        }
        Ok(Self(config))
    }

    pub(crate) fn separate_from(&self, pr_reference: &str) -> bool {
        !same_reference(&self.secret_ref, pr_reference)
            && !same_reference(&self.observe_push.secret_ref, pr_reference)
    }

    pub(crate) fn evidence_binding(&self) -> ProviderSecretBindingRequirement {
        ProviderSecretBindingRequirement {
            provider: "push_evidence".into(),
            secret_ref: self.observe_push.secret_ref.clone(),
            destination: self.observe_push.evidence_url.clone(),
        }
    }

    pub(crate) fn matches_environment(&self, url: Option<&str>) -> bool {
        let Some(target) = url.and_then(endpoint) else {
            return false;
        };
        endpoint(&self.observe_push.readiness_url).is_some_and(|ready| {
            let prefix = target.path().trim_end_matches('/');
            target.origin() == ready.origin()
                && ready
                    .path()
                    .strip_prefix(prefix)
                    .is_some_and(|p| p.starts_with('/') && p.len() > 1)
        })
    }

    pub(crate) fn run_url(&self, id: i64, attempt: i64) -> String {
        format!(
            "{}/{}/actions/runs/{id}/attempts/{attempt}",
            self.base_url, self.repository
        )
    }
}

#[derive(Default, Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    pub run_id: Option<i64>,
    pub attempt: Option<i64>,
    pub job: Option<i64>,
    pub digest: Option<String>,
}

pub(crate) struct Progress {
    pub stage: Stage,
    pub reason: Option<&'static str>,
    pub identity: Identity,
}

impl Progress {
    pub(crate) const fn new(identity: Identity) -> Self {
        Self {
            stage: Stage::PushCi,
            reason: None,
            identity,
        }
    }
}

type Check<T> = Result<T, &'static str>;

/// Rechecked before each outbound request, including subsequent pages.
#[async_trait::async_trait]
pub(crate) trait Authorization: Sync {
    async fn active(&self) -> bool;
}

pub(crate) struct Request<'a> {
    pub config: &'a Config,
    pub raw: &'a Value,
    pub bindings: &'a [ProviderSecretBinding],
    pub project: Uuid,
    pub environment: Uuid,
    pub commit: &'a str,
    pub now: OffsetDateTime,
    pub newest: Option<i64>,
    pub authorization: &'a dyn Authorization,
}

struct Client<'a> {
    config: &'a Config,
    transport: &'a dyn ProviderHttpTransport,
    token: &'a str,
    signing_key: &'a str,
    project: Uuid,
    environment: Uuid,
    commit: &'a str,
    started: Instant,
    now: OffsetDateTime,
    authorization: &'a dyn Authorization,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    version: u8,
    challenge: String,
    project_id: Uuid,
    environment_id: Uuid,
    base_url: String,
    repository: String,
    workflow: String,
    branch: String,
    commit: String,
    run_id: i64,
    run_attempt: i64,
    publish_job_id: i64,
    image_repository: String,
    readiness_url: String,
    published_digest: String,
    running_digest: String,
    observed_at_ms: i64,
}

fn digest_valid(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

fn http_error(error: ProviderError) -> &'static str {
    match error {
        ProviderError::Rejected(code)
            if matches!(code.as_str(), "http_status_401" | "http_status_403") =>
        {
            "access_denied"
        }
        _ => "provider_unavailable",
    }
}

fn positive(value: &Value) -> Check<i64> {
    value.as_i64().filter(|n| *n > 0).ok_or("provider_mismatch")
}

fn successful(job: &Value) -> bool {
    job["status"] == "completed" && job["conclusion"] == "success"
}

fn ready_status(value: &Value) -> bool {
    value.as_str().is_some_and(|status| {
        status.eq_ignore_ascii_case("ok") || status.eq_ignore_ascii_case("healthy")
    })
}

fn ready(body: &Value) -> bool {
    let Some(fields) = body.as_object() else {
        return false;
    };
    ready_status(&body["status"])
        && fields.iter().all(|(key, value)| match key.as_str() {
            "database" | "storage" => ready_status(value) || ready(value),
            "checks" | "entries" | "components" => value.as_object().is_some_and(|checks| {
                !checks.is_empty() && checks.values().all(|v| ready_status(v) || ready(v))
            }),
            "ready" => value == true,
            _ => true,
        })
}

impl Client<'_> {
    async fn get(&self, url: String, headers: BTreeMap<String, String>) -> Check<Value> {
        if !self.authorization.active().await {
            return Err("access_denied");
        }
        let response = self
            .transport
            .send(&HttpRequestTemplate {
                method: "GET",
                url,
                headers,
                body: Value::Null,
            })
            .await
            .map_err(http_error)?;
        match response.status {
            200 => Ok(response.body),
            401 | 403 => Err("access_denied"),
            _ => Err("provider_unavailable"),
        }
    }

    async fn gitea(&self, path: &str) -> Check<Value> {
        let url = format!(
            "{}/api/v1/repos/{}/{path}",
            self.config.base_url, self.config.repository
        );
        self.get(
            url,
            BTreeMap::from([("Authorization".to_owned(), format!("token {}", self.token))]),
        )
        .await
    }

    async fn pages(&self, path: &str, field: &str) -> Check<Vec<Value>> {
        let mut results = Vec::new();
        let mut total = None;
        let sep = if path.contains('?') { '&' } else { '?' };
        for page in 1..=10 {
            let mut response = self
                .gitea(&format!("{path}{sep}limit=50&page={page}"))
                .await?;
            let count = response["total_count"]
                .as_u64()
                .ok_or("provider_mismatch")?;
            let items = response
                .get_mut(field)
                .and_then(Value::as_array_mut)
                .ok_or("provider_mismatch")?;
            if count > 500
                || total.is_some_and(|n| n != count)
                || items.len() > 50
                || (items.is_empty() && count != 0)
            {
                return Err("provider_mismatch");
            }
            total = Some(count);
            results.append(items);
            if results.len() as u64 == count {
                return Ok(results);
            }
            if results.len() as u64 > count {
                break;
            }
        }
        Err("provider_mismatch")
    }

    async fn workflow(&self) -> Check<(i64, i64, Value)> {
        let config = self.config;
        let path = format!(
            "actions/workflows/{}/runs?event=push&branch=dev&head_sha={}",
            config.workflow, self.commit
        );
        let mut matches = BTreeMap::new();
        let workflow = format!("{}@refs/heads/dev", config.workflow);
        for run in self.pages(&path, "workflow_runs").await? {
            // Gitea omits head_repository on push. If supplied, it must
            // independently identify the same repository (including on retries).
            if run["head_sha"] != self.commit
                || run["head_branch"] != "dev"
                || run["event"] != "push"
                || run["path"] != workflow
                || run["repository"]["full_name"] != config.repository
                || run
                    .get("head_repository")
                    .is_some_and(|head| head["full_name"] != config.repository)
            {
                continue;
            }
            let key = (positive(&run["id"])?, positive(&run["run_attempt"])?);
            if matches.insert(key, run).is_some() {
                return Err("provider_mismatch");
            }
        }
        matches
            .pop_last()
            .map(|((id, attempt), run)| (id, attempt, run))
            .ok_or("waiting_for_push")
    }

    async fn publish_job(&self, id: i64, attempt: i64, run: &Value) -> Check<i64> {
        let jobs = self
            .pages(&format!("actions/runs/{id}/jobs"), "jobs")
            .await?;
        let mut ids = BTreeSet::new();
        for job in &jobs {
            if !ids.insert(positive(&job["id"])?) {
                return Err("publish_mismatch");
            }
        }
        let mut matching = jobs
            .iter()
            .filter(|j| j["name"] == self.config.observe_push.publish_job);
        let Some(job) = matching.next() else {
            return Err(if successful(run) {
                "publish_missing"
            } else {
                "ci_failed"
            });
        };
        if matching.next().is_some()
            || job["run_id"] != id
            || job["run_attempt"] != attempt
            || job["head_branch"] != "dev"
            || job["head_sha"] != self.commit
        {
            return Err("publish_mismatch");
        }
        let job_id = positive(&job["id"])?;
        if !successful(job) {
            if job["conclusion"] == "failure"
                && let Ok(Value::String(log)) =
                    self.gitea(&format!("actions/jobs/{job_id}/logs")).await
                && log.lines().any(|line| line.contains("error NETSDK1152:"))
            {
                return Err("netsdk1152");
            }
            return Err("publish_failed");
        }
        if !successful(run) {
            return Err("ci_failed");
        }
        Ok(job_id)
    }

    async fn receipt(&self, identity: &Identity) -> Check<Receipt> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| "provider_unavailable")?;
        let challenge = URL_SAFE_NO_PAD.encode(bytes);
        let proof = self
            .get(
                self.config.observe_push.evidence_url.clone(),
                BTreeMap::from([
                    ("X-Atrium-Challenge".into(), challenge.clone()),
                    ("X-Atrium-Environment".into(), self.environment.to_string()),
                    ("X-Atrium-Commit".into(), self.commit.to_owned()),
                    ("Cache-Control".into(), "no-store".into()),
                ]),
            )
            .await?;
        let payload = proof["payload"]
            .as_str()
            .filter(|s| s.len() <= 16384)
            .ok_or("invalid_evidence")?;
        let signature = proof["signature"].as_str().ok_or("invalid_evidence")?;
        if !verify_signature(
            self.signing_key.as_bytes(),
            format!("atrium.push.v1\n{payload}").as_bytes(),
            signature,
        ) {
            return Err("invalid_evidence");
        }
        let receipt: Receipt = serde_json::from_str(payload).map_err(|_| "invalid_evidence")?;
        let observed = i128::from(receipt.observed_at_ms);
        let now = self.now.unix_timestamp_nanos() / 1_000_000;
        let elapsed = i128::try_from(self.started.elapsed().as_millis()).unwrap_or_default();
        if receipt.version != 1
            || receipt.challenge != challenge
            || receipt.project_id != self.project
            || receipt.environment_id != self.environment
            || receipt.base_url != self.config.base_url
            || receipt.repository != self.config.repository
            || receipt.workflow != self.config.workflow
            || receipt.branch != self.config.branch
            || receipt.commit != self.commit
            || Some(receipt.run_id) != identity.run_id
            || Some(receipt.run_attempt) != identity.attempt
            || Some(receipt.publish_job_id) != identity.job
            || receipt.image_repository != self.config.image_repository
            || receipt.readiness_url != self.config.observe_push.readiness_url
            || !digest_valid(&receipt.published_digest)
            || !digest_valid(&receipt.running_digest)
            || !(now + elapsed - 120_000..=now + elapsed + 5_000).contains(&observed)
        {
            return Err("invalid_evidence");
        }
        Ok(receipt)
    }

    async fn head(&self) -> Check<()> {
        let branch = self.gitea("branches/dev").await?;
        if branch["name"] != "dev" || branch["commit"]["id"] != self.commit {
            return Err("branch_changed");
        }
        Ok(())
    }

    async fn observe(&self, progress: &mut Progress, newest: Option<i64>) -> Check<()> {
        self.head().await?;
        let (id, attempt, run) = self.workflow().await?;
        let previous = &mut progress.identity;
        if newest.is_some_and(|latest| id <= latest) {
            progress.stage = Stage::Superseded;
            return Err("newer_build");
        }
        if let (Some(prior), Some(retry)) = (previous.run_id, previous.attempt)
            && (id, attempt) < (prior, retry)
        {
            return Err("provider_mismatch");
        }
        if previous.run_id != Some(id) || previous.attempt != Some(attempt) {
            *previous = Identity {
                run_id: Some(id),
                attempt: Some(attempt),
                ..Identity::default()
            };
        }
        if run["status"] != "completed" {
            return Err("ci_pending");
        }
        progress.stage = Stage::Publish;
        let job = self.publish_job(id, attempt, &run).await?;
        if previous.job.is_some_and(|prior| prior != job) {
            return Err("publish_mismatch");
        }
        previous.job = Some(job);
        progress.stage = Stage::Activation;
        let receipt = self.receipt(previous).await?;
        if previous
            .digest
            .as_ref()
            .is_some_and(|d| d != &receipt.published_digest)
        {
            return Err("digest_changed");
        }
        previous.digest = Some(receipt.published_digest.clone());
        if receipt.running_digest != receipt.published_digest {
            return Err("digest_mismatch");
        }
        progress.stage = Stage::Readiness;
        let response = self
            .get(
                self.config.observe_push.readiness_url.clone(),
                BTreeMap::from([("Cache-Control".into(), "no-cache".into())]),
            )
            .await?;
        if !ready(&response) {
            return Err("not_ready");
        }
        // Readiness alone cannot tell which container served the request.
        // Require a second fresh, independently challenged reading across it.
        progress.stage = Stage::Activation;
        let after = self.receipt(previous).await?;
        if after.published_digest != receipt.published_digest {
            return Err("digest_changed");
        }
        if after.running_digest != after.published_digest {
            return Err("digest_mismatch");
        }
        // A re-run or a newer push can overtake a successful poll.
        progress.stage = Stage::PushCi;
        let (latest, retry, status) = self.workflow().await?;
        if (latest, retry) < (id, attempt) {
            return Err("provider_mismatch");
        }
        if (latest, retry) > (id, attempt) {
            // Remember a newer attempt even if observed only at the end of
            // this poll. Lagging replicas must never revive the older proof.
            *previous = Identity {
                run_id: Some(latest),
                attempt: Some(retry),
                ..Identity::default()
            };
            return Err("ci_pending");
        }
        if !successful(&status) {
            return Err(if status["status"] == "completed" {
                "ci_failed"
            } else {
                "ci_pending"
            });
        }
        progress.stage = Stage::Publish;
        if self.publish_job(id, attempt, &status).await? != job {
            return Err("publish_mismatch");
        }
        progress.stage = Stage::PushCi;
        self.head().await?;
        progress.stage = Stage::Confirmed;
        Ok(())
    }
}

impl EnvironmentProviderRegistry {
    pub(crate) async fn observe_push(&self, request: Request<'_>, progress: &mut Progress) {
        let Request {
            config,
            raw,
            bindings,
            project,
            environment,
            commit,
            now,
            newest,
            authorization,
        } = request;
        let resolver = self.gitea.secrets.as_deref();
        let Ok(token) = resolve_bound_provider_secret(project, raw, bindings, resolver) else {
            progress.reason = Some("access_denied");
            return;
        };
        let Some(key) = resolver
            .and_then(|r| r.resolve(&config.observe_push.secret_ref))
            .filter(|k| k.len() >= 32 && k != &token)
        else {
            progress.reason = Some("access_denied");
            return;
        };
        let Some(transport) = self.gitea.transport.as_deref() else {
            progress.reason = Some("provider_unavailable");
            return;
        };
        let client = Client {
            config,
            transport,
            token: &token,
            signing_key: &key,
            project,
            environment,
            commit,
            now,
            started: Instant::now(),
            authorization,
        };
        progress.reason =
            tokio::time::timeout(Duration::from_secs(12), client.observe(progress, newest))
                .await
                .unwrap_or(Err("provider_unavailable"))
                .err();
    }
}
