use super::*;

// ftyp, moov/mvhd v0, timescale 1000. No video decoder is involved.
fn movie(ms: u32) -> Vec<u8> {
    let mut bytes = mp4_bytes();
    bytes.extend_from_slice(b"\0\0\0\x24moov\0\0\0\x1cmvhd");
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&1000_u32.to_be_bytes());
    bytes.extend_from_slice(&ms.to_be_bytes());
    bytes
}

fn parts(s: &Setup, notes: Vec<Value>, files: &[(&str, &[u8])]) -> Vec<MultipartPart> {
    let mut metadata = proof_metadata(None, notes, "Timeline");
    let mut uploads = Vec::new();
    let mut descriptors = Vec::new();
    for (i, (kind, bytes)) in files.iter().enumerate() {
        let name = format!("artifact_{i}");
        let (mime, ext) = match *kind {
            "video" => ("video/mp4", "mp4"),
            "manifest" | "trace" => ("application/json", "json"),
            _ => ("image/png", "png"),
        };
        let filename = format!("proof-{i}.{ext}");
        descriptors.push(json!({"kind":kind,"part_name":name,"mime":mime,"filename":filename}));
        uploads.push(file_part(&name, Some(&filename), Some(mime), bytes));
    }
    metadata["artifacts"] = Value::Array(descriptors);
    let mut result = vec![
        text_part("metadata", &metadata.to_string()),
        text_part("command_id", &s.claimed.command.id.to_string()),
        text_part("lease_id", &s.claimed.lease_id.to_string()),
        text_part("lease_token", &s.claimed.lease_token),
    ];
    result.extend(uploads);
    result
}

async fn counts(app: &TestApp) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_array(
          (SELECT count(*) FROM visual_rounds),
          (SELECT count(*) FROM visual_proof_round_metadata),
          (SELECT count(*) FROM visual_idempotency_keys),
          (SELECT count(*) FROM artifacts),
          (SELECT count(*) FROM events WHERE run_id IS NOT NULL),
          (SELECT count(*) FROM audit_events WHERE action IN ('artifact.created','proof.round_created')))",
    ).fetch_one(&app.pool).await.unwrap()
}

fn marker(ms: u64) -> Value {
    video_annotation(ms, Some("Proof frame"))
}

fn interval(end: u64) -> Value {
    let mut note = marker(0);
    note["time"] = json!({"start_ms":4000,"end_ms":end});
    note
}

fn untimed() -> Value {
    annotation_rect(0.1, 0.1, 0.2, 0.2, Some("Round note"))
}

#[tokio::test]
async fn rejects_times_outside_the_only_proof_video_without_writes() {
    let Some(db) = migrated_test_db_or_skip("proof_timeline_reject").await else {
        return;
    };
    init_default_visual_config();
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (s, _) = setup_with_media(
        &app,
        "long-intake",
        video_metadata(320, 200, 20_000, vec![]),
        &movie(20_000),
        "intake.mp4",
        "video/mp4",
    )
    .await;
    let before = counts(&app).await;
    let gates = browser::gates(&app).await;
    let video = movie(5000);
    let shot = png_bytes(320, 200, 1);
    let submit = async |notes, files: &[(&str, &[u8])]| {
        upload_proof_round_multipart(
            &app,
            s.run_id,
            &bearer_headers(&s.worker_token),
            parts(&s, notes, files),
            Some("timeline"),
        )
        .await
    };
    let denied = upload_proof_round_multipart(
        &app,
        s.run_id,
        &s.session.mutation_headers(),
        parts(&s, vec![marker(15_000)], &[("video", &video)]),
        None,
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let clip = ("video", video.as_slice());
    for (note, files) in [
        (marker(15_000), vec![clip]),
        (marker(5001), vec![clip]),
        (interval(6000), vec![clip]),
        (marker(0), vec![("video", movie(0).as_slice())]),
        (marker(1), vec![("video", mp4_bytes().as_slice())]),
        (marker(1), vec![("screenshot", shot.as_slice())]),
        (marker(1), vec![("manifest", br#"{"ok":true}"#.as_slice())]),
        (marker(1), vec![clip, ("video", movie(6000).as_slice())]),
        (marker(1), vec![("screenshot", shot.as_slice()), clip]),
        (marker(1), vec![clip, ("contact_sheet", shot.as_slice())]),
        (marker(1), vec![clip, ("annotated_png", shot.as_slice())]),
    ] {
        let request = submit(vec![note], &files).await;
        request.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            request.text.contains("/annotations/0/time"),
            "{}",
            request.text
        );
    }
    assert_eq!(counts(&app).await, before);
    let accepted = submit(vec![interval(5000)], &[("video", &video)]).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    // A changed payload must reach the receipt lookup before the new timeline rules.
    submit(vec![marker(5001)], &[("video", &video)])
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(browser::gates(&app).await, gates);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_uses_its_own_clock_and_preserves_round_notes() {
    let Some(db) = migrated_test_db_or_skip("proof_timeline_accept").await else {
        return;
    };
    init_default_visual_config();
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (s, _) = setup_with_media(
        &app,
        "short-intake",
        video_metadata(320, 200, 5000, vec![]),
        &movie(5000),
        "intake.mp4",
        "video/mp4",
    )
    .await;
    let gates = browser::gates(&app).await;
    let video = movie(20_000);
    let headers = bearer_headers(&s.worker_token);
    let request = parts(&s, vec![marker(15_000)], &[("video", &video)]);
    let send = async || {
        upload_proof_round_multipart(
            &app,
            s.run_id,
            &headers,
            clone_parts(&request),
            Some("long"),
        )
        .await
    };
    let saved = send().await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    let before = counts(&app).await;
    let replay = send().await;
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, saved.body);
    assert_eq!(counts(&app).await, before);
    let compare = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{}/visual-proof", s.task_id),
        s.session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        compare.body["proof_annotations"][0]["time"]["at_ms"],
        15_000
    );
    assert_eq!(
        compare.body["rounds"][1]["annotations"],
        saved.body["annotations"]
    );
    for request in [
        parts(
            &s,
            vec![untimed()],
            &[("screenshot", &png_bytes(320, 200, 1))],
        ),
        parts(&s, vec![], &[("video", &video), ("video", &movie(6000))]),
        parts(
            &s,
            vec![untimed()],
            &[("video", &video), ("video", &movie(6000))],
        ),
        parts(&s, vec![], &[("video", &mp4_bytes())]),
        parts(
            &s,
            vec![untimed(), marker(20_000)],
            &[("video", &video), ("manifest", br#"{"ok":true}"#)],
        ),
    ] {
        let result = upload_proof_round_multipart(&app, s.run_id, &headers, request, None).await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    }
    assert_eq!(browser::gates(&app).await, gates);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn screenshot_intake_allows_timed_video_proof() {
    let Some(db) = migrated_test_db_or_skip("proof_timeline_screenshot").await else {
        return;
    };
    init_default_visual_config();
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let s = setup(&app, "shot-intake").await;
    let result = upload_proof_round_multipart(
        &app,
        s.run_id,
        &bearer_headers(&s.worker_token),
        parts(&s, vec![marker(5000)], &[("video", &movie(5000))]),
        None,
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    db.cleanup().await.unwrap();
}
