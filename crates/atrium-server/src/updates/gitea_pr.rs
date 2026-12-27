#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::doc_markdown,
    clippy::module_name_repetitions,
    clippy::too_many_arguments
)]

//! Server-side Gitea pull-request client for protected integration branch checkout sync (AT-S16.1).
//!
//! The client talks to a project-configured Gitea repository using an owner-authorized secret
//! binding (`gitea_actions`, destination `<base_url>/<repository>`). Secrets are resolved only at
//! request time through the provider secret resolver and are never persisted, logged, returned in
//! errors or written to job/event/audit metadata. Tests inject an isolated HTTP server/transport;
//! production uses [`ReqwestHttpTransport`] with redirects/proxies disabled.

use std::collections::BTreeMap;
use std::sync::Arc;

use atrium_contracts::updates::{GiteaPullRequestConfig, valid_gitea_repository};
use serde_json::{Value, json};
use url::Url;

use crate::environments::provider::{
    EnvSecretResolver, HttpRequestTemplate, ProviderError, ProviderHttpResponse,
    ProviderHttpTransport, ProviderSecretBinding, ProviderSecretResolver, ReqwestHttpTransport,
    provider_secret_binding_requirements, provider_secret_bindings_cover,
    resolve_bound_provider_secret, sanitize_provider_url,
};
use sqlx::{Postgres, Transaction};

/// Safety bound on Gitea pull-request discovery pages (fail closed when exhausted).
pub const MAX_PULL_REQUEST_PAGES: u32 = 100;

/// Loads active owner/admin-authorized provider secret bindings for one project.
///
/// Bindings are non-secret pointers only and stop authorizing when the authorizing account is no
/// longer an active global owner/admin.
pub async fn load_active_secret_bindings_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: uuid::Uuid,
) -> Result<Vec<ProviderSecretBinding>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT b.project_id, b.provider, b.secret_ref, b.destination, b.authorized_by \
         FROM environment_secret_bindings b \
         JOIN accounts a ON a.id = b.authorized_by \
         WHERE b.project_id = $1 AND a.status = 'active' \
           AND a.global_role IN ('owner', 'admin') \
           AND (b.provider <> 'push_evidence' OR a.global_role='owner') \
         ORDER BY b.provider, b.secret_ref, b.destination FOR SHARE OF b, a NOWAIT",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut bindings = Vec::with_capacity(rows.len());
    for row in rows {
        use sqlx::Row as _;
        bindings.push(ProviderSecretBinding {
            project_id: row.try_get("project_id")?,
            provider: row.try_get("provider")?,
            secret_ref: row.try_get("secret_ref")?,
            destination: row.try_get("destination")?,
            authorized_by: row.try_get("authorized_by")?,
        });
    }
    Ok(bindings)
}

/// True when every Gitea destination requirement of `config` is covered by an active binding.
#[must_use]
pub fn config_has_owner_authorized_binding(
    project_id: uuid::Uuid,
    config: &GiteaPullRequestConfig,
    bindings: &[ProviderSecretBinding],
) -> bool {
    provider_secret_bindings_cover(
        project_id,
        &GiteaPullRequestClient::provider_config(config),
        bindings,
    )
}

/// Parsed Gitea pull request identity/state relevant to protected integration sync.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiteaPullRequest {
    /// Gitea pull request number.
    pub number: u64,
    /// Safe http(s) pull request URL when present.
    pub url: Option<String>,
    /// `open` or `closed`.
    pub state: String,
    /// True when Gitea reports the PR merged.
    pub merged: bool,
    /// Actual remote merge commit SHA reported by Gitea when merged.
    pub merge_commit_sha: Option<String>,
    /// Head branch ref (must equal the deterministic integration branch).
    pub head_ref: String,
    /// Authorized head repository identity (`owner/repo`) parsed from the PR head.
    pub head_repository: String,
    /// Exact head commit SHA when reported.
    pub head_sha: Option<String>,
    /// Base branch ref (must equal the protected base branch).
    pub base_ref: String,
    /// Authorized base repository identity (`owner/repo`) parsed from the PR base.
    pub base_repository: String,
}

impl GiteaPullRequest {
    /// True only when both PR head and base repository identities match the authorized project
    /// repository (case-insensitive), rejecting fork/missing/mismatched identities.
    #[must_use]
    pub fn matches_repository(&self, authorized_repository: &str) -> bool {
        let authorized = authorized_repository.trim();
        !authorized.is_empty()
            && self.head_repository.eq_ignore_ascii_case(authorized)
            && self.base_repository.eq_ignore_ascii_case(authorized)
    }
}

/// Server-side Gitea pull request API client.
#[derive(Clone)]
pub struct GiteaPullRequestClient {
    transport: Option<Arc<dyn ProviderHttpTransport>>,
    secrets: Option<Arc<dyn ProviderSecretResolver>>,
    lease: Option<(Arc<dyn crate::auth::Clock>, time::OffsetDateTime)>,
}

impl std::fmt::Debug for GiteaPullRequestClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GiteaPullRequestClient")
            .field("transport_configured", &self.transport.is_some())
            .field("secrets_configured", &self.secrets.is_some())
            .field("lease_limited", &self.lease.is_some())
            .finish()
    }
}

impl Default for GiteaPullRequestClient {
    fn default() -> Self {
        Self {
            transport: ReqwestHttpTransport::optional(),
            secrets: Some(Arc::new(EnvSecretResolver)),
            lease: None,
        }
    }
}

impl GiteaPullRequestClient {
    /// Builds a client with explicit transport and secret resolver (tests may omit both to fail
    /// closed without network/secret resolution).
    #[must_use]
    pub fn new(
        transport: Option<Arc<dyn ProviderHttpTransport>>,
        secrets: Option<Arc<dyn ProviderSecretResolver>>,
    ) -> Self {
        Self {
            transport,
            secrets,
            lease: None,
        }
    }

    /// Applied only to the client clone used by one worker result. A later
    /// discovery page, create or merge must still fit the original window.
    pub(super) fn limit_to_lease(
        &mut self,
        clock: Arc<dyn crate::auth::Clock>,
        deadline: time::OffsetDateTime,
    ) {
        self.lease = Some((clock, deadline));
    }

    /// Isolated test client bound to an explicit transport/resolver.
    #[must_use]
    pub fn isolated(
        transport: Arc<dyn ProviderHttpTransport>,
        secrets: Arc<dyn ProviderSecretResolver>,
    ) -> Self {
        Self::new(Some(transport), Some(secrets))
    }

    /// Returns the non-secret provider config used for secret binding derivation.
    #[must_use]
    pub fn provider_config(config: &GiteaPullRequestConfig) -> Value {
        json!({
            "provider": "gitea_actions",
            "base_url": config.base_url.trim().trim_end_matches('/'),
            "repository": config.repository.trim(),
            "secret_ref": config.secret_ref.trim(),
        })
    }

    /// Normalized owner-authorized destination `<base_url>/<repository>`.
    #[must_use]
    pub fn destination(config: &GiteaPullRequestConfig) -> String {
        format!(
            "{}/{}",
            config.base_url.trim().trim_end_matches('/'),
            config.repository.trim().trim_matches('/')
        )
    }

    fn base_url(config: &GiteaPullRequestConfig) -> Result<String, ProviderError> {
        let raw = config.base_url.trim().trim_end_matches('/');
        let normalized =
            sanitize_provider_url(raw).ok_or(ProviderError::InvalidConfig("base_url"))?;
        Ok(normalized.trim_end_matches('/').to_owned())
    }

    fn repository(config: &GiteaPullRequestConfig) -> Result<String, ProviderError> {
        let repository = config.repository.trim();
        if !valid_gitea_repository(repository) {
            return Err(ProviderError::InvalidConfig("repository"));
        }
        Ok(repository.to_owned())
    }

    fn project_pull(
        config: &GiteaPullRequestConfig,
        response: &Value,
    ) -> Result<GiteaPullRequest, ProviderError> {
        let mut pull = parse_pull_request(response)?;
        // Never persist URLs from provider content: the host, repository
        // and PR number are sufficient to build the authorized UI link.
        let url = format!(
            "{}/{}/pulls/{}",
            Self::base_url(config)?,
            Self::repository(config)?,
            pull.number
        );
        pull.url = (url.len() <= 2048).then_some(url);
        Ok(pull)
    }

    fn resolve_token(
        &self,
        project_id: uuid::Uuid,
        config: &GiteaPullRequestConfig,
        bindings: &[ProviderSecretBinding],
    ) -> Result<String, ProviderError> {
        let provider_config = Self::provider_config(config);
        if provider_secret_binding_requirements(&provider_config)?.is_empty() {
            return Err(ProviderError::InvalidConfig("secret_ref"));
        }
        resolve_bound_provider_secret(
            project_id,
            &provider_config,
            bindings,
            self.secrets.as_deref(),
        )
    }

    async fn send_with_token(
        &self,
        token: &str,
        method: &'static str,
        url: String,
        body: Value,
    ) -> Result<ProviderHttpResponse, ProviderError> {
        let Some(transport) = &self.transport else {
            return Err(ProviderError::Unavailable);
        };
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".to_owned(), format!("token {token}"));
        headers.insert("Accept".to_owned(), "application/json".to_owned());
        if !body.is_null() {
            headers.insert("Content-Type".to_owned(), "application/json".to_owned());
        }
        let request = HttpRequestTemplate {
            method,
            url,
            headers,
            body,
        };
        let response = if let Some((clock, deadline)) = &self.lease {
            let left = *deadline - clock.now();
            if !left.is_positive() {
                return Err(ProviderError::Unavailable);
            }
            tokio::time::timeout(left.unsigned_abs(), transport.send(&request))
                .await
                .map_err(|_| ProviderError::Unavailable)??
        } else {
            transport.send(&request).await?
        };
        if !(200..300).contains(&response.status) {
            return Err(ProviderError::Rejected(format!(
                "http_status_{}",
                response.status
            )));
        }
        Ok(response)
    }

    async fn request(
        &self,
        project_id: uuid::Uuid,
        config: &GiteaPullRequestConfig,
        bindings: &[ProviderSecretBinding],
        method: &'static str,
        path: &str,
        query: &[(&str, String)],
        body: Value,
    ) -> Result<Value, ProviderError> {
        let token = self.resolve_token(project_id, config, bindings)?;
        let base = Self::base_url(config)?;
        let repository = Self::repository(config)?;
        let url = format!("{base}/api/v1/repos/{repository}/{path}");
        let url = if query.is_empty() {
            url
        } else {
            let mut parsed =
                Url::parse(&url).map_err(|_| ProviderError::InvalidConfig("base_url"))?;
            {
                let mut pairs = parsed.query_pairs_mut();
                for (key, value) in query {
                    pairs.append_pair(key, value);
                }
            }
            parsed.to_string()
        };
        let response = self.send_with_token(&token, method, url, body).await?;
        if response.body.is_null() && method == "POST" {
            return Ok(Value::Null);
        }
        if response.body.is_null() {
            return Err(ProviderError::Rejected(
                "invalid_pull_request_response".to_owned(),
            ));
        }
        Ok(response.body)
    }

    /// Lists all PR pages for a repository, following pagination until a genuinely empty page (or
    /// a consistent server-reported total) is observed.
    ///
    /// APIs that cap `limit` below 50 entries per page are still traversed fully; a repeated page,
    /// malformed response, inconsistent total or exhausted safety bound fails closed as
    /// `pull_request_discovery_incomplete` so callers never create duplicate PRs from a partial
    /// listing.
    pub async fn list_pull_requests(
        &self,
        project_id: uuid::Uuid,
        config: &GiteaPullRequestConfig,
        bindings: &[ProviderSecretBinding],
    ) -> Result<Vec<GiteaPullRequest>, ProviderError> {
        let mut pulls = Vec::new();
        let mut seen_numbers = std::collections::BTreeSet::new();
        let mut expected_total: Option<u64> = None;
        for page in 1..=MAX_PULL_REQUEST_PAGES {
            let body = self
                .request(
                    project_id,
                    config,
                    bindings,
                    "GET",
                    "pulls",
                    &[
                        ("state", "all".to_owned()),
                        ("page", page.to_string()),
                        ("limit", "50".to_owned()),
                    ],
                    Value::Null,
                )
                .await?;
            let (items, page_total) = match body {
                Value::Array(items) => (items, None),
                Value::Object(map) => {
                    let items = map
                        .get("items")
                        .or_else(|| map.get("pulls"))
                        .and_then(Value::as_array)
                        .cloned()
                        .ok_or(ProviderError::Rejected(
                            "invalid_pull_request_response".to_owned(),
                        ))?;
                    let total = map
                        .get("total_count")
                        .or_else(|| map.get("totalCount"))
                        .or_else(|| map.get("total"))
                        .map(|raw| {
                            raw.as_u64()
                                .or_else(|| raw.as_i64().and_then(|n| u64::try_from(n).ok()))
                                .ok_or(ProviderError::Rejected(
                                    "invalid_pull_request_response".to_owned(),
                                ))
                        })
                        .transpose()?;
                    (items, total)
                }
                _ => {
                    return Err(ProviderError::Rejected(
                        "invalid_pull_request_response".to_owned(),
                    ));
                }
            };
            if let Some(total) = page_total {
                if expected_total.is_some_and(|expected| expected != total) {
                    return Err(ProviderError::Rejected(
                        "pull_request_discovery_incomplete".to_owned(),
                    ));
                }
                expected_total = Some(total);
            }
            if items.is_empty() {
                if expected_total
                    .is_some_and(|total| u64::try_from(pulls.len()).ok() != Some(total))
                {
                    return Err(ProviderError::Rejected(
                        "pull_request_discovery_incomplete".to_owned(),
                    ));
                }
                return Ok(pulls);
            }
            for item in items {
                let pull = Self::project_pull(config, &item)?;
                if !seen_numbers.insert(pull.number) {
                    return Err(ProviderError::Rejected(
                        "pull_request_discovery_incomplete".to_owned(),
                    ));
                }
                pulls.push(pull);
            }
            if let Some(total) = expected_total {
                let seen = u64::try_from(pulls.len()).map_err(|_| {
                    ProviderError::Rejected("pull_request_discovery_incomplete".to_owned())
                })?;
                if seen > total {
                    return Err(ProviderError::Rejected(
                        "pull_request_discovery_incomplete".to_owned(),
                    ));
                }
                if seen == total {
                    return Ok(pulls);
                }
            }
        }
        Err(ProviderError::Rejected(
            "pull_request_discovery_incomplete".to_owned(),
        ))
    }

    /// Finds existing PRs whose head branch equals `head_branch`, base branch equals
    /// `base_branch`, and both head/base repository identities equal the authorized repository.
    pub async fn find_matching_pull_requests(
        &self,
        project_id: uuid::Uuid,
        config: &GiteaPullRequestConfig,
        bindings: &[ProviderSecretBinding],
        head_branch: &str,
        base_branch: &str,
    ) -> Result<Vec<GiteaPullRequest>, ProviderError> {
        let repository = Self::repository(config)?;
        let pulls = self
            .list_pull_requests(project_id, config, bindings)
            .await?;
        Ok(pulls
            .into_iter()
            .filter(|pull| {
                pull.head_ref == head_branch
                    && pull.base_ref == base_branch
                    && pull.matches_repository(&repository)
            })
            .collect())
    }

    /// Creates a pull request (caller must first re-find existing PRs for idempotency).
    pub async fn create_pull_request(
        &self,
        project_id: uuid::Uuid,
        config: &GiteaPullRequestConfig,
        bindings: &[ProviderSecretBinding],
        head_branch: &str,
        base_branch: &str,
        title: &str,
        body: &str,
    ) -> Result<GiteaPullRequest, ProviderError> {
        let response = self
            .request(
                project_id,
                config,
                bindings,
                "POST",
                "pulls",
                &[],
                json!({
                    "head": head_branch,
                    "base": base_branch,
                    "title": title,
                    "body": body,
                }),
            )
            .await?;
        let repository = Self::repository(config)?;
        let pull = Self::project_pull(config, &response)?;
        if pull.head_ref != head_branch
            || pull.base_ref != base_branch
            || !pull.matches_repository(&repository)
        {
            return Err(ProviderError::Rejected(
                "pull_request_target_mismatch".to_owned(),
            ));
        }
        Ok(pull)
    }

    /// Fetches the current state of a pull request.
    pub async fn get_pull_request(
        &self,
        project_id: uuid::Uuid,
        config: &GiteaPullRequestConfig,
        bindings: &[ProviderSecretBinding],
        number: u64,
    ) -> Result<GiteaPullRequest, ProviderError> {
        let response = self
            .request(
                project_id,
                config,
                bindings,
                "GET",
                &format!("pulls/{number}"),
                &[],
                Value::Null,
            )
            .await?;
        let repository = Self::repository(config)?;
        let pull = Self::project_pull(config, &response)?;
        if pull.number != number {
            return Err(ProviderError::Rejected(
                "pull_request_number_mismatch".to_owned(),
            ));
        }
        if !pull.matches_repository(&repository) {
            return Err(ProviderError::Rejected(
                "pull_request_repository_mismatch".to_owned(),
            ));
        }
        Ok(pull)
    }

    /// Arms Gitea's native auto-merge (`merge_when_checks_succeed`) for the exact approved head.
    ///
    /// Never sets `force_merge`; branch protections and required CI are enforced by Gitea.
    pub async fn arm_native_auto_merge(
        &self,
        project_id: uuid::Uuid,
        config: &GiteaPullRequestConfig,
        bindings: &[ProviderSecretBinding],
        number: u64,
        expected_head_sha: &str,
    ) -> Result<Value, ProviderError> {
        self.request(
            project_id,
            config,
            bindings,
            "POST",
            &format!("pulls/{number}/merge"),
            &[],
            json!({
                "do": "merge",
                "merge_when_checks_succeed": true,
                "head_commit_id": expected_head_sha,
                "delete_branch_after_merge": false,
            }),
        )
        .await
    }
}

/// Parses a Gitea pull request payload, failing closed on malformed identity fields.
pub fn parse_pull_request(value: &Value) -> Result<GiteaPullRequest, ProviderError> {
    let invalid = || ProviderError::Rejected("invalid_pull_request_response".to_owned());
    let object = value.as_object().ok_or_else(invalid)?;
    let number = object
        .get("number")
        .and_then(|raw| {
            raw.as_u64()
                .or_else(|| raw.as_i64().and_then(|n| u64::try_from(n).ok()))
        })
        .filter(|number| *number > 0 && i64::try_from(*number).is_ok())
        .ok_or_else(invalid)?;
    let head = object
        .get("head")
        .and_then(Value::as_object)
        .ok_or_else(invalid)?;
    let base = object
        .get("base")
        .and_then(Value::as_object)
        .ok_or_else(invalid)?;
    let head_ref = head
        .get("ref")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && *value == value.trim())
        .ok_or_else(invalid)?
        .to_owned();
    let base_ref = base
        .get("ref")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && *value == value.trim())
        .ok_or_else(invalid)?
        .to_owned();
    let head_repository = parse_repository_identity(head)?;
    let base_repository = parse_repository_identity(base)?;
    let head_sha = parse_optional_commit(head.get("sha"), "invalid_pull_request_identity")?;
    let merge_commit_sha = parse_optional_commit(
        object.get("merge_commit_sha"),
        "invalid_pull_request_merge_identity",
    )?;
    let merged = match object.get("merged") {
        Some(Value::Bool(value)) => *value,
        None => false,
        _ => return Err(invalid()),
    };
    let state = object
        .get("state")
        .and_then(Value::as_str)
        .filter(|value| matches!(*value, "open" | "closed"))
        .ok_or_else(invalid)?;
    if (merged && state != "closed")
        || (!merged
            && object
                .get("merged_at")
                .is_some_and(|value| !value.is_null()))
    {
        return Err(invalid());
    }
    Ok(GiteaPullRequest {
        number,
        url: None,
        state: state.to_owned(),
        merged,
        merge_commit_sha,
        head_ref,
        head_repository,
        head_sha,
        base_ref,
        base_repository,
    })
}

fn parse_repository_identity(
    branch: &serde_json::Map<String, Value>,
) -> Result<String, ProviderError> {
    let invalid = || ProviderError::Rejected("invalid_pull_request_identity".to_owned());
    let repo = branch
        .get("repo")
        .and_then(Value::as_object)
        .ok_or_else(invalid)?;
    let owner = repo.get("owner").and_then(Value::as_object);
    let login = owner.and_then(|o| o.get("login")).and_then(Value::as_str);
    let username = owner
        .and_then(|o| o.get("username"))
        .and_then(Value::as_str);
    let name = repo.get("name").and_then(Value::as_str);
    let candidate = match repo.get("full_name") {
        Some(value) => value.as_str().ok_or_else(invalid)?.to_owned(),
        None => format!(
            "{}/{}",
            login.or(username).ok_or_else(invalid)?,
            name.ok_or_else(invalid)?
        ),
    };
    let (org, project) = candidate.split_once('/').ok_or_else(invalid)?;
    if !valid_gitea_repository(&candidate)
        || [login, username]
            .into_iter()
            .flatten()
            .any(|o| !org.eq_ignore_ascii_case(o))
        || name.is_some_and(|n| !project.eq_ignore_ascii_case(n))
    {
        return Err(invalid());
    }
    Ok(candidate)
}

fn parse_optional_commit(
    value: Option<&Value>,
    code: &'static str,
) -> Result<Option<String>, ProviderError> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let Some(raw) = value.as_str() else {
        return Err(ProviderError::Rejected(code.to_owned()));
    };
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if !atrium_contracts::updates::is_full_commit_oid(&trimmed) {
        return Err(ProviderError::Rejected(code.to_owned()));
    }
    Ok(Some(trimmed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct PagedPullTransport {
        pages: Vec<Vec<Value>>,
        requests: Mutex<Vec<u32>>,
    }

    impl crate::environments::provider::ProviderHttpTransport for PagedPullTransport {
        fn send<'a>(
            &'a self,
            request: &'a HttpRequestTemplate,
        ) -> crate::environments::provider::ProviderFuture<'a, ProviderHttpResponse> {
            Box::pin(async move {
                let parsed = Url::parse(&request.url)
                    .map_err(|_| ProviderError::InvalidConfig("base_url"))?;
                let page = parsed
                    .query_pairs()
                    .find_map(|(key, value)| {
                        (key == "page").then(|| value.parse::<u32>().ok()).flatten()
                    })
                    .unwrap_or(1);
                self.requests.lock().expect("lock").push(page);
                let items = self
                    .pages
                    .get(usize::try_from(page.saturating_sub(1)).unwrap_or(usize::MAX))
                    .cloned()
                    .unwrap_or_default();
                Ok(ProviderHttpResponse {
                    status: 200,
                    body: Value::Array(items),
                    location: None,
                })
            })
        }
    }

    fn pull_json(number: u64, head_ref: &str, head_sha: &str) -> Value {
        json!({
            "number": number,
            "state": "open",
            "head": {
                "ref": head_ref,
                "sha": head_sha,
                "repo": { "full_name": "org/repo" }
            },
            "base": {
                "ref": "dev",
                "repo": { "full_name": "org/repo" }
            }
        })
    }

    #[tokio::test]
    async fn pagination_follows_capped_pages_through_page_eleven_and_fails_closed_on_repeats() {
        let project_id = uuid::Uuid::now_v7();
        let config = GiteaPullRequestConfig {
            base_url: "http://127.0.0.1:43210".to_owned(),
            repository: "org/repo".to_owned(),
            secret_ref: "secret://atrium/gitea-token".to_owned(),
            auto_merge: false,
        };
        let binding = ProviderSecretBinding {
            project_id,
            provider: "gitea_actions".to_owned(),
            secret_ref: "secret://atrium/gitea-token".to_owned(),
            destination: GiteaPullRequestClient::destination(&config),
            authorized_by: uuid::Uuid::now_v7(),
        };
        let reviewed_head = "a".repeat(40);
        let mut pages = Vec::new();
        for number in 1..=10_u64 {
            pages.push(vec![pull_json(
                number,
                &format!("other/{number}"),
                &reviewed_head,
            )]);
        }
        pages.push(vec![pull_json(
            11,
            "atrium/integration/target",
            &reviewed_head,
        )]);
        pages.push(Vec::new());
        let transport = Arc::new(PagedPullTransport {
            pages: pages.clone(),
            requests: Mutex::new(Vec::new()),
        });
        let client = GiteaPullRequestClient::isolated(
            transport.clone(),
            Arc::new(crate::environments::provider::MapSecretResolver::new([(
                "secret://atrium/gitea-token".to_owned(),
                "token-value".to_owned(),
            )])),
        );
        let found = client
            .find_matching_pull_requests(
                project_id,
                &config,
                std::slice::from_ref(&binding),
                "atrium/integration/target",
                "dev",
            )
            .await
            .expect("paginated discovery");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].number, 11);
        let requests = transport.requests.lock().expect("lock").clone();
        assert!(
            requests.contains(&11) && requests.contains(&12),
            "discovery must traverse capped pages until an empty page: {requests:?}"
        );

        // A server that ignores the page parameter and repeats the same PR fails closed.
        let repeated_item = pull_json(1, "other/1", &reviewed_head);
        let repeated = Arc::new(PagedPullTransport {
            pages: vec![vec![repeated_item.clone()], vec![repeated_item]],
            requests: Mutex::new(Vec::new()),
        });
        let repeated_client = GiteaPullRequestClient::isolated(
            repeated,
            Arc::new(crate::environments::provider::MapSecretResolver::new([(
                "secret://atrium/gitea-token".to_owned(),
                "token-value".to_owned(),
            )])),
        );
        let error = repeated_client
            .find_matching_pull_requests(
                project_id,
                &config,
                std::slice::from_ref(&binding),
                "atrium/integration/target",
                "dev",
            )
            .await
            .expect_err("repeated page must fail closed");
        assert!(matches!(
            error,
            ProviderError::Rejected(ref code) if code == "pull_request_discovery_incomplete"
        ));
    }

    #[test]
    fn contradictory_or_ambiguous_pull_request_evidence_cannot_be_merged() {
        let valid = pull_json(1, "atrium/integration/head", &"a".repeat(40));
        for (field, value) in [
            ("merged_at", json!("2026-01-03T02:03:04Z")),
            ("merged", json!(true)),
            ("state", json!("unknown")),
            ("number", json!(u64::MAX)),
        ] {
            let mut item = valid.clone();
            item["merged"] = json!(false);
            item["merge_commit_sha"] = json!("c".repeat(40));
            item[field] = value;
            assert!(parse_pull_request(&item).is_err(), "{field}");
        }
        let mut contradictory = valid;
        contradictory["head"]["repo"]["owner"] = json!({"login":"fork"});
        contradictory["head"]["repo"]["name"] = json!("repo");
        assert!(parse_pull_request(&contradictory).is_err());
    }

    #[test]
    fn pull_request_parser_requires_exact_identity_and_sanitizes_urls() {
        let valid = json!({
            "number": 7,
            "html_url": "https://gitea.example.invalid/org/repo/pulls/7?token=raw",
            "state": "closed",
            "merged": true,
            "merge_commit_sha": "e".repeat(40),
            "head": {
                "ref": "atrium/integration/abc",
                "sha": "a".repeat(40),
                "repo": { "full_name": "org/repo" }
            },
            "base": {
                "ref": "dev",
                "repo": { "full_name": "org/repo" }
            }
        });
        let parsed = parse_pull_request(&valid).expect("parse");
        assert_eq!(parsed.number, 7);
        assert!(parsed.merged);
        assert_eq!(parsed.head_ref, "atrium/integration/abc");
        assert_eq!(parsed.head_repository, "org/repo");
        assert_eq!(parsed.base_ref, "dev");
        assert_eq!(parsed.base_repository, "org/repo");
        assert!(parsed.matches_repository("org/repo"));
        assert!(parsed.url.is_none(), "unsafe query URL is dropped");
        assert_eq!(parsed.merge_commit_sha, Some("e".repeat(40)));

        let fork = json!({
            "number": 8,
            "state": "open",
            "head": {
                "ref": "atrium/integration/abc",
                "sha": "a".repeat(40),
                "repo": { "full_name": "fork/repo" }
            },
            "base": {
                "ref": "dev",
                "repo": { "full_name": "org/repo" }
            }
        });
        let fork = parse_pull_request(&fork).expect("parse fork");
        assert!(!fork.matches_repository("org/repo"));

        let missing_repo = json!({
            "number": 7,
            "head": { "ref": "atrium/integration/abc", "sha": "a".repeat(40) },
            "base": { "ref": "dev", "repo": { "full_name": "org/repo" } }
        });
        assert!(parse_pull_request(&missing_repo).is_err());

        let missing_base = json!({
            "number": 7,
            "head": {
                "ref": "atrium/integration/abc",
                "sha": "a".repeat(40),
                "repo": { "full_name": "org/repo" }
            },
            "base": {}
        });
        assert!(parse_pull_request(&missing_base).is_err());
        let bad_number = json!({
            "number": 0,
            "head": { "ref": "x", "repo": { "full_name": "org/repo" } },
            "base": { "ref": "dev", "repo": { "full_name": "org/repo" } }
        });
        assert!(parse_pull_request(&bad_number).is_err());
        let invalid_sha = json!({
            "number": 1,
            "head": {
                "ref": "x",
                "sha": "bad",
                "repo": { "full_name": "org/repo" }
            },
            "base": { "ref": "dev", "repo": { "full_name": "org/repo" } }
        });
        assert!(parse_pull_request(&invalid_sha).is_err());
    }

    #[test]
    fn client_config_derives_bound_destination_and_never_accepts_raw_secret_ref() {
        let config = GiteaPullRequestConfig {
            base_url: "https://gitea.example.invalid/".to_owned(),
            repository: "org/repo".to_owned(),
            secret_ref: "secret://atrium/gitea-token".to_owned(),
            auto_merge: false,
        };
        assert_eq!(
            GiteaPullRequestClient::destination(&config),
            "https://gitea.example.invalid/org/repo"
        );
        let provider_config = GiteaPullRequestClient::provider_config(&config);
        assert_eq!(provider_config["provider"], "gitea_actions");
        let client = GiteaPullRequestClient::new(None, None);
        let error = client
            .resolve_token(uuid::Uuid::nil(), &config, &[])
            .expect_err("unbound client fails closed");
        assert!(matches!(
            error,
            ProviderError::InvalidConfig("secret_binding_denied")
        ));

        let raw = GiteaPullRequestConfig {
            secret_ref: "raw-token".to_owned(),
            ..config
        };
        let error = client
            .resolve_token(uuid::Uuid::nil(), &raw, &[])
            .expect_err("raw secret rejected");
        assert!(matches!(error, ProviderError::InvalidConfig(_)));

        let local = GiteaPullRequestConfig {
            base_url: "http://127.0.0.1:43210".to_owned(),
            repository: "org/repo".to_owned(),
            secret_ref: "secret://atrium/gitea-token".to_owned(),
            auto_merge: false,
        };
        assert_eq!(
            GiteaPullRequestClient::base_url(&local).expect("base"),
            "http://127.0.0.1:43210"
        );
        assert_eq!(
            GiteaPullRequestClient::destination(&local),
            "http://127.0.0.1:43210/org/repo"
        );
        let project_id = uuid::Uuid::now_v7();
        let binding = ProviderSecretBinding {
            project_id,
            provider: "gitea_actions".to_owned(),
            secret_ref: "secret://atrium/gitea-token".to_owned(),
            destination: "http://127.0.0.1:43210/org/repo".to_owned(),
            authorized_by: uuid::Uuid::now_v7(),
        };
        assert!(config_has_owner_authorized_binding(
            project_id,
            &local,
            std::slice::from_ref(&binding)
        ));
        let bound_client = GiteaPullRequestClient::isolated(
            Arc::new(crate::environments::provider::ReqwestHttpTransport::new().expect("client")),
            Arc::new(crate::environments::provider::MapSecretResolver::new([(
                "secret://atrium/gitea-token".to_owned(),
                "token-value".to_owned(),
            )])),
        );
        assert_eq!(
            bound_client
                .resolve_token(project_id, &local, std::slice::from_ref(&binding))
                .expect("bound token"),
            "token-value"
        );
    }
}
