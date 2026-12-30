use super::{decode, matches_pts, sandbox, webm};
use std::process::Command;
use std::time::Duration;

#[test]
fn malformed_inputs_are_unavailable() {
    for data in [&[][..], &[0; 128], &[0x1a, 0x45, 0xdf, 0xa3, 0xff]] {
        assert!(decode(data, 64, 48, 1000).is_none());
    }
    assert!(!matches_pts(
        b"frame:0 pts:9 pts_time:0.009\natrium=1\n",
        &[8]
    ));
    assert!(!matches_pts(b"", &[0]));
}

fn fixture(pts: &str) -> Vec<u8> {
    // Test-only trusted, synthetic input; no external fixture or network.
    let output = Command::new("/usr/bin/ffmpeg")
        .env_clear()
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!(
                "color=red:s=64x48:r=4:d=0.25[a];color=lime:s=64x48:r=4:d=0.25[b];\
             color=blue:s=64x48:r=4:d=0.25[c];color=white:s=64x48:r=4:d=0.25[d];\
             [a][b][c][d]concat=n=4:v=1:a=0,setpts={pts}/(4*TB)"
            ),
            "-fps_mode",
            "passthrough",
            "-c:v",
            "libvpx",
            "-g",
            "1",
            "-threads",
            "1",
            "-f",
            "webm",
            "pipe:1",
        ])
        .output()
        .expect("FFmpeg with libvpx required");
    assert!(output.status.success());
    output.stdout
}

#[test]
#[ignore = "requires Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
fn real_webm_contact_sheet() {
    let bytes = fixture("N");
    let times = [0, 250, 500, 750];
    assert_eq!(webm::inspect(&bytes, 64, 48, 1000).unwrap(), times);
    assert_eq!(webm::inspect(&bytes, 64, 48, 750).unwrap(), times);
    let sheet = decode(&bytes, 64, 48, 750).expect("sandboxed VP8 decode at last PTS");
    assert_eq!(sheet.timestamps_ms, times);
    let sparse = fixture("floor(N*40/3)");
    let capped = decode(&sparse, 64, 48, 10_000).expect("last PTS exactly at the cap");
    assert_eq!(capped.timestamps_ms, [0, 3250, 6500, 10_000]);
    assert_eq!(capped.rgb, sheet.rgb);
    assert!(decode(&sparse, 64, 48, 9999).is_none());
    assert_eq!((sheet.width, sheet.height), (128, 96));
    assert_eq!(sheet.rgb.len(), 128 * 96 * 3);
    for (x, y, expected) in [
        (32, 24, [255, 0, 0]),
        (96, 24, [0, 255, 0]),
        (32, 72, [0, 0, 255]),
        (96, 72, [255, 255, 255]),
    ] {
        let start = (y * 128 + x) * 3;
        for (&pixel, target) in sheet.rgb[start..start + 3].iter().zip(expected) {
            assert!(pixel.abs_diff(target) < 10);
        }
    }
    for (w, h, ms) in [
        (65, 48, 1000),
        (64, 47, 1000),
        (64, 48, 749),
        (64, 48, 10_001),
    ] {
        assert!(decode(&bytes, w, h, ms).is_none());
    }
    let mut changed = bytes.clone();
    let codec = changed.windows(5).position(|v| v == b"V_VP8").unwrap();
    changed[codec + 4] = b'9';
    assert!(decode(&changed, 64, 48, 1000).is_none());
    let mut forged = bytes.clone();
    let width = forged
        .windows(3)
        .position(|v| v == [0xb0, 0x81, 64])
        .unwrap();
    forged[width + 2] = 62;
    assert!(webm::inspect(&forged, 62, 48, 1000).is_some());
    assert!(decode(&forged, 62, 48, 1000).is_none());
    for len in 0..bytes.len() {
        assert!(webm::inspect(&bytes[..len], 64, 48, 1000).is_none());
    }
    assert!(sandbox::run(&bytes, "format=rgb24", 8, Duration::from_secs(5)).is_none());
}
