//! Portable tests of the exact source identity and read guard used by GDI.
use atrium_desktop_lib::capture::{
    geometry::{self, RectF},
    media::{validate_source_info, CaptureSourceInfo, SnapshotRequest},
    plan::{build_plan, PixelRect},
    CaptureCommandError, CaptureResult,
};

#[path = "../src/capture/windows/sources.rs"]
mod sources;

fn monitor(index: usize, interface: u16, x: i32) -> CaptureSourceInfo {
    CaptureSourceInfo {
        id: sources::screen_id(&[42], &mut [vec![interface]], [x, 0, x + 800, 600], 1.0).unwrap(),
        kind: "screen".into(),
        title: format!("Display {}", index + 1),
        bounds: RectF::new(x.into(), 0.0, 800.0, 600.0),
        scale_factor: 1.0,
        primary: x == 0,
        preview_data_url: None,
    }
}

#[test]
fn capture_reorder_keeps_preview_screen_and_region_on_the_selected_device() {
    let selected = monitor(0, 1, -800);
    let reordered = [monitor(0, 2, 0), monitor(1, 1, -800)];
    validate_source_info(&selected).unwrap();
    assert_eq!(selected.id, reordered[1].id);
    assert_ne!(selected.id, reordered[0].id);
    assert_eq!(
        sources::checked_read(&selected, || Ok(reordered.to_vec()), || Ok(42)),
        Ok(42)
    );
    for (mode, region, left) in [
        ("screen", None, -800),
        ("region", Some(RectF::new(0.5, 0.0, 0.5, 1.0)), -400),
    ] {
        let request = SnapshotRequest {
            mode: mode.into(),
            source_id: Some(selected.id.clone()),
            region,
        };
        assert_eq!(build_plan(&request, &reordered).unwrap().target.x, left);
        let replacement = [monitor(0, 2, -800)];
        assert_eq!(
            build_plan(&request, &replacement).unwrap_err().code,
            "invalid_source"
        );
    }
}

#[test]
fn capture_rejects_subpixel_region_rounded_onto_another_display() {
    let selected = monitor(0, 1, -800);
    for (x, y, valid) in [
        (0.999, 0.999, true),
        (0.9999, 0.5, false),
        (0.5, 0.9999, false),
    ] {
        let request = SnapshotRequest {
            mode: "region".into(),
            source_id: Some(selected.id.clone()),
            region: Some(RectF::new(x, y, 0.0001, 0.0001)),
        };
        let plan = build_plan(&request, std::slice::from_ref(&selected)).unwrap();
        assert_eq!(
            sources::validate_target(&selected, plan.target).is_ok(),
            valid
        );
    }
}

#[test]
fn capture_requires_complete_opaque_device_identity_and_geometry() {
    assert_eq!(sources::device_name(&[0, 1]), None);
    assert_eq!(sources::device_name(&[1, 2]), None);
    assert_eq!(sources::device_name(&[1, 0, 2]), Some(&[1][..]));
    let edges = [0, 0, 800, 600];
    assert!(sources::screen_id(&[], &mut [vec![1]], edges, 1.0).is_none());
    assert!(sources::screen_id(&[42], &mut [], edges, 1.0).is_none());
    let path: Vec<u16> = "private-device".encode_utf16().collect();
    let id = |adapter, rect, dpi, reverse| {
        let mut devices = [path.clone(), vec![2]];
        if reverse {
            devices.reverse();
        }
        sources::screen_id(&[adapter], &mut devices, rect, dpi).unwrap()
    };
    let original = id(42, edges, 1.0, false);
    assert!(!original.contains("private-device"));
    assert_eq!(original, id(42, edges, 1.0, true));
    assert_ne!(original, id(43, edges, 1.0, false));
    assert_ne!(original, id(42, [0, 0, 801, 600], 1.0, false));
    assert_ne!(original, id(42, edges, 1.5, false));
}

#[test]
fn capture_reused_hwnd_requires_matching_owner_class_title_and_bounds() {
    let id = |pid, tid, class, title: &str, width| {
        sources::window_id(0x1234, pid, tid, &[class], title, [0, 0, width, 600], 1.0)
    };
    let original = id(1, 2, 3, "Editor", 800);
    assert!(original.is_some());
    assert_ne!(original.as_deref(), Some("window:1234"));
    assert_eq!(id(0, 2, 3, "Editor", 800), None);
    assert_ne!(original, id(4, 2, 3, "Editor", 800));
    assert_ne!(original, id(1, 4, 3, "Editor", 800));
    assert_ne!(original, id(1, 2, 4, "Editor", 800));
    assert_ne!(original, id(1, 2, 3, "Other", 800));
    assert_ne!(original, id(1, 2, 3, "Editor", 801));
}

#[test]
fn capture_rejects_stale_or_ambiguous_source_and_discards_pixels_on_change() {
    let selected = monitor(0, 1, 0);
    let mut resized = selected.clone();
    resized.bounds.width += 1.0;
    for invalid in [
        vec![],
        vec![selected.clone(), selected.clone()],
        vec![resized],
        vec![monitor(0, 2, 0)],
    ] {
        let before = sources::checked_read::<()>(&selected, || Ok(invalid.clone()), || panic!());
        assert_eq!(before.unwrap_err().code, "invalid_source");
        let mut states = [vec![selected.clone()], invalid].into_iter();
        let during = sources::checked_read(&selected, || Ok(states.next().unwrap()), || Ok(42));
        assert_eq!(during.unwrap_err().code, "invalid_source");
    }
}
