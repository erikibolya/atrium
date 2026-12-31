//! P5-03/04: shared loopback API and persistence checks for CI and the unpacked extension.

mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
mod support;

use std::{env, fs, time::Duration};

use p2_07_support::{
    TestApp, add_membership, create_pat, file_part, multipart_request_body, seed_account,
    seed_project, text_part,
};
use p5_support::count_rows;
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use support::db::{TestDatabase, migrated_test_db_or_skip};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};
use uuid::Uuid;

const SCOPES: [&str; 6] = [
    "project:read",
    "task:read",
    "task:write",
    "artifact:read",
    "events:read",
    "capture:write",
];
const ALL: &[&str] = &["screenshot", "trace", "video"];
#[cfg(unix)]
const WITH_EXISTING_TASK: &[&str] = &["screenshot", "screenshot", "trace", "video"];
const WITH_ATTACHMENT: &[&str] = &[
    "screenshot",
    "screenshot",
    "screenshot",
    "screenshot",
    "trace",
    "video",
];

struct Fixture {
    app: TestApp,
    contact_sheets: bool,
    project: Uuid,
    token: String,
    url: String,
    client: Client,
    stop: Option<oneshot::Sender<()>>,
    server: JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Fixture {
    async fn start(db: &TestDatabase, contact_sheets: bool) -> Self {
        use atrium_server::visual::{VisualConfig, install_visual_config, visual_config};
        let _ = install_visual_config(VisualConfig {
            webm_contact_sheets: contact_sheets,
            ..VisualConfig::default()
        });
        assert_eq!(visual_config().webm_contact_sheets, contact_sheets);
        let app = TestApp::new(db, 512 * 1024 * 1024);
        let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
        let member = seed_account(&app.pool, "extension@example.test", "member").await;
        let project = seed_project(&app.pool, "extension", owner).await;
        add_membership(&app.pool, project, member, "member", owner).await;
        let token = create_pat(&app.pool, member, &[project], &SCOPES, false, "Extension").await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let router = app.router.clone();
        let (stop, stopped) = oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
                .unwrap();
        });
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap();
        let fixture = Self {
            app,
            contact_sheets,
            project,
            token,
            url,
            client,
            stop: Some(stop),
            server,
        };
        fixture.check_connection().await;
        fixture
    }

    async fn close(&mut self) {
        self.stop.take().unwrap().send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(10), &mut self.server)
            .await
            .expect("loopback server did not stop")
            .unwrap();
    }

    async fn get(&self, path: &str) -> Value {
        json_response(
            self.client
                .get(format!("{}/api/v1/{path}", self.url))
                .bearer_auth(&self.token),
        )
        .await
    }

    async fn tasks(&self) -> Value {
        self.get(&format!("projects/{}/tasks?limit=50", self.project))
            .await
    }

    async fn check_connection(&self) {
        let health = json_response(self.client.get(format!("{}/health/live", self.url))).await;
        assert_eq!(health["status"], "ok");
        let me = self.get("auth/me").await;
        assert_eq!(me["account"]["email"], "extension@example.test");
        assert_eq!(me["principal"]["kind"], "pat");
        assert_eq!(me["principal"]["read_only"], false);
        assert_eq!(me["principal"]["project_ids"], json!([self.project]));
        let scopes = me["principal"]["scopes"].as_array().unwrap();
        assert_eq!(scopes.len(), SCOPES.len());
        assert!(SCOPES.iter().all(|scope| scopes.contains(&json!(scope))));
        assert_eq!(me["available_projects"].as_array().unwrap().len(), 1);
        assert_eq!(me["available_projects"][0]["id"], json!(self.project));
        assert_eq!(me["available_projects"][0]["role"], "member");
        let projects = self.get("projects?limit=50").await;
        assert_eq!(projects["items"].as_array().unwrap().len(), 1);
        assert_eq!(projects["items"][0]["id"], json!(self.project));
        assert_eq!(projects["items"][0]["name"], "Project extension");
        assert_eq!(self.tasks().await["items"], json!([]));
    }

    async fn upload(&self, metadata: Value, bytes: &[u8], mime: &str, filename: &str) -> Value {
        let part = if mime == "application/json" {
            "trace"
        } else {
            "media"
        };
        let (content_type, body) = multipart_request_body(&[
            text_part("metadata", &metadata.to_string()),
            file_part(part, Some(filename), Some(mime), bytes),
        ]);
        let request = self
            .client
            .post(format!(
                "{}/api/v1/projects/{}/captures",
                self.url, self.project
            ))
            .bearer_auth(&self.token)
            .header("Content-Type", content_type)
            .header("Idempotency-Key", filename)
            .body(body);
        let first = json_response(request.try_clone().unwrap()).await;
        let replay = json_response(request).await;
        assert_eq!(first["capture"]["kind"], metadata["kind"]);
        assert_eq!(first["capture"]["id"], replay["capture"]["id"]);
        first
    }

    async fn verify(&self, expected: &[&str]) {
        let pool = &self.app.pool;
        let kinds: Vec<String> =
            sqlx::query_scalar("SELECT kind FROM visual_captures ORDER BY kind")
                .fetch_all(pool)
                .await
                .unwrap();
        assert_eq!(kinds, expected);
        let uploads: Vec<i64> = sqlx::query_scalar(
            "SELECT count(k.idempotency_key) FROM visual_captures c
             LEFT JOIN visual_idempotency_keys k ON k.response_body #>> '{capture,id}' = c.id::text
                AND k.route=$2 AND k.response_status=200
             WHERE c.project_id=$1 AND c.source='extension' GROUP BY c.id",
        )
        .bind(self.project)
        .bind(format!("POST /api/v1/projects/{}/captures", self.project))
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(uploads, vec![1; expected.len()]);
        for (table, count) in [
            ("tasks", 1),
            (
                "visual_task_links",
                1 + i64::from(expected == WITH_ATTACHMENT),
            ),
            ("runs", 0),
            ("worker_commands", 0),
            ("budget_reservations", 0),
            ("spend_ledger", 0),
        ] {
            assert_eq!(count_rows(pool, table).await, count, "{table}");
        }
        let linked: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM tasks t JOIN visual_task_links l ON l.task_id=t.id
             JOIN visual_captures c ON c.id=l.capture_id
             JOIN visual_rounds r ON r.id=l.round_id AND r.task_id=t.id AND r.capture_id=c.id
             WHERE t.project_id=$1 AND t.status='backlog' AND l.kind='created_task'
             AND t.queue_epoch=0 AND t.attempts_used=0 AND t.infra_attempts=0
             AND c.kind='screenshot' AND EXISTS (SELECT FROM visual_annotations WHERE capture_id=c.id))")
            .bind(self.project).fetch_one(pool).await.unwrap();
        assert!(linked, "missing annotated screenshot intake");
        if expected.contains(&"video") {
            let timed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT FROM visual_captures c JOIN visual_annotations a ON a.capture_id=c.id
                 WHERE c.kind='video' AND coalesce(a.time_at_ms,a.time_start_ms) BETWEEN 0 AND c.duration_ms)")
                .fetch_one(pool).await.unwrap();
            assert!(timed, "missing timed video annotation");
        }
        let sheets = i64::from(self.contact_sheets && expected.contains(&"video"));
        assert_eq!(count_rows(pool, "visual_derived_artifacts").await, sheets);
        if sheets == 1 {
            self.verify_contact_sheet().await;
        }
        self.verify_artifacts(expected.len(), sheets).await;
    }

    async fn verify_contact_sheet(&self) {
        let row = sqlx::query(
            "SELECT d.metadata, a.storage_key, a.sha256, a.size_bytes, c.duration_ms
             FROM visual_derived_artifacts d
             JOIN visual_captures c ON d.capture_id=c.id AND d.project_id=c.project_id
                  AND d.source_artifact_id=c.media_artifact_id AND c.round_id=d.round_id
             JOIN artifacts a ON d.artifact_id=a.id AND c.project_id=a.project_id
             WHERE c.project_id=$1 AND c.source='extension' AND c.kind='video'
               AND d.kind='contact_sheet' AND d.status='ready' AND a.deleted_at IS NULL
               AND a.kind='capture_contact_sheet' AND a.mime='image/png' AND a.source='visual'",
        )
        .bind(self.project)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        let metadata: Value = row.get("metadata");
        let times: [u32; 4] = serde_json::from_value(metadata["timestamps_ms"].clone()).unwrap();
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]));
        // The streaming Chromium fixture has no declared duration. Capture's
        // timeline ends at the same final video PTS selected by the decoder.
        assert_eq!(i64::from(times[3]), row.get::<i64, _>("duration_ms"));
        let key: &str = row.get("storage_key");
        assert!(atrium_server::artifacts::is_valid_storage_key(key));
        let bytes = fs::read(self.app.artifact_root.join(key)).unwrap();
        assert_eq!(
            row.get::<&str, _>("sha256"),
            format!("sha256:{:x}", Sha256::digest(&bytes))
        );
        assert_eq!(
            row.get::<i64, _>("size_bytes"),
            i64::try_from(bytes.len()).unwrap()
        );
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut image = vec![0; 320 * 180 * 3];
        let info = reader.next_frame(&mut image).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgb);
        assert_eq!(metadata["width"], info.width);
        assert_eq!(metadata["height"], info.height);
        assert!((2..=320).contains(&info.width) && (2..=180).contains(&info.height));
    }

    async fn verify_artifacts(&self, captures: usize, sheets: i64) {
        let pool = &self.app.pool;
        let rows = sqlx::query(
            "SELECT c.kind, a.storage_key, a.mime, a.size_bytes, a.sha256,
                    a.id=c.trace_artifact_id AS trace, m.redacted, m.console_count+m.network_count+m.action_count AS events
             FROM visual_captures c JOIN artifacts a ON a.id IN (c.media_artifact_id,c.trace_artifact_id)
             LEFT JOIN visual_trace_metadata m ON m.capture_id=c.id AND m.trace_artifact_id=a.id
             WHERE a.deleted_at IS NULL AND a.project_id=c.project_id")
            .fetch_all(pool).await.unwrap();
        assert!(rows.len() >= captures);
        assert_eq!(
            i64::try_from(rows.len()).unwrap() + sheets,
            count_rows(pool, "artifacts").await
        );
        for row in rows {
            let key: &str = row.get("storage_key");
            assert!(atrium_server::artifacts::is_valid_storage_key(key));
            let bytes = fs::read(self.app.artifact_root.join(key)).unwrap();
            assert_ne!(bytes.len(), 0, "missing capture artifact content");
            assert_eq!(
                i64::try_from(bytes.len()).unwrap(),
                row.get::<i64, _>("size_bytes")
            );
            assert_eq!(
                format!("sha256:{:x}", Sha256::digest(&bytes)),
                row.get::<&str, _>("sha256")
            );
            let mime: &str = row.get("mime");
            if row.get::<Option<bool>, _>("trace") == Some(true) {
                assert_eq!(mime, "application/json");
                assert!(row.get::<bool, _>("redacted"));
                if row.get::<&str, _>("kind") == "trace" {
                    assert!(row.get::<i32, _>("events") > 0);
                }
                let trace: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(trace["version"], 1);
                let text = trace.to_string();
                for secret in [
                    self.token.as_str(),
                    "atr_pat_",
                    "TEST_TracePassword",
                    "TEST_QueryToken",
                    "TEST_HeaderSecret",
                    "TEST_Cookie",
                    "TEST_TypedPassword",
                    "TEST_TypedSecret",
                    "TEST_BodyPassword",
                    "TEST_TargetToken",
                    "TEST_UrlPass",
                ] {
                    assert!(!text.contains(secret), "trace leaked sensitive data");
                }
            } else {
                match row.get::<&str, _>("kind") {
                    "screenshot" => assert!(mime.starts_with("image/")),
                    "video" => assert!(mime.starts_with("video/")),
                    _ => panic!("missing trace metadata"),
                }
            }
        }
    }
}

async fn json_response(request: RequestBuilder) -> Value {
    request
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

fn test_database_configured() -> bool {
    env::var("TEST_DATABASE_URL").is_ok_and(|value| !value.trim().is_empty())
}

#[tokio::test]
async fn scoped_pat_access_and_capture_intake() {
    if !test_database_configured() {
        assert!(
            env::var_os("ATRIUM_EXTENSION_BROWSER").is_none(),
            "TEST_DATABASE_URL required"
        );
        eprintln!("SKIP scoped_pat_access_and_capture_intake: set TEST_DATABASE_URL");
        return;
    }
    let db = migrated_test_db_or_skip("extension_pat").await.unwrap();
    let mut fixture = Fixture::start(&db, false).await;
    #[cfg(unix)]
    handoff::check_publication(&fixture);
    let shot = fixture
        .upload(
            p5_support::screenshot_metadata(
                320,
                200,
                vec![p5_support::annotation_rect(
                    0.1,
                    0.1,
                    0.2,
                    0.2,
                    Some("Overlap"),
                )],
            ),
            &p5_support::png_bytes(320, 200, 0),
            "image/png",
            "screen.png",
        )
        .await;
    let id = shot["capture"]["id"].as_str().unwrap();
    let task = json_response(
        fixture
            .client
            .post(format!("{}/api/v1/captures/{id}/task", fixture.url))
            .bearer_auth(&fixture.token)
            .header("Idempotency-Key", "save-task")
            .json(&json!({"title":"Fix overlap"})),
    )
    .await;
    assert_eq!(task["link"]["capture_id"], id);
    let tasks = fixture.tasks().await;
    assert_eq!(tasks["items"].as_array().unwrap().len(), 1);
    assert_eq!(tasks["items"][0]["id"], task["task"]["id"]);
    assert_eq!(tasks["items"][0]["title"], "Fix overlap");
    assert_eq!(tasks["items"][0]["status"], "backlog");
    fixture
        .upload(
            p5_support::video_metadata(
                320,
                200,
                5000,
                vec![p5_support::video_annotation(1200, None)],
            ),
            &p5_support::webm_bytes(),
            "video/webm",
            "video.webm",
        )
        .await;
    fixture
        .upload(
            p5_support::trace_metadata(320, 200),
            &p5_support::trace_document_with_secrets(),
            "application/json",
            "trace.json",
        )
        .await;
    fixture.close().await;
    fixture.verify(ALL).await;
    drop(fixture);
    db.cleanup().await.unwrap();
}

#[cfg(unix)]
#[path = "p5_03_extension/discussion.rs"]
mod discussion;

#[cfg(unix)]
#[path = "p5_03_extension/handoff.rs"]
mod handoff;

#[cfg(unix)]
async fn verify_existing_task(fixture: &Fixture, attached: bool) {
    let pool = &fixture.app.pool;
    // The full scenario uploads one more member capture, attaches a copy
    // to the task, then pairs as a tester for a project-only upload.
    let extra_uploads = if attached { 2 } else { 0 };
    let extra_rounds = extra_uploads + i64::from(attached);
    for (table, count) in [
        ("visual_captures", 4 + extra_uploads),
        ("visual_rounds", 5 + extra_rounds),
        ("visual_round_artifacts", 5 + extra_rounds),
        ("visual_annotations", 3 + extra_uploads),
        ("visual_trace_metadata", 1),
        ("visual_idempotency_keys", 5 + extra_rounds),
        (
            "artifacts",
            4 + extra_uploads + i64::from(fixture.contact_sheets),
        ),
    ] {
        assert_eq!(count_rows(pool, table).await, count, "{table}");
    }
    // Task creation copies the original screenshot round into intake. A direct upload
    // must continue that chain without creating a second task or attachment link.
    let chain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks t
         JOIN visual_task_links l ON l.task_id=t.id AND l.kind='created_task'
         JOIN visual_captures first ON first.id=l.capture_id AND first.round_id=l.source_round_id
         JOIN visual_rounds intake ON intake.id=l.round_id AND intake.capture_id=first.id
         JOIN visual_rounds next ON next.previous_round_id=intake.id AND next.task_id=t.id
         JOIN visual_captures c ON c.id=next.capture_id AND c.round_id=next.id AND c.task_id=t.id
         JOIN visual_annotations a ON a.capture_id=c.id AND a.round_id=next.id
         JOIN visual_round_artifacts ra ON ra.round_id=next.id AND ra.artifact_id=c.media_artifact_id
          WHERE t.project_id=$1 AND t.title='Check the payment button layout'
           AND t.kind='visual_task' AND t.priority=-12 AND t.role_key='designer'
           AND t.description='Keep the button under the payment form.'
           AND t.acceptance_criteria='Button stays visible at 360 px and 1280 px.'
           AND first.kind='screenshot' AND first.task_id IS NULL AND first.id<>c.id
           AND intake.task_id=t.id AND intake.round_number=1 AND intake.previous_round_id IS NULL
           AND next.round_number=2 AND c.kind='screenshot' AND a.note='Recheck the payment button'",
    )
    .bind(fixture.project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        chain, 1,
        "expected one direct follow-up to the intake round"
    );
    if attached {
        verify_attachment(fixture).await;
        discussion::verify(fixture).await;
    }
}

#[cfg(unix)]
async fn verify_attachment(fixture: &Fixture) {
    // The fifth upload stays project-only. Attach copies its artifact into
    // task round three; a replay must return that same persisted round.
    let matches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM visual_task_links l
         JOIN visual_captures c ON c.id=l.capture_id AND c.project_id=l.project_id
         JOIN visual_rounds src ON src.id=l.source_round_id AND src.id=c.round_id AND src.capture_id=c.id
         JOIN visual_annotations a ON a.capture_id=c.id AND a.round_id=src.id
         JOIN visual_rounds r ON r.id=l.round_id AND r.capture_id=c.id AND r.task_id=l.task_id
         JOIN visual_rounds prev ON prev.id=r.previous_round_id AND prev.task_id=r.task_id
         JOIN visual_captures direct ON direct.id=prev.capture_id AND direct.round_id=prev.id
         JOIN visual_task_links first ON first.task_id=l.task_id AND first.round_id=prev.previous_round_id
         JOIN visual_round_artifacts orig ON orig.round_id=src.id AND orig.artifact_id=c.media_artifact_id
         JOIN visual_round_artifacts copied ON copied.round_id=r.id AND copied.artifact_id=orig.artifact_id
         JOIN visual_idempotency_keys k ON k.route='POST /api/v1/captures/' || c.id::text || '/attach'
         WHERE l.project_id=$1 AND l.kind='attached' AND first.kind='created_task'
           AND c.kind='screenshot' AND c.task_id IS NULL AND src.task_id IS NULL
           AND src.round_number=1 AND src.previous_round_id IS NULL AND src.id<>r.id
           AND a.note='Review the final payment state'
           AND prev.round_number=2 AND direct.task_id=l.task_id AND r.round_number=3
           AND k.idempotency_key='extension-task:' || c.id::text AND k.response_status=200
           AND k.response_body->>'id'=r.id::text AND k.response_body->>'task_id'=l.task_id::text
           AND k.response_body->>'capture_id'=c.id::text AND k.response_body->>'previous_round_id'=prev.id::text",
    )
    .bind(fixture.project)
    .fetch_one(&fixture.app.pool)
    .await
    .unwrap();
    assert_eq!(
        matches, 1,
        "expected one replayable attachment to round two"
    );
}

/// Run this test by exact name with a fresh absolute filename in a private directory.
/// The driver writes `finish\n` on stdin after all extension requests have completed.
#[cfg(unix)]
#[tokio::test]
async fn browser_capture_uses_real_storage() {
    let Some(path) = env::var_os("ATRIUM_EXTENSION_BROWSER") else {
        return;
    };
    assert!(test_database_configured(), "TEST_DATABASE_URL required");
    let expected: &[&str] = match env::var("ATRIUM_EXTENSION_SCENARIO").as_deref() {
        Err(env::VarError::NotPresent) | Ok("all") => ALL,
        Ok("all-existing-task") => WITH_EXISTING_TASK,
        Ok("all-attach-receipt") => WITH_ATTACHMENT,
        Ok("screenshot") => &["screenshot"],
        Ok("screenshot-video") => &["screenshot", "video"],
        Ok("screenshot-trace") => &["screenshot", "trace"],
        _ => panic!("unknown ATRIUM_EXTENSION_SCENARIO"),
    };
    let db = migrated_test_db_or_skip("extension_browser").await.unwrap();
    let sheets = env::var("ATRIUM_VISUAL_WEBM_CONTACT_SHEETS").as_deref() == Ok("1");
    let mut fixture = Fixture::start(&db, sheets).await;
    let tester = if expected == WITH_ATTACHMENT {
        Some(discussion::tester(&fixture).await)
    } else {
        None
    };
    let ready = handoff::publish(path.into(), &fixture, tester.as_deref())
        .expect("private browser handoff");
    let finished = handoff::wait_for_finish().await;
    drop(ready);
    fixture.close().await;
    if !finished {
        drop(fixture);
        db.cleanup().await.unwrap();
        panic!("Browser scenario failed or timed out before confirming completion");
    }
    fixture.verify(expected).await;
    if expected == WITH_EXISTING_TASK || expected == WITH_ATTACHMENT {
        verify_existing_task(&fixture, expected == WITH_ATTACHMENT).await;
    }
    if expected.contains(&"video") {
        let unmeasured: bool = sqlx::query_scalar(
            "SELECT fps IS NULL AND frame_count IS NULL FROM visual_captures
             WHERE project_id=$1 AND source='extension' AND kind='video'",
        )
        .bind(fixture.project)
        .fetch_one(&fixture.app.pool)
        .await
        .unwrap();
        assert!(unmeasured, "tab recording statistics must remain unknown");
    }
    drop(fixture);
    db.cleanup().await.unwrap();
}
