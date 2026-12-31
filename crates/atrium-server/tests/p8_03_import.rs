//! P8-03: exercise both real staging converters through the authenticated
//! server router, real transactions and the filesystem artifact store.

mod p7_03_support;
mod support;

use atrium_contracts::migration::import::ImportReport;
use atrium_server::artifacts::storage::content_sha256;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use base64::{Engine, engine::general_purpose::STANDARD};
use p7_03_support::{
    TestApp, TestResponse, bearer_headers, create_agent_token, create_pat, login, seed_account,
    seed_project, send,
};
use serde_json::{Value, json};
use std::process::Command;
use support::db::{during_write, migrated_test_db_or_skip};

const SCRIPT: &str = r#"
import {convertInput, loadUserMapFile} from "./lib/transform.mjs";
const c=convertInput({inputPath:`fixtures/${process.argv[1]}-export.json`,userMap:loadUserMapFile("fixtures/user-map.json").userMap});
if (!c.ok) process.exit(1);
console.log(JSON.stringify([
 ["import-plan.json",c.planBytes.toString("base64")],
 ["import-payload.json",c.payloadBytes.toString("base64")],
 ["artifact-manifest.json",c.manifestBytes.toString("base64")],
 ...[...c.blobs].map(([key,b])=>["blob-"+key.split("/").at(-1),b.toString("base64")])
]));
"#;

#[derive(Clone)]
struct Bundle(Vec<(String, Vec<u8>)>);

impl Bundle {
    fn new(source: &str) -> Self {
        let out = Command::new("node")
            .args(["--input-type=module", "-e", SCRIPT, source])
            .current_dir(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../scripts/legacy-import"
            ))
            .output()
            .unwrap();
        assert!(out.status.success(), "converter failed");
        let parts: Vec<(String, String)> = serde_json::from_slice(&out.stdout).unwrap();
        Self(
            parts
                .into_iter()
                .map(|(k, v)| (k, STANDARD.decode(v).unwrap()))
                .collect(),
        )
    }
    fn hash(&self) -> String {
        content_sha256(&self.0[0].1)
    }
    fn json(&self, i: usize) -> Value {
        serde_json::from_slice(&self.0[i].1).unwrap()
    }
    fn change(&self, edit: impl FnOnce(&mut Value, &mut Value)) -> Self {
        let mut out = self.clone();
        let (mut plan, mut payload) = (self.json(0), self.json(1));
        edit(&mut plan, &mut payload);
        out.0[1].1 = format!("{payload:#}\n").into_bytes();
        plan["outputs"]["payload_sha256"] = json!(content_sha256(&out.0[1].1));
        out.0[0].1 = format!("{plan:#}\n").into_bytes();
        out
    }
    async fn post(
        &self,
        app: &TestApp,
        mut headers: HeaderMap,
        mode: &str,
        hash: Option<&str>,
    ) -> TestResponse {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("multipart/form-data; boundary=import-fixture"),
        );
        let mut body = Vec::new();
        let mut part = |name: &str, data: &[u8]| {
            body.extend(
                format!(
                    "--import-fixture\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend_from_slice(data);
            body.extend_from_slice(b"\r\n");
        };
        part("mode", mode.as_bytes());
        if let Some(h) = hash {
            part("plan_sha256", h.as_bytes());
        }
        for (k, v) in &self.0 {
            part(k, v);
        }
        body.extend_from_slice(b"--import-fixture--\r\n");
        send(
            app,
            Method::POST,
            "/api/v1/ops/imports",
            headers,
            Some(body),
        )
        .await
    }
    async fn commit(&self, app: &TestApp, headers: HeaderMap) -> TestResponse {
        self.post(app, headers, "commit", Some(&self.hash())).await
    }
}

async fn mappings(app: &TestApp) {
    sqlx::query(
        "INSERT INTO accounts(id,email,display_name) VALUES
         ('0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01','erik@example.test','Erik'),
         ('0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02','martina@example.test','Martina')",
    )
    .execute(&app.pool)
    .await
    .unwrap();
}

async fn count(app: &TestApp, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&app.pool).await.unwrap()
}

fn success(response: TestResponse, b: &Bundle, replayed: bool, mode: &str) {
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let report: ImportReport = serde_json::from_value(response.body).unwrap();
    assert_eq!(report.plan_sha256, b.hash());
    assert_eq!(report.counts, b.json(0)["counts"]["import"]);
    assert_eq!(
        report.identities,
        b.json(0)["id_map"].as_array().unwrap().len()
    );
    assert_eq!(report.mode, mode);
    assert_eq!(report.replayed, replayed);
    assert!(!response.text.contains("example.test"));
}

#[tokio::test]
async fn converter_to_postgres_and_verified_blobs() {
    let Some(db) = migrated_test_db_or_skip("p803_domain").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let (pat, _) = create_pat(&app.pool, owner, &[], &["ops:action"], false, "import").await;
    let agent = Bundle::new("agentatrium");
    let red = Bundle::new("redline");
    agent
        .post(&app, bearer_headers(&pat), "dry_run", Some(&agent.hash()))
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    mappings(&app).await;
    for b in [&agent, &red] {
        success(
            b.post(&app, session.mutation_headers(), "dry_run", None)
                .await,
            b,
            false,
            "dry_run",
        );
    }
    assert_eq!(count(&app, "SELECT count(*) FROM projects").await, 0);
    assert_eq!(
        count(&app, "SELECT count(*) FROM legacy_import_batches").await,
        0
    );
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM audit_events WHERE action='ops.legacy_import'"
        )
        .await,
        0
    );
    assert!(!app.artifact_root.exists());
    agent
        .change(|_, p| p["accounts"][0]["email"] = json!("another@example.test"))
        .commit(&app, bearer_headers(&pat))
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    for (b, auth) in [
        (&agent, session.mutation_headers()),
        (&red, bearer_headers(&pat)),
    ] {
        success(b.commit(&app, auth.clone()).await, b, false, "commit");
        success(b.commit(&app, auth.clone()).await, b, true, "commit");
        let changed = b.change(|_, p| p["projects"][0]["name"] = json!("Changed"));
        changed
            .commit(&app, auth)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        for blob in b.json(2)["blobs"].as_array().unwrap() {
            let bytes = app
                .state
                .artifact_store()
                .read_blob(blob["storage_key"].as_str().unwrap())
                .unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains("FAKE"));
            app.state
                .artifact_store()
                .verify_blob(
                    blob["storage_key"].as_str().unwrap(),
                    blob["sha256"].as_str().unwrap(),
                    blob["size_bytes"].as_u64(),
                )
                .unwrap();
        }
    }
    assert_domain(&app).await;
    let blob = &red.json(2)["blobs"][0];
    std::fs::write(
        app.artifact_root
            .join(blob["storage_key"].as_str().unwrap()),
        vec![0; usize::try_from(blob["size_bytes"].as_u64().unwrap()).unwrap()],
    )
    .unwrap();
    red.commit(&app, bearer_headers(&pat))
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    db.cleanup().await.unwrap();
}

async fn assert_domain(app: &TestApp) {
    for (sql, n) in [
        (
            "SELECT count(*) FROM projects WHERE status='archived' AND archived_at IS NOT NULL AND repository_url IS NULL AND verify_command IS NULL AND review_policy='human_approval'",
            3,
        ),
        ("SELECT count(*) FROM accounts", 3),
        ("SELECT count(*) FROM project_memberships", 3),
        (
            "SELECT count(*) FROM project_memberships m JOIN projects p ON p.id=m.project_id JOIN accounts a ON a.id=m.account_id WHERE p.slug='atrium-main' AND a.email='erik@example.test' AND m.role='manager'",
            1,
        ),
        (
            "SELECT count(*) FROM project_memberships m JOIN projects p ON p.id=m.project_id JOIN accounts a ON a.id=m.account_id WHERE p.slug='old-archive' AND a.email='martina@example.test' AND m.role='viewer'",
            1,
        ),
        (
            "SELECT count(*) FROM tasks WHERE status IN ('backlog','done','cancelled') AND queue_epoch=0",
            8,
        ),
        (
            "SELECT count(*) FROM tasks c JOIN tasks g ON g.id=c.parent_id WHERE g.title='Ship Atrium v2'",
            2,
        ),
        ("SELECT count(*) FROM task_dependencies", 1),
        (
            "SELECT count(*) FROM knowledge_documents WHERE status='proposed' AND approved_at IS NULL",
            2,
        ),
        (
            "SELECT count(*) FROM knowledge_document_history WHERE action='proposed'",
            2,
        ),
        ("SELECT count(*) FROM runs", 0),
        ("SELECT count(*) FROM worker_commands", 0),
        (
            "SELECT count(*) FROM project_loops WHERE state='stopped' AND stopped_at IS NOT NULL",
            3,
        ),
        (
            "SELECT count(*) FROM project_loops WHERE state<>'stopped'",
            0,
        ),
        ("SELECT count(*) FROM budget_limits", 0),
        (
            "SELECT count(*) FROM agent_instances WHERE status='active' AND NOT system_managed",
            0,
        ),
        (
            "SELECT count(*) FROM agent_instances a JOIN project_loops l ON a.project_id=l.project_id WHERE a.status='active' AND a.system_managed AND a.role_key='orchestrator' AND l.state='stopped'",
            3,
        ),
    ] {
        assert_eq!(count(app, sql).await, n, "{sql}");
    }
    assert_archived_evidence(app).await;
}

async fn assert_archived_evidence(app: &TestApp) {
    for (sql, n) in [
        (
            "SELECT count(*) FROM legacy_import_history WHERE record->>'cost_usd'='1.25' AND record->>'tokens'='4200'",
            1,
        ),
        (
            "SELECT count(*) FROM legacy_import_history WHERE record->>'type'='run.log'",
            1,
        ),
        (
            "SELECT count(*) FROM legacy_import_history WHERE record ? 'decisions'",
            1,
        ),
        (
            "SELECT count(*) FROM legacy_import_history WHERE record::text LIKE '%scripts/verify.mjs%' OR record::text LIKE '%atrium.git%'",
            0,
        ),
        (
            "SELECT count(*) FROM artifacts WHERE source='legacy_import'",
            10,
        ),
        (
            "SELECT count(*) FROM visual_captures WHERE status='submitted'",
            2,
        ),
        ("SELECT count(*) FROM visual_rounds WHERE kind='intake'", 2),
        (
            "SELECT count(*) FROM visual_captures c JOIN visual_rounds r ON r.id=c.round_id
             JOIN legacy_import_history t ON t.atrium_id=c.task_id
             JOIN legacy_import_history h ON h.atrium_id=c.id AND h.project_id=c.project_id
             WHERE c.created_at=(t.record->>'legacy_created_at')::timestamptz
             AND c.submitted_at=(h.record#>>'{legacy_times,submitted_at}')::timestamptz
             AND c.submitted_at IN ('2026-11-20T10:15:00Z','2026-11-21T11:30:00Z')
             AND c.submitted_at=r.created_at AND r.created_at=r.submitted_at",
            2,
        ),
        (
            "SELECT count(*) FROM visual_captures WHERE kind='screenshot' AND viewport_width=1440 AND media_width=1 AND media_height=1",
            1,
        ),
        ("SELECT count(*) FROM visual_round_artifacts", 3),
        ("SELECT count(*) FROM visual_annotations", 8),
        (
            "SELECT count(*) FROM visual_annotations WHERE time_at_ms=500 AND shape_type='pin'",
            1,
        ),
        (
            "SELECT count(*) FROM audit_events WHERE action='ops.legacy_import'",
            4,
        ),
        ("SELECT count(*) FROM legacy_import_batches", 2),
        (
            "SELECT count(*) FROM (SELECT record::text AS data FROM legacy_import_history
          UNION ALL SELECT to_jsonb(t)::text FROM tasks t
          UNION ALL SELECT to_jsonb(d)::text FROM knowledge_documents d
          UNION ALL SELECT to_jsonb(c)::text FROM visual_captures c
          UNION ALL SELECT to_jsonb(a)::text FROM visual_annotations a
          UNION ALL SELECT metadata::text FROM audit_events) x
          WHERE data LIKE '%FAKE%' OR data LIKE '%SECRET_PROMPT%' OR data LIKE '%test-leak%'",
            0,
        ),
    ] {
        assert_eq!(count(app, sql).await, n, "{sql}");
    }
}

#[tokio::test]
async fn authentication_revocation_and_tampering() {
    let Some(db) = migrated_test_db_or_skip("p803_auth").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    let owner = seed_account(&app.pool, "admin@example.test", "admin").await;
    let project = seed_project(&app.pool, "unrelated", "Unrelated", owner).await;
    seed_account(&app.pool, "member@example.test", "member").await;
    mappings(&app).await;
    let b = Bundle::new("agentatrium");
    let session = login(&app, "admin@example.test").await;
    assert_eq!(
        b.commit(&app, HeaderMap::new()).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        b.commit(&app, session.read_headers()).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        b.commit(
            &app,
            login(&app, "member@example.test").await.mutation_headers()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let (worker, _) =
        create_agent_token(&app.pool, owner, &[project], &["worker:claim"], None).await;
    assert_eq!(
        b.commit(&app, bearer_headers(&worker)).await.status,
        StatusCode::FORBIDDEN
    );
    for (scope, limited, projects) in [
        ("ops:read", false, vec![]),
        ("ops:action", true, vec![]),
        ("ops:action", false, vec![project]),
    ] {
        let (pat, _) = create_pat(&app.pool, owner, &projects, &[scope], limited, "denied").await;
        assert_eq!(
            b.commit(&app, bearer_headers(&pat)).await.status,
            StatusCode::FORBIDDEN
        );
    }
    for hash in [None, Some("sha256:incorrect")] {
        b.post(&app, session.mutation_headers(), "commit", hash)
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let mut broken = b.clone();
    broken.0[3].1[0] ^= 1;
    let mut missing = b.clone();
    missing.0.pop();
    let mut duplicate = b.clone();
    duplicate.0.push(b.0[3].clone());
    let mut swapped = b.clone();
    swapped.0.swap(1, 2);
    let mut oversized = b.clone();
    oversized.0[1].1.resize(8 * 1024 * 1024 + 1, b' ');
    assert_eq!(
        oversized
            .commit(&app, session.mutation_headers())
            .await
            .status,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let mut invalid = vec![broken, missing, duplicate, swapped];
    invalid.extend(invalid_payloads(&b));
    for bad in invalid {
        let result = bad.commit(&app, session.mutation_headers()).await;
        assert!(!result.text.contains("test-leak"));
        result.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let (pat, id) = create_pat(&app.pool, owner, &[], &["ops:admin"], false, "revoked").await;
    let response = during_write(
        &app.pool,
        "legacy_import_batches",
        b.commit(&app, bearer_headers(&pat)),
        async {
            sqlx::query("UPDATE personal_access_tokens SET revoked_at=now() WHERE id=$1")
                .bind(id)
                .execute(&app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::UNAUTHORIZED,
        "{}",
        response.text
    );
    assert_eq!(count(&app, "SELECT count(*) FROM projects").await, 1);
    assert_eq!(count(&app, "SELECT count(*) FROM legacy_id_map").await, 0);
    assert_eq!(count(&app, "SELECT count(*) FROM artifacts").await, 0);
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
    db.cleanup().await.unwrap();
}

fn invalid_payloads(b: &Bundle) -> Vec<Bundle> {
    let red = Bundle::new("redline");
    vec![
        red.change(|_, p| p["rounds"][0]["kind"] = json!("proof")),
        red.change(|_, p| {
            p["captures"][0]["media"]["artifact_id"] =
                p["captures"][1]["media"]["artifact_id"].clone();
        }),
        red.change(|_, p| {
            let id = p["captures"][0]["annotations"][0]["id"].clone();
            p["captures"][0]["annotations"][0]["x"] = json!(2);
            p["annotations"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|a| a["id"] == id)
                .unwrap()["x"] = json!(2);
        }),
        b.change(|plan, _| plan["counts"]["import"]["tasks"] = json!(500)),
        b.change(|plan, _| plan["id_map"][0]["legacy_id"] = json!("wrong")),
        b.change(|_, p| p["tasks"][0]["status"] = json!("ready")),
        b.change(|_, p| p["tasks"][0]["parent_task_id"] = p["tasks"][1]["id"].clone()),
        b.change(|_, p| p["tasks"][2]["depends_on_task_ids"] = json!([p["tasks"][0]["id"]])),
        b.change(|_, p| p["knowledge_documents"][0]["status"] = json!("active")),
        b.change(|_, p| p["run_events"][0]["payload"]["password_hash"] = json!("test-leak")),
        b.change(|_, p| p["tasks"][0]["description"] = json!("Authorization: Bearer test-leak")),
        b.change(|_, p| p["memberships"][0]["role"] = json!("owner")),
    ]
}
