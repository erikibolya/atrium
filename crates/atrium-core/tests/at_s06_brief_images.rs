//! AT-S06 pure brief image region rules: normalized bounds, plain-text safety, HTML selector
//! validation and deterministic pixel mapping over original image dimensions.

use atrium_core::brief::{
    BriefImageRegion, MAX_HTML_SELECTOR_CHARS, MAX_IMAGE_REGIONS, MAX_REGION_NOTE_CHARS,
    validate_image_regions, validate_image_title,
};

fn region(x: f64, y: f64, width: f64, height: f64) -> BriefImageRegion {
    BriefImageRegion {
        label: "Card".to_owned(),
        note: "Primary comparison area".to_owned(),
        active: true,
        html_selector: Some("main > .card".to_owned()),
        x,
        y,
        width,
        height,
    }
}

#[test]
fn regions_validate_and_map_to_original_pixels() {
    let valid = region(0.1, 0.2, 0.3, 0.4);
    assert_eq!(
        validate_image_regions(std::slice::from_ref(&valid)).len(),
        0
    );
    let rect = valid.pixel_rect(120, 80);
    assert_eq!(rect.x, 12);
    assert_eq!(rect.y, 16);
    assert_eq!(rect.width, 36);
    assert_eq!(rect.height, 32);

    // Same normalized region maps proportionally on another client's original dimensions.
    let rect = valid.pixel_rect(1200, 800);
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (120, 160, 360, 320)
    );

    // Bounds and text caps are deterministic.
    let mut bad = region(0.8, 0.0, 0.3, 0.2);
    bad.label = "<script>alert(1)</script>".to_owned();
    let errors = validate_image_regions(&[bad]);
    assert!(errors.iter().any(|error| error.code() == "out_of_bounds"));
    assert!(errors.iter().any(|error| error.code() == "unsafe_markup"));

    let mut bad_width = region(0.0, 0.0, 0.0, 0.2);
    bad_width.note = "n".repeat(MAX_REGION_NOTE_CHARS + 1);
    let errors = validate_image_regions(&[bad_width]);
    assert!(errors.iter().any(|error| error.code() == "out_of_range"));
    assert!(errors.iter().any(|error| error.code() == "too_long"));

    let long_selector = "x".repeat(MAX_HTML_SELECTOR_CHARS + 1);
    let mut bad_selector = region(0.0, 0.0, 0.5, 0.5);
    bad_selector.html_selector = Some(long_selector);
    assert!(
        validate_image_regions(&[bad_selector])
            .iter()
            .any(|error| error.code() == "too_long")
    );

    let too_many = vec![region(0.0, 0.0, 0.5, 0.5); MAX_IMAGE_REGIONS + 1];
    assert!(
        validate_image_regions(&too_many)
            .iter()
            .any(|error| error.code() == "too_many")
    );
}

#[test]
fn image_titles_reject_unsafe_markup_and_overlong_text() {
    assert_eq!(validate_image_title("Checkout reference").len(), 0);
    assert!(
        validate_image_title("<img src=x onerror=alert(1)>")
            .iter()
            .any(|error| error.code() == "unsafe_markup")
    );
    assert!(
        validate_image_title(&"t".repeat(201))
            .iter()
            .any(|error| error.code() == "too_long")
    );
}
