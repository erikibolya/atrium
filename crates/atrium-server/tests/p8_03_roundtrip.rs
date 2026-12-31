//! Linux opt-in: node scripts/legacy-import/tests/roundtrip/run.mjs (see runner prerequisites).

mod p7_03_support;
#[path = "p8_03_roundtrip/state.rs"]
mod state;
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use p7_03_support::{TestApp, create_pat, seed_account};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::db::TestDatabase;
use tokio::process::Command;

fn digest(data: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(data))
}

fn check_screenshot(data: &[u8]) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.ignore_checksums(false);
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = [0; 16 * 16 * 3];
    let frame = reader.next_frame(&mut pixels).unwrap();
    reader.finish().unwrap();
    assert_eq!((frame.width, frame.height), (16, 16));
    assert_eq!(frame.color_type, png::ColorType::Rgb);
    assert_eq!(frame.bit_depth, png::BitDepth::Eight);
    for y in 0..16_u8 {
        for x in 0..16_u8 {
            let offset = usize::from(y * 16 + x) * 3;
            assert_eq!(pixels[offset..offset + 3], [x, y, 255 - x - y]);
        }
    }
}

struct Client {
    root: PathBuf,
    cli: PathBuf,
    url: String,
    pat: String,
}

impl Client {
    fn clean(&self, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains("FAKE_") && !text.contains(&self.pat));
    }

    async fn run(&self, args: &[&str], code: i32) -> Value {
        let mut cmd = Command::new(&self.cli);
        cmd.env_clear().current_dir(&self.root).arg("--json");
        if !args.starts_with(&["export", "verify"]) {
            cmd.env("ATRIUM_SERVER_URL", &self.url)
                .env("ATRIUM_TOKEN", &self.pat);
        }
        let out = cmd.args(args).output().await.unwrap();
        self.clean(&out.stdout);
        self.clean(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(code),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if code == 0 {
            serde_json::from_slice(&out.stdout).unwrap()
        } else {
            Value::Null
        }
    }

    async fn import(&self, system: &str, approved: Option<&str>, replay: bool) -> Value {
        let bytes = fs::read(self.root.join(system).join("import-plan.json")).unwrap();
        let plan: Value = serde_json::from_slice(&bytes).unwrap();
        let hash = digest(&bytes);
        let mut args = vec!["migrate", "import", "--bundle", system];
        let mode = if let Some(approval) = approved {
            args.extend(["--commit", "--plan-sha256", approval]);
            "commit"
        } else {
            args.push("--dry-run");
            "dry_run"
        };
        let report = self.run(&args, 0).await;
        assert_eq!(report["mode"], mode);
        assert_eq!(report["source_system"], system);
        assert_eq!(report["plan_sha256"], hash);
        assert_eq!(report["replayed"], replay);
        assert_eq!(
            report["identities"],
            plan["id_map"].as_array().unwrap().len()
        );
        assert_eq!(report["counts"], plan["counts"]["import"]);
        report
    }

    async fn verify(&self, dir: &str, report: &Value) {
        let args = ["export", "verify", "--dir", dir];
        assert_eq!(self.run(&args, 0).await, *report);
        let root = self.root.join(dir);
        let bytes = fs::read(root.join("manifest.json")).unwrap();
        self.clean(&bytes);
        assert_eq!(report["manifest_sha256"], digest(&bytes));
        let manifest: Value = serde_json::from_slice(&bytes).unwrap();
        for file in manifest["files"].as_array().unwrap() {
            let data = fs::read(root.join(file["path"].as_str().unwrap())).unwrap();
            self.clean(&data);
            assert_eq!(file["sha256"], digest(&data));
            assert_eq!(file["size_bytes"], data.len());
        }
        self.tamper(&root.join("tasks.jsonl"), &args).await;
        if dir.ends_with("-visual") {
            let png = self
                .root
                .join("input/redline/sessions/capture/screenshot.png");
            let artifacts = manifest["artifacts"].as_array().unwrap();
            assert_eq!(artifacts.len(), 1);
            let item = &artifacts[0];
            let path = root
                .join("artifacts")
                .join(item["artifact_id"].as_str().unwrap());
            let data = fs::read(&path).unwrap();
            assert_eq!(data, fs::read(png).unwrap());
            assert_eq!(item["sha256"], digest(&data));
            assert_eq!(item["mime"], "image/png");
            assert_eq!(item["kind"], "screenshot");
            assert_eq!(item["size_bytes"], data.len());
            check_screenshot(&data);
            self.tamper(&path, &args).await;
        }
        assert_eq!(self.run(&args, 0).await, *report);
    }

    async fn tamper(&self, path: &Path, args: &[&str]) {
        let original = fs::read(path).unwrap();
        let mut changed = original.clone();
        if changed.starts_with(b"{") {
            let index = changed.iter().position(u8::is_ascii_lowercase).unwrap();
            changed[index].make_ascii_uppercase();
        } else {
            *changed.last_mut().unwrap() ^= 1;
        }
        fs::write(path, changed).unwrap();
        self.run(args, 6).await;
        fs::write(path, original).unwrap();
    }
}

#[tokio::test]
#[ignore = "requires scripts/legacy-import/tests/roundtrip/run.mjs"]
async fn source_to_portable_export() {
    let root = PathBuf::from(std::env::var_os("P803_ROOT").expect("use roundtrip/run.mjs"));
    let cli = PathBuf::from(std::env::var_os("P803_CLI").expect("missing CLI"));
    let db = TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let (pat, _) = create_pat(&app.pool, owner, &[], &["ops:action"], false, "transfer").await;
    sqlx::query(
        "INSERT INTO accounts(id,email,display_name) VALUES
        ('0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01','erik@example.test','Erik'),
        ('0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02','martina@example.test','Martina')",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let router = app.router.clone();
    let server = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
    let client = Client {
        root,
        cli,
        url,
        pat,
    };
    let reports = import_sources(&client, &app).await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    for (dir, report) in reports {
        client.verify(&dir, &report).await;
    }
    db.cleanup().await.unwrap();
    fs::write(client.root.join("passed"), []).unwrap();
}

async fn import_sources(client: &Client, app: &TestApp) -> Vec<(String, Value)> {
    let mut approvals = Vec::new();
    for source in ["agentatrium", "redline"] {
        let report = client.import(source, None, false).await;
        let counts = &report["counts"];
        assert_eq!(counts["tasks"], 1);
        if source == "agentatrium" {
            assert_eq!(counts["memberships"], json!({"mapped":2,"skipped":1}));
        }
        approvals.push((source, report["plan_sha256"].as_str().unwrap().to_owned()));
    }
    client
        .run(
            &[
                "migrate",
                "import",
                "--bundle",
                "redline",
                "--commit",
                "--plan-sha256",
                &approvals[0].1,
            ],
            3,
        )
        .await;
    state::empty(app).await;
    let mut reports = Vec::new();
    for (phase, replay) in [("commit", false), ("replay", true)] {
        for (source, approval) in &approvals {
            client.import(source, Some(approval), replay).await;
        }
        state::persisted(app, client).await;
        reports.extend(export_projects(client, app, phase).await);
    }
    reports
}

async fn export_projects(client: &Client, app: &TestApp, phase: &str) -> Vec<(String, Value)> {
    let mut reports = Vec::new();
    for slug in ["history", "visual"] {
        let id: String = sqlx::query_scalar("SELECT id::text FROM projects WHERE slug=$1")
            .bind(slug)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        let dir = format!("{phase}-{slug}");
        let report = client
            .run(&["export", "project", &id, "--output", &dir], 0)
            .await;
        assert_eq!(report["verified"], true);
        assert_eq!(report["project_id"], id);
        let counts = &report["counts"];
        assert_eq!(counts["tasks"], 1);
        assert_eq!(
            counts["project_memberships"],
            2 * u8::from(slug == "history")
        );
        for key in ["knowledge_documents", "legacy_runs", "legacy_run_events"] {
            assert_eq!(counts[key], u8::from(slug == "history"), "{key}");
        }
        for key in [
            "visual_captures",
            "visual_rounds",
            "visual_annotations",
            "artifacts",
        ] {
            assert_eq!(counts[key], u8::from(slug == "visual"), "{key}");
        }
        state::exported(&client.root.join(&dir), slug, &id);
        reports.push((dir, report));
    }
    reports
}
