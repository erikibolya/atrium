//! Import isolation, content deduplication and exact-plan replay.
#[path = "p8_03_import_consistency/agent.rs"]
mod agent;
#[path = "p8_03_import_consistency/artifact_run.rs"]
mod artifact_run;
#[path = "p8_03_import_consistency/history.rs"]
mod history;
mod p7_03_support;
#[path = "p8_03_import_consistency/projection.rs"]
mod projection;
mod support;

use atrium_server::artifacts::storage::content_sha256;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use base64::{Engine, engine::general_purpose::STANDARD};
use p7_03_support::{TestApp, TestResponse, login, seed_account, send};
use serde_json::{Value, json};
use std::{fs, process::Command};
use support::db::{during_write, migrated_test_db_or_skip};

// The rollback/replay test can use both process-wide import slots.
static IMPORT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Bundle {
    plan: Value,
    payload: Value,
    manifest: Value,
    blobs: Vec<(String, Vec<u8>)>,
}

impl Bundle {
    fn new(source: &str) -> Self {
        Self::with_events(source, 0)
    }

    fn with_events(source: &str, identities: usize) -> Self {
        let out = Command::new("node")
            .args([
                "--input-type=module",
                "-e",
                r#"
                import {convertInput, loadUserMapFile} from "./lib/transform.mjs";
                import {deterministicUuidV7} from "./lib/util.mjs";
                const c = convertInput({inputPath:`fixtures/${process.argv[1]}-export.json`,
                    userMap:loadUserMapFile("fixtures/user-map.json").userMap});
                if (!c.ok) process.exit(1);
                const plan = JSON.parse(c.planBytes), payload = JSON.parse(c.payloadBytes);
                if (+process.argv[2]) {
                    const source_system = payload.source_system, entity_kind = 'run_event';
                    while (plan.id_map.length < +process.argv[2]) {
                        const legacy_id = `limit-${plan.id_map.length}`;
                        const dedupe_key = `${source_system}:${entity_kind}:${legacy_id}`;
                        const id = deterministicUuidV7(source_system, entity_kind, legacy_id);
                        plan.id_map.push({source_system,entity_kind,legacy_id,dedupe_key,atrium_id:id});
                        payload.run_events.push({...payload.run_events[0],legacy_id,dedupe_key,id,payload:""});
                    }
                    plan.id_map.sort((a,b)=>a.dedupe_key < b.dedupe_key ? -1 : 1);
                    plan.counts.source.run_events = plan.counts.import.run_events = payload.run_events.length;
                }
                console.log(JSON.stringify([plan, payload,
                    JSON.parse(c.manifestBytes), [...c.blobs].map(([key,b]) =>
                    ["blob-"+key.split("/").at(-1), b.toString("base64")])]));
                "#,
                source,
                &identities.to_string(),
            ])
            .current_dir(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../scripts/legacy-import"
            ))
            .output()
            .unwrap();
        assert!(out.status.success());
        let (plan, payload, manifest, blobs): (_, _, _, Vec<(String, String)>) =
            serde_json::from_slice(&out.stdout).unwrap();
        Self {
            plan,
            payload,
            manifest,
            blobs: blobs
                .into_iter()
                .map(|(name, data)| (name, STANDARD.decode(data).unwrap()))
                .collect(),
        }
    }

    async fn commit(
        &self,
        app: &TestApp,
        headers: HeaderMap,
        edit: impl FnOnce(&mut Value, &mut Value),
    ) -> TestResponse {
        self.post(app, headers, "commit", edit).await
    }

    async fn post(
        &self,
        app: &TestApp,
        mut headers: HeaderMap,
        mode: &str,
        edit: impl FnOnce(&mut Value, &mut Value),
    ) -> TestResponse {
        let (mut plan, mut payload) = (self.plan.clone(), self.payload.clone());
        edit(&mut plan, &mut payload);
        let payload = format!("{payload:#}\n");
        plan["outputs"]["payload_sha256"] = json!(content_sha256(payload.as_bytes()));
        let plan = format!("{plan:#}\n");
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("multipart/form-data; boundary=consistency"),
        );
        let mut body = Vec::new();
        let mut part = |name: &str, data: &[u8]| {
            body.extend(
                format!("--consistency\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n")
                    .as_bytes(),
            );
            body.extend_from_slice(data);
            body.extend_from_slice(b"\r\n");
        };
        part("mode", mode.as_bytes());
        part("plan_sha256", content_sha256(plan.as_bytes()).as_bytes());
        part("import-plan.json", plan.as_bytes());
        part("import-payload.json", payload.as_bytes());
        part(
            "artifact-manifest.json",
            format!("{:#}\n", self.manifest).as_bytes(),
        );
        for (name, bytes) in &self.blobs {
            part(name, bytes);
        }
        body.extend_from_slice(b"--consistency--\r\n");
        send(
            app,
            Method::POST,
            "/api/v1/ops/imports",
            headers,
            Some(body),
        )
        .await
    }
}

fn media_png(size: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder = png::Encoder::new(&mut bytes, 1, 1);
    let mut writer = encoder.write_header().unwrap();
    let mut data = b"....\0".repeat(size / 5 + 1);
    data.truncate(size);
    writer
        .write_chunk(png::chunk::ChunkType(*b"teSt"), &data)
        .unwrap();
    writer.write_image_data(&[0]).unwrap();
    writer.finish().unwrap();
    bytes
}

fn media_bundle(total: usize) -> Bundle {
    let mut bundle = Bundle::new("agentatrium");
    bundle.blobs.clear();
    let mut entries = Vec::new();
    let overhead = media_png(0).len();
    for (a, size) in bundle.payload["artifacts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip([20 << 20, 21 << 20, total - (41 << 20)])
    {
        let bytes = media_png(size - overhead);
        assert_eq!(bytes.len(), size);
        let hash = content_sha256(&bytes);
        let key = format!("sha256/{}/{}/{}", &hash[7..9], &hash[9..11], &hash[7..]);
        a["size_bytes"] = json!(size);
        a["mime"] = json!("image/png");
        a["kind"] = json!("screenshot");
        a["filename"] = json!("media.png");
        a["sha256"] = json!(hash);
        a["storage_key"] = json!(key);
        entries.push(json!({"sha256":hash,"storage_key":key,"path":format!("artifacts/{key}"),"size_bytes":size}));
        bundle.blobs.push((format!("blob-{}", &hash[7..]), bytes));
    }
    bundle.manifest["blobs"] = json!(entries);
    bundle.manifest["artifacts"] = bundle.payload["artifacts"].clone();
    bundle.manifest["counts"]["total_bytes"] = json!(total);
    bundle.plan["counts"]["import"]["artifact_bytes"] = json!(total);
    bundle.plan["outputs"]["artifact_manifest_sha256"] = json!(content_sha256(
        format!("{:#}\n", bundle.manifest).as_bytes()
    ));
    bundle
}

async fn mapped_accounts(app: &TestApp) {
    sqlx::query(
        "INSERT INTO accounts(id,email,display_name) VALUES
         ('0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01','erik@example.test','Erik'),
         ('0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02','martina@example.test','Martina')",
    )
    .execute(&app.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn aggregate_blob_limit_before_persistence() {
    use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
    let _guard = IMPORT.lock().await;
    let Some(db) = migrated_test_db_or_skip("p803_blob_limits").await else {
        return;
    };
    let mut app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    app.state = app
        .state
        .clone()
        .with_artifact_store(ArtifactStore::new(ArtifactConfig::new(
            app.artifact_root.clone(),
            25 << 20,
        )));
    app.router = atrium_server::build_router(app.state.clone());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    mapped_accounts(&app).await;
    media_bundle((64 << 20) + 1)
        .commit(&app, session.mutation_headers(), |_, _| {})
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(count(&app, "SELECT count(*) FROM legacy_id_map").await, 0);
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
    let response = media_bundle(64 << 20)
        .commit(&app, session.mutation_headers(), |_, _| {})
        .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(
        count(&app, "SELECT sum(size_bytes)::bigint FROM artifacts").await,
        64 << 20
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn aggregate_identity_and_payload_limits_before_persistence() {
    let _guard = IMPORT.lock().await;
    let Some(db) = migrated_test_db_or_skip("p803_identity_limits").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let auth = || session.mutation_headers();
    mapped_accounts(&app).await;
    let over = Bundle::with_events("agentatrium", 10_001);
    assert!(over.payload["run_events"].as_array().unwrap().len() < 10_000);
    over.commit(&app, auth(), |_, _| {})
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    drop(over);
    let mut exact = Bundle::with_events("agentatrium", 10_000);
    let mut remaining = (8 << 20) - format!("{:#}\n", exact.payload).len();
    for event in exact.payload["run_events"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .skip(1)
    {
        let add = remaining.min(16_000);
        event["payload"] = json!(".".repeat(add));
        remaining -= add;
        if remaining == 0 {
            break;
        }
    }
    assert_eq!(format!("{:#}\n", exact.payload).len(), 8 << 20);
    exact
        .commit(&app, auth(), |_, p| {
            p["run_events"].as_array_mut().unwrap().last_mut().unwrap()["payload"] = json!("x");
        })
        .await
        .assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert_eq!(count(&app, "SELECT count(*) FROM legacy_id_map").await, 0);
    let response = exact.commit(&app, auth(), |_, _| {}).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["identities"], 10_000);
    let replay = exact.commit(&app, auth(), |_, _| {}).await;
    assert_eq!(replay.body["replayed"], true, "{}", replay.text);
    assert_eq!(
        count(&app, "SELECT count(*) FROM legacy_id_map").await,
        10_000
    );
    db.cleanup().await.unwrap();
}

async fn count(app: &TestApp, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&app.pool).await.unwrap()
}

async fn reject_foreign_links(app: &TestApp, headers: HeaderMap, agent: &Bundle, red: &Bundle) {
    agent
        .commit(app, headers.clone(), |_, p| {
            p["runs"][0]["task_id"] = red.payload["tasks"][0]["id"].clone();
        })
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    agent
        .commit(app, headers, |_, p| {
            p["memberships"][0]["project_id"] = red.payload["projects"][0]["id"].clone();
            p["memberships"][0]["legacy_project_id"] =
                red.payload["projects"][0]["legacy_id"].clone();
            p["memberships"][0]["dedupe_key"] = json!(format!(
                "agentatrium:membership:{}:acct-martina",
                red.payload["projects"][0]["legacy_id"].as_str().unwrap()
            ));
        })
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

#[tokio::test]
async fn shared_blob_rollback_and_replay_preserve_archives_and_revocations() {
    let _guard = IMPORT.lock().await;
    let Some(db) = migrated_test_db_or_skip("p803_consistency").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let auth = || session.mutation_headers();
    mapped_accounts(&app).await;
    let red = Bundle::new("redline");
    let agent = Bundle::new("agentatrium");
    let first = red.commit(&app, auth(), |_, _| {}).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    reject_foreign_links(&app, auth(), &agent, &red).await;
    reject_impossible_acl_counts(&app, auth(), &agent).await;

    // Fail on the last promotion, after a new blob and the shared screenshot.
    let mut keys: Vec<_> = agent.manifest["blobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| app.artifact_root.join(b["storage_key"].as_str().unwrap()))
        .collect();
    keys.sort();
    let [new, shared, last] = keys.as_slice() else {
        panic!("expected three AgentAtrium blobs");
    };
    let original = fs::read(shared).unwrap();
    assert!(!new.exists() && !last.exists());
    during_write(
        &app.pool,
        "legacy_import_batches",
        agent.commit(&app, auth(), |_, _| {}),
        async { fs::create_dir_all(last).unwrap() },
    )
    .await
    .assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    fs::remove_dir(last).unwrap();
    assert_eq!(fs::read(shared).unwrap(), original);
    assert!(!new.exists());
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
    assert_eq!(count(&app, "SELECT count(*) FROM projects").await, 1);
    assert_eq!(
        count(&app, "SELECT count(*) FROM project_memberships").await,
        0
    );
    assert_eq!(
        count(&app, "SELECT count(*) FROM legacy_import_batches").await,
        1
    );

    let (replay, fresh) = tokio::join!(
        red.commit(&app, auth(), |_, _| {}),
        agent.commit(&app, auth(), |_, _| {})
    );
    for (response, expected) in [(replay, true), (fresh, false)] {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["replayed"], expected);
    }
    let removed = sqlx::query("DELETE FROM project_memberships WHERE role='viewer'")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(removed.rows_affected(), 1);
    for mode in ["dry_run", "commit"] {
        agent
            .post(&app, auth(), mode, |_, _| {})
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
    }
    assert_eq!(
        count(&app, "SELECT count(*) FROM project_memberships").await,
        2
    );
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM projects p JOIN project_loops l ON p.id=l.project_id
            WHERE p.status='archived' AND l.state='stopped' AND l.stopped_at IS NOT NULL"
        )
        .await,
        3
    );
    assert_eq!(count(&app, "SELECT count(*) FROM worker_commands").await, 0);
    assert_eq!(
        count(&app, "SELECT count(*) FROM legacy_import_batches").await,
        2
    );
    assert_eq!(fs::read(shared).unwrap(), original);
    db.cleanup().await.unwrap();
}

async fn reject_impossible_acl_counts(app: &TestApp, headers: HeaderMap, agent: &Bundle) {
    let mut statuses = vec![];
    for (path, n) in [
        ("/options/user_map_entries", 1),
        ("/counts/source/memberships", 0),
        ("/counts/source/memberships", 100),
    ] {
        let response = agent
            .post(app, headers.clone(), "dry_run", |plan, _| {
                *plan.pointer_mut(path).unwrap() = json!(n);
            })
            .await;
        statuses.push(response.status);
    }
    assert_eq!(statuses, [StatusCode::UNPROCESSABLE_ENTITY; 3]);
    assert_eq!(count(app, "SELECT count(*) FROM projects").await, 1);
}
