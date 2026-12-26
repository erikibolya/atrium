//! Owner-operated probes. The local allowlist binds a test to an immutable plan
//! and exact operation. Task text, results and model output never select a URL,
//! executable, credential or expected value.
use crate::{ApiClient, CliError, api_call_json};
use atrium_contracts::acceptance::{Observation, ObservationReport};
use atrium_contracts::environments::EnvironmentDeploymentId;
use atrium_contracts::ids::{AcceptanceVersion, ProjectId, Sha256Hash, TaskId};
use atrium_contracts::orchestrator::ServiceRequirement;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs::File, io::Read, time::Duration};
use time::OffsetDateTime;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    project: ProjectId,
    checks: Vec<Probe>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Probe {
    version: AcceptanceVersion,
    key: String,
    service: Option<ServiceRequirement>,
    target: String,
    expected: Option<Value>,
    source: Option<String>,
    test_import: Option<String>,
}

#[derive(Deserialize)]
struct Pending {
    task_id: TaskId,
    version: AcceptanceVersion,
    reason: Option<String>,
    revision: u64,
    build_commit: Option<String>,
    required_commits: Vec<String>,
    checks: Vec<Check>,
}

#[derive(Deserialize)]
struct Check {
    key: String,
    service: Option<ServiceRequirement>,
    deployment_id: Option<EnvironmentDeploymentId>,
    deployment_commit: Option<String>,
    outcome: Option<ObservationState>,
    fresh: bool,
    current: bool,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ObservationState {
    Passed,
    Failed,
    Skipped,
    #[serde(other)]
    Waiting,
}

fn config_error() -> CliError {
    CliError::config(
        "Invalid acceptance configuration; supply unique version/key pairs with a fixed comparison or a dedicated test import.",
    )
}

fn load(path: &str) -> Result<Config, CliError> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| config_error())?
        .take(1_048_577)
        .read_to_end(&mut bytes)
        .map_err(|_| config_error())?;
    if bytes.len() > 1_048_576 {
        return Err(config_error());
    }
    let config: Config = serde_json::from_slice(&bytes).map_err(|_| config_error())?;
    let mut seen = BTreeSet::new();
    if config.checks.is_empty() {
        return Err(config_error());
    }
    for probe in &config.checks {
        let import = probe.service.as_ref().is_some_and(|s| s.import);
        if !seen.insert((probe.version, probe.key.as_str()))
            || probe.key.is_empty()
            || import != probe.source.is_some()
            || import != probe.test_import.is_some()
            || import == probe.expected.is_some()
            || probe.expected.as_ref().is_some_and(Value::is_null)
        {
            return Err(config_error());
        }
        for endpoint in [
            Some(&probe.target),
            probe.source.as_ref(),
            probe.test_import.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            // Same TLS and redirect policy as the operator CLI, separate unauthenticated client.
            ApiClient::new(endpoint, None)?;
        }
    }
    Ok(config)
}

fn now_ms() -> i64 {
    let now = OffsetDateTime::now_utc();
    now.unix_timestamp() * 1000 + i64::from(now.millisecond())
}

fn call(url: &str, key: Option<&str>) -> Result<Value, Observation> {
    let client = ApiClient::new(url, None).map_err(|_| Observation::Skipped)?;
    let response = if let Some(key) = key {
        client.json_request("POST", "", None, &[("idempotency-key", key)], None)
    } else {
        client.json_request("GET", "", None, &[("cache-control", "no-cache")], None)
    }
    .map_err(|e| {
        if e.code == crate::EXIT_TRANSPORT {
            Observation::Offline
        } else {
            Observation::Failed
        }
    })?;
    match response.status {
        401 | 403 => Err(Observation::Denied),
        408 | 429 | 502..=504 => Err(Observation::Offline),
        204 if key.is_some() => Ok(Value::Null),
        200 => {
            let value: Value =
                serde_json::from_slice(&response.body).map_err(|_| Observation::Failed)?;
            match value.get("result").and_then(Value::as_str) {
                Some("skipped") => Err(Observation::Skipped),
                Some("passed") => Ok(value),
                _ => Err(Observation::Failed),
            }
        }
        _ => Err(Observation::Failed),
    }
}

fn target(probe: &Probe, report: &ObservationReport) -> Result<Value, Observation> {
    let value = call(&probe.target, None)?;
    if value["build_commit"] != report.build_commit
        || value["deployment_id"] != json!(report.deployment_id)
        || report.included_commits.iter().any(|sha| {
            !value["included_commits"]
                .as_array()
                .is_some_and(|commits| commits.iter().any(|item| item == sha))
        })
    {
        return Err(Observation::Stale);
    }
    Ok(value)
}

fn records(value: &Value) -> Result<BTreeSet<&str>, Observation> {
    let rows = value["records"].as_array().ok_or(Observation::Failed)?;
    let mut values = BTreeSet::new();
    for row in rows {
        let id = row
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or(Observation::Failed)?;
        if !values.insert(id) {
            return Err(Observation::Failed);
        }
    }
    Ok(values)
}

fn source_time(value: &Value, started: i64) -> Result<i64, Observation> {
    value["data_at_ms"]
        .as_i64()
        .filter(|t| (started..=now_ms()).contains(t))
        .ok_or(Observation::Stale)
}

fn measure(probe: &Probe, report: &mut ObservationReport) -> Result<(), Observation> {
    let started = now_ms();
    let initial = target(probe, report)?;
    if let Some(expected) = &probe.expected {
        if probe.service.is_some() {
            report.data_at_ms = Some(source_time(&initial, started)?);
        }
        if initial.get("value") != Some(expected) {
            return Err(Observation::Failed);
        }
        report.assertions = 1;
        return Ok(());
    }
    // Import probes need an isolated, initially empty target. Two distinct
    // executions must produce the very same persisted identities and values.
    let before = records(&initial)?;
    report.initial_count = u32::try_from(before.len()).ok();
    if !before.is_empty() {
        return Err(Observation::Failed);
    }
    let source = call(probe.source.as_deref().ok_or(Observation::Skipped)?, None)?;
    report.data_at_ms = Some(source_time(&source, started)?);
    let reference = records(&source)?;
    if reference.is_empty() {
        return Err(Observation::Failed);
    }
    report.source_count = u32::try_from(reference.len()).ok();
    for round in 1..=2 {
        let key = format!(
            "{}-{}-{}-{round}",
            probe.version, probe.key, report.expected_revision
        );
        call(
            probe.test_import.as_deref().ok_or(Observation::Skipped)?,
            Some(&key),
        )?;
        let after = target(probe, report)?;
        let found = records(&after)?;
        report.matched_count = u32::try_from(reference.intersection(&found).count()).ok();
        if found != reference {
            return Err(Observation::Failed);
        }
        report.assertions += 1;
    }
    Ok(())
}

fn observe(
    task: &Pending,
    check: &Check,
    probe: &Probe,
    commit: &str,
) -> Result<ObservationReport, CliError> {
    let mut included_commits = task.required_commits.clone();
    let deployed = check.deployment_commit.as_deref().unwrap_or(commit);
    if deployed != commit {
        if check.service.is_none()
            || check.deployment_id.is_none()
            || !atrium_contracts::updates::is_full_commit_oid(deployed)
        {
            return Err(CliError::api("Invalid deployment identity."));
        }
        // The remote PR merge can differ from the final local merge. Both
        // the original revision and all other required children must be
        // present in the independent probe's observed Git history.
        included_commits.push(commit.to_owned());
    }
    let mut report = ObservationReport {
        version: task.version,
        expected_revision: task.revision,
        check_key: probe.key.clone(),
        service: probe.service.clone(),
        deployment_id: check.deployment_id,
        build_commit: deployed.to_owned(),
        included_commits,
        result: Observation::Skipped,
        observed_at_ms: 0,
        evidence: None,
        assertions: 0,
        data_at_ms: None,
        initial_count: None,
        source_count: None,
        matched_count: None,
    };
    report.result = measure(probe, &mut report)
        .err()
        .unwrap_or(Observation::Passed);
    report.observed_at_ms = now_ms();
    let record = serde_json::to_vec(&report).map_err(|_| config_error())?;
    report.evidence = Some(
        Sha256Hash::parse(&format!("sha256:{:x}", Sha256::digest(record)))
            .map_err(|_| config_error())?,
    );
    Ok(report)
}

fn once(client: &ApiClient, config: &Config) -> Result<Value, CliError> {
    let path = format!("/api/v1/projects/{}/acceptance", config.project);
    let mut list = api_call_json(client, "GET", &path, None, &[])?;
    let tasks: Vec<Pending> = serde_json::from_value(list["items"].take())
        .map_err(|_| CliError::api("Invalid verification queue."))?;
    let mut reported = 0;
    let mut accepted = 0;
    for mut task in tasks {
        if !matches!(
            task.reason.as_deref(),
            Some("goal_evidence_missing" | "goal_external_dependency" | "goal_check_failed")
        ) {
            continue;
        }
        let Some(commit) = task.build_commit.as_deref() else {
            continue;
        };
        for check in &task.checks {
            if check.service.is_some() && check.deployment_id.is_none()
                || check.fresh && check.outcome == Some(ObservationState::Passed)
                || check.current
                    && matches!(
                        check.outcome,
                        Some(ObservationState::Failed | ObservationState::Skipped)
                    )
            {
                continue;
            }
            let Some(probe) = config.checks.iter().find(|p| {
                p.version == task.version && p.key == check.key && p.service == check.service
            }) else {
                continue;
            };
            let report = observe(&task, check, probe, commit)?;
            let response = client.json_request(
                "POST",
                &format!("/api/v1/tasks/{}/acceptance", task.task_id),
                Some(&json!(report)),
                &[],
                None,
            )?;
            if response.status == 409 {
                break;
            }
            crate::ensure_success(&response)?;
            let result = crate::parse_json_body(&response)?;
            reported += 1;
            if result["status"] == "done" {
                accepted += 1;
                break;
            }
            task.revision = result["revision"]
                .as_u64()
                .ok_or_else(|| CliError::api("Missing task revision."))?;
        }
    }
    Ok(json!({"reported":reported,"accepted":accepted}))
}

pub(super) fn run(client: &ApiClient, args: &[String]) -> Result<Value, CliError> {
    let [cmd, flag, path, rest @ ..] = args else {
        return Err(CliError::usage("acceptance verify --config PATH [--watch]"));
    };
    if cmd != "verify" || flag != "--config" || (!rest.is_empty() && rest != ["--watch"]) {
        return Err(CliError::usage("acceptance verify --config PATH [--watch]"));
    }
    loop {
        let summary = once(client, &load(path)?)?;
        if rest.is_empty() {
            return Ok(summary);
        }
        println!("{summary}");
        std::thread::sleep(Duration::from_secs(60));
    }
}
