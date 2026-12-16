//! P6-03 preferences/theme-sync contract tests: strict serde, validation issues, token schema
//! bounds, caps, secret rejection and view/request round trips.

use std::collections::BTreeMap;

use atrium_contracts::preferences::{
    AccountPreferencesView, LayoutHints, MAX_CUSTOM_THEMES, PreferencesDensity,
    PreferencesDocument, PreferencesLocale, ThemeAppearance, ThemeDocument,
    UpdatePreferencesRequest,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate;
use serde_json::json;

fn extending_theme(id: &str) -> ThemeDocument {
    serde_json::from_value(json!({
        "schemaVersion": 1,
        "id": id,
        "name": "Ocean Breeze",
        "description": "Custom theme with an Atrium Dark base.",
        "extends": "atrium-dark",
        "tokens": {
            "surfaces": { "bg-window": "#071a24", "bg-panel": "#0b2430" },
            "text": { "text-primary": "#e6f4f1" },
            "brand": { "brand": "rgb(34, 211, 238)" }
        }
    }))
    .expect("theme fixture")
}

#[test]
fn request_and_view_round_trip_with_strict_schema() {
    let request: UpdatePreferencesRequest = serde_json::from_value(json!({
        "schema_version": 1,
        "theme_id": "ocean-breeze",
        "accent_override": "hsl(172, 66%, 50%)",
        "density": "comfortable",
        "locale": "cs",
        "layout": {
            "inspector_width": 320,
            "inspector_percent": 72,
            "inspector_collapsed": false,
            "sidebar_width": 220,
            "sidebar_collapsed": true,
            "window_width": 1440,
            "window_height": 900,
            "window_maximized": true
        },
        "custom_themes": [json!({
            "schemaVersion": 1,
            "id": "ocean-breeze",
            "name": "Ocean Breeze",
            "extends": "atrium-dark",
            "tokens": { "brand": { "brand": "#22d3ee" } }
        })],
        "expected_revision": 3
    }))
    .expect("strict request parses");
    assert_eq!(request.expected_revision, Some(3));
    assert_eq!(request.validate(), Ok(()));
    let document = request.document();
    assert_eq!(document.density, PreferencesDensity::Comfortable);
    assert_eq!(document.locale, PreferencesLocale::Cs);
    let serialized = serde_json::to_value(&document).expect("serialize document");
    let parsed: PreferencesDocument = serde_json::from_value(serialized).expect("round trip");
    assert_eq!(parsed, document);

    let timestamp = Timestamp::parse("2026-12-15T12:34:56.789Z").expect("timestamp");
    let view = AccountPreferencesView::from_document(4, Some(timestamp), document.clone());
    assert_eq!(view.revision, 4);
    assert_eq!(view.updated_at, Some(timestamp));
    let view_json = serde_json::to_value(&view).expect("serialize view");
    assert_eq!(view_json["updated_at"], "2026-12-15T12:34:56.789Z");
    assert_eq!(view_json["custom_themes"][0]["schemaVersion"], 1);
    assert_eq!(view_json["custom_themes"][0]["extends"], "atrium-dark");
    let view_round: AccountPreferencesView =
        serde_json::from_value(view_json).expect("view round trip");
    assert_eq!(view_round.document(), document);

    // Unknown fields are rejected at every strict boundary.
    assert!(
        serde_json::from_value::<UpdatePreferencesRequest>(json!({
            "theme_id": "atrium-dark",
            "unexpected": true
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<LayoutHints>(json!({ "inspector_width": 320, "zoom": 100 }))
            .is_err()
    );
    assert!(
        serde_json::from_value::<ThemeDocument>(json!({
            "schemaVersion": 1,
            "id": "ocean-breeze",
            "name": "Ocean Breeze",
            "extends": "atrium-dark",
            "accent": "#ffffff"
        }))
        .is_err()
    );
    // Unknown enum values fail strict deserialization.
    assert!(serde_json::from_value::<UpdatePreferencesRequest>(json!({ "locale": "de" })).is_err());
    assert!(
        serde_json::from_value::<UpdatePreferencesRequest>(json!({ "density": "loose" })).is_err()
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn validation_reports_paths_codes_and_caps() {
    // Unknown token group/key and wrong-group token.
    let mut theme = extending_theme("ocean-breeze");
    theme.tokens = Some(BTreeMap::from([
        (
            "surfaces".to_owned(),
            json!({ "bg-window-typo": "#000000", "bg-window": "url(https://evil.test)" }),
        ),
        ("borders".to_owned(), json!({ "bg-window": "#000000" })),
        ("extra".to_owned(), json!({ "x": "#ffffff" })),
    ]));
    let document = PreferencesDocument {
        theme_id: "ocean-breeze".to_owned(),
        custom_themes: vec![theme],
        ..PreferencesDocument::default()
    };
    let issues = document.validate().expect_err("invalid theme");
    let has = |path: &str, code: &str| {
        issues
            .iter()
            .any(|issue| issue.path == path && issue.code == code)
    };
    assert!(has(
        "/custom_themes/0/tokens/surfaces/bg-window-typo",
        "unknown_token"
    ));
    assert!(has(
        "/custom_themes/0/tokens/surfaces/bg-window",
        "invalid_color"
    ));
    assert!(has(
        "/custom_themes/0/tokens/borders/bg-window",
        "unknown_token"
    ));
    assert!(has("/custom_themes/0/tokens/extra", "unknown_token_group"));

    // Token kind bounds.
    let mut bad_values = extending_theme("bad-values");
    bad_values.tokens = Some(BTreeMap::from([
        ("surfaces".to_owned(), json!({ "bg-window": "#ggg" })),
        ("radius".to_owned(), json!({ "radius-sm": "3pt" })),
        (
            "shadow".to_owned(),
            json!({ "shadow-panel": "0 0 2px expression(alert(1))" }),
        ),
        (
            "typography".to_owned(),
            json!({ "font-sans": "\"Inter\"; url(x)" }),
        ),
        (
            "motion".to_owned(),
            json!({ "motion-fast": "1m", "motion-ease": "cubic-bezier(2, 0, 0, 1)" }),
        ),
        ("layers".to_owned(), json!({ "z-base": 100_001 })),
    ]));
    let issues = PreferencesDocument {
        theme_id: "bad-values".to_owned(),
        custom_themes: vec![bad_values],
        ..PreferencesDocument::default()
    }
    .validate()
    .expect_err("token bounds");
    for (path, code) in [
        (
            "/custom_themes/0/tokens/surfaces/bg-window",
            "invalid_color",
        ),
        ("/custom_themes/0/tokens/radius/radius-sm", "invalid_length"),
        (
            "/custom_themes/0/tokens/shadow/shadow-panel",
            "invalid_shadow",
        ),
        (
            "/custom_themes/0/tokens/typography/font-sans",
            "invalid_font_family",
        ),
        (
            "/custom_themes/0/tokens/motion/motion-fast",
            "invalid_duration",
        ),
        (
            "/custom_themes/0/tokens/motion/motion-ease",
            "invalid_easing",
        ),
        ("/custom_themes/0/tokens/layers/z-base", "invalid_integer"),
    ] {
        assert!(
            issues
                .iter()
                .any(|issue| issue.path == path && issue.code == code),
            "missing {path} {code}"
        );
    }

    // Complete themes require every token; extends themes may be partial.
    let mut complete = extending_theme("complete-theme");
    complete.extends = None;
    complete.appearance = Some(ThemeAppearance::Dark);
    let issues = PreferencesDocument {
        theme_id: "complete-theme".to_owned(),
        custom_themes: vec![complete],
        ..PreferencesDocument::default()
    }
    .validate()
    .expect_err("missing tokens");
    assert!(issues.iter().any(|issue| {
        issue.path == "/custom_themes/0/tokens/surfaces/bg-panel-raised"
            && issue.code == "missing_token"
    }));
    assert!(
        PreferencesDocument {
            theme_id: "ocean-breeze".to_owned(),
            custom_themes: vec![extending_theme("ocean-breeze")],
            ..PreferencesDocument::default()
        }
        .validate()
        .is_ok()
    );

    // Reserved / duplicate / self-extends / unknown base / missing appearance.
    let mut reserved = extending_theme("atrium-dark");
    assert!(reserved.validate().is_err());
    reserved.id = "system".to_owned();
    assert!(reserved.validate().is_err());
    let mut self_extend = extending_theme("loop-theme");
    self_extend.extends = Some("loop-theme".to_owned());
    assert!(self_extend.validate().is_err());
    let mut unknown_base = extending_theme("custom-base");
    unknown_base.extends = Some("some-other-base".to_owned());
    assert!(unknown_base.validate().is_err());
    let mut missing_appearance = extending_theme("no-appearance");
    missing_appearance.extends = None;
    assert!(missing_appearance.validate().is_err());

    // Caps: theme count, theme byte size, preferences byte size, secret scan, accent/layout.
    let too_many = PreferencesDocument {
        custom_themes: (0..=MAX_CUSTOM_THEMES)
            .map(|index| extending_theme(&format!("theme-{index}")))
            .collect(),
        ..PreferencesDocument::default()
    };
    let issues = too_many.validate().expect_err("too many themes");
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/custom_themes" && issue.code == "too_many")
    );

    let mut secret_theme = extending_theme("secret-theme");
    secret_theme.description = Some("api key atr_pat_TEST_contract_secret".to_owned());
    let issues = PreferencesDocument {
        theme_id: "secret-theme".to_owned(),
        custom_themes: vec![secret_theme],
        ..PreferencesDocument::default()
    }
    .validate()
    .expect_err("secret rejected");
    assert!(issues.iter().any(
        |issue| issue.path == "/custom_themes/0/description" && issue.code == "secret_detected"
    ));

    let invalid_misc = UpdatePreferencesRequest {
        theme_id: "unknown-theme".to_owned(),
        accent_override: Some("not-a-color".to_owned()),
        layout: LayoutHints {
            inspector_width: Some(10),
            inspector_percent: Some(95),
            window_width: Some(10),
            ..LayoutHints::default()
        },
        ..UpdatePreferencesRequest::default()
    };
    let issues = invalid_misc.validate().expect_err("invalid misc");
    for path in [
        "/theme_id",
        "/accent_override",
        "/layout/inspector_width",
        "/layout/inspector_percent",
        "/layout/window_width",
    ] {
        assert!(
            issues.iter().any(|issue| issue.path == path),
            "missing {path}"
        );
    }
}
