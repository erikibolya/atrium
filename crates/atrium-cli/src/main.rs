//! Atrium operator/agent CLI prototype (P2-07).
//!
//! ## Configuration and secret handling
//!
//! - Server URL: `--server URL` or `ATRIUM_SERVER_URL` (default `http://127.0.0.1:8080`). The
//!   prototype network client speaks HTTP/1.1 over plaintext TCP for loopback/self-hosted local
//!   use; HTTPS/TLS termination is a reverse-proxy concern left for a later CLI hardening pass.
//! - Bearer token: `ATRIUM_TOKEN` (environment) or `--token-file PATH` / `ATRIUM_TOKEN_FILE`
//!   (whitespace-trimmed file contents). Tokens are never accepted as command-line arguments,
//!   printed, or placed in URLs; API errors are redacted before display.
//! - Passwords (`bootstrap-owner`, `token create --login-email`): read from
//!   `--password-env VAR` (name of an environment variable), the default environment variable
//!   (`ATRIUM_BOOTSTRAP_PASSWORD` / `ATRIUM_PASSWORD`), or stdin with `--password-stdin`. Never
//!   pass passwords in argv.
//! - `bootstrap-owner` is the local-admin helper routed through the shared
//!   `atrium_server::accounts::bootstrap_owner` library entry (P1-03) using `DATABASE_URL` from
//!   the environment (never from argv or embedded credentials).
//! - `token create --login-email EMAIL` logs in with a cookie session + CSRF token, creates a PAT,
//!   and discards the session; use `--output-token-file PATH` to write the one-time plaintext PAT
//!   with owner-only permissions instead of printing it.
//!
//! ## Exit codes
//!
//! `0` success, `2` usage error, `3` configuration/auth/IO error, `4` API error response,
//! `5` transport error. `--json` selects machine-readable JSON output.

#![allow(clippy::too_many_lines, clippy::semicolon_if_nothing_returned)]

mod ops;

use std::env;
use std::fmt;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use atrium_core::redaction::RedactionConfig;
use serde_json::{Value, json};
use url::Url;

const EXIT_OK: u8 = 0;
const EXIT_USAGE: u8 = 2;
const EXIT_CONFIG: u8 = 3;
const EXIT_API: u8 = 4;
const EXIT_TRANSPORT: u8 = 5;

const HELP: &str = "\
atrium-cli — Atrium operator/agent CLI prototype (P2-07)

USAGE:
  atrium-cli [--server URL] [--token-file PATH] [--json] <command> [options]

GLOBAL:
  --server URL          Server base URL (or ATRIUM_SERVER_URL; default http://127.0.0.1:8080)
  --token-file PATH     Read bearer PAT from file (or ATRIUM_TOKEN_FILE)
  --json                Print machine-readable JSON
  -h, --help            Show this help
  -V, --version         Show version

COMMANDS:
  health [--live]                              GET /health/ready (or /health/live)
  bootstrap-owner --email E --name N
                  [--password-env VAR|--password-stdin]
                  [--database-url-env VAR]     Create the one-time owner via local library entry
  token create --name N --scopes a,b --projects ID,...
                  [--read-only] [--expires-at TS]
                  [--login-email EMAIL [--password-env VAR|--password-stdin]]
                  [--output-token-file PATH]   Create a PAT (shows plaintext once or writes file)
  project create --name NAME [--slug S] [--description D] [--default-branch B]
                  [--repository-url URL] [--verify-command CMD]
                  [--review-policy human_approval|full_autonomy]
  project list [--limit N] [--status active|archived] [--q TEXT] [--cursor C]
  project show PROJECT_ID
  task create --project PROJECT_ID --title TITLE [--description D] [--kind K]
                  [--priority P] [--parent TASK_ID] [--acceptance-criteria T]
                  [--retry-guidance T] [--role-key R]
  task list --project PROJECT_ID [--status S] [--kind K] [--limit N] [--cursor C]
  task show TASK_ID
  task queue TASK_ID [--expected-revision R]
  task cancel TASK_ID [--reason TEXT] [--expected-revision R]
  task runs TASK_ID [--limit N] [--cursor C] [--status S]
  run show RUN_ID
  run evidence RUN_ID
  run events RUN_ID [--limit N] [--after-seq SEQ] [--cursor C]
  run list --task TASK_ID [--limit N] [--cursor C] [--status S]
  run cancel RUN_ID [--reason TEXT]
  run review RUN_ID approve|reject|request-changes [--feedback TEXT]
  artifact upload --run RUN_ID --file PATH [--kind KIND]
  artifact download ARTIFACT_ID --output PATH

  ops backup create --backup-dir DIR --artifact-root DIR
                  [--database-url-env VAR] [--pg-dump-tool PATH]
                                               Create a verified backup manifest, pg_dump and
                                               content-addressed artifact snapshot (secrets via env)
  ops backup verify --backup-dir DIR [--database-url-env VAR]
                                               Verify manifest, dump hash, artifact hashes/sizes
                                               and optionally database counts/digest (exit 6 on
                                               verification failure; 7 when tooling is blocked)
  ops backup restore-drill --backup-dir DIR --admin-database-url-env VAR
                  [--pg-restore-tool PATH]      Restore into a disposable PostgreSQL database and
                                               temp artifact root, verify counts/hashes, then clean
                                               up (never targets live DBs or host services)

Secrets are read from environment variables, stdin or a token file, never argv. Passwords use
--password-env VAR or --password-stdin. The prototype HTTP client supports http:// loopback/local
servers only (terminate TLS in a reverse proxy for remote deployments).

Exit codes: 0 success, 2 usage, 3 configuration/auth/IO, 4 API, 5 transport, 6 verification
failed, 7 backup tooling blocked (pg_dump/pg_restore unavailable).";

#[derive(Debug, Clone)]
struct CliError {
    code: u8,
    message: String,
}

impl CliError {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_USAGE,
            message: message.into(),
        }
    }

    fn config(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_CONFIG,
            message: message.into(),
        }
    }

    fn api(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_API,
            message: message.into(),
        }
    }

    fn transport(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_TRANSPORT,
            message: message.into(),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

fn redact(text: &str) -> String {
    RedactionConfig::default().redact_text(text)
}

#[derive(Debug, Clone)]
struct GlobalOptions {
    server: String,
    token_file: Option<PathBuf>,
    json_output: bool,
    args: Vec<String>,
}

fn parse_global_args(args: &[String]) -> Result<GlobalOptions, CliError> {
    let mut server = env::var("ATRIUM_SERVER_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8080".to_owned());
    let mut token_file = env::var("ATRIUM_TOKEN_FILE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from);
    let mut json_output = false;
    let mut remaining = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--server" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| CliError::usage("--server requires a URL"))?;
                server.clone_from(value);
                index += 2;
            }
            "--token-file" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| CliError::usage("--token-file requires a path"))?;
                token_file = Some(PathBuf::from(value));
                index += 2;
            }
            "--json" => {
                json_output = true;
                index += 1;
            }
            "--token" | "--password" => {
                return Err(CliError::usage(
                    "secrets are not accepted on the command line; use ATRIUM_TOKEN / --token-file \
                     and --password-env / --password-stdin",
                ));
            }
            _ => {
                remaining.push(arg.clone());
                index += 1;
            }
        }
    }
    Ok(GlobalOptions {
        server,
        token_file,
        json_output,
        args: remaining,
    })
}

fn resolve_token(options: &GlobalOptions) -> Result<Option<String>, CliError> {
    if let Ok(token) = env::var("ATRIUM_TOKEN") {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            return Ok(Some(trimmed.to_owned()));
        }
    }
    let Some(path) = options.token_file.as_ref() else {
        return Ok(None);
    };
    let text = fs::read_to_string(path).map_err(|error| {
        CliError::config(format!("failed to read token file: {}", error.kind()))
    })?;
    let token = text.trim().to_owned();
    if token.is_empty() {
        return Err(CliError::config("token file is empty"));
    }
    Ok(Some(token))
}

fn read_secret(args: &[String], default_env: &str, stdin_flag: bool) -> Result<String, CliError> {
    let mut env_name: Option<String> = None;
    let mut use_stdin = stdin_flag;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--password-env" {
            env_name = Some(
                args.get(index + 1)
                    .ok_or_else(|| CliError::usage("--password-env requires a variable name"))?
                    .clone(),
            );
            index += 2;
        } else if args[index] == "--password-stdin" {
            use_stdin = true;
            index += 1;
        } else {
            index += 1;
        }
    }
    if use_stdin {
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).map_err(|error| {
            CliError::config(format!("failed to read password from stdin: {error}"))
        })?;
        let trimmed = line.trim_end_matches(['\r', '\n']).to_owned();
        if trimmed.is_empty() {
            return Err(CliError::config("password from stdin is empty"));
        }
        return Ok(trimmed);
    }
    let name = env_name.unwrap_or_else(|| default_env.to_owned());
    let value = env::var(&name).map_err(|_| {
        CliError::config(format!(
            "password environment variable {name} is not set (use --password-stdin to read stdin)"
        ))
    })?;
    if value.is_empty() {
        return Err(CliError::config("password environment variable is empty"));
    }
    Ok(value)
}

fn parse_flag_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, CliError> {
    let value = args
        .get(*index + 1)
        .ok_or_else(|| CliError::usage(format!("{flag} requires a value")))?;
    *index += 2;
    Ok(value.clone())
}

fn reject_positional(args: &[String]) -> Result<(), CliError> {
    if let Some(extra) = args.first() {
        return Err(CliError::usage(format!("unexpected argument: {extra}")));
    }
    Ok(())
}

fn print_output(
    options: &GlobalOptions,
    value: &Value,
    human: impl FnOnce(&Value) -> String,
) -> Result<(), CliError> {
    if options.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(value)
                .map_err(|_| CliError::config("json encode failed"))?
        );
    } else {
        println!("{}", human(value));
    }
    Ok(())
}

fn value_str<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or("-")
}

// ---------------------------------------------------------------------------
// Minimal HTTP/1.1 client (plaintext TCP, Connection: close)
// ---------------------------------------------------------------------------

struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn header_values(&self, name: &str) -> Vec<&str> {
        let lower = name.to_ascii_lowercase();
        self.headers
            .iter()
            .filter(|(key, _)| *key == lower)
            .map(|(_, value)| value.as_str())
            .collect()
    }
}

struct ApiClient {
    base: Url,
    token: Option<String>,
    agent_label: &'static str,
}

impl ApiClient {
    fn new(server: &str, token: Option<String>) -> Result<Self, CliError> {
        let base = Url::parse(server)
            .map_err(|_| CliError::config("ATRIUM_SERVER_URL/--server is not a valid URL"))?;
        if base.scheme() != "http" || base.host_str().is_none() {
            return Err(CliError::config(
                "CLI prototype supports http:// server URLs only (use a loopback/self-hosted \
                 http endpoint or terminate TLS with a later client)",
            ));
        }
        Ok(Self {
            base,
            token,
            agent_label: "atrium-cli/0.1",
        })
    }

    fn path_with_base(&self, path: &str) -> String {
        let prefix = self.base.path().trim_end_matches('/');
        if prefix.is_empty() {
            path.to_owned()
        } else {
            format!("{prefix}{path}")
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        extra_headers: &[(&str, &str)],
        body: &[u8],
        content_type: Option<&str>,
        bearer: Option<&str>,
    ) -> Result<HttpResponse, CliError> {
        let host = self
            .base
            .host_str()
            .ok_or_else(|| CliError::config("server URL has no host"))?;
        let port = self
            .base
            .port_or_known_default()
            .ok_or_else(|| CliError::config("server URL has no port"))?;
        let host_header = if port == 80 {
            host.to_owned()
        } else {
            format!("{host}:{port}")
        };
        let full_path = self.path_with_base(path);
        let mut request = format!(
            "{method} {full_path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: {}\r\n\
             Accept: application/json\r\nConnection: close\r\n",
            self.agent_label
        );
        let token_to_use = bearer.or(self.token.as_deref());
        if let Some(token) = token_to_use {
            let _ = write!(request, "Authorization: Bearer {token}\r\n");
        }
        if let Some(content_type) = content_type {
            let _ = write!(request, "Content-Type: {content_type}\r\n");
        }
        for (name, value) in extra_headers {
            let _ = write!(request, "{name}: {value}\r\n");
        }
        let _ = write!(request, "Content-Length: {}\r\n\r\n", body.len());
        let mut stream = TcpStream::connect((host, port))
            .map_err(|error| CliError::transport(format!("connection failed: {error}")))?;
        stream.set_read_timeout(Some(Duration::from_secs(120))).ok();
        stream
            .set_write_timeout(Some(Duration::from_secs(120)))
            .ok();
        stream
            .write_all(request.as_bytes())
            .and_then(|()| stream.write_all(body))
            .and_then(|()| stream.flush())
            .map_err(|error| CliError::transport(format!("request write failed: {error}")))?;
        read_http_response(stream)
    }

    fn json_request(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        extra_headers: &[(&str, &str)],
        bearer: Option<&str>,
    ) -> Result<HttpResponse, CliError> {
        let bytes = match body {
            Some(value) => serde_json::to_vec(value)
                .map_err(|_| CliError::usage("request JSON encoding failed"))?,
            None => Vec::new(),
        };
        self.send(
            method,
            path,
            extra_headers,
            &bytes,
            body.map(|_| "application/json"),
            bearer,
        )
    }
}

fn read_http_response(stream: TcpStream) -> Result<HttpResponse, CliError> {
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|error| CliError::transport(format!("response read failed: {error}")))?;
    let mut parts = status_line.split_whitespace();
    let _version = parts.next();
    let status = parts
        .next()
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| CliError::transport("malformed HTTP status line"))?;
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|error| {
            CliError::transport(format!("response header read failed: {error}"))
        })?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    let header = |name: &str| -> Option<String> {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    let mut body = Vec::new();
    let chunked = header("transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"));
    if chunked {
        loop {
            let mut size_line = String::new();
            reader
                .read_line(&mut size_line)
                .map_err(|error| CliError::transport(format!("chunk read failed: {error}")))?;
            let size_text = size_line.trim().split(';').next().unwrap_or_default();
            let size = usize::from_str_radix(size_text, 16)
                .map_err(|_| CliError::transport("malformed chunked response"))?;
            if size == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader
                .read_exact(&mut body[start..])
                .map_err(|error| CliError::transport(format!("chunk body read failed: {error}")))?;
            let mut crlf = [0_u8; 2];
            reader.read_exact(&mut crlf).map_err(|error| {
                CliError::transport(format!("chunk terminator read failed: {error}"))
            })?;
        }
    } else if let Some(length) =
        header("content-length").and_then(|value| value.parse::<usize>().ok())
    {
        body.resize(length, 0);
        reader
            .read_exact(&mut body)
            .map_err(|error| CliError::transport(format!("response body read failed: {error}")))?;
    } else {
        reader
            .read_to_end(&mut body)
            .map_err(|error| CliError::transport(format!("response body read failed: {error}")))?;
    }
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

fn parse_json_body(response: &HttpResponse) -> Result<Value, CliError> {
    serde_json::from_slice::<Value>(&response.body)
        .map_err(|_| CliError::transport("server returned a non-JSON response"))
}

fn ensure_success(response: &HttpResponse) -> Result<(), CliError> {
    if (200..300).contains(&response.status) {
        return Ok(());
    }
    let message = match serde_json::from_slice::<Value>(&response.body) {
        Ok(value) => {
            let code = value
                .pointer("/error/code")
                .and_then(Value::as_str)
                .unwrap_or("error");
            let text = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("request failed");
            let request_id = value
                .pointer("/error/request_id")
                .and_then(Value::as_str)
                .unwrap_or("-");
            format!(
                "API error HTTP {} ({code}): {text} [request_id {request_id}]",
                response.status
            )
        }
        Err(_) => format!("API error HTTP {}", response.status),
    };
    Err(CliError::api(redact(&message)))
}

fn api_call_json(
    client: &ApiClient,
    method: &str,
    path: &str,
    body: Option<&Value>,
    extra_headers: &[(&str, &str)],
) -> Result<Value, CliError> {
    let response = client.json_request(method, path, body, extra_headers, None)?;
    ensure_success(&response)?;
    parse_json_body(&response)
}

fn query_string(params: &[(&str, String)]) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in params {
        serializer.append_pair(key, value);
    }
    let encoded = serializer.finish();
    if encoded.is_empty() {
        String::new()
    } else {
        format!("?{encoded}")
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn cmd_health(client: &ApiClient, args: &[String]) -> Result<Value, CliError> {
    let mut live = false;
    for arg in args {
        match arg.as_str() {
            "--live" => live = true,
            other => return Err(CliError::usage(format!("unknown health option: {other}"))),
        }
    }
    let path = if live {
        "/health/live"
    } else {
        "/health/ready"
    };
    let response = client.json_request("GET", path, None, &[], None)?;
    ensure_success(&response)?;
    parse_json_body(&response)
}

fn cmd_bootstrap_owner(args: &[String]) -> Result<Value, CliError> {
    let mut email: Option<String> = None;
    let mut name: Option<String> = None;
    let mut password_env_args = Vec::new();
    let mut db_env = "DATABASE_URL".to_owned();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--email" => {
                email = Some(parse_flag_value(args, &mut index, "--email")?);
            }
            "--name" => {
                name = Some(parse_flag_value(args, &mut index, "--name")?);
            }
            "--database-url-env" => {
                db_env = parse_flag_value(args, &mut index, "--database-url-env")?;
            }
            "--password-env" | "--password-stdin" => {
                password_env_args.push(args[index].clone());
                if args[index] == "--password-env" {
                    let value = args.get(index + 1).ok_or_else(|| {
                        CliError::usage("--password-env requires a variable name")
                    })?;
                    password_env_args.push(value.clone());
                    index += 2;
                } else {
                    index += 1;
                }
            }
            other => {
                return Err(CliError::usage(format!(
                    "unknown bootstrap-owner option: {other}"
                )));
            }
        }
    }
    let email = email.ok_or_else(|| CliError::usage("bootstrap-owner requires --email"))?;
    let name = name.ok_or_else(|| CliError::usage("bootstrap-owner requires --name"))?;
    let password = read_secret(&password_env_args, "ATRIUM_BOOTSTRAP_PASSWORD", false)?;
    let database_url = env::var(&db_env)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            CliError::config(format!(
                "database URL environment variable {db_env} is not set (never pass DB credentials in argv)"
            ))
        })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| CliError::config("failed to start async runtime"))?;
    let input = atrium_server::accounts::BootstrapOwnerInput::new(email, name, password);
    let account = runtime.block_on(async move {
        let pool = atrium_server::db::pool::connect(&database_url)
            .await
            .map_err(|_| CliError::config("database connection failed"))?;
        atrium_server::db::migrations::run(&pool)
            .await
            .map_err(|_| CliError::config("database migrations failed"))?;
        let hasher = atrium_server::auth::PasswordHasher::production();
        let policy = atrium_server::auth::PasswordPolicy::default();
        atrium_server::accounts::bootstrap_owner(&pool, &hasher, policy, &input)
            .await
            .map_err(|error| CliError::api(redact(&format!("bootstrap-owner failed: {error}"))))
    })?;
    serde_json::to_value(account).map_err(|_| CliError::config("account encode failed"))
}

fn parse_list_arg(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

fn cmd_token_create(
    client: &ApiClient,
    args: &[String],
    runtime_token: Option<&str>,
) -> Result<Value, CliError> {
    let mut name: Option<String> = None;
    let mut scopes: Vec<String> = Vec::new();
    let mut projects: Vec<String> = Vec::new();
    let mut read_only = false;
    let mut expires_at: Option<String> = None;
    let mut login_email: Option<String> = None;
    let mut output_token_file: Option<PathBuf> = None;
    let mut password_args = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--name" => name = Some(parse_flag_value(args, &mut index, "--name")?),
            "--scopes" | "--scope" => {
                let value = parse_flag_value(args, &mut index, "--scopes")?;
                scopes.extend(parse_list_arg(&value));
            }
            "--projects" | "--project" => {
                let value = parse_flag_value(args, &mut index, "--projects")?;
                projects.extend(parse_list_arg(&value));
            }
            "--read-only" => {
                read_only = true;
                index += 1;
            }
            "--expires-at" => {
                expires_at = Some(parse_flag_value(args, &mut index, "--expires-at")?)
            }
            "--login-email" => {
                login_email = Some(parse_flag_value(args, &mut index, "--login-email")?);
            }
            "--output-token-file" => {
                output_token_file = Some(PathBuf::from(parse_flag_value(
                    args,
                    &mut index,
                    "--output-token-file",
                )?));
            }
            "--password-env" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| CliError::usage("--password-env requires a variable name"))?;
                password_args.push(args[index].clone());
                password_args.push(value.clone());
                index += 2;
            }
            "--password-stdin" => {
                password_args.push(args[index].clone());
                index += 1;
            }
            other => {
                return Err(CliError::usage(format!(
                    "unknown token create option: {other}"
                )));
            }
        }
    }
    let name = name.ok_or_else(|| CliError::usage("token create requires --name"))?;
    if scopes.is_empty() {
        return Err(CliError::usage("token create requires --scopes"));
    }
    if projects.is_empty() {
        return Err(CliError::usage("token create requires --projects"));
    }
    let mut body = json!({
        "name": name,
        "scopes": scopes,
        "project_ids": projects,
        "read_only": read_only,
    });
    if let Some(expires_at) = expires_at {
        body["expires_at"] = Value::String(expires_at);
    }
    let response_value = if let Some(email) = login_email {
        let password = read_secret(&password_args, "ATRIUM_PASSWORD", false)?;
        let login_response = client.json_request(
            "POST",
            "/api/v1/auth/login",
            Some(&json!({ "email": email, "password": password })),
            &[],
            None,
        )?;
        ensure_success(&login_response)?;
        let login_json = parse_json_body(&login_response)?;
        let csrf = login_json
            .get("csrf_token")
            .and_then(Value::as_str)
            .ok_or_else(|| CliError::api("login response did not include a CSRF token"))?;
        let cookies: Vec<&str> = login_response
            .header_values("set-cookie")
            .iter()
            .filter_map(|value| value.split(';').next())
            .filter(|value| {
                value.starts_with("atrium_session=") || value.starts_with("atrium_csrf=")
            })
            .collect();
        if cookies.is_empty() {
            return Err(CliError::api(
                "login response did not include session cookies",
            ));
        }
        let cookie_header = cookies.join("; ");
        let response = client.json_request(
            "POST",
            "/api/v1/tokens",
            Some(&body),
            &[("Cookie", cookie_header.as_str()), ("X-CSRF-Token", csrf)],
            None,
        )?;
        ensure_success(&response)?;
        parse_json_body(&response)?
    } else {
        if runtime_token.is_none() {
            return Err(CliError::config(
                "token create requires a bearer PAT (ATRIUM_TOKEN/--token-file) or --login-email",
            ));
        }
        api_call_json(client, "POST", "/api/v1/tokens", Some(&body), &[])?
    };
    if let Some(path) = output_token_file {
        let token = response_value
            .get("token")
            .and_then(Value::as_str)
            .ok_or_else(|| CliError::api("token create response missing token"))?;
        write_secret_file(&path, token)?;
        let mut redacted = response_value;
        if let Some(object) = redacted.as_object_mut() {
            object.insert(
                "token".to_owned(),
                Value::String("[written to token file]".to_owned()),
            );
            object.insert(
                "token_file".to_owned(),
                Value::String(path.to_string_lossy().into_owned()),
            );
        }
        Ok(redacted)
    } else {
        Ok(response_value)
    }
}

fn write_secret_file(path: &Path, secret: &str) -> Result<(), CliError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|error| {
        CliError::config(format!("failed to write token file: {}", error.kind()))
    })?;
    file.write_all(secret.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.flush())
        .map_err(|error| CliError::config(format!("failed to write token file: {}", error.kind())))
}

fn cmd_project(client: &ApiClient, args: &[String]) -> Result<Value, CliError> {
    let sub = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| CliError::usage("project requires create|list|show"))?;
    let rest = &args[1..];
    match sub {
        "create" => {
            let mut body = serde_json::Map::new();
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--name" => {
                        body.insert(
                            "name".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--name")?),
                        );
                    }
                    "--slug" => {
                        body.insert(
                            "slug".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--slug")?),
                        );
                    }
                    "--description" => {
                        body.insert(
                            "description".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--description")?),
                        );
                    }
                    "--default-branch" => {
                        body.insert(
                            "default_branch".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--default-branch")?),
                        );
                    }
                    "--repository-url" => {
                        body.insert(
                            "repository_url".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--repository-url")?),
                        );
                    }
                    "--verify-command" => {
                        body.insert(
                            "verify_command".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--verify-command")?),
                        );
                    }
                    "--review-policy" => {
                        body.insert(
                            "review_policy".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--review-policy")?),
                        );
                    }
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown project create option: {other}"
                        )));
                    }
                }
            }
            if !body.contains_key("name") {
                return Err(CliError::usage("project create requires --name"));
            }
            api_call_json(
                client,
                "POST",
                "/api/v1/projects",
                Some(&Value::Object(body)),
                &[],
            )
        }
        "list" => {
            let mut params = Vec::new();
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--limit" => {
                        params.push(("limit", parse_flag_value(rest, &mut index, "--limit")?))
                    }
                    "--status" => {
                        params.push(("status", parse_flag_value(rest, &mut index, "--status")?))
                    }
                    "--q" => params.push(("q", parse_flag_value(rest, &mut index, "--q")?)),
                    "--cursor" => {
                        params.push(("cursor", parse_flag_value(rest, &mut index, "--cursor")?))
                    }
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown project list option: {other}"
                        )));
                    }
                }
            }
            let query = query_string(&params);
            api_call_json(
                client,
                "GET",
                &format!("/api/v1/projects{query}"),
                None,
                &[],
            )
        }
        "show" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("project show requires PROJECT_ID"))?;
            reject_positional(&rest[1..])?;
            api_call_json(client, "GET", &format!("/api/v1/projects/{id}"), None, &[])
        }
        other => Err(CliError::usage(format!(
            "unknown project subcommand: {other}"
        ))),
    }
}

fn cmd_task(client: &ApiClient, args: &[String]) -> Result<Value, CliError> {
    let sub = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| CliError::usage("task requires create|list|show|queue|cancel|runs"))?;
    let rest = &args[1..];
    match sub {
        "create" => {
            let mut body = serde_json::Map::new();
            let mut index = 0;
            while index < rest.len() {
                let (field, flag) = match rest[index].as_str() {
                    "--project" => ("project", "--project"),
                    "--title" => ("title", "--title"),
                    "--description" => ("description", "--description"),
                    "--kind" => ("kind", "--kind"),
                    "--priority" => ("priority", "--priority"),
                    "--parent" => ("parent_id", "--parent"),
                    "--acceptance-criteria" => ("acceptance_criteria", "--acceptance-criteria"),
                    "--retry-guidance" => ("retry_guidance", "--retry-guidance"),
                    "--role-key" => ("role_key", "--role-key"),
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown task create option: {other}"
                        )));
                    }
                };
                let value = parse_flag_value(rest, &mut index, flag)?;
                if field == "priority" {
                    let priority = value
                        .parse::<i32>()
                        .map_err(|_| CliError::usage("--priority must be an integer"))?;
                    body.insert(field.into(), Value::from(priority));
                } else {
                    body.insert(field.into(), Value::String(value));
                }
            }
            let project = body
                .remove("project")
                .and_then(|value| value.as_str().map(str::to_owned))
                .ok_or_else(|| CliError::usage("task create requires --project"))?;
            if !body.contains_key("title") {
                return Err(CliError::usage("task create requires --title"));
            }
            api_call_json(
                client,
                "POST",
                &format!("/api/v1/projects/{project}/tasks"),
                Some(&Value::Object(body)),
                &[],
            )
        }
        "list" => {
            let mut project: Option<String> = None;
            let mut params = Vec::new();
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--project" => project = Some(parse_flag_value(rest, &mut index, "--project")?),
                    "--limit" => {
                        params.push(("limit", parse_flag_value(rest, &mut index, "--limit")?))
                    }
                    "--cursor" => {
                        params.push(("cursor", parse_flag_value(rest, &mut index, "--cursor")?))
                    }
                    "--status" => {
                        params.push(("status", parse_flag_value(rest, &mut index, "--status")?))
                    }
                    "--kind" => {
                        params.push(("kind", parse_flag_value(rest, &mut index, "--kind")?))
                    }
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown task list option: {other}"
                        )));
                    }
                }
            }
            let project = project.ok_or_else(|| CliError::usage("task list requires --project"))?;
            let query = query_string(&params);
            api_call_json(
                client,
                "GET",
                &format!("/api/v1/projects/{project}/tasks{query}"),
                None,
                &[],
            )
        }
        "show" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("task show requires TASK_ID"))?;
            reject_positional(&rest[1..])?;
            api_call_json(client, "GET", &format!("/api/v1/tasks/{id}"), None, &[])
        }
        "queue" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("task queue requires TASK_ID"))?;
            let mut body = serde_json::Map::new();
            let mut index = 1;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--expected-revision" => {
                        let value = parse_flag_value(rest, &mut index, "--expected-revision")?;
                        let revision = value.parse::<u64>().map_err(|_| {
                            CliError::usage("--expected-revision must be an integer")
                        })?;
                        body.insert("expected_revision".into(), Value::from(revision));
                    }
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown task queue option: {other}"
                        )));
                    }
                }
            }
            api_call_json(
                client,
                "POST",
                &format!("/api/v1/tasks/{id}/queue"),
                Some(&Value::Object(body)),
                &[],
            )
        }
        "cancel" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("task cancel requires TASK_ID"))?;
            let mut body = serde_json::Map::new();
            let mut index = 1;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--reason" => {
                        body.insert(
                            "reason".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--reason")?),
                        );
                    }
                    "--expected-revision" => {
                        let value = parse_flag_value(rest, &mut index, "--expected-revision")?;
                        let revision = value.parse::<u64>().map_err(|_| {
                            CliError::usage("--expected-revision must be an integer")
                        })?;
                        body.insert("expected_revision".into(), Value::from(revision));
                    }
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown task cancel option: {other}"
                        )));
                    }
                }
            }
            api_call_json(
                client,
                "POST",
                &format!("/api/v1/tasks/{id}/cancel"),
                Some(&Value::Object(body)),
                &[],
            )
        }
        "runs" => cmd_run_list(client, rest),
        other => Err(CliError::usage(format!("unknown task subcommand: {other}"))),
    }
}

fn parse_task_runs_query(rest: &[String], task_required: bool) -> Result<String, CliError> {
    let mut task: Option<String> = None;
    let mut params = Vec::new();
    let mut index = 0;
    while index < rest.len() {
        match rest[index].as_str() {
            "--task" if task_required => task = Some(parse_flag_value(rest, &mut index, "--task")?),
            "--task" => {
                // For `task runs TASK_ID` positional form the task is already stripped.
                let _ = parse_flag_value(rest, &mut index, "--task")?;
            }
            "--limit" => params.push(("limit", parse_flag_value(rest, &mut index, "--limit")?)),
            "--cursor" => params.push(("cursor", parse_flag_value(rest, &mut index, "--cursor")?)),
            "--status" => params.push(("status", parse_flag_value(rest, &mut index, "--status")?)),
            other => {
                return Err(CliError::usage(format!(
                    "unknown runs list option: {other}"
                )));
            }
        }
    }
    let task = task.ok_or_else(|| CliError::usage("run list requires --task TASK_ID"))?;
    let query = query_string(&params);
    Ok(format!("/api/v1/tasks/{task}/runs{query}"))
}

fn cmd_run_list(client: &ApiClient, args: &[String]) -> Result<Value, CliError> {
    let path = parse_task_runs_query(args, true)?;
    api_call_json(client, "GET", &path, None, &[])
}

fn cmd_run(client: &ApiClient, args: &[String]) -> Result<Value, CliError> {
    let sub = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| CliError::usage("run requires show|evidence|events|list|cancel|review"))?;
    let rest = &args[1..];
    match sub {
        "list" => cmd_run_list(client, rest),
        "show" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("run show requires RUN_ID"))?;
            reject_positional(&rest[1..])?;
            api_call_json(client, "GET", &format!("/api/v1/runs/{id}"), None, &[])
        }
        "evidence" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("run evidence requires RUN_ID"))?;
            reject_positional(&rest[1..])?;
            api_call_json(
                client,
                "GET",
                &format!("/api/v1/runs/{id}/evidence"),
                None,
                &[],
            )
        }
        "events" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("run events requires RUN_ID"))?;
            let mut params = Vec::new();
            let mut index = 1;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--limit" => {
                        params.push(("limit", parse_flag_value(rest, &mut index, "--limit")?))
                    }
                    "--cursor" => {
                        params.push(("cursor", parse_flag_value(rest, &mut index, "--cursor")?))
                    }
                    "--after-seq" => params.push((
                        "after_seq",
                        parse_flag_value(rest, &mut index, "--after-seq")?,
                    )),
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown run events option: {other}"
                        )));
                    }
                }
            }
            let query = query_string(&params);
            api_call_json(
                client,
                "GET",
                &format!("/api/v1/runs/{id}/events{query}"),
                None,
                &[],
            )
        }
        "cancel" => {
            let id = rest
                .first()
                .ok_or_else(|| CliError::usage("run cancel requires RUN_ID"))?;
            let mut body = serde_json::Map::new();
            let mut index = 1;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--reason" => {
                        body.insert(
                            "reason".into(),
                            Value::String(parse_flag_value(rest, &mut index, "--reason")?),
                        );
                    }
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown run cancel option: {other}"
                        )));
                    }
                }
            }
            api_call_json(
                client,
                "POST",
                &format!("/api/v1/runs/{id}/cancel"),
                Some(&Value::Object(body)),
                &[],
            )
        }
        "review" => {
            let mut positionals: Vec<String> = Vec::new();
            let mut feedback: Option<String> = None;
            let mut decision_flag: Option<String> = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--feedback" => {
                        feedback = Some(parse_flag_value(rest, &mut index, "--feedback")?)
                    }
                    "--decision" => {
                        decision_flag = Some(parse_flag_value(rest, &mut index, "--decision")?)
                    }
                    arg if arg.starts_with("--") => {
                        return Err(CliError::usage(format!("unknown run review option: {arg}")));
                    }
                    arg => {
                        positionals.push(arg.to_owned());
                        index += 1;
                    }
                }
            }
            let (run_id, decision) = if let Some(decision) = decision_flag {
                let run_id = positionals
                    .first()
                    .ok_or_else(|| CliError::usage("run review requires RUN_ID"))?;
                reject_positional(&positionals[1..])?;
                (run_id.clone(), decision)
            } else {
                if positionals.len() != 2 {
                    return Err(CliError::usage(
                        "run review requires RUN_ID and approve|reject|request-changes",
                    ));
                }
                let normalize = |value: &str| value.replace('-', "_");
                let first = normalize(&positionals[0]);
                if matches!(first.as_str(), "approve" | "reject" | "request_changes") {
                    (positionals[1].clone(), first)
                } else {
                    (positionals[0].clone(), normalize(&positionals[1]))
                }
            };
            if !matches!(decision.as_str(), "approve" | "reject" | "request_changes") {
                return Err(CliError::usage(
                    "decision must be approve, reject or request-changes",
                ));
            }
            let mut body = serde_json::Map::new();
            body.insert("decision".into(), Value::String(decision));
            if let Some(feedback) = feedback {
                body.insert("feedback".into(), Value::String(feedback));
            }
            api_call_json(
                client,
                "POST",
                &format!("/api/v1/runs/{run_id}/review"),
                Some(&Value::Object(body)),
                &[],
            )
        }
        other => Err(CliError::usage(format!("unknown run subcommand: {other}"))),
    }
}

fn cmd_artifact(client: &ApiClient, args: &[String]) -> Result<Value, CliError> {
    let sub = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| CliError::usage("artifact requires upload|download"))?;
    let rest = &args[1..];
    match sub {
        "upload" => {
            let mut run_id: Option<String> = None;
            let mut file: Option<PathBuf> = None;
            let mut kind: Option<String> = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--run" => run_id = Some(parse_flag_value(rest, &mut index, "--run")?),
                    "--file" => {
                        file = Some(PathBuf::from(parse_flag_value(rest, &mut index, "--file")?))
                    }
                    "--kind" => kind = Some(parse_flag_value(rest, &mut index, "--kind")?),
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown artifact upload option: {other}"
                        )));
                    }
                }
            }
            let run_id = run_id.ok_or_else(|| CliError::usage("artifact upload requires --run"))?;
            let file = file.ok_or_else(|| CliError::usage("artifact upload requires --file"))?;
            let bytes = fs::read(&file).map_err(|error| {
                CliError::config(format!("failed to read artifact file: {}", error.kind()))
            })?;
            let filename = file
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| CliError::config("artifact file has no UTF-8 file name"))?;
            let boundary = format!(
                "atrium-cli-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or_default(|duration| duration.as_nanos())
            );
            let mut body = Vec::new();
            if let Some(kind) = kind {
                body.extend_from_slice(format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\n{kind}\r\n"
                ).as_bytes());
            }
            let safe_filename = filename.replace(['"', '\r', '\n'], "_");
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{safe_filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend_from_slice(&bytes);
            body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            let content_type = format!("multipart/form-data; boundary={boundary}");
            let response = client.send(
                "POST",
                &format!("/api/v1/runs/{run_id}/artifacts"),
                &[],
                &body,
                Some(&content_type),
                None,
            )?;
            ensure_success(&response)?;
            parse_json_body(&response)
        }
        "download" => {
            let artifact_id = rest
                .first()
                .ok_or_else(|| CliError::usage("artifact download requires ARTIFACT_ID"))?;
            let mut output: Option<PathBuf> = None;
            let mut index = 1;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--output" => {
                        output = Some(PathBuf::from(parse_flag_value(
                            rest, &mut index, "--output",
                        )?))
                    }
                    other => {
                        return Err(CliError::usage(format!(
                            "unknown artifact download option: {other}"
                        )));
                    }
                }
            }
            let output =
                output.ok_or_else(|| CliError::usage("artifact download requires --output"))?;
            let response = client.json_request(
                "GET",
                &format!("/api/v1/artifacts/{artifact_id}"),
                None,
                &[],
                None,
            )?;
            ensure_success(&response)?;
            fs::write(&output, &response.body).map_err(|error| {
                CliError::config(format!("failed to write artifact: {}", error.kind()))
            })?;
            Ok(json!({
                "artifact_id": artifact_id,
                "output": output.to_string_lossy(),
                "size_bytes": response.body.len(),
            }))
        }
        other => Err(CliError::usage(format!(
            "unknown artifact subcommand: {other}"
        ))),
    }
}

fn human_output(command: &str, value: &Value) -> String {
    match command {
        "health" => format!("status: {}", value_str(value, "/status")),
        "bootstrap-owner" => format!(
            "account {} <{}> role {} ({})",
            value_str(value, "/id"),
            value_str(value, "/email"),
            value_str(value, "/global_role"),
            value_str(value, "/status")
        ),
        "project show" | "project create" => format!(
            "project {} ({}) status {} default_branch {}",
            value_str(value, "/id"),
            value_str(value, "/slug"),
            value_str(value, "/status"),
            value_str(value, "/default_branch")
        ),
        "project list" => format_page(value, |item| {
            format!(
                "{}  {}  {}  {}",
                value_str(item, "/id"),
                value_str(item, "/status"),
                value_str(item, "/slug"),
                value_str(item, "/name")
            )
        }),
        "task show" | "task create" | "task queue" | "task cancel" => {
            let task = value.get("task").unwrap_or(value);
            format!(
                "task {} status {} priority {} title {} revision {}",
                value_str(task, "/id"),
                value_str(task, "/status"),
                value_str(task, "/priority"),
                value_str(task, "/title"),
                value_str(task, "/revision")
            )
        }
        "task list" => format_page(value, |item| {
            format!(
                "{}  {}  {}  {}",
                value_str(item, "/id"),
                value_str(item, "/status"),
                value_str(item, "/priority"),
                value_str(item, "/title")
            )
        }),
        "run show" => {
            let run = value.get("run").unwrap_or(value);
            format!(
                "run {} task {} status {} attempt {} revision {}",
                value_str(run, "/id"),
                value_str(run, "/task_id"),
                value_str(run, "/status"),
                value_str(run, "/attempt_number"),
                value_str(run, "/revision")
            )
        }
        "run evidence" => format!(
            "run {} base {} head {} merge {}",
            value_str(value, "/run_id"),
            value_str(value, "/base_commit"),
            value_str(value, "/head_commit"),
            value_str(value, "/merge_commit")
        ),
        "run events" | "task runs" | "run list" => format_page(value, |item| {
            format!(
                "{}  {}  seq/status {}",
                value_str(item, "/id"),
                value_str(item, "/type")
                    .to_owned()
                    .chars()
                    .collect::<String>(),
                value_str(item, "/seq")
            )
        }),
        "run cancel" => {
            let run = value.get("run").unwrap_or(value);
            format!(
                "run {} status {}",
                value_str(run, "/id"),
                value_str(run, "/status")
            )
        }
        "artifact upload" => format!(
            "artifact {} mime {} size {} filename {}",
            value_str(value, "/id"),
            value_str(value, "/mime"),
            value_str(value, "/size_bytes"),
            value_str(value, "/filename")
        ),
        "artifact download" => format!(
            "artifact {} saved to {} ({} bytes)",
            value_str(value, "/artifact_id"),
            value_str(value, "/output"),
            value_str(value, "/size_bytes")
        ),
        "token create" => format!(
            "token {} name {} prefix {} (plaintext shown once in JSON mode or written to token file)",
            value_str(value, "/pat/id"),
            value_str(value, "/pat/name"),
            value_str(value, "/pat/token_prefix")
        ),
        _ => serde_json::to_string_pretty(value).unwrap_or_default(),
    }
}

fn format_page(value: &Value, row: impl Fn(&Value) -> String) -> String {
    let mut lines = Vec::new();
    if let Some(items) = value.get("items").and_then(Value::as_array) {
        for item in items {
            lines.push(row(item));
        }
    }
    if let Some(next) = value.get("next_cursor").and_then(Value::as_str) {
        lines.push(format!("next_cursor: {next}"));
    }
    if lines.is_empty() {
        "no items".to_owned()
    } else {
        lines.join("\n")
    }
}

fn run() -> Result<u8, CliError> {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    if raw_args.is_empty()
        || raw_args
            .iter()
            .any(|arg| arg == "--help" || arg == "-h" || arg == "help")
    {
        println!("{HELP}");
        return Ok(EXIT_OK);
    }
    if raw_args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("atrium-cli {}", env!("CARGO_PKG_VERSION"));
        return Ok(EXIT_OK);
    }
    let options = parse_global_args(&raw_args)?;
    if options.args.is_empty() {
        println!("{HELP}");
        return Ok(EXIT_OK);
    }
    let command = options.args[0].as_str();
    let args = &options.args[1..];
    if command == "ops" {
        return crate::ops::run_ops(args, options.json_output);
    }
    if command == "bootstrap-owner" {
        let value = cmd_bootstrap_owner(args)?;
        print_output(&options, &value, |value| {
            human_output("bootstrap-owner", value)
        })?;
        return Ok(EXIT_OK);
    }
    let token = resolve_token(&options)?;
    if command != "health"
        && token.is_none()
        && !(command == "token"
            && args.first().map(String::as_str) == Some("create")
            && args.iter().any(|arg| arg == "--login-email"))
    {
        return Err(CliError::config(
            "missing bearer token (set ATRIUM_TOKEN or use --token-file)",
        ));
    }
    let client = ApiClient::new(&options.server, token.clone())?;
    let (value, human_key): (Value, String) = match command {
        "health" => (cmd_health(&client, args)?, "health".to_owned()),
        "token" => {
            let sub = args
                .first()
                .map(String::as_str)
                .ok_or_else(|| CliError::usage("token requires create"))?;
            if sub != "create" {
                return Err(CliError::usage(format!("unknown token subcommand: {sub}")));
            }
            (
                cmd_token_create(&client, &args[1..], token.as_deref())?,
                "token create".to_owned(),
            )
        }
        "project" => {
            let sub = args.first().map_or("", String::as_str);
            (cmd_project(&client, args)?, format!("project {sub}"))
        }
        "task" => {
            let sub = args.first().map_or("", String::as_str);
            if sub == "runs" {
                let value = if let Some(task_id) = args.get(1) {
                    let mut run_args = vec!["--task".to_owned(), task_id.clone()];
                    run_args.extend_from_slice(&args[2..]);
                    cmd_run_list(&client, &run_args)?
                } else {
                    return Err(CliError::usage("task runs requires TASK_ID"));
                };
                (value, "task runs".to_owned())
            } else {
                (
                    cmd_task(&client, args)?,
                    match sub {
                        "create" => "task create".to_owned(),
                        "list" => "task list".to_owned(),
                        "show" => "task show".to_owned(),
                        "queue" => "task queue".to_owned(),
                        "cancel" => "task cancel".to_owned(),
                        _ => "task".to_owned(),
                    },
                )
            }
        }
        "run" => {
            let sub = args.first().map_or("", String::as_str);
            (
                cmd_run(&client, args)?,
                match sub {
                    "show" => "run show".to_owned(),
                    "evidence" => "run evidence".to_owned(),
                    "events" => "run events".to_owned(),
                    "list" => "run list".to_owned(),
                    "cancel" => "run cancel".to_owned(),
                    "review" => "run review".to_owned(),
                    _ => "run".to_owned(),
                },
            )
        }
        "artifact" => {
            let sub = args.first().map_or("", String::as_str);
            (
                cmd_artifact(&client, args)?,
                match sub {
                    "upload" => "artifact upload".to_owned(),
                    "download" => "artifact download".to_owned(),
                    _ => "artifact".to_owned(),
                },
            )
        }
        other => return Err(CliError::usage(format!("unknown command: {other}"))),
    };
    print_output(&options, &value, |value| human_output(&human_key, value))?;
    Ok(EXIT_OK)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            let message = redact(&error.message);
            eprintln!("error: {message}");
            ExitCode::from(error.code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_contains_commands_and_secret_policy() {
        assert!(HELP.contains("project create"));
        assert!(HELP.contains("run review"));
        assert!(HELP.contains("--password-stdin"));
        assert!(HELP.contains("never argv"));
    }

    #[test]
    fn global_args_reject_token_and_password_in_argv() {
        let error = parse_global_args(&["--token".to_owned(), "SUPER_SECRET_ARG_VALUE".to_owned()])
            .expect_err("token option rejected");
        assert_eq!(error.code, EXIT_USAGE);
        assert!(!error.message.contains("SUPER_SECRET_ARG_VALUE"));
        let error =
            parse_global_args(&["--password".to_owned(), "SUPER_SECRET_ARG_VALUE".to_owned()])
                .expect_err("password option rejected");
        assert_eq!(error.code, EXIT_USAGE);
        assert!(!error.message.contains("SUPER_SECRET_ARG_VALUE"));
    }

    #[test]
    fn list_arg_splits_commas_and_trims() {
        assert_eq!(parse_list_arg("a, b,,c "), vec!["a", "b", "c"]);
    }

    #[test]
    fn redaction_hides_token_shaped_text() {
        let message = redact("failed with atr_pat_TEST_cli_secret and password=TEST_Secret");
        assert!(!message.contains("atr_pat_TEST_cli_secret"));
        assert!(!message.contains("TEST_Secret"));
    }
}
