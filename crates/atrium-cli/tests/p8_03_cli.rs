//! CLI wire and filesystem smoke tests. All network traffic is loopback-only.
#![allow(clippy::too_many_lines)]
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("p8-cli-{}", Uuid::now_v7()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn cli(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_atrium-cli"));
        cmd.current_dir(&self.0)
            .env("ATRIUM_SERVER_URL", "http://127.0.0.1:0")
            .env_remove("ATRIUM_TOKEN_FILE")
            .env_remove("ATRIUM_TOKEN")
            .env("HTTP_PROXY", "http://127.0.0.1:1")
            .env("NO_PROXY", "")
            .arg("--json")
            .args(args);
        cmd
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sha(data: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(data))
}

fn result(out: &Output, success: bool) {
    assert_eq!(
        out.status.success(),
        success,
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for data in [&out.stdout, &out.stderr] {
        assert!(!String::from_utf8_lossy(data).contains("fixture-canary"));
    }
}

fn exchange(
    cmd: Command,
    responses: Vec<(u16, Vec<u8>)>,
    success: bool,
) -> (Output, Vec<(String, Vec<u8>)>) {
    exchange_with(cmd, responses, success, |_| {})
}

fn exchange_with(
    mut cmd: Command,
    responses: Vec<(u16, Vec<u8>)>,
    success: bool,
    before_reply: impl Fn(usize) + Send + 'static,
) -> (Output, Vec<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for (status, data) in responses {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(&socket);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut headers).unwrap() > 0);
            }
            assert!(
                headers
                    .to_ascii_lowercase()
                    .contains("authorization: bearer fixture-canary")
            );
            let len = headers
                .to_ascii_lowercase()
                .lines()
                .find_map(|line| {
                    line.strip_prefix("content-length: ")
                        .map(|s| s.parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            requests.push((headers, body));
            before_reply(requests.len());
            write!(socket,"HTTP/1.1 {status} fixture\r\nConnection: close\r\nLocation: http://{address}/redirect\r\nContent-Length: {}\r\n\r\n",data.len()).unwrap();
            socket.write_all(&data).unwrap();
        }
        requests
    });
    let out = cmd
        .env("ATRIUM_TOKEN", "fixture-canary")
        .arg("--server")
        .arg(format!("http://{address}"))
        .output()
        .unwrap();
    // Wake a blocked accept if the CLI returned before an expected request.
    drop(std::net::TcpStream::connect(address));
    result(&out, success);
    (out, server.join().unwrap())
}

#[test]
fn canonical_bundle_requires_approval_and_posts_exact_bytes() {
    let tmp = Scratch::new();
    let bundle = tmp.0.join("bundle");
    let converter = Command::new("node")
        .current_dir("../../scripts/legacy-import")
        .args([
            "cli.mjs",
            "write",
            "--input",
            "fixtures/redline-export.json",
            "--out",
        ])
        .arg(&bundle)
        .output()
        .unwrap();
    result(&converter, true);
    let plan_bytes = fs::read(bundle.join("import-plan.json")).unwrap();
    let digest = sha(&plan_bytes);
    let plan: Value = serde_json::from_slice(&plan_bytes).unwrap();
    let manifest: Value =
        serde_json::from_slice(&fs::read(bundle.join("artifact-manifest.json")).unwrap()).unwrap();
    let blobs = manifest["blobs"].as_array().unwrap();
    assert_ne!(blobs.len(), 0, "missing media in Redline fixture");
    let cli = || tmp.cli(&["migrate", "import", "--bundle", "bundle"]);
    for flags in [
        vec!["--commit"],
        vec!["--commit", "--plan-sha256", "bad"],
        vec!["--dry-run", "--commit", "--plan-sha256", &digest],
    ] {
        assert_eq!(cli().args(flags).output().unwrap().status.code(), Some(2));
    }
    let mismatch = cli()
        .args(["--commit", "--plan-sha256", &sha(b"wrong")])
        .output()
        .unwrap();
    assert_eq!(mismatch.status.code(), Some(3));
    for mode in ["dry_run", "commit"] {
        let mut cmd = cli();
        if mode == "commit" {
            cmd.args(["--commit", "--plan-sha256", &digest]);
        }
        let report = json!({"mode":mode,"plan_sha256":digest,"source_system":"redline",
            "counts":plan["counts"]["import"],"replayed":false,"identities":plan["id_map"].as_array().unwrap().len(),"notices":["fixture-canary"]});
        let (out, requests) = exchange(cmd, vec![(200, report.to_string().into_bytes())], true);
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap()["mode"],
            mode
        );
        let (headers, body) = &requests[0];
        assert!(headers.starts_with("POST /api/v1/ops/imports HTTP/"));
        let boundary = headers
            .lines()
            .find_map(|l| l.split_once("boundary=").map(|p| p.1))
            .unwrap();
        let mut expected = Vec::new();
        let mut part = |name: &str, mime: &str, data: &[u8]| {
            write!(expected,"--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").unwrap();
            expected.extend(data);
            expected.extend(b"\r\n");
        };
        part("mode", "text/plain", mode.as_bytes());
        part("plan_sha256", "text/plain", digest.as_bytes());
        for name in [
            "import-plan.json",
            "import-payload.json",
            "artifact-manifest.json",
        ] {
            part(
                name,
                "application/json",
                &fs::read(bundle.join(name)).unwrap(),
            );
        }
        for blob in blobs {
            let data = fs::read(bundle.join(blob["path"].as_str().unwrap())).unwrap();
            part(
                &format!("blob-{}", &sha(&data)[7..]),
                "application/octet-stream",
                &data,
            );
        }
        write!(expected, "--{boundary}--\r\n").unwrap();
        assert_eq!(body, &expected);
    }
    let wrong = json!({"mode":"dry_run","plan_sha256":digest,"source_system":"redline",
        "counts":plan["counts"]["import"],"replayed":false,"identities":0,"notices":[]});
    exchange(cli(), vec![(200, wrong.to_string().into_bytes())], false);
    let blob = bundle.join(blobs[0]["path"].as_str().unwrap());
    let mut bytes = fs::read(&blob).unwrap();
    bytes[0] ^= 1;
    fs::write(&blob, &bytes).unwrap();
    assert_eq!(
        cli()
            .env("ATRIUM_TOKEN", "fixture-canary")
            .output()
            .unwrap()
            .status
            .code(),
        Some(6)
    );
    bytes[0] ^= 1;
    fs::write(&blob, bytes).unwrap();
    #[cfg(unix)]
    {
        let target = tmp.0.join("external");
        fs::rename(&blob, &target).unwrap();
        std::os::unix::fs::symlink(&target, &blob).unwrap();
        assert_eq!(cli().output().unwrap().status.code(), Some(6));
        fs::remove_file(&blob).unwrap();
        fs::rename(target, &blob).unwrap();
    }
    fs::write(bundle.join("import-payload.json"), b"fixture-canary").unwrap();
    let output = cli().output().unwrap();
    result(&output, false);
    assert_eq!(output.status.code(), Some(6));
}

#[test]
fn rejects_unsafe_transport_and_inline_tokens() {
    let tmp = Scratch::new();
    let project = Uuid::now_v7().to_string();
    let command = || tmp.cli(&["export", "project", &project, "--output", "out"]);
    for url in [
        "http://192.0.2.1:0",
        "https://fixture-canary@127.0.0.1:0",
        "https://127.0.0.1:0/?token=fixture-canary",
    ] {
        let out = command()
            .env("ATRIUM_TOKEN", "fixture-canary")
            .args(["--server", url])
            .output()
            .unwrap();
        result(&out, false);
        assert_eq!(out.status.code(), Some(3));
    }
    let out = command()
        .args(["--token", "fixture-canary"])
        .output()
        .unwrap();
    result(&out, false);
    assert_eq!(out.status.code(), Some(2));
}

const PNG: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x04\0\0\0\xb5\x1c\x0c\x02\
    \0\0\0\x0bIDAT\x78\xda\x63\xfc\xff\x1f\0\x03\x03\x02\0\xef\xa2\xa7\x5b\0\0\0\0IEND\xaeB`\x82";

fn offline(tmp: &Scratch, export: &Value) -> Output {
    let dir = tmp.0.join("offline");
    fs::create_dir_all(dir.join("artifacts")).unwrap();
    for (path, data) in export["files"].as_object().unwrap() {
        fs::write(dir.join(path), data.as_str().unwrap()).unwrap();
    }
    save_manifest(&dir, &export["manifest"]);
    tmp.cli(&["export", "verify", "--dir", "offline"])
        .output()
        .unwrap()
}

#[test]
fn offline_rejects_rehashed_png_with_bad_chunk_crc() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let artifact = Uuid::now_v7().to_string();
    fs::create_dir_all(tmp.0.join("offline/artifacts")).unwrap();
    for offset in [None, Some(32), Some(55), Some(67)] {
        let mut bytes = PNG.to_vec();
        if let Some(i) = offset {
            bytes[i] ^= 1;
        }
        fs::write(tmp.0.join("offline/artifacts").join(&artifact), &bytes).unwrap();
        result(
            &offline(&tmp, &snapshot(&id, Some((&artifact, &bytes)))),
            offset.is_none(),
        );
    }
}

fn media_snapshot(id: &str, artifacts: &[String]) -> Value {
    let mut export = snapshot(id, None);
    let mut tables = std::collections::BTreeMap::<String, String>::new();
    for artifact in artifacts {
        let one = snapshot(id, Some((artifact, PNG)));
        for (path, rows) in one["files"].as_object().unwrap() {
            if path != "projects.jsonl" && rows != "" {
                tables
                    .entry(path.clone())
                    .or_default()
                    .push_str(rows.as_str().unwrap());
            }
        }
        export["manifest"]["artifacts"]
            .as_array_mut()
            .unwrap()
            .push(one["manifest"]["artifacts"][0].clone());
    }
    for (path, rows) in tables {
        table(&mut export, path.strip_suffix(".jsonl").unwrap(), &rows);
    }
    export["manifest"]["counts"]["artifacts"] = json!(artifacts.len());
    export
}

#[test]
fn export_checks_aggregate_media_before_download() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let ids: Vec<_> = (0..21).map(|_| Uuid::now_v7().to_string()).collect();
    let mut export = media_snapshot(&id, &ids);
    for i in 0..21 {
        let size = if i == 20 { 12 } else { 25 };
        export["manifest"]["artifacts"][i]["size_bytes"] = json!(size << 20);
    }
    let cmd = || tmp.cli(&["export", "project", &id, "--output", "out"]);
    // At exactly 512 MiB the CLI proceeds to the first real HTTP download.
    let (out, requests) = exchange(
        cmd(),
        vec![(200, export.to_string().into_bytes()), (404, vec![])],
        false,
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(requests[1].0.contains("/artifacts/"));
    export["manifest"]["artifacts"][20]["size_bytes"] = json!((12 << 20) + 1);
    let (out, _) = exchange(cmd(), vec![(200, export.to_string().into_bytes())], false);
    assert_eq!(out.status.code(), Some(6));
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 0);
}

#[test]
fn offline_counts_files_even_when_all_hashes_match() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let dir = tmp.0.join("offline/artifacts");
    fs::create_dir_all(&dir).unwrap();
    let mut artifacts = Vec::new();
    for i in 1..=1025 {
        let artifact = Uuid::now_v7().to_string();
        fs::write(dir.join(&artifact), PNG).unwrap();
        artifacts.push(artifact);
        if i >= 1024 {
            result(&offline(&tmp, &media_snapshot(&id, &artifacts)), i == 1024);
        }
    }
}

#[test]
fn offline_jsonl_limits_include_project_and_newlines() {
    use std::fmt::Write as _;
    let tmp = Scratch::new();
    let id = Uuid::now_v7();
    let mut export = snapshot(&id.to_string(), None);
    let mut rows = String::new();
    for i in 1..=100_000 {
        writeln!(
            rows,
            r#"{{"id":"{}","project_id":"{id}","key":"r{i}","name":"R","status":"active","system":false}}"#,
            Uuid::from_u128(i)
        )
        .unwrap();
        if i >= 99_999 {
            table(&mut export, "roles", &rows);
            result(&offline(&tmp, &export), i == 99_999);
        }
    }
    rows.clear();
    let project = export["files"]["projects.jsonl"].as_str().unwrap().len();
    for i in 1..=64 {
        let start = rows.len();
        write!(
            rows,
            r#"{{"id":"{}","project_id":"{id}","key":"r{i}","name":"R","status":"active","system":false}}"#,
            Uuid::from_u128(i)
        )
        .unwrap();
        let end = if i == 64 {
            (16 << 20) - project - 1
        } else {
            start + 262_144
        };
        rows.extend(std::iter::repeat_n(' ', end - rows.len()));
        rows.push('\n');
    }
    table(&mut export, "roles", &rows);
    result(&offline(&tmp, &export), true);
    rows.insert(rows.len() - 1, ' ');
    table(&mut export, "roles", &rows);
    result(&offline(&tmp, &export), false);
    rows.truncate(262_145);
    rows.insert(0, ' ');
    table(&mut export, "roles", &rows);
    result(&offline(&tmp, &export), false);
}

#[test]
fn import_limits_apply_before_network() {
    let tmp = Scratch::new();
    let dir = tmp.0.join("bundle");
    fs::create_dir_all(dir.join("artifacts")).unwrap();
    let env = json!({"source_system":"redline","source_schema":"v1","source_exported_at":"2026-01-01T00:00:00.000Z"});
    let mut payload = env.clone();
    payload["schema"] = json!("atrium.legacy-import.payload.v1");
    let mut plan = env.clone();
    plan["schema"] = json!("atrium.legacy-import.plan.v1");
    plan["deterministic"] = json!(true);
    let mut manifest = env;
    manifest["schema"] = json!("atrium.legacy-import.artifact-manifest.v1");
    manifest["blobs"] = json!([]);
    let mut total = 0;
    let mut failures = Vec::new();
    for (json_size, media, identities, allowed) in [
        (256, 0, 10_000, true),
        (256, 0, 10_001, false),
        (8 << 20, 0, 1, true),
        ((8 << 20) + 1, 0, 1, false),
        (256, 64 << 20, 2, true),
        (256, 1, 2, false),
    ] {
        plan["id_map"] = json!(
            (0..identities)
                .map(|i| json!({"atrium_id":Uuid::from_u128(i+1)}))
                .collect::<Vec<_>>()
        );
        if media != 0 {
            let bytes = vec![0u8; media];
            let hash = sha(&bytes);
            let key = format!("sha256/{}/{}/{}", &hash[7..9], &hash[9..11], &hash[7..]);
            let path = format!("artifacts/{key}");
            fs::create_dir_all(dir.join(&path).parent().unwrap()).unwrap();
            fs::write(dir.join(&path), bytes).unwrap();
            manifest["blobs"]
                .as_array_mut()
                .unwrap()
                .push(json!({"path":path,"storage_key":key,"sha256":hash,"size_bytes":media}));
            total += media;
        }
        let n = manifest["blobs"].as_array().unwrap().len();
        manifest["counts"] = json!({"blobs":n,"total_bytes":total});
        plan["counts"] = json!({"import":{"artifact_bytes":total,"artifact_blobs":n}});
        let mut data = payload.to_string().into_bytes();
        data.resize(json_size, b' ');
        let meta = manifest.to_string();
        plan["outputs"] = json!({"plan_file":"import-plan.json","payload_file":"import-payload.json",
          "artifact_manifest_file":"artifact-manifest.json","payload_sha256":sha(&data),"artifact_manifest_sha256":sha(meta.as_bytes())});
        fs::write(dir.join("import-payload.json"), data).unwrap();
        fs::write(dir.join("artifact-manifest.json"), meta).unwrap();
        fs::write(dir.join("import-plan.json"), plan.to_string()).unwrap();
        let out = tmp
            .cli(&["migrate", "import", "--bundle", "bundle"])
            .output()
            .unwrap();
        // Credentials are requested only after local bundle validation.
        if out.status.code() != Some(if allowed { 3 } else { 6 })
            || (allowed && !String::from_utf8_lossy(&out.stderr).contains("bearer token required"))
        {
            failures.push((
                json_size,
                total,
                identities,
                String::from_utf8_lossy(&out.stderr).into_owned(),
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

fn table(export: &mut Value, key: &str, rows: &str) {
    let path = format!("{key}.jsonl");
    export["files"][&path] = json!(rows);
    export["manifest"]["counts"][key] = json!(rows.lines().count());
    let files = export["manifest"]["files"].as_array_mut().unwrap();
    files.retain(|f| f["path"] != path);
    files.push(json!({"path":path,"size_bytes":rows.len(),"sha256":sha(rows.as_bytes())}));
}

const AT: &str = "2026-01-01T00:00:00+00:00";

fn task_row(project: &str, task: Uuid) -> Value {
    json!({"id":task,"project_id":project,"parent_id":null,"title":"Example","description":"",
        "kind":"implementation","status":"backlog","priority":0,"role_key":null,
        "acceptance_criteria":null,"attempts_used":0,"revision":1,"created_by":Uuid::now_v7(),
        "created_at":AT,"updated_at":AT})
}

fn artifact_row(project: &str, artifact: &str, mime: &str) -> Value {
    json!({"project_id":project,"artifact_id":artifact,"declared_media_type":mime,
        "task_id":null,"run_id":null,"created_at":AT})
}

#[test]
fn historic_artifact_references_resolve_to_one_archived_run_and_task() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let task = Uuid::now_v7();
    let other = Uuid::now_v7();
    let run = Uuid::now_v7();
    let live = Uuid::now_v7();
    let mut base = snapshot(&id, None);
    table(
        &mut base,
        "tasks",
        &format!("{}\n{}\n", task_row(&id, task), task_row(&id, other)),
    );
    let history = json!({"id":run,"project_id":id,"task_id":task,"status":"succeeded","attempt":"1",
        "started_at":AT,"ended_at":AT,"cost_usd":"1.25","tokens":"123","verify_exit_code":"0"});
    let active = json!({"id":live,"project_id":id,"task_id":task,"attempt_number":1,"status":"running",
        "failure_class":null,"failure_reason":null,"verify_exit_code":null,"tokens_in":0,"tokens_out":0,
        "cost_usd":"0","started_at":AT,"finished_at":null,"created_at":AT});
    table(&mut base, "legacy_runs", &format!("{history}\n"));
    table(&mut base, "runs", &format!("{active}\n"));
    let mut artifact = artifact_row(&id, &Uuid::now_v7().to_string(), "other");
    artifact["task_id"] = json!(task);
    let with_reference = |row: &Value| {
        let mut copy = base.clone();
        table(&mut copy, "artifact_refs", &format!("{row}\n"));
        copy
    };
    // Both earlier v1 exports and native artifacts omit this history-only field.
    result(&offline(&tmp, &with_reference(&artifact)), true);
    artifact["legacy_run_id"] = json!(run);
    let export = with_reference(&artifact);
    result(&offline(&tmp, &export), true);
    let (out, _) = exchange(
        tmp.cli(&["export", "project", &id, "--output", "out"]),
        vec![(200, export.to_string().into_bytes())],
        true,
    );
    result(&out, true);
    for (field, value) in [
        ("task_id", json!(other)),
        ("task_id", Value::Null),
        ("legacy_run_id", json!(live)),
        ("legacy_run_id", json!(Uuid::now_v7())),
        ("legacy_run_id", Value::Null),
        ("legacy_run_id", json!({"ref": run})),
        ("run_id", json!(live)),
    ] {
        let mut row = artifact.clone();
        row[field] = value;
        let bad = with_reference(&row);
        assert_eq!(offline(&tmp, &bad).status.code(), Some(6), "{field}");
    }
}

fn snapshot(id: &str, media: Option<(&str, &[u8])>) -> Value {
    let mut export = json!({"manifest":{"schema_version":1,"project_id":id,"project_name":"Fixture",
        "generated_at":"2026-01-01T00:00:00.000Z","atrium_version":"1.0.0","exclusions":[
            "Only listed projections included; credentials, audit, settings, event payloads, logs, URLs, citations and style omitted. Suspect text fields redacted.",
            "Only listed artifacts have verified bytes. Derived previews, traces, video, text, documents, active content, unsupported images and unlinked uploads are excluded. Review visible pixels before sharing."
        ],
        "counts":{"artifacts":0},"files":[],"artifacts":[]},"files":{}});
    for key in "project_memberships roles tasks task_dependencies runs events legacy_runs \
        legacy_run_events budget_limits spend_ledger knowledge_documents artifact_refs \
        visual_captures visual_rounds visual_annotations visual_round_artifacts"
        .split_whitespace()
    {
        table(&mut export, key, "");
    }
    let mut row = |key: &str, value: Value| table(&mut export, key, &format!("{value}\n"));
    row(
        "projects",
        json!({"id":id,"name":"Fixture","description":"","status":"active","created_by":Uuid::now_v7(),
            "created_at":AT,"updated_at":AT,"archived_at":null}),
    );
    if let Some((artifact, raw)) = media {
        let capture = Uuid::now_v7();
        let round = Uuid::now_v7();
        row("artifact_refs", artifact_row(id, artifact, "image/png"));
        row(
            "visual_captures",
            json!({"project_id":id,"id":capture,"round_id":round,"media_artifact_id":artifact,
                "kind":"screenshot","source":"desktop","media_width":1,"media_height":1,
                "task_id":null,"run_id":null,"duration_ms":null,"summary":"","submitted_at":AT}),
        );
        row(
            "visual_rounds",
            json!({"project_id":id,"id":round,"capture_id":capture,"task_id":null,"run_id":null,
                "kind":"intake","round_number":1,"summary":"","submitted_at":AT}),
        );
        row(
            "visual_round_artifacts",
            json!({"round_id":round,"ordinal":0,"kind":"screenshot","artifact_id":artifact}),
        );
        export["manifest"]["counts"]["artifacts"] = json!(1);
        export["manifest"]["artifacts"] = json!([{"artifact_id":artifact,"mime":"image/png",
            "kind":"capture_media","size_bytes":raw.len(),"sha256":sha(raw)}]);
    }
    export
}

fn save_manifest(dir: &std::path::Path, value: &Value) {
    let bytes = value.to_string();
    fs::write(dir.join("manifest.json"), &bytes).unwrap();
    fs::write(
        dir.join("manifest.sha256"),
        format!("{}\n", sha(bytes.as_bytes())),
    )
    .unwrap();
}

#[test]
fn rejects_rehashed_invalid_snapshots_online_and_offline() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let cmd = || tmp.cli(&["export", "project", &id, "--output", "out"]);
    let dir = tmp.0.join("offline");
    fs::create_dir_all(dir.join("artifacts")).unwrap();
    let base = snapshot(&id, None);
    let mut cases = vec![];
    for (field, value) in [
        ("schema_version", json!(2)),
        ("atrium_version", json!(" ")),
        ("generated_at", json!("yesterday")),
        ("project_name", json!("Other")),
        ("project_id", json!(Uuid::now_v7())),
    ] {
        let mut bad = base.clone();
        bad["manifest"][field] = value;
        cases.push((field, bad));
    }
    let task = Uuid::now_v7();
    let row = format!("{}\n", task_row(&id, task));
    for (label, rows) in [
        (
            "foreign project",
            row.replace(&id, &Uuid::now_v7().to_string()),
        ),
        ("duplicate task", row.repeat(2)),
        ("duplicate key", row.replace('{', "{\"id\":null,")),
        ("secret", row.replace("Example", "Bearer fixture-canary")),
        (
            "excluded field",
            row.replace('{', "{\"password_hash\":\"fixture-canary\","),
        ),
    ] {
        let mut bad = base.clone();
        table(&mut bad, "tasks", &rows);
        cases.push((label, bad));
    }
    let mut missing = base.clone();
    missing["files"]
        .as_object_mut()
        .unwrap()
        .remove("roles.jsonl");
    missing["manifest"]["counts"]
        .as_object_mut()
        .unwrap()
        .remove("roles");
    missing["manifest"]["files"]
        .as_array_mut()
        .unwrap()
        .retain(|v| v["path"] != "roles.jsonl");
    cases.push(("missing collection", missing));
    let mut extra = base.clone();
    table(&mut extra, "con", "");
    cases.push(("reserved name", extra));
    let mut accepted = vec![];
    for (label, bad) in cases {
        for (name, data) in bad["files"].as_object().unwrap() {
            fs::write(dir.join(name), data.as_str().unwrap()).unwrap();
        }
        save_manifest(&dir, &bad["manifest"]);
        let out = tmp
            .cli(&["export", "verify", "--dir", "offline"])
            .output()
            .unwrap();
        if out.status.success() {
            accepted.push(label);
        }
        for name in bad["files"].as_object().unwrap().keys() {
            fs::remove_file(dir.join(name)).unwrap();
        }
    }
    assert!(accepted.is_empty(), "{accepted:?}");
    let mut invalid = base.clone();
    table(&mut invalid, "tasks", &row.repeat(2));
    let duplicate = base
        .to_string()
        .replace("\"files\":{", "\"files\":{\"roles.jsonl\":\"x\",");
    for bytes in [invalid.to_string(), duplicate] {
        exchange(cmd(), vec![(200, bytes.into_bytes())], false);
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    }
    exchange(cmd(), vec![(200, base.to_string().into_bytes())], true);
}

#[test]
fn metadata_only_still_requires_reciprocal_visual_links() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let artifact = Uuid::now_v7().to_string();
    let mut base = snapshot(&id, Some((&artifact, PNG)));
    base["manifest"]["counts"]["artifacts"] = json!(0);
    base["manifest"]["artifacts"] = json!([]);
    let dir = tmp.0.join("offline");
    fs::create_dir_all(dir.join("artifacts")).unwrap();
    let verify = |export: &Value| {
        for (path, data) in export["files"].as_object().unwrap() {
            fs::write(dir.join(path), data.as_str().unwrap()).unwrap();
        }
        save_manifest(&dir, &export["manifest"]);
        tmp.cli(&["export", "verify", "--dir", "offline"])
            .output()
            .unwrap()
    };
    result(&verify(&base), true);
    let mut accepted = vec![];
    for (name, field) in [
        ("visual_captures", "round_id"),
        ("visual_captures", "media_artifact_id"),
        ("visual_round_artifacts", "artifact_id"),
        ("visual_rounds", "task_id"),
    ] {
        let mut bad = base.clone();
        let task = Uuid::now_v7();
        let mut row: Value =
            serde_json::from_str(bad["files"][format!("{name}.jsonl")].as_str().unwrap()).unwrap();
        row[field] = json!(task);
        table(&mut bad, name, &format!("{row}\n"));
        let task = task_row(&id, task);
        table(&mut bad, "tasks", &format!("{task}\n"));
        if verify(&bad).status.success() {
            accepted.push(field);
        }
    }
    assert!(accepted.is_empty(), "{accepted:?}");
}

fn annotated_snapshot(id: &str) -> Value {
    let mut export = media_snapshot(
        id,
        &[Uuid::now_v7().to_string(), Uuid::now_v7().to_string()],
    );
    export["manifest"]["counts"]["artifacts"] = json!(0);
    export["manifest"]["artifacts"] = json!([]);
    let annotation = Uuid::now_v7();
    let mut rows = String::new();
    for line in export["files"]["visual_captures.jsonl"]
        .as_str()
        .unwrap()
        .lines()
    {
        let capture: Value = serde_json::from_str(line).unwrap();
        let row = json!({"id":annotation,"capture_id":capture["id"],"round_id":capture["round_id"],
            "ordinal":0,"shape_type":"pin","geometry":{"type":"pin","x":0.5,"y":0.5,"number":1},
            "time_at_ms":null,"time_start_ms":null,"time_end_ms":null,"note":null,"created_at":AT});
        rows.push_str(&row.to_string());
        rows.push('\n');
    }
    table(&mut export, "visual_annotations", &rows);
    export
}

#[test]
fn rejects_rehashed_incomplete_projections() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let mut base = annotated_snapshot(&id);
    table(
        &mut base,
        "tasks",
        &format!("{}\n", task_row(&id, Uuid::now_v7())),
    );
    result(&offline(&tmp, &base), true);
    let mut accepted = vec![];
    for (name, field) in [
        ("projects", "archived_at"),
        ("tasks", "title"),
        ("tasks", "parent_id"),
        ("artifact_refs", "created_at"),
        ("visual_captures", "duration_ms"),
        ("visual_rounds", "summary"),
        ("visual_annotations", "note"),
        ("visual_annotations", "geometry"),
        ("visual_round_artifacts", "kind"),
    ] {
        let mut bad = base.clone();
        let (first, rest) = base["files"][format!("{name}.jsonl")]
            .as_str()
            .unwrap()
            .split_once('\n')
            .unwrap();
        let mut row: Value = serde_json::from_str(first).unwrap();
        assert!(row.as_object_mut().unwrap().remove(field).is_some());
        table(&mut bad, name, &format!("{row}\n{rest}"));
        if offline(&tmp, &bad).status.code() != Some(6) {
            accepted.push((name, field));
        }
    }
    assert!(accepted.is_empty(), "Chybějící sloupce: {accepted:?}");
}

#[test]
fn rejects_rehashed_annotation_conflicts() {
    let tmp = Scratch::new();
    let base = annotated_snapshot(&Uuid::now_v7().to_string());
    let rows = base["files"]["visual_annotations.jsonl"].as_str().unwrap();
    let first: Value = serde_json::from_str(rows.lines().next().unwrap()).unwrap();
    let mut next = first.clone();
    next["id"] = json!(Uuid::now_v7());
    next["ordinal"] = json!(1);
    next["geometry"]["number"] = json!(2);
    let with_annotation = |row: &Value| {
        let mut export = base.clone();
        table(&mut export, "visual_annotations", &format!("{rows}{row}\n"));
        export
    };
    result(&offline(&tmp, &with_annotation(&next)), true);
    let mut accepted = vec![];
    for (field, value) in [
        ("id", first["id"].clone()),
        ("ordinal", json!(0)),
        ("ordinal", json!(2_147_483_648_u64)),
        ("ordinal", Value::Null),
        ("shape_type", json!("ellipse")),
    ] {
        let mut row = next.clone();
        row[field] = value.clone();
        if offline(&tmp, &with_annotation(&row)).status.code() != Some(6) {
            accepted.push((field, value));
        }
    }
    assert!(accepted.is_empty(), "Přijaté konflikty: {accepted:?}");
}

#[test]
fn annotation_ids_are_local_to_each_capture() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let export = annotated_snapshot(&id);
    let (out, _) = exchange(
        tmp.cli(&["export", "project", &id, "--output", "out"]),
        vec![(200, export.to_string().into_bytes())],
        true,
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["metadata_only_artifacts"], 2);
}

#[test]
fn offline_media_must_match_project_capture_and_filters() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let artifact = Uuid::now_v7().to_string();
    let dir = tmp.0.join("offline");
    fs::create_dir_all(dir.join("artifacts")).unwrap();
    fs::write(dir.join("artifacts").join(&artifact), PNG).unwrap();
    let base = snapshot(&id, Some((&artifact, PNG)));
    let mut accepted = vec![];
    for (name, field, value) in [
        ("artifact_refs", "artifact_id", json!(Uuid::now_v7())),
        ("visual_captures", "media_width", json!(2)),
        ("visual_captures", "source", json!("agent_proof")),
        ("visual_rounds", "capture_id", json!(Uuid::now_v7())),
        ("visual_round_artifacts", "kind", json!("trace")),
    ] {
        let mut bad = base.clone();
        let mut row: Value =
            serde_json::from_str(bad["files"][format!("{name}.jsonl")].as_str().unwrap()).unwrap();
        row[field] = value;
        table(&mut bad, name, &format!("{row}\n"));
        for (path, data) in bad["files"].as_object().unwrap() {
            fs::write(dir.join(path), data.as_str().unwrap()).unwrap();
        }
        save_manifest(&dir, &bad["manifest"]);
        let out = tmp
            .cli(&["export", "verify", "--dir", "offline"])
            .output()
            .unwrap();
        if out.status.success() {
            accepted.push(field);
        }
    }
    assert!(accepted.is_empty(), "{accepted:?}");
}

#[test]
fn rejects_non_png_even_with_matching_hash() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let artifact = Uuid::now_v7().to_string();
    let data = b"<html>fixture-canary</html>";
    let export = snapshot(&id, Some((&artifact, data)));
    exchange(
        tmp.cli(&["export", "project", &id, "--output", "out"]),
        vec![(200, export.to_string().into_bytes()), (200, data.to_vec())],
        false,
    );
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 0);
}

#[test]
fn never_publishes_a_different_rehashed_manifest() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let artifact = Uuid::now_v7().to_string();
    let mut export = snapshot(&id, Some((&artifact, PNG)));
    let dir = tmp.0.clone();
    let bytes = export.to_string().into_bytes();
    export["manifest"]["atrium_version"] = json!("2.0.0");
    exchange_with(
        tmp.cli(&["export", "project", &id, "--output", "out"]),
        vec![(200, bytes), (200, PNG.to_vec())],
        false,
        move |request| {
            if request == 2 {
                let stage = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
                save_manifest(&stage, &export["manifest"]);
            }
        },
    );
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 0);
}

#[test]
fn legacy_media_without_link_and_metadata_only_references_are_valid() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let artifact = Uuid::now_v7().to_string();
    let mut export = snapshot(&id, Some((&artifact, PNG)));
    export["manifest"]["artifacts"][0]["kind"] = json!("screenshot");
    table(&mut export, "visual_round_artifacts", "");
    let extra = artifact_row(&id, &Uuid::now_v7().to_string(), "other");
    let refs = export["files"]["artifact_refs.jsonl"].as_str().unwrap();
    let rows = format!("{refs}{extra}\n");
    table(&mut export, "artifact_refs", &rows);
    let cmd = || tmp.cli(&["export", "project", &id, "--output", "out"]);
    let responses = vec![(200, export.to_string().into_bytes()), (200, PNG.to_vec())];
    let dest = tmp.0.join("out");
    exchange_with(cmd(), responses.clone(), false, move |request| {
        if request == 2 {
            fs::create_dir(&dest).unwrap();
            fs::write(dest.join("mine"), b"keep").unwrap();
        }
    });
    assert_eq!(fs::read(tmp.0.join("out/mine")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    fs::rename(tmp.0.join("out"), tmp.0.join("previous")).unwrap();
    let (out, _) = exchange(cmd(), responses, true);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["metadata_only_artifacts"], 1);
    assert_eq!(
        fs::read(tmp.0.join("out/artifact_refs.jsonl")).unwrap(),
        rows.as_bytes()
    );
}

#[test]
fn export_checks_wire_content_and_verifies_offline() {
    let tmp = Scratch::new();
    let id = Uuid::now_v7().to_string();
    let artifact = Uuid::now_v7().to_string();
    let raw = PNG;
    let mut export = snapshot(&id, Some((&artifact, raw)));
    let rows = export["files"]["projects.jsonl"].as_str().unwrap();
    let cmd = || tmp.cli(&["export", "project", &id, "--output", "out"]);
    let out = tmp.0.join("out");
    let response = export.to_string().into_bytes();
    let (redirect, _) = exchange(cmd(), vec![(302, b"fixture-canary".to_vec())], false);
    assert_eq!(redirect.status.code(), Some(4));
    exchange(
        cmd(),
        vec![(200, response.clone()), (200, b"wrong".to_vec())],
        false,
    );
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 0);
    let (_, requests) = exchange(cmd(), vec![(200, response), (200, raw.to_vec())], true);
    let route = format!("GET /api/v1/ops/exports/projects/{id}");
    assert!(requests[0].0.starts_with(&format!("{route} HTTP/")));
    assert!(
        requests[1]
            .0
            .starts_with(&format!("{route}/artifacts/{artifact} HTTP/"))
    );
    let blob = out.join("artifacts").join(artifact);
    assert_eq!(fs::read(&blob).unwrap(), raw);
    let manifest = out.join("manifest.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Check the CLI's files before the missing-blob case recreates one under the test's umask.
        for path in [
            &out,
            &out.join("artifacts"),
            &blob,
            &manifest,
            &out.join("projects.jsonl"),
        ] {
            let mode = path.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "{}: mode {mode:o}", path.display());
        }
    }
    let verify = || {
        tmp.cli(&["export", "verify", "--dir", "out"])
            .output()
            .unwrap()
    };
    result(&verify(), true);
    fs::remove_file(&blob).unwrap();
    result(&verify(), false);
    fs::write(&blob, raw).unwrap();
    result(&cmd().output().unwrap(), false);
    let original = fs::read(&manifest).unwrap();
    let mut modified = original.clone();
    modified.push(b'\n');
    fs::write(&manifest, modified).unwrap();
    result(&verify(), false);
    fs::write(&manifest, original).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let copy = tmp.0.join("copy");
        fs::rename(&blob, &copy).unwrap();
        symlink(copy, &blob).unwrap();
        result(&verify(), false);
        fs::remove_file(&blob).unwrap();
    }
    fs::write(&blob, b"tamper").unwrap();
    result(&verify(), false);
    fs::write(&blob, raw).unwrap();
    fs::write(out.join("extra"), b"").unwrap();
    result(&verify(), false);
    fs::remove_file(out.join("extra")).unwrap();
    result(&verify(), true);
    fs::write(out.join("projects.jsonl"), rows.replace("id", "xx")).unwrap();
    result(&verify(), false);
    fs::rename(&out, tmp.0.join("saved")).unwrap();
    export["manifest"]["files"][0]["path"] = json!("../escape.jsonl");
    exchange(cmd(), vec![(200, export.to_string().into_bytes())], false);
    assert!(!out.exists() && !tmp.0.join("escape.jsonl").exists());
}
