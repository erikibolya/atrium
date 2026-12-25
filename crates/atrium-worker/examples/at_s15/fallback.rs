//! Launch this executable as a controlled CLI. Only the second launch exposes
//! the fixture server, so a successful prompt requires genuine managed fallback.
use super::{fixture, local_executor};
use atrium_contracts::worker::{CommandPayload, CommandResultStatus};
use atrium_worker::{
    opencode::{FakeOpenCodeServer, FakeServerConfig},
    runtime::Cancellation,
};
use std::{env, fs, io::Write};
use tokio::net::{TcpListener, TcpStream};

pub(super) async fn serve() {
    let mut trace = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(env::var("PROBE_TRACE").unwrap())
        .unwrap();
    let isolated = env::var_os("OPENCODE_DISABLE_PROJECT_CONFIG").is_some();
    assert!(!isolated);
    if env::var_os("OPENCODE_CONFIG_CONTENT").is_some() {
        trace.write_all(b"plugin\n").unwrap();
        std::process::exit(42);
    }
    trace.write_all(b"vanilla\n").unwrap();
    let port = env::args().next_back().unwrap().parse::<u16>().unwrap();
    let upstream = env::var("PROBE_PORT").unwrap().parse::<u16>().unwrap();
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    loop {
        let (mut socket, _) = listener.accept().await.unwrap();
        tokio::spawn(async move {
            let mut peer = TcpStream::connect(("127.0.0.1", upstream)).await.unwrap();
            let _ = tokio::io::copy_bidirectional(&mut socket, &mut peer).await;
        });
    }
}

pub(super) async fn check() {
    let env = fixture::TestEnv::new("fallback");
    env.init_repo(fixture::PROJECT_ID);
    let trace = env.fixture_tmp.join("launches");
    let server = FakeOpenCodeServer::start(FakeServerConfig {
        version: "2.5.1".into(),
        reported_model_provider: "deepseek".into(),
        reported_model_id: "deepseek-flash".into(),
        summary: "Done.\nTargeted checks: fixture -> PASS.".into(),
        ..Default::default()
    })
    .await
    .unwrap();
    let port = server.base_url().rsplit(':').next().unwrap().to_owned();
    let binary = fixture::cli_path(&env::current_exe().unwrap());
    let services = env.services_with_extra_env(&[
        ("ATRIUM_WORKER_MODULATOR", "enforce"),
        ("ATRIUM_WORKER_OPENCODE_BIN", &binary),
    ]);
    let mut payload = fixture::run_task_payload(Some(&fixture::verify_ok_command()));
    payload.model = Some("deepseek/deepseek-flash".into());
    let (context, mut rx) = fixture::context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let executor = local_executor(true, Some((port, fixture::cli_path(&trace))), false);
    let (result, events) = fixture::run_context(executor, context, &mut rx).await;
    assert_eq!(fs::read_to_string(trace).unwrap(), "plugin\nvanilla\n");
    assert_eq!(
        result.status,
        CommandResultStatus::Succeeded,
        "fallback: {:?}",
        result.error.as_ref().map(|error| &error.code)
    );
    let requests = server.requests();
    for path in ["/api/session", "/prompt"] {
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.method == "POST" && r.path.ends_with(path))
                .count(),
            1
        );
    }
    assert!(requests.iter().all(|r| !r.path.contains("/rpc/")));
    assert!(
        events
            .iter()
            .all(|e| e.payload["signal"] != "agent.modulator")
    );
    println!("PASS: failed plugin start, vanilla start, one session and one prompt");
}
