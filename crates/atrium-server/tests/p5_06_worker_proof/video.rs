use super::*;
use std::os::unix::fs::DirBuilderExt;
use std::process::Command;

const MIME: &str = "video/webm";
const INTAKE: (u64, &str) = (375, "Move the lime frame later");
const PROOF: (u64, &str) = (625, "Lime frame moved later");

fn video(app: &TestApp, [a, b, c, d]: [&str; 4]) -> Vec<u8> {
    // TestApp owns and cleans this temporary tree. A seekable output lets the
    // muxer finalize Duration and Cues; every frame is a seek point.
    let dir = app.artifact_root.join(new_id().to_string());
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    let path = dir.join("colors.webm");
    let graph = format!(
        "color={a}:s=320x180:r=4:d=0.25[a];color={b}:s=320x180:r=4:d=0.25[b];\
         color={c}:s=320x180:r=4:d=0.25[c];color={d}:s=320x180:r=4:d=0.25[d];\
         [a][b][c][d]concat=n=4:v=1:a=0,setpts=N/(4*TB)"
    );
    let output = Command::new("/usr/bin/ffmpeg")
        .env_clear()
        .args([
            "-nostdin", "-v", "error", "-f", "lavfi", "-i", &graph, "-c:v", "libvpx", "-g", "1",
            "-threads", "1", "-r", "4",
        ])
        .arg(&path)
        .output()
        .expect("requires /usr/bin/ffmpeg with libvpx");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let decoded = Command::new("/usr/bin/ffmpeg")
        .env_clear()
        .args(["-nostdin", "-v", "error", "-xerror", "-i"])
        .arg(&path)
        .args([
            "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(decoded.status.success());
    let frame_size = 320 * 180 * 3;
    assert_eq!(decoded.stdout.len(), 4 * frame_size);
    for (frame, color) in decoded.stdout.chunks_exact(frame_size).zip([a, b, c, d]) {
        let expected = match color {
            "red" => [255, 0, 0],
            "lime" => [0, 255, 0],
            "blue" => [0, 0, 255],
            "white" => [255; 3],
            _ => unreachable!(),
        };
        assert!(frame.iter().zip(expected).all(|(&x, y)| x.abs_diff(y) < 10));
    }
    let bytes = std::fs::read(path).unwrap();
    assert!(
        bytes.windows(4).any(|w| w == [0x1c, 0x53, 0xbb, 0x6b]),
        "missing WebM Cues"
    );
    bytes
}

async fn check_video(app: &TestApp, s: &Setup, artifact: &Value, bytes: &[u8], worker: bool) {
    let id = artifact["artifact_id"].as_str().unwrap();
    let url = format!("/api/v1/artifacts/{id}");
    let metadata = format!("{url}/metadata");
    for path in [&metadata, &url] {
        let denied = send(app, Method::GET, path, HeaderMap::new(), None).await;
        assert_eq!(denied.status, StatusCode::UNAUTHORIZED);
        assert_eq!(denied.header("cache-control"), Some("no-store"));
    }
    let response = send(app, Method::GET, &metadata, s.session.read_headers(), None).await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.header("cache-control"), Some("no-store"));
    let meta = response.body;
    assert_eq!(meta["id"], id);
    assert_eq!(meta["project_id"], json!(s.project));
    assert_eq!(meta["task_id"], json!(s.task_id));
    assert_eq!(artifact["available"], true);
    assert_eq!(artifact["kind"], "video");
    for file in [artifact, &meta] {
        assert_eq!(file["mime"], MIME);
        assert_eq!(file["size_bytes"], bytes.len());
        assert_eq!(file["sha256"], sha256_prefixed(bytes));
        assert_eq!(
            file["filename"],
            if worker { "proof.webm" } else { "capture.webm" }
        );
    }
    if worker {
        assert_eq!(meta["source"], "worker");
        assert_eq!(meta["kind"], "video");
        assert_eq!(meta["worker_id"], json!(s.worker_id));
        assert_eq!(meta["worker_command_id"], json!(s.claimed.command.id));
        assert_eq!(meta["run_id"], json!(s.run_id));
        assert_eq!(
            meta["metadata"]["media"],
            json!({"width":320,"height":180,"duration_ms":1000})
        );
        assert_eq!(artifact["width"], 320);
        assert_eq!(artifact["height"], 180);
    } else {
        assert_eq!(meta["source"], "upload");
        assert_eq!(meta["kind"], "capture_media");
        assert_eq!(meta["uploaded_by"], json!(s.owner));
        assert!(meta.get("run_id").is_none());
        assert_eq!(meta["metadata"], json!({}));
    }
    let raw = send(app, Method::GET, &url, s.session.read_headers(), None).await;
    assert_eq!(raw.status, StatusCode::OK);
    assert_eq!(raw.header("cache-control"), Some("no-store"));
    assert_eq!(raw.header("content-type"), Some(MIME));
    assert_eq!(raw.bytes, bytes);
}

#[tokio::test]
#[ignore = "requires PostgreSQL and /usr/bin/ffmpeg with libvpx"]
async fn studio_video_browser() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL required for Studio video");
    let app = default_app(&db);
    let intake = video(&app, ["red", "lime", "blue", "white"]);
    let proof = video(&app, ["white", "blue", "lime", "red"]);
    assert_ne!(sha256_prefixed(&intake), sha256_prefixed(&proof));
    let mut metadata = video_metadata(
        320,
        180,
        1000,
        vec![video_annotation(INTAKE.0, Some(INTAKE.1))],
    );
    metadata["media"]["fps"] = json!(4.0);
    metadata["media"]["frame_count"] = json!(4);
    metadata["summary"] = json!("Check the color sequence");
    let (s, uploaded) =
        setup_with_media(&app, "studio-video", metadata, &intake, "intake.webm", MIME).await;
    let mut metadata = proof_metadata(
        Some(&s.capture_id),
        vec![video_annotation(PROOF.0, Some(PROOF.1))],
        "Reversed the color sequence",
    );
    metadata["artifacts"][0] = json!({
        "kind":"video", "part_name":"artifact_0", "filename":"proof.webm",
        "mime":MIME, "sha256":sha256_prefixed(&proof), "size_bytes":proof.len()
    });
    let parts = proof_file_parts(&s.claimed, &metadata, "proof.webm", MIME, &proof);
    let before = gates(&app).await;
    let saved = upload_proof_round_multipart(
        &app,
        s.run_id,
        &bearer_headers(&s.worker_token),
        parts,
        Some("studio-video"),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(gates(&app).await, before);
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{}/visual-proof", s.task_id),
        s.session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.header("cache-control"), Some("no-store"));
    let compare = response.body;
    assert_eq!(compare["task"]["id"], json!(s.task_id));
    assert_eq!(compare["task"]["kind"], "visual_task");
    assert_eq!(compare["chain_valid"], true);
    assert_eq!(compare["latest_proof_confirmed"], false);
    assert_eq!(compare["proof_is_evidence_only"], true);
    assert_eq!(compare["requires_explicit_review_decision"], true);
    assert_eq!(compare["automerge_permitted"], false);
    let capture = &compare["original_capture"];
    assert_eq!(capture["id"], s.capture_id);
    assert_eq!(capture["kind"], "video");
    assert_eq!(capture["source"], "extension");
    assert_eq!(capture["task_id"], json!(s.task_id));
    assert_eq!(capture["round_id"], s.intake_round_id);
    let media = &capture["media"];
    assert_eq!(media, &uploaded["capture"]["media"]);
    assert_eq!(media["width"], 320);
    assert_eq!(media["height"], 180);
    assert_eq!(media["duration_ms"], 1000);
    assert_eq!(media["frame_count"], 4);
    assert_eq!(media["fps"], 4.0);
    assert_eq!(media["mime"], MIME);
    assert_eq!(media["sha256"], sha256_prefixed(&intake));
    assert_eq!(compare["original_round"], uploaded["round"]);
    assert_eq!(compare["latest_proof_round"], saved.body["round"]);
    assert_eq!(
        compare["latest_proof_round"]["previous_round_id"],
        s.intake_round_id
    );
    assert_eq!(compare["rounds"].as_array().unwrap().len(), 2);
    assert_eq!(
        compare["original_artifacts"][0]["artifact_id"],
        media["artifact_id"]
    );
    assert_eq!(compare["proof_artifacts"], saved.body["artifacts"]);
    for (index, (prefix, round_key, kind, pin, bytes)) in [
        ("original", "original_round", "intake", INTAKE, &intake),
        ("proof", "latest_proof_round", "proof", PROOF, &proof),
    ]
    .into_iter()
    .enumerate()
    {
        let round = &compare[round_key];
        let history = &compare["rounds"][index];
        let artifacts = &compare[format!("{prefix}_artifacts")];
        let notes = &compare[format!("{prefix}_annotations")];
        assert_eq!(history["id"], round["id"]);
        assert_eq!(history["artifacts"], round["artifacts"]);
        assert_eq!(round["round_number"], index + 1);
        assert_eq!(round["kind"], kind);
        assert_eq!(round["task_id"], json!(s.task_id));
        assert_eq!(round["capture_id"], s.capture_id);
        assert_eq!(round["run_id"], json!((index == 1).then_some(s.run_id)));
        assert_eq!(history["artifact_details"], *artifacts);
        assert_eq!(history["annotations"], *notes);
        assert_eq!(notes.as_array().unwrap().len(), 1);
        assert_eq!(notes[0]["time"]["at_ms"], pin.0);
        assert_eq!(notes[0]["note"], pin.1);
        assert_eq!(artifacts.as_array().unwrap().len(), 1);
        let artifact = &artifacts[0];
        assert_eq!(
            round["artifacts"],
            json!([{"kind":"video","artifact_id":artifact["artifact_id"],"sha256":artifact["sha256"]}])
        );
        check_video(&app, &s, artifact, bytes, index == 1).await;
    }
    assert_eq!(gates(&app).await, before);
    if std::env::var("ATRIUM_STUDIO_BROWSER").as_deref() == Ok("video") {
        serve_studio(&app, &s).await;
        assert_eq!(gates(&app).await, before);
    }
    db.cleanup().await.unwrap();
}
