//! One `OpenCode` profile owns `ChatGPT` login and rotation. It never opens a project,
//! runs a prompt or shares its database with a builder or reviewer.
use super::{OpenCodeClient, encode_path_segment};
use crate::client::WorkerClient;
use crate::exec::{CancelToken, CommandRunner, ExecPolicy};
use crate::executor::{allocate_loopback_port, generate_process_password};
use crate::opencode::config::ModelRef;
use crate::opencode::{
    OpenCodeConfig, OpenCodeError, OpenCodeProcessConfig, OpenCodeResult, RuntimeScope, SecretValue,
};
use crate::runtime::{Cancellation, WorkerServices};
use atrium_contracts::ids::WorkerId;
use atrium_contracts::openai_signin::{Directive, Phase, Report, device_code};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fmt, fs};
use tokio::sync::watch;
use tokio::time::{Instant, sleep};

mod owner;
#[cfg(all(test, target_os = "linux"))]
mod tests;

const DEVICE: &str = "/api/integration/openai/connect/oauth";
const RPC: &str = "/api/rpc/atrium-login/access";
const METHOD: &str = "chatgpt-headless";
const PLUGIN: &[u8] = include_bytes!("openai/login.mjs");

#[derive(Clone, PartialEq, Eq)]
struct Access {
    token: SecretValue,
    account: Option<String>,
    connection: String,
    expires: u64,
}

fn now_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
}

fn offline() -> OpenCodeError {
    OpenCodeError::offline(
        "worker sign-in",
        "Local OpenCode login service is unavailable.",
    )
}

fn required() -> OpenCodeError {
    OpenCodeError::agent_failed(
        Some("provider.auth".into()),
        "Reconnect OpenAI on this worker.",
    )
}

/// Shared, redacted handle to short-lived access. Only the login process has a refresh token.
#[derive(Clone)]
pub struct OpenAiLogin {
    access: watch::Sender<OpenCodeResult<Access>>,
    provider_keys: std::sync::Arc<[(String, SecretValue)]>,
}

impl fmt::Debug for OpenAiLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OpenAiLogin([REDACTED])")
    }
}

impl OpenAiLogin {
    pub(crate) fn new(keys: &[(String, SecretValue)]) -> Self {
        Self {
            access: watch::channel(Err(offline())).0,
            provider_keys: keys.into(),
        }
    }

    fn publish(&self, result: OpenCodeResult<Access>) {
        self.access.send_if_modified(|current| {
            if *current == result {
                return false;
            }
            *current = result;
            true
        });
    }

    async fn attach(&self, runtime: &OpenCodeClient, cancel: &CancelToken) -> OpenCodeResult<()> {
        let mut config = runtime.resolved.config.clone();
        let mut slot = runtime.process_slot.mutex().lock().await;
        let managed = slot.as_mut().ok_or_else(offline)?;
        if let Some(task) = &managed.access_updates {
            self.access.borrow().as_ref().map_err(Clone::clone)?;
            return if task.is_finished() {
                Err(offline())
            } else {
                Ok(())
            };
        }
        let mut updates = self.access.subscribe();
        let first = updates.borrow_and_update().clone()?;
        first.install(runtime, cancel).await?;
        config.openai_login = None;
        let mut destination = OpenCodeClient::new(config)?;
        destination.redactor = runtime.redactor.clone();
        managed.access_updates = Some(tokio::spawn(async move {
            while updates.changed().await.is_ok() {
                let Ok(next) = updates.borrow_and_update().clone() else {
                    continue;
                };
                // Never switch an in-flight session to another account.
                if next.account != first.account || next.connection != first.connection {
                    break;
                }
                let mut retries = 0;
                while next
                    .install(&destination, &CancelToken::new())
                    .await
                    .is_err()
                {
                    if retries >= 3 || updates.has_changed().unwrap_or(true) {
                        break;
                    }
                    retries += 1;
                    sleep(Duration::from_secs(2)).await;
                }
            }
        }));
        Ok(())
    }

    pub(crate) async fn run(
        &self,
        services: &WorkerServices,
        server: &WorkerClient,
        worker: WorkerId,
        shutdown: &Cancellation,
    ) {
        loop {
            if let Some((client, scope)) = login_process(services) {
                tokio::select! {
                    () = shutdown.cancelled() => {},
                    () = self.serve(&client,scope,server,worker) => {},
                }
                let _ = client.stop_runtime().await;
            }
            self.publish(Err(offline()));
            if shutdown.is_cancelled() {
                return;
            }
            tracing::warn!("OpenCode worker sign-in unavailable; retrying the private profile");
            tokio::select! {
                () = shutdown.cancelled() => return,
                () = sleep(Duration::from_secs(10)) => {}
            }
        }
    }

    async fn serve(
        &self,
        client: &OpenCodeClient,
        scope: RuntimeScope,
        server: &WorkerClient,
        worker: WorkerId,
    ) {
        if !client
            .start_runtime(scope)
            .await
            .is_ok_and(|health| health.version == "2.5.1")
        {
            return;
        }
        // Healthy precedes plugin registration on a cold start.
        let mut due = Instant::now();
        let mut failures = 0;
        loop {
            if Instant::now() >= due {
                let result = resolve(client).await;
                let transient = result
                    .as_ref()
                    .is_err_and(|e| !e.is_provider_auth_failure());
                if transient {
                    failures += 1;
                    if failures >= 5 {
                        return;
                    }
                    sleep(Duration::from_secs(2)).await;
                    continue;
                }
                failures = 0;
                self.publish(result);
                // OpenCode refreshes when less than five minutes remain, under its database lock.
                due = Instant::now() + Duration::from_secs(30);
            }
            let state = if self.access.borrow().is_ok() {
                Phase::Idle
            } else {
                Phase::Required
            };
            let report = Report {
                worker_id: worker,
                state,
                request_id: None,
                code: None,
            };
            if let Ok(directive) = server.openai_sign_in(&report).await
                && directive.request_id.is_some()
            {
                if !self.connect(client, server, worker, directive).await {
                    return;
                }
                due = Instant::now();
            }
            sleep(Duration::from_secs(5)).await;
        }
    }

    // A missing or replaced request closes this process and its pending OpenCode callback.
    async fn connect(
        &self,
        client: &OpenCodeClient,
        server: &WorkerClient,
        worker: WorkerId,
        directive: Directive,
    ) -> bool {
        let mut report = Report {
            worker_id: worker,
            request_id: directive.request_id,
            state: Phase::Failed,
            code: None,
        };
        let deadline = Instant::now() + Duration::from_secs(570);
        let mut outcome = false;
        if let Some((path, code)) = begin(client).await {
            report.state = Phase::Verifying;
            report.code = Some(code);
            while Instant::now() < deadline {
                match server.openai_sign_in(&report).await {
                    Ok(reply) if reply.request_id != report.request_id => return false,
                    Err(_) => {
                        sleep(Duration::from_secs(3)).await;
                        continue;
                    }
                    Ok(_) => {}
                }
                sleep(Duration::from_secs(2)).await;
                let Some(response) = control(client, &path, None).await else {
                    break;
                };
                match response["data"]["status"].as_str() {
                    Some("pending") => {}
                    Some("complete") => {
                        if let Ok(access) = resolve(client).await {
                            self.publish(Ok(access));
                            outcome = true;
                        }
                        break;
                    }
                    _ => break,
                }
            }
        }
        report.state = if outcome {
            Phase::Connected
        } else {
            Phase::Failed
        };
        report.code = None;
        for _ in 0..3 {
            if server.openai_sign_in(&report).await.is_ok() {
                break;
            }
            sleep(Duration::from_secs(2)).await;
        }
        outcome
    }
}

// Keep raw bodies, code instructions and errors local, including on malformed responses.
async fn control(client: &OpenCodeClient, path: &str, body: Option<&Value>) -> Option<Value> {
    let method = if body.is_some() { "POST" } else { "GET" };
    let (_, text) = client
        .request_json(
            "worker sign-in",
            method,
            path,
            body,
            Duration::from_secs(35),
            &CancelToken::new(),
        )
        .await
        .ok()?;
    serde_json::from_str(&text).ok()
}

async fn begin(client: &OpenCodeClient) -> Option<(String, String)> {
    let response = control(client, DEVICE, Some(&json!({"methodID":METHOD}))).await?;
    let data = &response["data"];
    if data["mode"] != "auto" || data["url"] != "https://auth.openai.com/codex/device" {
        return None;
    }
    let code = data["instructions"]
        .as_str()?
        .strip_prefix("Enter code: ")?
        .trim();
    let id = data["attemptID"].as_str()?;
    if !device_code(code)
        || id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return None;
    }
    Some((
        format!("{DEVICE}/{}", encode_path_segment(id)),
        code.to_owned(),
    ))
}

async fn resolve(client: &OpenCodeClient) -> OpenCodeResult<Access> {
    let reply = control(client, RPC, Some(&json!({"input":{}})))
        .await
        .ok_or_else(offline)?;
    let data = &reply["output"];
    if data["state"] == "required" {
        return Err(required());
    }
    let expires = data["expires"].as_u64().ok_or_else(offline)?;
    let token = data["access"].as_str().ok_or_else(offline)?;
    if data["state"] != "ready" || token.is_empty() || token.len() > 32_768 || expires <= now_ms() {
        return Err(offline());
    }
    Ok(Access {
        token: SecretValue::new(token),
        expires,
        account: data["account"].as_str().map(str::to_owned),
        connection: data["connection"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(offline)?
            .to_owned(),
    })
}

impl Access {
    async fn install(&self, runtime: &OpenCodeClient, cancel: &CancelToken) -> OpenCodeResult<()> {
        if self.expires <= now_ms() {
            return Err(offline());
        }
        runtime.redactor.protect(&self.token);
        // This is an access-only snapshot. An expiry of zero disables per-job refresh in
        // OpenCode. The issuer enforces the real expiry; rotation comes from the login process.
        let mut value = json!({"methodID":METHOD,"type":"oauth","refresh":"","access":self.token.expose_secret(),"expires":0});
        if let Some(account) = &self.account {
            value["metadata"] = json!({"accountID":account});
        }
        runtime.install_credential("openai", value, cancel).await
    }
}

impl OpenCodeClient {
    pub(super) async fn attach_provider(
        &self,
        model: &ModelRef,
        directory: &Path,
        cancel: &CancelToken,
    ) -> OpenCodeResult<()> {
        let config = &self.resolved.config;
        let Some(login) = &config.openai_login else {
            return Ok(());
        };
        let process = config.process.as_ref().ok_or_else(offline)?;
        if process.hostname != "127.0.0.1"
            || config.base_url != format!("http://127.0.0.1:{}", process.port)
            || self.resolved.auth_header.is_none()
        {
            return Err(offline());
        }
        if model.provider_id == "openai" {
            login.attach(self, cancel).await?;
        } else {
            self.attach_key(login, &model.provider_id, cancel).await?;
        }
        self.confirm_model(model, directory, cancel).await
    }

    async fn attach_key(
        &self,
        login: &OpenAiLogin,
        provider: &str,
        cancel: &CancelToken,
    ) -> OpenCodeResult<()> {
        let variable = format!("{}_API_KEY", provider.to_ascii_uppercase());
        let key = if let Some((_, key)) = login
            .provider_keys
            .iter()
            .find(|(name, _)| name == &variable)
        {
            Some(key.clone())
        } else if let Some(owner) = &self.resolved.config.owner_config_dir {
            owner::selected_key(owner, provider).await?
        } else {
            None
        };
        if let Some(key) = key {
            let slot = self.process_slot.mutex().lock().await;
            slot.as_ref().ok_or_else(offline)?;
            self.redactor.protect(&key);
            self.install_credential(
                provider,
                json!({"type":"key","key":key.expose_secret()}),
                cancel,
            )
            .await?;
        } else if provider == "deepseek" {
            return Err(OpenCodeError::config(
                "This worker needs a DeepSeek API key.",
            ));
        }
        Ok(())
    }

    // On a fresh store, OpenCode 2.5.1 first loads its bundled catalog, then
    // refreshes it (10 s timeout). A provider can be ready before its models.
    // Check the effective per-model endpoint at this location before prompting.
    async fn confirm_model(
        &self,
        model: &ModelRef,
        directory: &Path,
        cancel: &CancelToken,
    ) -> OpenCodeResult<()> {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair(
                "location[directory]",
                directory.to_str().ok_or_else(offline)?,
            )
            .finish();
        let path = format!("/api/model?{query}");
        let timeout = self
            .resolved
            .config
            .request_timeout
            .min(Duration::from_secs(12));
        let deadline = Instant::now() + timeout;
        let interval = Duration::from_millis(250);
        let mut received_catalog = false;
        while !cancel.is_cancelled() && Instant::now() < deadline {
            // A final poll may have only milliseconds left. If the total budget
            // interrupts it, classify the last completed response.
            let Ok(result) = tokio::time::timeout_at(
                deadline,
                self.get_json_value("model preflight", &path, timeout, cancel),
            )
            .await
            else {
                break;
            };
            let entries: &[Value] = result
                .as_ref()
                .ok()
                .and_then(|body| body["data"].as_array())
                .map_or(&[], Vec::as_slice);
            received_catalog = !entries.is_empty();
            if entries.iter().any(|entry| {
                entry["providerID"] == model.provider_id
                    && entry["id"] == model.id
                    && entry["enabled"] == true
                    && (model.provider_id != "openai"
                        || entry["settings"]["baseURL"] == "https://chatgpt.com/backend-api/codex")
            }) {
                return Ok(());
            }
            tokio::time::sleep_until(deadline.min(Instant::now() + interval)).await;
        }
        if cancel.is_cancelled() {
            return Err(OpenCodeError::cancelled("model preflight"));
        }
        if !received_catalog {
            return Err(OpenCodeError::offline(
                "model preflight",
                "OpenCode model catalog is unavailable.",
            ));
        }
        Err(OpenCodeError::model_unavailable(
            self.redactor.bounded(&model.canonical(), 200),
            "OpenCode did not confirm the selected model and provider endpoint. No prompt was sent.",
        ))
    }

    async fn install_credential(
        &self,
        provider: &str,
        value: Value,
        cancel: &CancelToken,
    ) -> OpenCodeResult<()> {
        let body = json!({"integrationID":provider,"activate":true,"value":value});
        let (_, text) = self
            .request_json(
                "provider access",
                "POST",
                "/api/credential",
                Some(&body),
                Duration::from_secs(10),
                cancel,
            )
            .await
            .map_err(|_| offline())?;
        let response: Value = serde_json::from_str(&text).map_err(|_| offline())?;
        if response["data"]["active"] != true || response["data"]["integrationID"] != provider {
            return Err(offline());
        }
        Ok(())
    }
}

fn private_dir(parent: &Path, name: &str) -> Option<PathBuf> {
    let path = parent.join(name);
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt as _;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    if let Err(error) = builder.create(&path)
        && error.kind() != std::io::ErrorKind::AlreadyExists
    {
        return None;
    }
    if !fs::symlink_metadata(&path).ok()?.is_dir() || path.canonicalize().ok()? != path {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).ok()?;
    }
    Some(path)
}

fn login_process(services: &WorkerServices) -> Option<(OpenCodeClient, RuntimeScope)> {
    let config = services.config();
    let root = private_dir(&config.data_dir().canonicalize().ok()?, "openai-login")?;
    // A changed embedded plugin must not require deleting the durable profile.
    let plugin = private_dir(&root, &format!("plugin-{:x}", Sha256::digest(PLUGIN)))?;
    let path = plugin.join("index.ts");
    match fs::File::create_new(&path) {
        Ok(mut file) => file.write_all(PLUGIN).ok()?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if !fs::symlink_metadata(&path).ok()?.is_file() || fs::read(&path).ok()? != PLUGIN {
                return None;
            }
        }
        Err(_) => return None,
    }
    let url = url::Url::from_directory_path(plugin).ok()?;
    let port = allocate_loopback_port()?;
    let password = generate_process_password().ok()?;
    let process = OpenCodeProcessConfig {
        program: config.opencode_bin().to_str()?.to_owned(),
        port,
        process_timeout: Duration::from_hours(24),
        ..OpenCodeProcessConfig::default()
    };
    let profile = OpenCodeConfig::new(format!("http://127.0.0.1:{port}"))
        .with_accepted_versions(["2.5.1"])
        .with_process(process)
        .with_basic_auth("opencode", &password)
        .with_process_secret_env("OPENCODE_SERVER_PASSWORD", password)
        .with_process_secret_env("OPENCODE_DISABLE_PROJECT_CONFIG", "true")
        .with_process_secret_env(
            "OPENCODE_CONFIG_CONTENT",
            json!({"plugins":[{"package":url.as_str()}]}).to_string(),
        );
    let policy = ExecPolicy::new(
        [root.clone()],
        services.runner().policy().path_dirs().to_vec(),
        root.clone(),
    )
    .ok()?;
    let client =
        OpenCodeClient::with_runner(profile, CommandRunner::with_direct_sandbox(policy)).ok()?;
    Some((
        client,
        RuntimeScope {
            working_directory: Some(root.clone()),
            run_root: Some(root),
        },
    ))
}
