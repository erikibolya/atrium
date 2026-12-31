//! P5-05: Windows MP4 contract from the video backend boundary to loopback HTTP.
//! Only generated colour fields enter the engine. No display, microphone or keyring.

use atrium_desktop_lib::{
    auth::{MemoryCredentialBackend, Profile},
    capture::{
        base64, commands,
        drafts::DraftStore,
        error::CaptureResult,
        hotkey::UnavailableHotkeyRegistrar,
        media::{
            CapturedVideo, SystemCaptureBackend, UnavailableVideoBackend, VideoBackend,
            VideoCapabilities, VideoSourcePicker, VideoStartRequest,
        },
        state::CaptureState,
    },
    updater::sha256_hex,
    BackendState,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::Duration,
};
use tauri::{
    ipc::CallbackFn,
    test::{get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY},
    webview::InvokeRequest,
    WebviewWindow, WebviewWindowBuilder,
};
use uuid::Uuid;

const PROJECT: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const OWNER: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
const OTHER: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02";
const DRAFT: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const CAPTURE: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
const ROUND: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e05";
const TIME: &str = "2026-12-16T10:00:05.000Z";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn silent_mp4(dir: &Path) -> Vec<u8> {
    let path = dir.join("fields.mp4");
    let output = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
        .arg("color=red:s=160x90:r=10:d=0.5[a];color=blue:s=160x90:r=10:d=0.5[b];[a][b]concat=n=2:v=1:a=0")
        .args(["-an", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-r", "10", "-f", "mp4"])
        .arg(&path)
        .output().expect("run ffmpeg");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(&path)
        .output()
        .expect("run ffprobe");
    assert!(
        probe.status.success() && probe.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&probe.stderr)
    );
    let info: Value = serde_json::from_slice(&probe.stdout).unwrap();
    assert!(info["format"]["format_name"]
        .as_str()
        .unwrap()
        .split(',')
        .any(|name| name == "mp4"));
    assert_eq!(info["streams"].as_array().unwrap().len(), 1);
    let stream = &info["streams"][0];
    assert_eq!(stream["codec_type"], "video");
    assert_eq!(stream["codec_name"], "h264");
    assert_eq!(stream["width"], 160);
    assert_eq!(stream["height"], 90);
    assert_eq!(stream["avg_frame_rate"], "10/1");
    assert_eq!(stream["nb_read_frames"], "10");
    assert_eq!(stream["duration"], "1.000000");
    let bytes = fs::read(&path).unwrap();
    assert_eq!(info["format"]["size"], bytes.len().to_string());
    fs::remove_file(path).unwrap();
    bytes
}

struct Fields(Vec<u8>);

impl VideoBackend for Fields {
    fn backend_name(&self) -> &str {
        "synthetic-fields"
    }
    fn capabilities(&self) -> VideoCapabilities {
        VideoCapabilities {
            available: true,
            source_picker: Some(VideoSourcePicker::Windows),
            max_width: 160,
            max_height: 90,
            max_duration_ms: 1000,
            max_fps: 10,
            max_bytes: 65536,
        }
    }
    fn start(&self, request: &VideoStartRequest) -> CaptureResult<()> {
        assert!(request.consent);
        assert_eq!(request.source_id, "windows:picker");
        Ok(())
    }
    fn stop(&self) -> CaptureResult<CapturedVideo> {
        Ok(CapturedVideo {
            mime: "video/mp4".into(),
            bytes: self.0.clone(),
            width: 160,
            height: 90,
            duration_ms: 1000,
            fps: 10.0,
            frame_count: Some(10),
        })
    }
    fn cancel(&self) -> CaptureResult<()> {
        Ok(())
    }
}

type Window = WebviewWindow<MockRuntime>;

fn desktop(
    dir: &Path,
    profile: &Profile,
    video: Arc<dyn VideoBackend>,
) -> (tauri::App<MockRuntime>, Window) {
    let state = BackendState::new(dir.into(), Arc::new(MemoryCredentialBackend::new()));
    state
        .update_settings(|s| {
            s.upsert_profile(profile.clone())?;
            s.active_profile_id = Some(profile.id.clone());
            Ok(())
        })
        .unwrap();
    let app = mock_builder()
        .manage(state)
        .manage(CaptureState::with_parts(
            Arc::new(SystemCaptureBackend),
            video,
            Arc::new(UnavailableHotkeyRegistrar),
            DraftStore::new(dir.into()),
            Arc::new(|| 1000),
        ))
        .invoke_handler(tauri::generate_handler![
            atrium_desktop_lib::commands::auth_login_pat,
            commands::capture_capabilities,
            commands::capture_video_start,
            commands::capture_video_stop,
            commands::capture_draft_save,
            commands::capture_draft_load,
            commands::capture_upload,
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "capture", Default::default())
        .build()
        .unwrap();
    (app, window)
}

fn invoke(window: &Window, cmd: &str, body: Value) -> Result<Value, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: window.url().unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.into(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

fn header<'a>(headers: &'a str, name: &str) -> &'a str {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .unwrap()
        .1
        .trim()
}

fn receive(listener: &TcpListener, response: Value) -> (String, Vec<u8>) {
    let (mut socket, _) = listener.accept().unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(&socket);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut headers).unwrap() > 0 && headers.len() < 16384);
    }
    let mut body = Vec::new();
    if headers.starts_with("POST ") {
        let len = header(&headers, "Content-Length").parse::<usize>().unwrap();
        assert!(len < 128 * 1024);
        body.resize(len, 0);
        reader.read_exact(&mut body).unwrap();
    }
    let text = response.to_string();
    write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{text}",text.len()).unwrap();
    (headers, body)
}

fn check_upload(headers: &str, body: &[u8], original: &[u8]) {
    assert!(headers.starts_with(&format!("POST /api/v1/projects/{PROJECT}/captures ")));
    assert_eq!(
        header(headers, "Idempotency-Key"),
        format!("desktop-capture:{DRAFT}")
    );
    let boundary = header(headers, "Content-Type")
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap();
    let prefix = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"metadata\"\r\nContent-Type: application/json\r\n\r\n");
    let separator = format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"media\"; filename=\"capture.mp4\"\r\nContent-Type: video/mp4\r\n\r\n");
    let suffix = format!("\r\n--{boundary}--\r\n");
    let parts = body
        .strip_prefix(prefix.as_bytes())
        .unwrap()
        .strip_suffix(suffix.as_bytes())
        .unwrap();
    let split = parts
        .windows(separator.len())
        .position(|w| w == separator.as_bytes())
        .unwrap();
    let metadata: Value = serde_json::from_slice(&parts[..split]).unwrap();
    assert_eq!(
        metadata,
        json!({
            "schema_version":1,"kind":"video","source":"desktop","source_client":"desktop",
            "page_title":"Colour fields","annotations":[],
            "viewport":{"width":160,"height":90,"device_scale_factor":1,"scroll_x":0,"scroll_y":0},
            "media":{"width":160,"height":90,"duration_ms":1000,"fps":10.0,"frame_count":10}
        })
    );
    let media = &parts[split + separator.len()..];
    assert_eq!(media.len(), original.len());
    assert_eq!(media, original);
}

#[test]
#[ignore = "Requires local ffmpeg with lavfi/libx264 and ffprobe; synthetic video only"]
fn silent_h264_survives_restart_and_uploads_only_as_its_owner() {
    let root = Scratch(std::env::temp_dir().join(format!("atrium-mp4-{}", Uuid::new_v4())));
    fs::create_dir(&root.0).unwrap();
    let original = silent_mp4(&root.0);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let profile = Profile::with_id(Some("local"), "Local", &url).unwrap();
    let actor = json!({"kind":"user","id":OWNER});
    let response = json!({
        "capture":{"id":CAPTURE,"round_id":ROUND,"round_number":1,"project_id":PROJECT,"task_id":null,
            "source":"desktop","kind":"video","created_by":actor,"status":"submitted",
            "media":{"mime":"video/mp4","size_bytes":original.len(),"sha256":format!("sha256:{}",sha256_hex(&original))}},
        "round":{"id":ROUND,"capture_id":CAPTURE,"project_id":PROJECT,"task_id":null,
            "status":"submitted","round_number":1,"submitted_at":TIME,"created_by":actor}
    });
    let peer = thread::spawn(move || {
        let mut last_auth = String::new();
        for id in [OWNER, OWNER, OTHER, OWNER] {
            let (headers, _) = receive(
                &listener,
                json!({
                    "account":{"id":id,"status":"active"},"principal":{"kind":"pat","account_id":id}
                }),
            );
            assert!(headers.starts_with("GET /api/v1/auth/me "));
            last_auth = header(&headers, "Authorization").to_owned();
        }
        let (headers, body) = receive(&listener, response);
        assert_eq!(header(&headers, "Authorization"), last_auth);
        (headers, body)
    });
    let login = |window: &Window, account: &str| {
        invoke(window,"auth_login_pat",json!({
            "profileId":"local","serverUrl":url,"token":format!("atr_pat_TEST_{}",Uuid::new_v4().simple())
        })).unwrap();
        json!({"profileId":"local","serverUrl":url,"accountId":account})
    };
    let queued = {
        let (_app, window) = desktop(&root.0, &profile, Arc::new(Fields(original.clone())));
        let owner = login(&window, OWNER);
        let caps = invoke(&window, "capture_capabilities", json!({})).unwrap();
        assert_eq!(caps["video"]["source_picker"], "windows");
        let page = caps["capture_page_id"].as_str().unwrap();
        for (source, consent, error) in [
            ("screen:0", true, "invalid_source"),
            ("window:abc", true, "invalid_source"),
            ("windows:picker", false, "consent_required"),
        ] {
            assert_eq!(
                invoke(
                    &window,
                    "capture_video_start",
                    json!({"capturePageId":page,"request":{"source_id":source,"consent":consent}})
                )
                .unwrap_err()["code"],
                error
            );
        }
        let start = invoke(
            &window,
            "capture_video_start",
            json!({"capturePageId":page,"request":{"source_id":"windows:picker","consent":true}}),
        )
        .unwrap();
        let mut media = invoke(
            &window,
            "capture_video_stop",
            json!({"recordingId":start["recording_id"]}),
        )
        .unwrap();
        let data = media
            .as_object_mut()
            .unwrap()
            .remove("media_data_url")
            .unwrap();
        let draft = json!({
            "schema_version":1,"draft_id":DRAFT,"created_at":TIME,"updated_at":TIME,
            "kind":"video","source":"desktop","project_id":PROJECT,"task_id":null,
            "url":"","page_title":"Colour fields","annotations":[],"summary":"",
            "viewport":{"width":media["width"],"height":media["height"],"device_scale_factor":1,"scroll_x":0,"scroll_y":0},
            "media":media,"media_data_url":data,"capture_mode":"screen","capture_source_id":"windows:picker",
            "capture_source_name":"Windows recording","trace_json":null,"upload_state":"queued",
            "idempotency_key":format!("desktop-capture:{DRAFT}"),"retry_count":0,
            "next_attempt_at":null,"last_error":null,"receipt":null
        });
        invoke(
            &window,
            "capture_draft_save",
            json!({"owner":owner,"draft":draft}),
        )
        .unwrap()
    };
    let (_app, window) = desktop(&root.0, &profile, Arc::new(UnavailableVideoBackend));
    let owner = login(&window, OWNER);
    let load = |who: &Value| {
        invoke(
            &window,
            "capture_draft_load",
            json!({"owner":who,"draftId":DRAFT}),
        )
    };
    let restored = load(&owner).unwrap();
    assert_eq!(restored["revision"], queued["revision"]);
    let mut draft = restored["draft"].clone();
    assert_eq!(draft["upload_state"], "queued");
    assert_eq!(draft["capture_source_id"], "windows:picker");
    assert_eq!(draft["capture_source_name"], "Windows recording");
    assert_eq!(
        draft["media"],
        json!({"mime":"video/mp4","size_bytes":original.len(),"width":160,"height":90,"duration_ms":1000,"fps":10.0,"frame_count":10})
    );
    let data = draft
        .as_object_mut()
        .unwrap()
        .remove("media_data_url")
        .unwrap();
    let encoded = data
        .as_str()
        .unwrap()
        .strip_prefix("data:video/mp4;base64,")
        .unwrap();
    assert_eq!(base64::decode(encoded).unwrap(), original);
    let save = |value: &Value, revision: &Value| {
        invoke(
            &window,
            "capture_draft_save",
            json!({"owner":owner,"draft":value,"expectedRevision":revision}),
        )
        .unwrap()
    };
    draft["upload_state"] = json!("uploading");
    let reservation = save(&draft, &restored["revision"]);
    let mut media = draft["media"].clone();
    let fields = media.as_object_mut().unwrap();
    fields.remove("mime");
    fields.remove("size_bytes");
    let args = json!({"owner":owner,"draftId":DRAFT,"expectedRevision":reservation["revision"],"request":{
        "project_id":draft["project_id"],"idempotency_key":draft["idempotency_key"],
        "media_mime":draft["media"]["mime"],"media_base64":encoded,
        "metadata":{"schema_version":1,"source_client":"desktop","source":draft["source"],"kind":draft["kind"],
            "page_title":draft["page_title"],"viewport":draft["viewport"],"annotations":draft["annotations"],"media":media}
    }});
    let other = login(&window, OTHER);
    assert!(load(&other).unwrap().is_null());
    assert_eq!(load(&owner).unwrap_err()["code"], "account_changed");
    assert_eq!(
        invoke(&window, "capture_upload", args.clone()).unwrap_err()["code"],
        "account_changed"
    );
    login(&window, OWNER);
    let uploaded = invoke(&window, "capture_upload", args).unwrap();
    let (headers, body) = peer.join().unwrap();
    check_upload(&headers, &body, &original);
    let round = &uploaded["round"];
    draft["upload_state"] = json!("uploaded");
    draft["receipt"] = json!({"capture_id":round["capture_id"],"round_id":round["id"],"round_number":round["round_number"],"submitted_at":round["submitted_at"]});
    save(&draft, &reservation["revision"]);
    let saved = load(&owner).unwrap();
    assert_eq!(saved["draft"]["receipt"]["capture_id"], CAPTURE);
    assert_eq!(saved["draft"]["upload_state"], "uploaded");
    assert_eq!(saved["draft"]["media_data_url"], data);
}
