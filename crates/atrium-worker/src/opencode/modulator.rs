//! Modulator decisions use the managed server's authenticated RPC only. Never inspect
//! SSE text, assistant responses, command output or repository files for instructions.
use super::OpenCodeConfig;
use crate::exec::{CommandRunner, CommandSpec, RunOptions};
use crate::runtime::CommandContext;
use atrium_contracts::{domain::TaskKind, worker::CommandPayload};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Duration};

pub(crate) const PIN: &str = "2.5.1";
const MODEL: &str = "deepseek/deepseek-flash";
const FILES: [&str; 6] = [
    "profile.json",
    "profile.ts",
    "telemetry.ts",
    "guards/edit.ts",
    "guards/index.ts",
    "index.ts",
];
// Pin the entire ordered installation, including the code that validates profile.json.
const BUNDLE: &str = "3d38a8cb08635fa05912787b177a545ab06c501bef2a77fddb37f7df5f05fd76";
const GUARDS: [&str; 10] = [
    "build",
    "facts",
    "shell",
    "overlap",
    "ambiguous",
    "anchor",
    "partial",
    "missing",
    "batch",
    "broad",
];

pub(crate) fn parse(mode: Option<&str>, kill: Option<&str>) -> Option<&'static str> {
    if !matches!(kill, None | Some("0" | "false")) {
        return None;
    }
    match mode {
        Some("shadow") => Some("shadow"),
        Some("enforce") => Some("enforce"),
        _ => None,
    }
}
fn pinned(stdout: &str) -> bool {
    stdout.trim() == "opencode v2.5.1"
}

/// Keep the full `OpenCode` project policy when a project can contribute settings
/// or plugin code. Look only at directory entries, including broken symlinks.
/// An inaccessible location is not evidence that the project is unconfigured.
pub(crate) fn project_configuration(directory: &Path) -> bool {
    let Ok(root) = directory.canonicalize() else {
        return true;
    };
    for dir in root.ancestors() {
        for name in [
            ".opencode",
            "opencode.json",
            "opencode.jsonc",
            ".opencode.json",
            ".opencode.jsonc",
        ] {
            if !matches!(fs::symlink_metadata(dir.join(name)), Err(e) if e.kind()==std::io::ErrorKind::NotFound)
            {
                return true;
            }
        }
        // A linked worktree has a .git file. Never inspect a hosting repository
        // or host user directory above the project boundary.
        match fs::symlink_metadata(dir.join(".git")) {
            Ok(meta) => return !(meta.is_dir() || meta.is_file()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return true,
        }
    }
    true
}

/// Never replace explicit configuration passed through the worker's environment.
pub(crate) fn configuration_conflict(config: &OpenCodeConfig, directory: &Path) -> bool {
    config.process_secret_env.iter().any(|(key, _)| {
        [
            "OPENCODE_CONFIG_CONTENT",
            "OPENCODE_CONFIG",
            "OPENCODE_CONFIG_DIR",
        ]
        .iter()
        .any(|name| key.eq_ignore_ascii_case(name))
    }) || project_configuration(directory)
}

/// Private launch policy selected from a trusted task envelope before runtime creation.
#[derive(Debug, Clone)]
pub struct Activation {
    mode: &'static str,
    run: String,
}
impl Activation {
    pub(crate) fn for_command(ctx: &CommandContext, stage: &str) -> Option<Self> {
        let CommandPayload::RunTask(p) = &ctx.command.payload else {
            return None;
        };
        if p.verify_existing_sha.is_some()
            || !matches!(p.task.kind, TaskKind::Implementation | TaskKind::VisualTask)
        {
            return None;
        }
        // The legacy model field alone cannot authorize installing a plugin.
        // Newer envelopes can carry a more specific assignment for this run.
        let selection = p.implementation.as_ref();
        if p.task.model.is_some()
            || p.agent_model.as_deref().is_some_and(|model| model != MODEL)
            || selection.is_some_and(|s| {
                s.model.as_deref().is_some_and(|model| model != MODEL)
                    || s.role_key
                        .as_deref()
                        .is_some_and(|role| role != "programmer")
                    || !matches!(
                        s.agent_name.as_deref(),
                        None | Some("programmer" | "build" | "ambient")
                    )
            })
        {
            return None;
        }
        Self::select(
            ctx.services.config().modulator,
            stage,
            p.task.role_key.as_deref(),
            p.model.as_deref(),
            ctx.services.opencode_config().agent.as_deref(),
            ctx.command.run_id.as_ref().map(ToString::to_string),
        )
    }
    fn select(
        mode: Option<&'static str>,
        stage: &str,
        role: Option<&str>,
        model: Option<&str>,
        agent: Option<&str>,
        run: Option<String>,
    ) -> Option<Self> {
        if stage != "agent"
            || role != Some("programmer")
            || model != Some(MODEL)
            || !matches!(agent, None | Some("build" | "ambient"))
        {
            return None;
        }
        Some(Self {
            mode: mode?,
            run: run?,
        })
    }
    pub(crate) async fn prepare(
        &self,
        runner: &CommandRunner,
        config: &OpenCodeConfig,
        root: &Path,
    ) -> Option<String> {
        let process = config.process.as_ref()?;
        if process.hostname != "127.0.0.1"
            || config.base_url != format!("http://127.0.0.1:{}", process.port)
            || config.basic_auth_password.is_none()
        {
            return None;
        }
        let spec = CommandSpec::direct(&process.program, ["--version"])
            .cwd(root)
            .timeout(Duration::from_secs(5));
        let result = runner.run(&spec, RunOptions::new()).await.ok()?;
        if !result.success() || !pinned(&result.stdout.text) {
            return None;
        }
        let assets = std::env::current_exe()
            .ok()?
            .parent()?
            .join("atrium-modulator");
        self.stage(&assets, root)
    }
    fn stage(&self, assets: &Path, root: &Path) -> Option<String> {
        let mut hasher = Sha256::new();
        let mut files = Vec::new();
        for name in FILES {
            let path = assets.join(name);
            let meta = fs::symlink_metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > 32768 {
                return None;
            }
            let bytes = fs::read(path).ok()?;
            hasher.update(meta.len().to_le_bytes());
            hasher.update(&bytes);
            files.push((name, bytes));
        }
        if format!("{:x}", hasher.finalize()) != BUNDLE {
            return None;
        }
        let dest = root.join("atrium-modulator");
        fs::create_dir(&dest).ok()?;
        fs::create_dir(dest.join("guards")).ok()?;
        for (name, bytes) in files {
            fs::write(dest.join(name), bytes).ok()?;
        }
        let package = url::Url::from_directory_path(dest).ok()?;
        Some(
            json!({
                "plugins": [{
                    "package": package.as_str(),
                    "options": {
                        "mode": self.mode,
                        "role": "programmer",
                        "model": MODEL,
                        "run": self.run
                    }
                }]
            })
            .to_string(),
        )
    }
    pub(crate) fn decode(&self, session: &str, raw: &str) -> Vec<Value> {
        if raw.len() > 8192 {
            return vec![];
        }
        let Ok(Packet { output }) = serde_json::from_str(raw) else {
            return vec![];
        };
        if output.run != self.run || output.session_id != session || output.rows.len() > 30 {
            return vec![];
        }
        let mut rows = Vec::new();
        let mut seen = [false; 31];
        for r in output.rows {
            if r.mode != self.mode
                || r.version != 1
                || !GUARDS.contains(&r.guard.as_str())
                || !matches!(
                    (self.mode, r.decision.as_str()),
                    ("shadow", "wouldHaveFired") | ("enforce", "acted")
                )
                || !(1..=30).contains(&r.seq)
                || seen[r.seq]
            {
                continue;
            }
            seen[r.seq] = true;
            rows.push(json!({"guard":r.guard,"mode":self.mode,"profile_version":1,"decision":r.decision,"seq":r.seq}));
        }
        rows
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    output: Output,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    run: String,
    #[serde(rename = "sessionID")]
    session_id: String,
    rows: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    guard: String,
    mode: String,
    version: u8,
    decision: String,
    seq: usize,
}
#[cfg(test)]
#[path = "modulator_tests.rs"]
mod tests;
