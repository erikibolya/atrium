//! P8-03: distinguish the source timeline from required intake timestamps.
mod p7_03_support;
mod support;

use axum::http::{HeaderValue, Method, StatusCode, header};
use p7_03_support::{TestApp, login, seed_account, send};
use std::process::Command;
use support::db::migrated_test_db_or_skip;

fn request(case: &str) -> Vec<u8> {
    let result = Command::new("node")
        .args([
            "--input-type=module",
            "-e",
            r#"
            import {convertRaw, buildOutputs} from "./lib/transform.mjs";
            import {stableJson, sha256Prefixed} from "./lib/util.mjs";
            const stamp = h => `2026-10-01T${h}:00:00.000Z`;
            const session = status => ({
                id: status, project_id: "p",
                meta: {status, image_width:1, image_height:1, created_at:stamp(10), updated_at:stamp(13),
                    ...(status === "resolved" ? {submitted_at:stamp(11), resolved_at:stamp(12)} : {})},
                files:[{path:"redline/session-image/screenshot.png",mime:"image/png"}]
            });
            const {payload,plan,blobs,manifestBytes} = buildOutputs(convertRaw({
                schema:"atrium.legacy.redline.export.v1", exported_at:stamp(14),
                projects:[{id:"p",name:"Redline"}], sessions:["open","resolved"].map(session)
            }, {artifactRoot:"fixtures/artifacts"}));
            const mode = process.argv[1];
            const c = payload.captures.find(c => c.legacy_id === "resolved");
            if (mode === "previous") {
                for (const capture of payload.captures) delete capture.legacy_times;
                for (const t of payload.tasks) {
                    if (t.legacy_id === "resolved") t.legacy_updated_at = stamp(11);
                    else delete t.legacy_updated_at;
                }
                plan.warnings = plan.warnings.filter(w => w.code !== "submitted_at_inferred_from_created_at");
                plan.counts.import.warnings = plan.warnings.length;
            } else if (mode === "invalid") {
                c.legacy_times = {submitted_at:stamp(11),updated_at:stamp(13),resolved_at:stamp(10)};
            } else if (mode === "early") {
                const early = "2026-10-01T09:00:00.000Z";
                c.legacy_times = {submitted_at:early,updated_at:stamp(13),resolved_at:stamp(12)};
                payload.rounds.find(r => r.capture_id === c.id).created_at = early;
            }
            const body = stableJson(payload);
            plan.outputs.payload_sha256 = sha256Prefixed(body);
            const part = (name,data) => {
                process.stdout.write(`--times\r\nContent-Disposition: form-data; name="${name}"\r\n\r\n`);
                process.stdout.write(data);
                process.stdout.write("\r\n");
            };
            part("mode",mode === "previous" ? "dry_run" : "commit");
            part("plan_sha256",sha256Prefixed(stableJson(plan)));
            part("import-plan.json",stableJson(plan));
            part("import-payload.json",body);
            part("artifact-manifest.json",manifestBytes);
            for (const [k,v] of blobs) part("blob-"+k.split("/").at(-1),v);
            process.stdout.write("--times--\r\n");
            "#,
            case,
        ])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/legacy-import"
        ))
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result.stderr);
    result.stdout
}

#[tokio::test]
async fn intake_and_immutable_source_times_survive_replay() {
    let Some(db) = migrated_test_db_or_skip("p803_redline_times").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let owner = login(&app, "owner@example.test").await;
    for case in ["previous", "invalid", "early", "current", "replay"] {
        let mut headers = owner.mutation_headers();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("multipart/form-data; boundary=times"),
        );
        let response = send(
            &app,
            Method::POST,
            "/api/v1/ops/imports",
            headers,
            Some(request(case)),
        )
        .await;
        if matches!(case, "invalid" | "early") {
            response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        } else {
            assert_eq!(response.status, StatusCode::OK, "{case}: {}", response.text);
            assert_eq!(response.body["replayed"], case == "replay");
        }
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM visual_captures c
         JOIN visual_rounds r ON r.id=c.round_id
         JOIN projects p ON p.id=c.project_id
         JOIN tasks task ON task.id=c.task_id
         JOIN legacy_import_history h ON h.atrium_id=c.id
         JOIN legacy_import_history t ON t.atrium_id=c.task_id
         WHERE p.status='archived' AND r.kind='intake'
           AND task.status='backlog' AND task.queue_epoch=0 AND NOT EXISTS(SELECT FROM runs)
           AND c.created_at='2026-10-01 10:00Z' AND c.submitted_at=r.created_at
           AND r.created_at=r.submitted_at
           AND h.record#>>'{legacy_times,updated_at}'='2026-10-01T13:00:00.000Z'
           AND t.record->>'legacy_updated_at'='2026-10-01T13:00:00.000Z'
           AND ((h.record->>'legacy_id'='open' AND c.submitted_at=c.created_at
                 AND h.record#>'{legacy_times,submitted_at}'='null'::jsonb)
             OR (h.record->>'legacy_id'='resolved' AND c.submitted_at='2026-10-01 11:00Z'
                 AND h.record#>>'{legacy_times,submitted_at}'='2026-10-01T11:00:00.000Z'
                 AND h.record#>>'{legacy_times,resolved_at}'='2026-10-01T12:00:00.000Z'))",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(count, 2);
    db.cleanup().await.unwrap();
}
