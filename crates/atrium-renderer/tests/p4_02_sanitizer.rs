//! P4-02 sanitizer bypass corpus, idempotence and CSP metadata tests.
#![allow(clippy::all, clippy::pedantic)]

use atrium_renderer::sanitize::{
    CSP_HEADER, SanitizeError, is_safe_local_url, sanitize_css, sanitize_css_declarations,
    sanitize_html, sanitize_svg,
};

const CAP: usize = 1024 * 1024;

fn assert_html_idempotent(input: &str) -> String {
    let first = sanitize_html(input, CAP).expect("sanitize html");
    let second = sanitize_html(&first.output, CAP).expect("sanitize html again");
    assert_eq!(
        first.output, second.output,
        "HTML sanitizer must be idempotent"
    );
    assert!(!second.changed);
    first.output
}

fn assert_css_idempotent(input: &str) -> String {
    let first = sanitize_css(input, CAP).expect("sanitize css");
    let second = sanitize_css(&first.output, CAP).expect("sanitize css again");
    assert_eq!(
        first.output, second.output,
        "CSS sanitizer must be idempotent"
    );
    assert!(!second.changed);
    first.output
}

fn assert_svg_idempotent(input: &str) -> String {
    let first = sanitize_svg(input, CAP).expect("sanitize svg");
    let second = sanitize_svg(&first.output, CAP).expect("sanitize svg again");
    assert_eq!(
        first.output, second.output,
        "SVG sanitizer must be idempotent"
    );
    assert!(!second.changed);
    first.output
}

#[test]
fn stripped_declarations_leave_the_document_root_first() {
    let document = "<html><body>Proceed &gt; Shipping</body></html>";
    for prefix in [
        "<!doctype html>",
        "<!DOCTYPE html PUBLIC \"a>b\">",
        "<?xml version='1.0'?>",
    ] {
        assert_eq!(
            assert_html_idempotent(&format!("{prefix}{document}")),
            document
        );
    }
    let svg = "<svg><title>Shipping</title></svg>";
    assert_eq!(
        assert_svg_idempotent(&format!("<?xml version=\"1.0\"?><!DOCTYPE svg>{svg}")),
        svg
    );
    assert_eq!(assert_html_idempotent("ok<!doctype html"), "ok");
    assert_eq!(assert_svg_idempotent("<svg></svg><?xml"), "<svg></svg>");
}

#[test]
fn csp_header_matches_security_baseline() {
    assert_eq!(
        CSP_HEADER,
        "default-src 'none'; img-src 'self' data:; style-src 'self'; font-src 'self'; script-src 'none'; connect-src 'none'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'"
    );
}

#[test]
fn html_strips_scripts_handlers_urls_containers_and_external_resources() {
    let input = r##"<!doctype html>
<html><head>
<title>ignored title</title>
<link rel="stylesheet" href="https://evil.example/x.css">
<meta http-equiv="refresh" content="0;url=https://evil.example">
<style>
@import url("https://evil.example/a.css");
body { background: url(https://evil.example/bg.png); color: red; }
.x { width: expression(alert(1)); behavior: url(x.htc); -moz-binding: url(x.xml); }
</style>
</head><body>
<h1 class="title" data-test="1">Hello &amp; &lt;world&gt;</h1>
<SCRIPT>alert('upper')</SCRIPT>
<script src="app.js"></script><script>alert('nested')</script>
<img src="assets/logo.png" alt="ok" onerror="alert(1)" srcset="https://evil.example/x.png 2x">
<img src="https://evil.example/track.png">
<img src="data:image/png;base64,AAAA">
<img src="//evil.example/x.png">
<img src="/absolute/path.png">
<img src="../escape.png">
<a href="javascript:alert(1)">js</a>
<a href="java&#x73;cript:alert(1)">entity</a>
<a href="  JaVaScRiPt:alert(1)">space</a>
<a href="java&#9;script:alert(1)">tab</a>
<a href="data:text/html;base64,PHNjcmlwdD4=">data</a>
<a href="https://evil.example/page">external</a>
<a href="//evil.example/page">proto-rel</a>
<a href="/absolute">absolute</a>
<a href="docs/page.html">relative</a>
<a href="#section">fragment</a>
<iframe src="https://evil.example"><p>inside iframe</p></iframe>
<object data="https://evil.example/x.swf"><p>inside object</p></object>
<embed src="https://evil.example/x.swf">
<form action="https://evil.example"><button>go</button><input name="x"></form>
<div style="color: blue; background: url(javascript:alert(1)); -moz-binding: url(x)">styled</div>
<svg onload="alert(1)" viewBox="0 0 10 10"><script>alert('svg')</script><foreignObject><iframe src="https://evil.example"></iframe></foreignObject><rect width="10" height="10" fill="url(https://evil.example/x)"/><path d="M0 0 H10" fill="url(#ok)"/></svg>
<!-- secret comment <script>alert(1)</script> -->
<p title="a &amp; b" onclick="x()" srcdoc="<script>x</script>">Text</p>
</body></html>"##;
    let outcome = sanitize_html(input, CAP).expect("sanitize");
    let output = outcome.output.clone();
    let lower = output.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "alert(",
        "onerror",
        "onload",
        "onclick",
        "javascript:",
        "data:image",
        "data:text",
        "https://",
        "http://",
        "//evil",
        "<iframe",
        "<object",
        "<embed",
        "<form",
        "<button",
        "<input",
        "meta http-equiv",
        "<link",
        "evil.example",
        "expression",
        "behavior",
        "-moz-binding",
        "url(https",
        "url(javascript",
        "<foreignobject",
        "srcdoc",
        "srcset",
        "<title",
        "<!--",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden token `{forbidden}` survived in:\n{output}"
        );
    }
    assert!(output.contains("class=\"title\""));
    assert!(output.contains("data-test=\"1\""));
    assert!(output.contains("src=\"assets/logo.png\""));
    assert!(output.contains("href=\"docs/page.html\""));
    assert!(output.contains("href=\"#section\""));
    assert!(output.contains("color: red"));
    assert!(output.contains("color: blue"));
    assert!(output.contains("fill=\"url(#ok)\""));
    assert!(output.contains("&lt;world&gt;"));
    assert!(output.contains("Text"));
    assert!(outcome.removed_count > 0);
    assert!(!outcome.warnings.is_empty());
    assert!(outcome.warnings.len() <= 100);
    let again = assert_html_idempotent(input);
    assert_eq!(again, output);
}

#[test]
fn html_handles_nested_encodings_and_malformed_markup_safely() {
    let cases = [
        r##"<a href="&#106;&#97;&#118;&#97;&#115;&#99;&#114;&#105;&#112;&#116;&#58;alert(1)">x</a>"##,
        r##"<a href="jav&#x09;ascript:alert(1)">x</a>"##,
        r##"<a href="&#x6a;avascript:alert(1)">x</a>"##,
        r##"<IMG SRC=x OnErRoR=alert(1)>"##,
        r##"<div style="width: expression(alert(1))">x</div>"##,
        r##"<style>body{background:\75 rl(https://evil.example/x);color:green}</style>"##,
        r##"<svg><script>alert(1)</script><text>ok</text></svg>"##,
        r##"<a href=" //evil.example/x">x</a>"##,
        r##"<img src="vbscript:msgbox(1)">"##,
    ];
    for input in cases {
        let output = assert_html_idempotent(input);
        let lower = output.to_ascii_lowercase();
        for forbidden in [
            "javascript:",
            "vbscript:",
            "expression",
            "https://",
            "evil.example",
            "onerror",
            "<script",
            "\\75",
            "url(",
        ] {
            assert!(
                !lower.contains(forbidden),
                "bypass token `{forbidden}` survived for {input:?}: {output}"
            );
        }
    }
    // Malformed markup must not panic or emit raw angle brackets from unterminated tags.
    let malformed = "<div title=\"unterminated <script>alert(1)</div><p>text";
    let output = assert_html_idempotent(malformed);
    assert!(!output.to_ascii_lowercase().contains("<script"));
    assert!(sanitize_html("<p>hello</p>", 5).is_err());
    assert_eq!(
        sanitize_html("<p>hello</p>", 5).unwrap_err(),
        SanitizeError::OutputTooLarge
    );
}

#[test]
fn css_strips_imports_urls_expression_behavior_bindings_and_external_fonts() {
    let input = r##"
@import "evil.css";
@import url("https://evil.example/x.css");
@charset "utf-8";
@namespace svg url(http://www.w3.org/2000/svg);
@font-face { font-family: Evil; src: url("https://evil.example/font.woff2"); }
/* url(https://evil.example/comment) */
body {
  color: red;
  background: url(https://evil.example/bg.png);
  background-image: image-set("https://evil.example/x.png" 1x);
  width: expression(alert(1));
  behavior: url(x.htc);
  -moz-binding: url(x.xml);
  font-family: "Safe", sans-serif;
}
.escaped { background: \75 rl(https://evil.example/x); color: green; }
@media (max-width: 600px) {
  .a { color: blue; background: url(x); }
}
@keyframes spin { from { transform: rotate(0deg); } to { transform: rotate(360deg); } }
"##;
    let outcome = sanitize_css(input, CAP).expect("sanitize css");
    let output = outcome.output.clone();
    let lower = output.to_ascii_lowercase();
    for forbidden in [
        "@import",
        "@charset",
        "@namespace",
        "@font-face",
        "url(",
        "expression",
        "behavior",
        "-moz-binding",
        "image-set(",
        "https://",
        "evil.example",
        "\\75",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden CSS token `{forbidden}` survived in:\n{output}"
        );
    }
    assert!(output.contains("color: red"));
    assert!(output.contains("color: green"));
    assert!(output.contains("color: blue"));
    assert!(output.contains("@media"));
    assert!(output.contains("@keyframes"));
    assert!(output.contains("font-family: \"Safe\", sans-serif"));
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("@import"))
    );
    let again = assert_css_idempotent(input);
    assert_eq!(again, output);

    let (declarations, decl_outcome) =
        sanitize_css_declarations("color:red; background:url(x); --custom: 1 !important;", CAP)
            .expect("declarations");
    let lower = declarations.to_ascii_lowercase();
    assert!(!lower.contains("url("));
    assert!(lower.contains("color: red"));
    assert!(lower.contains("--custom: 1 !important"));
    assert!(decl_outcome.removed_count >= 1);
    let (again_declarations, _) = sanitize_css_declarations(&declarations, CAP).unwrap();
    assert_eq!(again_declarations, declarations);
}

#[test]
fn svg_strips_active_content_external_references_and_keeps_safe_shapes() {
    let input = r##"<?xml version="1.0"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 100 100" onload="alert(1)">
  <!-- comment -->
  <script>alert('svg')</script>
  <foreignObject><body xmlns="http://www.w3.org/1999/xhtml"><iframe src="https://evil.example"></iframe></body></foreignObject>
  <defs><linearGradient id="grad"><stop offset="0" stop-color="#14B8A6"/></linearGradient></defs>
  <style>@import url("https://evil.example/x.css"); .a { fill: url(https://evil.example/x); }</style>
  <rect width="10" height="10" fill="url(#grad)" onclick="alert(1)"/>
  <rect width="10" height="10" fill="url(https://evil.example/x)"/>
  <a xlink:href="javascript:alert(1)"><text>click</text></a>
  <use href="https://evil.example/s.svg#x"/>
  <image href="https://evil.example/x.png"/>
  <animate attributeName="href" to="javascript:alert(1)"/>
  <path d="M0 0 H10" stroke="black" fill="none"/>
  <circle cx="5" cy="5" r="3" fill="red"/>
  <text x="1" y="10">Hello</text>
</svg>"##;
    let outcome = sanitize_svg(input, CAP).expect("sanitize svg");
    let output = outcome.output.clone();
    let lower = output.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "alert(",
        "onload",
        "onclick",
        "<foreignobject",
        "evil.example",
        "https://",
        "javascript:",
        "@import",
        "url(https",
        "<iframe",
        "<image",
        "<animate",
        "xlink:href",
        "<?xml",
        "<!doctype",
        "<!--",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden SVG token `{forbidden}` survived in:\n{output}"
        );
    }
    assert!(output.contains("viewBox=\"0 0 100 100\""));
    assert!(output.contains("fill=\"url(#grad)\""));
    assert!(output.contains("<path"));
    assert!(output.contains("<circle"));
    assert!(output.contains("Hello"));
    assert!(output.contains("<linearGradient"));
    assert!(outcome.removed_count > 0);
    assert!(!outcome.warnings.is_empty());
    let again = assert_svg_idempotent(input);
    assert_eq!(again, output);
    assert!(sanitize_svg("<svg><path/></svg>", 5).is_err());
}

#[test]
fn local_url_rule_rejects_schemes_absolute_and_traversal() {
    for good in [
        "assets/logo.png",
        "styles/site.css",
        "./styles/site.css",
        "docs/page.html?x=1#top",
        "#section",
    ] {
        assert!(is_safe_local_url(good, true), "should allow {good}");
    }
    for bad in [
        "",
        "/absolute",
        "//evil.example/x",
        "\\\\server\\share",
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "data:text/html,x",
        "http://evil.example",
        "https://evil.example",
        "mailto:a@b.c",
        "file:///etc/passwd",
        "../escape.png",
        "a/../../escape.png",
        "assets\\logo.png",
        "java\tscript:alert(1)",
    ] {
        assert!(!is_safe_local_url(bad, true), "should reject {bad:?}");
    }
    assert!(!is_safe_local_url("#section", false));
}
#[test]
fn local_raster_css_is_inert_and_survives_resanitization() {
    let input = r#"a { background: url("../logo.png?v=2#icon") center; }
        b { background: url(logo.png?token=private); }
        c { background: url(https://invalid.test/logo.png); }"#;
    let output = sanitize_css(input, CAP).unwrap().output;
    assert!(output.contains("var(--atrium-raster-2e2e2f6c6f676f2e706e67) center"));
    assert_eq!(output.matches("--atrium-raster-").count(), 1);
    assert!(!output.contains("url("));
    assert_eq!(sanitize_css(&output, CAP).unwrap().output, output);
    let html = assert_html_idempotent(
        r#"<link rel="stylesheet" href="styles.css?v=2#base" media="print"><img src="logo.png?token=private"><div style="background:url(logo.png?v=2)"></div>"#,
    );
    assert!(html.contains("href=\"styles.css?v=2#base\" media=\"print\""));
    assert!(html.contains("var(--atrium-raster-6c6f676f2e706e67)"));
    assert!(!html.contains("private"));
}
