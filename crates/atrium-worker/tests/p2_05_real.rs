//! Linux-only offline smoke. See `p2_05_real/README.md` for the required runner.

use std::env;
use std::time::Duration;

use atrium_worker::exec::CancelToken;
use atrium_worker::opencode::{
    OpenCodeClient, OpenCodeConfig, OpenCodeError, OpenCodeEventKind, PromptRunRequest,
    SessionOutcome,
};

fn request(label: &str) -> PromptRunRequest {
    PromptRunRequest {
        working_directory: env::var_os("P205_DIRECTORY")
            .expect("runner directory")
            .into(),
        title: format!("P2-05 {label}"),
        prompt: format!("fixture-{label}"),
        agent: Some("build".into()),
        model: Some("deepseek/deepseek-flash".into()),
        timeout: Some(Duration::from_secs(20)),
        idle_timeout: Some(Duration::from_secs(10)),
    }
}

#[tokio::test]
#[ignore = "requires isolated p2_05_real/runner.mjs with /oc251/opencode"]
async fn real_session_lifecycle() {
    let port: u16 = env::var("P205_PORT")
        .expect("use runner.mjs")
        .parse()
        .unwrap();
    let config = OpenCodeConfig::new(format!("http://127.0.0.1:{port}"))
        .with_accepted_versions(["2.5.1"])
        .with_basic_auth("opencode", env::var("P205_PASSWORD").unwrap());
    let client = OpenCodeClient::new(config).unwrap();
    assert_eq!(client.health().await.unwrap().version, "2.5.1");

    let mut streamed = None;
    let result = client
        .run_prompt(&request("complete"), CancelToken::new(), &mut |event| {
            if event.kind == OpenCodeEventKind::Text && event.text.as_deref() == Some("fixture-ok")
            {
                streamed.clone_from(&event.session_id);
            }
        })
        .await
        .expect("complete synthetic turn");
    assert_eq!(streamed.as_ref(), Some(&result.session_id));
    assert_eq!(result.outcome, SessionOutcome::Succeeded);
    assert_eq!(result.summary, "fixture-ok");
    let stats = client
        .get_stats(&result.session_id, &CancelToken::new())
        .await
        .unwrap();
    assert_eq!(stats.session_id, result.session_id);
    for usage in [&stats.usage, &result.stats.usage] {
        assert_eq!(usage.input_tokens, Some(37));
        assert_eq!(usage.output_tokens, Some(5));
    }

    let cancel = CancelToken::new();
    let mut interrupted = None;
    let held = request("interrupt");
    let error = client
        .run_prompt(&held, cancel.clone(), &mut |event| {
            if event.kind == OpenCodeEventKind::Text
                && event.text.as_deref() == Some("fixture-hold")
            {
                interrupted.clone_from(&event.session_id);
                cancel.cancel();
            }
        })
        .await
        .expect_err("held turn must be cancelled");
    assert!(matches!(error, OpenCodeError::Cancelled { .. }));
    assert!(error.is_infrastructure());
    let id = interrupted.expect("SSE for the held turn");
    assert_ne!(id, result.session_id);
    std::fs::write(held.working_directory.join("cancelled"), id).unwrap();
}
