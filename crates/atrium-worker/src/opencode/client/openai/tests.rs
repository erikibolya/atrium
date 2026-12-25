use super::*;
use crate::config::WorkerConfig;
use crate::executor::isolated_config;
use crate::opencode::CreateSessionRequest;
use std::os::unix::fs::PermissionsExt as _;

fn access(token: &str) -> Access {
    Access {
        token: SecretValue::new(token),
        account: Some("subscription".into()),
        connection: "fixture".into(),
        expires: now_ms() + 3_600_000,
    }
}

async fn job(services: &WorkerServices, name: &str) -> OpenCodeClient {
    let path = services.config().tmp_root().join(name);
    fs::create_dir(&path).unwrap();
    let config = isolated_config(services, Duration::from_secs(30), None);
    let client = OpenCodeClient::with_runner(config, services.runner().clone()).unwrap();
    client
        .start_runtime(RuntimeScope {
            working_directory: Some(path.clone()),
            run_root: Some(path),
        })
        .await
        .unwrap();
    client
}

async fn active(client: &OpenCodeClient) -> Value {
    let reply = control(client, "/api/credential", None).await.unwrap();
    reply["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["active"] == true)
        .cloned()
        .unwrap_or_default()
}

fn fixture(label: &str, explicit_key: bool) -> (PathBuf, WorkerServices) {
    let root = std::env::temp_dir().join(format!("atrium-signin-{label}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let owner = root.join("owner");
    fs::create_dir_all(owner.join("config/opencode")).unwrap();
    fs::create_dir_all(owner.join("data/opencode")).unwrap();
    let token = root.join("token");
    fs::write(&token, "atr_agt_TEST_p202_runtime_token_0001").unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    let exe = root.join("opencode");
    fs::write(&exe, include_str!("../../../../tests/openai/serve.py")).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    if std::env::var("ATRIUM_TEST_OFFLINE_DEVICE").as_deref() == Ok("1") {
        fs::create_dir(root.join("issuer")).unwrap();
    }
    let config = WorkerConfig::from_lookup(|k| match k {
        "ATRIUM_WORKER_OPENAI_OAUTH" => Some("1".into()),
        "ATRIUM_WORKER_TOKEN_FILE" => Some(token.to_string_lossy().into_owned()),
        "ATRIUM_WORKER_DATA_DIR" => Some(root.join("data").to_string_lossy().into_owned()),
        "ATRIUM_WORKER_OPENCODE_BIN" => Some(exe.to_string_lossy().into_owned()),
        "ATRIUM_WORKER_OPENCODE_CONFIG_DIR" => Some(owner.to_string_lossy().into_owned()),
        "ATRIUM_WORKER_OPENCODE_SECRET_ENV" if explicit_key => {
            Some("ANTHROPIC_API_KEY,DEEPSEEK_API_KEY".into())
        }
        "ATRIUM_WORKER_OPENCODE_SECRET_ENV" => Some("ANTHROPIC_API_KEY".into()),
        "DEEPSEEK_API_KEY" => Some("explicit-private-key".into()),
        "ANTHROPIC_API_KEY" => Some("other-private-key".into()),
        _ => None,
    })
    .unwrap();
    let services = WorkerServices::build(std::sync::Arc::new(config)).unwrap();
    assert_eq!(services.opencode_config().process_secret_env.len(), 0);
    (root, services)
}

#[tokio::test]
async fn openai_login_keeps_deepseek_available_from_a_read_only_wal_profile() {
    use sqlx::{
        ConnectOptions,
        sqlite::{SqliteConnectOptions, SqliteJournalMode},
    };
    let (root, services) = fixture("deepseek", false);
    let dir = root.join("owner/data/opencode");
    let mut store = SqliteConnectOptions::new()
        .filename(dir.join("opencode.db"))
        .journal_mode(SqliteJournalMode::Wal)
        .create_if_missing(true)
        .connect()
        .await
        .unwrap();
    sqlx::raw_sql(r#"CREATE TABLE credential (id TEXT, integration_id TEXT, value TEXT, active INTEGER, time_created INTEGER);
        INSERT INTO credential VALUES
        ('1','openai','{"type":"oauth","refresh":"private"}',1,1),
        ('2','deepseek','{"type":"key","key":"selected-private-key"}',1,1);"#)
        .execute(&mut store).await.unwrap();
    assert!(dir.join("opencode.db-wal").metadata().unwrap().len() > 0);
    for file in fs::read_dir(&dir).unwrap() {
        fs::set_permissions(file.unwrap().path(), fs::Permissions::from_mode(0o400)).unwrap();
    }
    let client = job(&services, "builder").await;
    let request = CreateSessionRequest {
        title: "build".into(),
        working_directory: services.config().tmp_root().to_owned(),
        agent: None,
        model: Some("deepseek/deepseek-flash".into()),
    };
    client
        .create_session(&request, &CancelToken::new())
        .await
        .unwrap();
    let body = active(&client).await;
    assert_eq!(body["integrationID"], "deepseek");
    assert_eq!(body["value"]["key"], "selected-private-key");
    assert!(
        !client
            .redactor
            .text("selected-private-key")
            .contains("private-key")
    );
    let entries = control(&client, "/api/credential", None).await.unwrap();
    assert_eq!(entries["data"].as_array().unwrap().len(), 1);
    client.stop_runtime().await.unwrap();
    sqlx::Connection::close(store).await.unwrap();
    fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn openai_login_uses_only_the_selected_explicit_key_and_requires_a_model() {
    let (root, services) = fixture("explicit", true);
    // A matching explicit key must not require opening the owner store.
    fs::write(root.join("owner/data/opencode/opencode.db"), b"invalid").unwrap();
    let client = job(&services, "explicit").await;
    let mut request = CreateSessionRequest {
        title: "build".into(),
        working_directory: services.config().tmp_root().to_owned(),
        agent: None,
        model: None,
    };
    let cancel = CancelToken::new();
    assert!(matches!(
        client.create_session(&request, &cancel).await,
        Err(OpenCodeError::Config { .. })
    ));
    assert!(active(&client).await.is_null());
    request.model = Some("deepseek/deepseek-flash".into());
    client.create_session(&request, &cancel).await.unwrap();
    let body = active(&client).await;
    assert_eq!(body["integrationID"], "deepseek");
    assert_eq!(body["value"]["key"], "explicit-private-key");
    assert!(
        !client
            .redactor
            .text("explicit-private-key")
            .contains("private-key")
    );
    let entries = control(&client, "/api/credential", None).await.unwrap();
    assert_eq!(entries["data"].as_array().unwrap().len(), 1);
    client.stop_runtime().await.unwrap();
    fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn openai_login_rejects_missing_deepseek_key_and_linked_stores() {
    use std::os::unix::fs::symlink;
    let (root, services) = fixture("missing", false);
    let dir = root.join("owner/data/opencode");
    let client = job(&services, "builder").await;
    let request = CreateSessionRequest {
        title: "build".into(),
        working_directory: services.config().tmp_root().to_owned(),
        agent: None,
        model: Some("deepseek/deepseek-flash".into()),
    };
    assert!(matches!(
        client.create_session(&request, &CancelToken::new()).await,
        Err(OpenCodeError::Config { .. })
    ));
    assert!(active(&client).await.is_null());
    client.stop_runtime().await.unwrap();
    let path = dir.join("opencode.db");
    assert!(!path.exists());
    symlink(root.join("missing.db"), &path).unwrap();
    assert!(
        owner::selected_key(&root.join("owner"), "deepseek")
            .await
            .is_err()
    );
    fs::remove_file(&path).unwrap();
    fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn openai_job_never_creates_a_session_for_a_missing_model() {
    let (root, services) = fixture("unlisted", false);
    let mut client = job(&services, "unlisted").await;
    // The real process must have time to load a cold catalog under parallel test load.
    // The HTTP fixture returns a catalog, then stalls the last read until the deadline.
    if !root.join("issuer").is_dir() {
        client.resolved.config.request_timeout = Duration::from_secs(1);
    }
    let login = services.opencode_config().openai_login.as_ref().unwrap();
    login.publish(Ok(access("synthetic")));
    let request = CreateSessionRequest {
        title: "review".into(),
        working_directory: services.config().tmp_root().to_owned(),
        agent: None,
        model: Some("openai/does-not-exist".into()),
    };
    let error = client
        .create_session(&request, &CancelToken::new())
        .await
        .unwrap_err();
    assert!(
        matches!(error, OpenCodeError::ModelUnavailable { .. }),
        "{error}"
    );
    let sessions = control(&client, "/api/session", None).await.unwrap();
    assert_eq!(sessions["data"], json!([]));
    client.stop_runtime().await.unwrap();
    fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn openai_job_only_installs_matching_access_and_follows_rotation() {
    let (root, services) = fixture("openai", false);
    let login = services.opencode_config().openai_login.as_ref().unwrap();
    let cancel = CancelToken::new();
    let (a, b) = tokio::join!(job(&services, "first"), job(&services, "second"));
    let request = CreateSessionRequest {
        title: "review".into(),
        working_directory: services.config().tmp_root().to_owned(),
        agent: None,
        // This fixture model is in the pinned binary's built-in, offline catalog.
        model: Some("openai/gpt-6.2-astra".into()),
    };
    login.publish(Err(required()));
    assert!(
        a.create_session(&request, &cancel)
            .await
            .unwrap_err()
            .is_provider_auth_failure()
    );
    assert!(active(&a).await.is_null());
    login.publish(Ok(access("first-private-access")));
    assert!(!format!("{login:?}").contains("first-private-access"));
    let (one, two) = tokio::join!(
        a.create_session(&request, &cancel),
        b.create_session(&request, &cancel)
    );
    one.unwrap();
    two.unwrap();
    for client in [&a, &b] {
        let body = active(client).await;
        assert_eq!(body["integrationID"], "openai");
        assert_eq!(body["value"]["access"], "first-private-access");
        assert_eq!(body["value"]["refresh"], "");
        assert_eq!(body["value"]["metadata"]["accountID"], "subscription");
        assert_eq!(body["value"]["expires"], 0);
    }
    login.publish(Ok(access("second-private-access")));
    tokio::time::timeout(Duration::from_secs(4), async {
        for client in [&a, &b] {
            while active(client).await["value"]["access"] != "second-private-access" {
                sleep(Duration::from_millis(20)).await;
            }
            assert!(
                !client
                    .redactor
                    .text("first-private-access second-private-access")
                    .contains("private-access")
            );
        }
    })
    .await
    .unwrap();
    let mut different = access("third-private-access");
    different.connection = "another".into();
    login.publish(Ok(different));
    tokio::time::timeout(Duration::from_secs(3), async {
        while login.access.receiver_count() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    for client in [&a, &b] {
        assert_eq!(
            active(client).await["value"]["access"],
            "second-private-access"
        );
        client.stop_runtime().await.unwrap();
    }
    fs::remove_dir_all(&root).unwrap();
}
