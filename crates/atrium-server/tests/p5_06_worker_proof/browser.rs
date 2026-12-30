use super::*;
use std::time::Duration;

#[path = "../support/studio_browser.rs"]
mod studio_browser;

#[path = "decisions.rs"]
mod decisions;

#[cfg(target_os = "linux")]
#[path = "video.rs"]
mod video;

// Keep the button inside the annotated rectangle in each screenshot.
fn screenshot(left: usize) -> Vec<u8> {
    let mut pixels = vec![240; 320 * 200];
    for row in &mut pixels.as_chunks_mut::<320>().0[50..90] {
        row[left..left + 80].fill(48);
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 320, 200);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

async fn assert_preview(app: &TestApp, s: &Setup, artifact: &Value, expected: &[u8]) {
    assert_eq!(artifact["available"], true);
    assert_eq!(artifact["sha256"], sha256_prefixed(expected));
    let id = artifact["artifact_id"].as_str().unwrap();
    let url = format!("/api/v1/artifacts/{id}/preview");
    let descriptor = send(
        app,
        Method::GET,
        &format!("{url}/descriptor"),
        s.session.read_headers(),
        None,
    )
    .await;
    assert_eq!(descriptor.status, StatusCode::OK);
    assert_eq!(descriptor.body["artifact_id"], id);
    assert_eq!(descriptor.body["project_id"], s.project.to_string());
    assert_eq!(descriptor.body["state"], "available");
    assert_eq!(descriptor.body["mime"], "image/png");
    assert_eq!(descriptor.body["preview_url"], url);
    assert_eq!(descriptor.body["sha256"], sha256_prefixed(expected));
    let image = send(app, Method::GET, &url, s.session.read_headers(), None).await;
    assert_eq!(image.status, StatusCode::OK);
    assert_eq!(image.header("content-type"), Some("image/png"));
    assert_eq!(image.bytes, expected);
    // Capture artifact metadata can omit dimensions. Decode both actual responses.
    let mut reader = png::Decoder::new(std::io::Cursor::new(image.bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((frame.width, frame.height), (320, 200));
}

pub(super) async fn gates(app: &TestApp) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_array(
            (SELECT jsonb_agg(xmin::text ORDER BY id) FROM tasks),
            (SELECT jsonb_agg(xmin::text ORDER BY id) FROM runs),
            (SELECT jsonb_agg(xmin::text ORDER BY id) FROM budget_reservations),
            (SELECT count(*) FROM visual_confirmations),
            (SELECT count(*) FROM capture_intake_approvals),
            (SELECT count(*) FROM review_decisions),
            (SELECT count(*) FROM worker_commands WHERE kind='merge_run'),
            (SELECT count(*) FROM spend_ledger))",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn studio_proof_browser() {
    let mode = std::env::var("ATRIUM_STUDIO_BROWSER").unwrap_or_default();
    let browser = matches!(
        mode.as_str(),
        "proof" | "confirm" | "stop" | "stop-uncertain"
    );
    let Some(db) = migrated_test_db_or_skip("studio_proof_browser").await else {
        assert!(!browser, "PostgreSQL required for Studio");
        return;
    };
    let app = default_app(&db);
    let intake = screenshot(72);
    let proof = screenshot(24);
    let s = setup_with_intake(&app, "studio-proof", &intake).await;
    let metadata = proof_metadata(
        Some(&s.capture_id),
        vec![annotation_rect(0.05, 0.2, 0.3, 0.3, Some("Button moved"))],
        "Moved the button to the left",
    );
    let saved = upload_proof_round_multipart(
        &app,
        s.run_id,
        &bearer_headers(&s.worker_token),
        proof_parts(&s.claimed, &metadata, "proof.png", &proof, None, None, None),
        Some("studio-proof"),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK);
    let before = gates(&app).await;
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{}/visual-proof", s.task_id),
        s.session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    let compare = response.body;
    assert_eq!(compare["task"]["id"], s.task_id.to_string());
    assert_eq!(compare["original_capture"]["id"], s.capture_id);
    assert_eq!(compare["original_round"]["id"], s.intake_round_id);
    assert_eq!(
        compare["latest_proof_round"]["id"],
        saved.body["round"]["id"]
    );
    assert_eq!(
        compare["original_annotations"][0]["note"],
        "Move button to the left"
    );
    assert_eq!(compare["proof_annotations"][0]["note"], "Button moved");
    assert_eq!(compare["chain_valid"], true);
    assert_eq!(compare["latest_proof_confirmed"], false);
    assert_eq!(compare["proof_is_evidence_only"], true);
    assert_eq!(compare["requires_explicit_review_decision"], true);
    assert_eq!(compare["automerge_permitted"], false);
    assert_eq!(compare["proof_artifacts"][0]["width"], 320);
    assert_eq!(compare["proof_artifacts"][0]["height"], 200);
    assert_eq!(
        compare["proof_artifacts"][0]["artifact_id"],
        saved.body["artifacts"][0]["artifact_id"]
    );
    assert_preview(&app, &s, &compare["original_artifacts"][0], &intake).await;
    assert_preview(&app, &s, &compare["proof_artifacts"][0], &proof).await;
    assert_eq!(gates(&app).await, before);
    if browser {
        serve_studio(&app, &s).await;
        match mode.as_str() {
            "confirm" => {
                decisions::confirmed(&app, &s, before, &saved.body["round"]["id"]).await;
            }
            "stop" | "stop-uncertain" => decisions::stopped(&app, &s, &compare).await,
            _ => assert_eq!(gates(&app).await, before),
        }
    }
    db.cleanup().await.unwrap();
}

async fn serve_studio(app: &TestApp, s: &Setup) {
    let (listener, router, done) =
        studio_browser::bind(app.router.clone(), &s.session.cookie).await;
    println!("\nSTUDIO_PROOF_IDS={},{}", s.project, s.task_id);
    println!("STUDIO_TEST_URL=http://{}", listener.local_addr().unwrap());
    tokio::time::timeout(Duration::from_secs(180), async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async move { done.notified().await })
            .await
            .unwrap();
    })
    .await
    .expect("Studio proof browser did not complete");
}
