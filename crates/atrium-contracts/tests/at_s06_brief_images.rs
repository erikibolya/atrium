//! AT-S06 brief image wire contracts: strict requests, region round-trip and additive fields.

use atrium_contracts::brief::{
    BriefImageImportResponse, BriefImageRegionInput, BriefImageRegionView, BriefImageView,
    UpdateBriefImageRequest, brief_events,
};
use atrium_contracts::validation::Validate;
use serde_json::json;

#[test]
fn region_view_and_update_requests_validate_strictly() {
    let view: BriefImageRegionView = serde_json::from_value(json!({
        "id": "region-1",
        "label": "Card",
        "note": "compare area",
        "active": true,
        "html_selector": "main > .card",
        "x": 0.1,
        "y": 0.2,
        "width": 0.3,
        "height": 0.4,
        "pixel_x": 12,
        "pixel_y": 16,
        "pixel_width": 36,
        "pixel_height": 32
    }))
    .expect("region view parses");
    assert_eq!(view.pixel_width, 36);

    let request: UpdateBriefImageRequest = serde_json::from_value(json!({
        "expected_revision": 1,
        "regions": [{
            "label": "Card",
            "note": "updated note",
            "active": true,
            "html_selector": "main > .card",
            "x": 0.1,
            "y": 0.2,
            "width": 0.3,
            "height": 0.4
        }]
    }))
    .expect("update request parses");
    assert!(request.validate().is_ok());
    assert!(UpdateBriefImageRequest::default().validate().is_err());
    assert!(serde_json::from_value::<UpdateBriefImageRequest>(json!({"unknown": true})).is_err());
    assert!(
        serde_json::from_value::<BriefImageRegionInput>(json!({
            "label": "x",
            "x": 0.9,
            "y": 0.1,
            "width": 0.3,
            "height": 0.1
        }))
        .is_ok()
    );

    let out_of_bounds: UpdateBriefImageRequest = serde_json::from_value(json!({
        "regions": [{"label": "x", "x": 0.9, "y": 0.1, "width": 0.3, "height": 0.1}]
    }))
    .expect("shape parses");
    assert!(out_of_bounds.validate().is_err());

    let image: BriefImageView = serde_json::from_value(json!({
        "id": "image-1",
        "brief_id": "brief-1",
        "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
        "artifact_id": "artifact-1",
        "sha256": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
        "filename": "synthetic.png",
        "mime": "image/png",
        "size_bytes": 120,
        "width": 120,
        "height": 80,
        "title": "Reference",
        "available": true,
        "preview_available": true,
        "content_url": "/api/v1/projects/p/briefs/b/images/i/content",
        "preview_url": "/api/v1/projects/p/briefs/b/images/i/preview",
        "regions": [],
        "revision": 1,
        "created_at": "2026-12-15T10:00:00.000Z",
        "updated_at": "2026-12-15T10:00:00.000Z"
    }))
    .expect("image view parses without binary fields");
    assert!(image.available);
    let response = BriefImageImportResponse {
        image,
        deduplicated: true,
    };
    assert!(response.deduplicated);
    assert_eq!(brief_events::BRIEF_IMAGE_IMPORTED, "brief.image_imported");
    assert!(atrium_contracts::events::EventType::parse(brief_events::BRIEF_IMAGE_UPDATED).is_ok());
}
