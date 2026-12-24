//! Central allowlist sanitizer for preview HTML, CSS and SVG artifacts.
//!
//! These functions are deterministic, idempotent and never perform network or filesystem access.
//! They are the single sanitizer authority shared by the renderer orchestrator, the `static-html`
//! adapter and preview serving (P4-07):
//!
//! - HTML: allowlisted elements/attributes; strips `<script>`, event handlers, `javascript:`/
//!   `data:`/external URLs, iframes/objects/embeds/forms, meta refresh, `srcdoc` and unsafe
//!   attributes; inline `<style>` and `style="..."` are sanitized with the CSS sanitizer and
//!   inline `<svg>` is sanitized with the SVG sanitizer.
//! - CSS: strips comments, `@import`, `@font-face`, `url()`, `expression()`, `behavior`,
//!   `-moz-binding`, `javascript:`/`data:` values and external fonts; keeps safe at-rules
//!   (`@media`, `@supports`, `@layer`, `@keyframes`).
//! - SVG: strips scripts, `foreignObject`, external references, event attributes, animation
//!   elements, `style` with unsafe declarations and `href`/`xlink:href` outside local `#id`s.
//!
//! Untrusted preview content must still be served with the restrictive [`CSP_HEADER`] and a
//! sandboxed iframe without `allow-scripts`/`allow-same-origin`; sanitization is defense in depth,
//! not the only boundary.

use std::collections::BTreeSet;

use atrium_contracts::renderer::RENDER_PREVIEW_CSP;

/// Exact restrictive preview CSP baseline (`docs/SECURITY.md` §4.5).
pub const CSP_HEADER: &str = RENDER_PREVIEW_CSP;
/// Maximum number of unique warnings recorded per sanitization call.
pub const MAX_SANITIZER_WARNINGS: usize = 100;
/// Maximum CSS recursion depth before dropping nested blocks.
const MAX_CSS_DEPTH: usize = 32;
/// Default sanitizer output cap (16 MiB).
pub const DEFAULT_SANITIZER_MAX_BYTES: usize = 16 * 1024 * 1024;

/// Sanitizer error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SanitizeError {
    /// Output would exceed the configured byte cap.
    #[error("sanitized output exceeds the configured byte cap")]
    OutputTooLarge,
}

/// Deterministic sanitization outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizeOutcome {
    /// Sanitized output text.
    pub output: String,
    /// Deduplicated bounded warnings in first-occurrence order.
    pub warnings: Vec<String>,
    /// Number of removed elements/attributes/declarations.
    pub removed_count: u64,
    /// True when output differs from input.
    pub changed: bool,
}

struct Sanitizer {
    output: String,
    warnings: Vec<String>,
    warning_set: BTreeSet<String>,
    removed: u64,
    max_bytes: usize,
    overflow: bool,
}

impl Sanitizer {
    fn new(max_bytes: usize) -> Self {
        Self {
            output: String::new(),
            warnings: Vec::new(),
            warning_set: BTreeSet::new(),
            removed: 0,
            max_bytes,
            overflow: false,
        }
    }

    fn push_str(&mut self, text: &str) {
        if self.overflow {
            return;
        }
        if self.output.len().saturating_add(text.len()) > self.max_bytes {
            self.overflow = true;
            return;
        }
        self.output.push_str(text);
    }

    fn push_char(&mut self, ch: char) {
        if self.overflow {
            return;
        }
        if self.output.len().saturating_add(ch.len_utf8()) > self.max_bytes {
            self.overflow = true;
            return;
        }
        self.output.push(ch);
    }

    fn push(&mut self, ch: char) {
        self.push_char(ch);
    }

    fn removed(&mut self, warning: impl Into<String>) {
        self.removed = self.removed.saturating_add(1);
        let warning = warning.into();
        if self.warnings.len() < MAX_SANITIZER_WARNINGS && self.warning_set.insert(warning.clone())
        {
            self.warnings.push(warning);
        }
    }

    fn finish(self, input: &str) -> Result<SanitizeOutcome, SanitizeError> {
        if self.overflow {
            return Err(SanitizeError::OutputTooLarge);
        }
        let changed = self.output != input;
        Ok(SanitizeOutcome {
            output: self.output,
            warnings: self.warnings,
            removed_count: self.removed,
            changed,
        })
    }
}

/// Sanitizes an HTML document/fragment with the strict preview allowlist.
///
/// # Errors
///
/// Returns [`SanitizeError::OutputTooLarge`] when sanitized output exceeds `max_output_bytes`.
#[allow(clippy::too_many_lines)]
pub fn sanitize_html(
    input: &str,
    max_output_bytes: usize,
) -> Result<SanitizeOutcome, SanitizeError> {
    let mut state = Sanitizer::new(max_output_bytes);
    let mut index = 0usize;
    let bytes = input.as_bytes();
    while index < bytes.len() {
        if bytes[index] != b'<' {
            let next = memchr_byte(bytes, b'<', index).unwrap_or(bytes.len());
            let text = &input[index..next];
            let decoded = decode_html_entities(text);
            state.push_str(&escape_html_text(&decoded));
            index = next;
            continue;
        }
        let rest = &input[index..];
        if rest.starts_with("<!--") {
            state.removed("removed HTML comment");
            index = find_comment_end(input, index).unwrap_or(bytes.len());
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            state.removed("removed HTML declaration/processing instruction");
            index = after_declaration(input, index);
            continue;
        }
        if rest.starts_with("</") {
            let after = &input[index + 2..];
            let name_len = after
                .bytes()
                .take_while(|byte| is_tag_name_byte(*byte))
                .count();
            if name_len == 0 {
                state.push_str("&lt;");
                index += 1;
                continue;
            }
            let name = after[..name_len].to_ascii_lowercase();
            let end = find_tag_end(input, index + 2).unwrap_or(bytes.len());
            if is_allowed_html_tag(&name) && !is_html_void(&name) {
                state.push_str("</");
                state.push_str(&name);
                state.push('>');
            }
            index = end.saturating_add(1).min(bytes.len());
            continue;
        }
        // Opening tag.
        let after_lt = index + 1;
        let name_len = input[after_lt..]
            .bytes()
            .take_while(|byte| is_tag_name_byte(*byte))
            .count();
        if name_len == 0 || !input.as_bytes()[after_lt].is_ascii_alphabetic() {
            state.push_str("&lt;");
            index += 1;
            continue;
        }
        let raw_name = &input[after_lt..after_lt + name_len];
        let name = raw_name.to_ascii_lowercase();
        let Some((attributes, self_closing, tag_end)) = parse_html_tag(input, after_lt + name_len)
        else {
            // Unterminated tag: escape the remainder as text.
            let remainder = &input[index..];
            state.push_str(&escape_html_text(&decode_html_entities(remainder)));
            break;
        };

        if name == "script" {
            state.removed("removed <script> element");
            index = if self_closing {
                tag_end + 1
            } else {
                skip_raw_element(input, tag_end + 1, "script")
            };
            continue;
        }
        if name == "style" {
            let (content, next_index) = if self_closing {
                (String::new(), tag_end + 1)
            } else {
                let (content, end) = extract_raw_element(input, tag_end + 1, "style");
                (content, end)
            };
            match sanitize_css(&content, state.max_bytes.saturating_sub(state.output.len())) {
                Ok(css) => {
                    state.removed += css.removed_count;
                    for warning in css.warnings {
                        state.removed(format!("style: {warning}"));
                    }
                    if !css.output.is_empty() {
                        state.push_str("<style>");
                        state.push_str(&css.output);
                        state.push_str("</style>");
                    }
                }
                Err(_) => state.overflow = true,
            }
            index = next_index;
            continue;
        }
        if name == "svg" {
            let (end_index, raw_slice) = if self_closing {
                (tag_end + 1, &input[index..=tag_end])
            } else {
                let Some((end, slice)) = extract_inline_svg(input, index, tag_end) else {
                    state.removed("removed unterminated <svg> element");
                    break;
                };
                (end, slice)
            };
            match sanitize_svg(
                raw_slice,
                state.max_bytes.saturating_sub(state.output.len()),
            ) {
                Ok(svg) => {
                    state.removed += svg.removed_count;
                    for warning in svg.warnings {
                        state.removed(format!("svg: {warning}"));
                    }
                    state.push_str(&svg.output);
                }
                Err(_) => state.overflow = true,
            }
            index = end_index;
            continue;
        }
        if name == "link" {
            let mut is_stylesheet = false;
            let mut href: Option<String> = None;
            let mut media: Option<String> = None;
            let mut rejected = false;
            for (attr_name, raw_value) in &attributes {
                let attr_lower = attr_name.to_ascii_lowercase();
                if attr_lower.starts_with("on") {
                    rejected = true;
                    continue;
                }
                let decoded = decode_html_entities(raw_value);
                match attr_lower.as_str() {
                    "rel" => is_stylesheet = decoded.trim().eq_ignore_ascii_case("stylesheet"),
                    "href" => {
                        if is_safe_local_url(&decoded, false) && asset_path(&decoded).is_some() {
                            href = Some(decoded.trim().to_owned());
                        } else {
                            rejected = true;
                        }
                    }
                    "media" => {
                        if is_safe_numeric_attr(&decoded) || is_safe_media_query(&decoded) {
                            media = Some(decoded.trim().to_owned());
                        } else {
                            rejected = true;
                        }
                    }
                    _ => rejected = true,
                }
            }
            if is_stylesheet
                && !rejected
                && let Some(href) = href
                && !href.is_empty()
            {
                state.push_str("<link rel=\"stylesheet\" href=\"");
                state.push_str(&escape_attr(&href));
                state.push('"');
                if let Some(media) = media {
                    state.push_str(" media=\"");
                    state.push_str(&escape_attr(&media));
                    state.push('"');
                }
                state.push('>');
            } else {
                state.removed("removed unsafe or external <link> element");
            }
            index = tag_end + 1;
            continue;
        }
        if is_void_drop_tag(&name) {
            state.removed(format!("removed <{name}> element"));
            index = tag_end + 1;
            continue;
        }
        if should_drop_with_content(&name) {
            state.removed(format!("removed <{name}> element"));
            index = if self_closing {
                tag_end + 1
            } else {
                skip_raw_element(input, tag_end + 1, &name)
            };
            continue;
        }
        if !is_allowed_html_tag(&name) {
            state.removed(format!("removed <{name}> element"));
            index = tag_end + 1;
            continue;
        }

        let mut emitted_attrs: Vec<(String, String)> = Vec::new();
        for (attr_name, raw_value) in attributes {
            let attr_lower = attr_name.to_ascii_lowercase();
            if attr_lower.starts_with("on") {
                state.removed("removed event handler attribute");
                continue;
            }
            if is_dangerous_html_attr(&attr_lower) {
                state.removed(format!("removed attribute `{attr_lower}`"));
                continue;
            }
            if attr_lower == "srcset" || attr_lower == "imagesrcset" {
                state.removed("removed srcset attribute");
                continue;
            }
            let decoded = decode_html_entities(&raw_value);
            if !is_allowed_html_attr(&name, &attr_lower) {
                state.removed(format!("removed attribute `{attr_lower}`"));
                continue;
            }
            if matches!(attr_lower.as_str(), "href" | "src") {
                if !is_safe_local_url(&decoded, attr_lower == "href")
                    || asset_path(&decoded).is_none()
                {
                    state.removed("stripped unsafe or external URL");
                    continue;
                }
                let normalized = decoded.trim().to_owned();
                if normalized.is_empty() {
                    state.removed("removed empty URL attribute");
                    continue;
                }
                if !emitted_attrs.iter().any(|(name, _)| name == &attr_lower) {
                    emitted_attrs.push((attr_lower, normalized));
                }
                continue;
            }
            if attr_lower == "style" {
                match sanitize_css_declarations(
                    &decoded,
                    state.max_bytes.saturating_sub(state.output.len()),
                ) {
                    Ok((declarations, css_outcome)) => {
                        state.removed += css_outcome.removed_count;
                        for warning in css_outcome.warnings {
                            state.removed(format!("style attribute: {warning}"));
                        }
                        if !declarations.is_empty()
                            && !emitted_attrs.iter().any(|(name, _)| name == &attr_lower)
                        {
                            emitted_attrs.push((attr_lower, declarations));
                        }
                    }
                    Err(_) => state.overflow = true,
                }
                continue;
            }
            if is_numeric_html_attr(&attr_lower) && !is_safe_numeric_attr(&decoded) {
                state.removed("removed invalid numeric attribute");
                continue;
            }
            if !emitted_attrs.iter().any(|(name, _)| name == &attr_lower) {
                emitted_attrs.push((attr_lower, decoded.trim().to_owned()));
            }
        }

        state.push_str("<");
        state.push_str(&name);
        for (attr_name, value) in emitted_attrs {
            state.push(' ');
            state.push_str(&attr_name);
            state.push_str("=\"");
            state.push_str(&escape_attr(&value));
            state.push('"');
        }
        if self_closing && is_html_void(&name) {
            // Canonical void tags have no XML slash.
        }
        state.push('>');
        index = tag_end + 1;
    }
    state.finish(input)
}

fn is_tag_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':')
}

fn memchr_byte(bytes: &[u8], needle: u8, start: usize) -> Option<usize> {
    bytes
        .get(start..)?
        .iter()
        .position(|byte| *byte == needle)
        .map(|offset| start + offset)
}

fn find_comment_end(input: &str, start: usize) -> Option<usize> {
    input[start + 4..]
        .find("-->")
        .map(|offset| start + 4 + offset + 3)
}

// A stray `>` would be escaped as text before the root, so upload inspection
// would classify the sanitized document as plain text.
fn after_declaration(input: &str, start: usize) -> usize {
    find_tag_end(input, start + 2).map_or(input.len(), |end| end + 1)
}

fn find_tag_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == active {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(index);
        }
        index += 1;
    }
    None
}

type HtmlAttributes = Vec<(String, String)>;

fn parse_html_tag(input: &str, start: usize) -> Option<(HtmlAttributes, bool, usize)> {
    let bytes = input.as_bytes();
    let mut attributes = Vec::new();
    let mut index = start;
    let mut self_closing = false;
    loop {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            return None;
        }
        if bytes[index] == b'>' {
            return Some((attributes, self_closing, index));
        }
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'>') {
            self_closing = true;
            return Some((attributes, self_closing, index + 1));
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && !matches!(bytes[index], b'=' | b'>' | b'/')
        {
            index += 1;
        }
        if index == name_start {
            index += 1;
            continue;
        }
        let name = input[name_start..index].to_owned();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let value = if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index >= bytes.len() {
                return None;
            }
            if bytes[index] == b'"' || bytes[index] == b'\'' {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                if index >= bytes.len() {
                    return None;
                }
                let value = input[value_start..index].to_owned();
                index += 1;
                value
            } else {
                let value_start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && !matches!(bytes[index], b'>')
                {
                    index += 1;
                }
                input[value_start..index].to_owned()
            }
        } else {
            String::new()
        };
        if !name.is_empty() {
            attributes.push((name, value));
        }
        if index >= bytes.len() {
            return None;
        }
    }
}

fn skip_raw_element(input: &str, start: usize, name: &str) -> usize {
    let (_, end) = extract_raw_element(input, start, name);
    end
}

fn extract_raw_element(input: &str, start: usize, name: &str) -> (String, usize) {
    let lower = input[start..].to_ascii_lowercase();
    let needle = format!("</{name}");
    if let Some(offset) = lower.find(&needle) {
        let close_start = start + offset;
        let content = input[start..close_start].to_owned();
        let close_end = input[close_start..]
            .find('>')
            .map_or(input.len(), |idx| close_start + idx + 1);
        (content, close_end)
    } else {
        (input[start..].to_owned(), input.len())
    }
}

fn extract_inline_svg(input: &str, start: usize, tag_end: usize) -> Option<(usize, &str)> {
    let lower = input[tag_end + 1..].to_ascii_lowercase();
    let offset = lower.find("</svg")?;
    let close_start = tag_end + 1 + offset;
    let close_end = input[close_start..]
        .find('>')
        .map(|idx| close_start + idx + 1)?;
    Some((close_end, &input[start..close_end]))
}

fn is_void_drop_tag(name: &str) -> bool {
    matches!(
        name,
        "meta"
            | "base"
            | "input"
            | "param"
            | "source"
            | "track"
            | "embed"
            | "frame"
            | "area"
            | "keygen"
    )
}

fn is_safe_media_query(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    !lower.is_empty()
        && lower.len() <= 120
        && lower.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b' ' | b'-' | b'(' | b')' | b':' | b'.' | b',' | b'/' | b'_'
                )
        })
        && !lower.contains("url")
        && !lower.contains("expression")
}

fn should_drop_with_content(name: &str) -> bool {
    matches!(
        name,
        "iframe"
            | "object"
            | "applet"
            | "noscript"
            | "template"
            | "textarea"
            | "select"
            | "option"
            | "frameset"
            | "noframes"
            | "form"
            | "title"
            | "video"
            | "audio"
    )
}

fn is_allowed_html_tag(name: &str) -> bool {
    matches!(
        name,
        "html"
            | "head"
            | "body"
            | "div"
            | "span"
            | "p"
            | "a"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ul"
            | "ol"
            | "li"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "main"
            | "nav"
            | "aside"
            | "strong"
            | "em"
            | "b"
            | "i"
            | "u"
            | "s"
            | "small"
            | "code"
            | "pre"
            | "blockquote"
            | "hr"
            | "br"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "th"
            | "td"
            | "caption"
            | "colgroup"
            | "col"
            | "img"
            | "figure"
            | "figcaption"
            | "dl"
            | "dt"
            | "dd"
            | "details"
            | "summary"
            | "mark"
            | "sub"
            | "sup"
            | "kbd"
            | "samp"
            | "var"
            | "time"
            | "abbr"
            | "cite"
            | "q"
            | "del"
            | "ins"
            | "address"
            | "label"
            | "fieldset"
            | "legend"
            | "button"
    )
}

fn is_html_void(name: &str) -> bool {
    matches!(name, "br" | "hr" | "img" | "col")
}

fn is_dangerous_html_attr(name: &str) -> bool {
    matches!(
        name,
        "srcdoc"
            | "formaction"
            | "action"
            | "poster"
            | "background"
            | "ping"
            | "manifest"
            | "codebase"
            | "archive"
            | "data"
            | "dynsrc"
            | "lowsrc"
            | "http-equiv"
            | "content"
            | "target"
            | "xlink:href"
            | "xmlns"
    )
}

fn is_allowed_html_attr(tag: &str, attr: &str) -> bool {
    if matches!(
        attr,
        "class" | "id" | "title" | "lang" | "dir" | "role" | "hidden" | "style"
    ) || attr.starts_with("aria-")
        || attr.starts_with("data-")
    {
        return true;
    }
    match tag {
        "a" => matches!(attr, "href" | "name" | "rel"),
        "img" => matches!(
            attr,
            "src" | "alt" | "width" | "height" | "loading" | "decoding"
        ),
        "th" | "td" => matches!(attr, "colspan" | "rowspan" | "scope" | "headers"),
        "ol" => matches!(attr, "start" | "reversed" | "type"),
        "li" => attr == "value",
        "time" => attr == "datetime",
        "details" => attr == "open",
        "button" => matches!(attr, "type" | "disabled"),
        "col" | "colgroup" => attr == "span",
        _ => false,
    }
}

fn is_numeric_html_attr(attr: &str) -> bool {
    matches!(
        attr,
        "width" | "height" | "colspan" | "rowspan" | "start" | "value" | "span"
    )
}

fn is_safe_numeric_attr(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 16
        && trimmed
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch == '%' || ch == '.')
}

fn escape_html_text(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            _ => output.push(ch),
        }
    }
    output
}

fn escape_attr(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '"' => output.push_str("&quot;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '\'' => output.push_str("&#39;"),
            _ => output.push(ch),
        }
    }
    output
}

fn decode_html_entities(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            let next = memchr_byte(bytes, b'&', index).unwrap_or(bytes.len());
            output.push_str(&input[index..next]);
            index = next;
            continue;
        }
        if let Some(relative) = input[index + 1..].find(';') {
            let entity = &input[index + 1..index + 1 + relative];
            if entity.len() <= 32
                && let Some(ch) = decode_entity(entity)
            {
                output.push(ch);
                index += relative + 2;
                continue;
            }
        }
        output.push('&');
        index += 1;
    }
    output
}

fn decode_entity(entity: &str) -> Option<char> {
    if let Some(numeric) = entity.strip_prefix('#') {
        let value = if let Some(hex) = numeric.strip_prefix(|ch| ch == 'x' || ch == 'X') {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            numeric.parse::<u32>().ok()?
        };
        return char::from_u32(value).or(Some('\u{FFFD}'));
    }
    let lower = entity.to_ascii_lowercase();
    let ch = match lower.as_str() {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" | "#39" => '\'',
        "nbsp" => '\u{00A0}',
        "colon" => ':',
        "sol" | "frasl" => '/',
        "bsol" => '\\',
        "lpar" => '(',
        "rpar" => ')',
        "period" => '.',
        "comma" => ',',
        "excl" => '!',
        "num" => '#',
        "percnt" => '%',
        "Tab" | "tab" => '\t',
        "NewLine" | "newline" => '\n',
        _ => return None,
    };
    Some(ch)
}

/// Returns true when a URL attribute points only at a relative local asset or (`allow_fragment`)
/// a local `#fragment`. Any scheme, protocol-relative URL, absolute path, backslash or parent
/// traversal is rejected.
#[must_use]
pub fn is_safe_local_url(value: &str, allow_fragment: bool) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return false;
    }
    if let Some(fragment) = trimmed.strip_prefix('#') {
        return allow_fragment
            && !fragment.is_empty()
            && fragment
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ':' | '.'));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains('\\') {
        return false;
    }
    let compact: String = trimmed
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    for marker in [
        "javascript:",
        "vbscript:",
        "data:",
        "file:",
        "http:",
        "https:",
        "ftp:",
        "mailto:",
        "blob:",
        "about:",
    ] {
        if compact.contains(marker) {
            return false;
        }
    }
    let path_part = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    if path_part.is_empty() {
        return false;
    }
    let first_segment = path_part.split('/').next().unwrap_or(path_part);
    if first_segment.contains(':') {
        return false;
    }
    if path_part.split('/').any(|segment| segment == "..") {
        return false;
    }
    true
}

/// Sanitizes CSS with the strict allowlist (declarations/rules only, no network fetches).
///
/// # Errors
///
/// Returns [`SanitizeError::OutputTooLarge`] when output exceeds `max_output_bytes`.
pub fn sanitize_css(
    input: &str,
    max_output_bytes: usize,
) -> Result<SanitizeOutcome, SanitizeError> {
    let mut state = Sanitizer::new(max_output_bytes);
    let without_comments = strip_css_comments(input, &mut state);
    sanitize_css_rules(&without_comments, 0, &mut state);
    state.finish(input)
}

/// Sanitizes a CSS declaration list (for inline `style="..."` attributes).
///
/// # Errors
///
/// Returns [`SanitizeError::OutputTooLarge`] when output exceeds `max_output_bytes`.
pub fn sanitize_css_declarations(
    input: &str,
    max_output_bytes: usize,
) -> Result<(String, SanitizeOutcome), SanitizeError> {
    let mut state = Sanitizer::new(max_output_bytes);
    let without_comments = strip_css_comments(input, &mut state);
    let declarations = sanitize_declaration_list(&without_comments, &mut state);
    let outcome = state.finish(input)?;
    Ok((declarations, outcome))
}

fn strip_css_comments(input: &str, state: &mut Sanitizer) -> String {
    let mut output = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut index = 0usize;
    let mut quote: Option<char> = None;
    let mut removed_comment = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            let ch = input[index..].chars().next().unwrap_or('\u{FFFD}');
            output.push(ch);
            index += ch.len_utf8();
            if ch == '\\' && index < bytes.len() {
                let escaped = input[index..].chars().next().unwrap_or('\u{FFFD}');
                output.push(escaped);
                index += escaped.len_utf8();
            } else if ch == active {
                quote = None;
            }
            continue;
        }
        if byte == b'"' || byte == b'\'' {
            quote = Some(char::from(byte));
            output.push(char::from(byte));
            index += 1;
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            let end = input[index + 2..]
                .find("*/")
                .map_or(bytes.len(), |offset| index + 2 + offset + 2);
            let comment = &input[index + 2..end.saturating_sub(2).max(index + 2)];
            if css_text_is_dangerous(comment) {
                removed_comment = true;
            }
            index = end;
            continue;
        }
        let ch = input[index..].chars().next().unwrap_or('\u{FFFD}');
        output.push(ch);
        index += ch.len_utf8();
    }
    if removed_comment {
        state.removed("stripped CSS comment with unsafe content");
    }
    output
}

fn css_text_is_dangerous(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    let unescaped = decode_css_escapes(&lowered);
    for candidate in [lowered, unescaped] {
        let compact: String = candidate
            .chars()
            .filter(|ch| !ch.is_ascii_whitespace() && !ch.is_control())
            .collect();
        for marker in CSS_DANGEROUS_MARKERS {
            if compact.contains(marker) {
                return true;
            }
        }
    }
    false
}

const CSS_DANGEROUS_MARKERS: &[&str] = &[
    "url(",
    "expression(",
    "javascript:",
    "vbscript:",
    "data:",
    "behavior:",
    "-moz-binding",
    "@import",
    "image-set(",
    "-webkit-image-set(",
    "cross-fade(",
    "element(",
    "-o-link",
];

fn decode_css_escapes(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            output.push(ch);
            continue;
        }
        let Some(next) = chars.next() else {
            break;
        };
        if next == '\n' || next == '\r' || next == '\u{000c}' {
            continue;
        }
        if next.is_ascii_hexdigit() {
            let mut hex = String::new();
            hex.push(next);
            while hex.len() < 6 {
                match chars.peek() {
                    Some(candidate) if candidate.is_ascii_hexdigit() => {
                        hex.push(*candidate);
                        chars.next();
                    }
                    _ => break,
                }
            }
            if matches!(chars.peek(), Some(c) if c.is_ascii_whitespace()) {
                chars.next();
            }
            if let Ok(value) = u32::from_str_radix(&hex, 16)
                && let Some(decoded) = char::from_u32(value)
            {
                output.push(decoded);
            }
            continue;
        }
        output.push(next);
    }
    output
}

fn sanitize_css_rules(input: &str, depth: usize, state: &mut Sanitizer) {
    if depth > MAX_CSS_DEPTH {
        state.removed("dropped deeply nested CSS");
        return;
    }
    let bytes = input.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        // Skip whitespace at top level.
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let Some(delimiter) = find_css_delimiter(input, index, true) else {
            let rest = input[index..].trim();
            if !rest.is_empty() {
                handle_css_statement(rest, state);
            }
            break;
        };
        let prelude = input[index..delimiter.index].trim();
        if delimiter.byte == b';' {
            handle_css_statement(prelude, state);
            index = delimiter.index + 1;
            continue;
        }
        // Block: find the matching closing brace.
        let Some(block_end) = find_matching_brace(input, delimiter.index + 1) else {
            state.removed("dropped unterminated CSS rule");
            break;
        };
        let block_content = &input[delimiter.index + 1..block_end];
        if prelude.starts_with('@') {
            let lower = prelude.to_ascii_lowercase();
            let at_name: String = lower
                .trim_start_matches('@')
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
                .collect();
            if matches!(
                at_name.as_str(),
                "import" | "font-face" | "charset" | "namespace" | "document" | "page"
            ) {
                state.removed(format!("stripped @{at_name} rule"));
            } else if matches!(
                at_name.as_str(),
                "media" | "supports" | "layer" | "keyframes" | "-webkit-keyframes" | "container"
            ) && !css_text_is_dangerous(prelude)
            {
                let sanitized_prelude = collapse_css_whitespace(prelude);
                state.push_str(&sanitized_prelude);
                state.push('{');
                sanitize_css_rules(block_content, depth + 1, state);
                state.push('}');
            } else {
                state.removed("stripped unsupported CSS at-rule");
            }
            index = block_end + 1;
            continue;
        }
        if prelude.is_empty() || css_text_is_dangerous(prelude) || prelude.contains('<') {
            state.removed("stripped unsafe CSS selector/rule");
            index = block_end + 1;
            continue;
        }
        let normalized_prelude = collapse_css_whitespace(prelude);
        if has_top_level_brace(block_content) {
            let mut nested_state =
                Sanitizer::new(state.max_bytes.saturating_sub(state.output.len()));
            sanitize_css_rules(block_content, depth + 1, &mut nested_state);
            state.removed += nested_state.removed;
            for warning in nested_state.warnings {
                state.removed(warning);
            }
            if !nested_state.output.is_empty() {
                state.push_str(&normalized_prelude);
                state.push('{');
                state.push_str(&nested_state.output);
                state.push('}');
            }
        } else {
            let declarations = sanitize_declaration_list(block_content, state);
            if !declarations.is_empty() {
                state.push_str(&normalized_prelude);
                state.push('{');
                state.push_str(&declarations);
                state.push('}');
            }
        }
        index = block_end + 1;
    }
}

fn handle_css_statement(prelude: &str, state: &mut Sanitizer) {
    let trimmed = prelude.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed.starts_with('@') {
        let lower = trimmed.to_ascii_lowercase();
        let at_name: String = lower
            .trim_start_matches('@')
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
            .collect();
        if at_name == "import" || at_name == "charset" || at_name == "namespace" {
            state.removed(format!("stripped @{at_name} rule"));
        } else if at_name == "layer" && !css_text_is_dangerous(trimmed) {
            state.push_str(&collapse_css_whitespace(trimmed));
            state.push(';');
        } else {
            state.removed("stripped unsupported CSS at-rule statement");
        }
    } else if !trimmed.is_empty() {
        state.removed("stripped stray CSS text");
    }
}

fn has_top_level_brace(content: &str) -> bool {
    find_top_level_brace(content).is_some()
}

fn find_top_level_brace(content: &str) -> Option<usize> {
    let bytes = content.as_bytes();
    let mut index = 0usize;
    let mut quote: Option<u8> = None;
    let mut paren_depth = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == active {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'(' => paren_depth += 1,
                b')' => paren_depth = paren_depth.saturating_sub(1),
                b'{' if paren_depth == 0 => return Some(index),
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn asset_path(reference: &str) -> Option<&str> {
    let (main, fragment) = reference.split_once('#').unwrap_or((reference, ""));
    let (path, query) = main.split_once('?').unwrap_or((main, ""));
    let simple = |s: &str| {
        s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    };
    if fragment.len() > 128 || !fragment.split(':').all(simple) {
        return None;
    }
    if !query.is_empty() {
        let version = query.strip_prefix("v=")?;
        if version.is_empty() || version.len() > 64 || !simple(version) {
            return None;
        }
    }
    Some(path)
}

// Keep network-capable CSS out of sanitized output. The desktop can resolve the
// inert marker against the stylesheet's own manifest, including sibling folders.
fn inert_rasters(value: &str) -> Option<String> {
    use std::fmt::Write;
    let lower = value.to_ascii_lowercase();
    let mut output = String::new();
    let mut cursor = 0;
    while let Some(index) = lower[cursor..].find("url(") {
        let start = cursor + index;
        output.push_str(&value[cursor..start]);
        let (raw, rest) = value[start + 4..].split_once(')')?;
        let raw = raw.trim();
        let reference = match raw.as_bytes().first()? {
            b'"' => raw.strip_prefix('"')?.strip_suffix('"')?,
            b'\'' => raw.strip_prefix('\'')?.strip_suffix('\'')?,
            _ => raw,
        };
        let path = asset_path(reference)?;
        if path.len() > 1024
            || path.starts_with('/')
            || !path
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"./_-".contains(&c))
            || !matches!(
                path.rsplit_once('.')?.1.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            )
        {
            return None;
        }
        output.push_str("var(--atrium-raster-");
        for byte in path.bytes() {
            write!(output, "{byte:02x}").ok()?;
        }
        output.push(')');
        cursor = value.len() - rest.len();
    }
    output.push_str(&value[cursor..]);
    Some(output)
}

fn sanitize_declaration_list(content: &str, state: &mut Sanitizer) -> String {
    let mut output = String::new();
    let mut pieces = Vec::new();
    split_top_level(content, b';', &mut pieces);
    for piece in pieces {
        let declaration = piece.trim();
        if declaration.is_empty() {
            continue;
        }
        let mut split = Vec::new();
        split_first_top_level(declaration, b':', &mut split);
        let Some(property) = split.first() else {
            continue;
        };
        let Some(value) = split.get(1) else {
            state.removed("stripped malformed CSS declaration");
            continue;
        };
        let property = property.trim();
        let value = value.trim();
        if property.is_empty() || !is_valid_css_property(property) {
            state.removed("stripped invalid CSS property");
            continue;
        }
        if value.contains('{') || value.contains('}') || value.contains('<') {
            state.removed("stripped unsafe CSS value");
            continue;
        }
        let Some(resolved) = inert_rasters(value) else {
            state.removed("stripped unsafe CSS asset");
            continue;
        };
        let value = resolved.as_str();
        let combined = format!("{property}:{value}");
        if css_text_is_dangerous(&combined) {
            state.removed("stripped unsafe CSS declaration");
            continue;
        }
        if value.is_empty() {
            continue;
        }
        if !output.is_empty() {
            output.push(' ');
        }
        output.push_str(property);
        output.push_str(": ");
        output.push_str(&collapse_css_whitespace(value));
        output.push(';');
    }
    output
}

fn is_valid_css_property(property: &str) -> bool {
    if property.is_empty() || property.len() > 64 {
        return false;
    }
    let mut chars = property.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '-' || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn collapse_css_whitespace(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut last_space = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_whitespace() {
            if !last_space {
                output.push(' ');
            }
            last_space = true;
        } else {
            output.push(ch);
            last_space = false;
        }
    }
    output
}

struct CssDelimiter {
    index: usize,
    byte: u8,
}

fn find_css_delimiter(input: &str, start: usize, stop_at_semicolon: bool) -> Option<CssDelimiter> {
    let bytes = input.as_bytes();
    let mut index = start;
    let mut quote: Option<u8> = None;
    let mut paren_depth = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == active {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'(' => paren_depth += 1,
                b')' => paren_depth = paren_depth.saturating_sub(1),
                b'{' if paren_depth == 0 => {
                    return Some(CssDelimiter { index, byte: b'{' });
                }
                b';' if paren_depth == 0 && stop_at_semicolon => {
                    return Some(CssDelimiter { index, byte: b';' });
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn find_matching_brace(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut index = start;
    let mut depth = 1usize;
    let mut quote: Option<u8> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == active {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(index);
                    }
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn split_top_level(input: &str, separator: u8, output: &mut Vec<String>) {
    let bytes = input.as_bytes();
    let mut start = 0usize;
    let mut index = 0usize;
    let mut quote: Option<u8> = None;
    let mut paren_depth = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == active {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'(' => paren_depth += 1,
                b')' => paren_depth = paren_depth.saturating_sub(1),
                _ if byte == separator && paren_depth == 0 => {
                    output.push(input[start..index].to_owned());
                    start = index + 1;
                }
                _ => {}
            }
        }
        index += 1;
    }
    if start <= input.len() {
        output.push(input[start..].to_owned());
    }
}

fn split_first_top_level(input: &str, separator: u8, output: &mut Vec<String>) {
    let bytes = input.as_bytes();
    let mut index = 0usize;
    let mut quote: Option<u8> = None;
    let mut paren_depth = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == active {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'(' => paren_depth += 1,
                b')' => paren_depth = paren_depth.saturating_sub(1),
                _ if byte == separator && paren_depth == 0 => {
                    output.push(input[..index].to_owned());
                    output.push(input[index + 1..].to_owned());
                    return;
                }
                _ => {}
            }
        }
        index += 1;
    }
    output.push(input.to_owned());
}

/// Sanitizes an SVG document/fragment with the strict allowlist.
///
/// # Errors
///
/// Returns [`SanitizeError::OutputTooLarge`] when output exceeds `max_output_bytes`.
#[allow(clippy::too_many_lines)]
pub fn sanitize_svg(
    input: &str,
    max_output_bytes: usize,
) -> Result<SanitizeOutcome, SanitizeError> {
    let mut state = Sanitizer::new(max_output_bytes);
    let mut index = 0usize;
    let bytes = input.as_bytes();
    while index < bytes.len() {
        if bytes[index] != b'<' {
            let next = memchr_byte(bytes, b'<', index).unwrap_or(bytes.len());
            let text = &input[index..next];
            let decoded = decode_html_entities(text);
            state.push_str(&escape_html_text(&decoded));
            index = next;
            continue;
        }
        let rest = &input[index..];
        if rest.starts_with("<!--") {
            state.removed("removed SVG comment");
            index = find_comment_end(input, index).unwrap_or(bytes.len());
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            state.removed("removed SVG declaration/processing instruction");
            index = after_declaration(input, index);
            continue;
        }
        if rest.starts_with("</") {
            let after = &input[index + 2..];
            let name_len = after
                .bytes()
                .take_while(|byte| is_tag_name_byte(*byte))
                .count();
            if name_len == 0 {
                state.push_str("&lt;");
                index += 1;
                continue;
            }
            let name = &after[..name_len];
            let end = find_tag_end(input, index + 2).unwrap_or(bytes.len());
            if let Some(canonical) = canonical_svg_element(name)
                && !is_svg_self_closing(canonical)
            {
                state.push_str("</");
                state.push_str(canonical);
                state.push('>');
            }
            index = end.saturating_add(1).min(bytes.len());
            continue;
        }
        let after_lt = index + 1;
        let name_len = input[after_lt..]
            .bytes()
            .take_while(|byte| is_tag_name_byte(*byte))
            .count();
        if name_len == 0 || !input.as_bytes()[after_lt].is_ascii_alphabetic() {
            state.push_str("&lt;");
            index += 1;
            continue;
        }
        let raw_name = &input[after_lt..after_lt + name_len];
        let lower_name = raw_name.to_ascii_lowercase();
        let Some((attributes, self_closing, tag_end)) = parse_html_tag(input, after_lt + name_len)
        else {
            let remainder = &input[index..];
            state.push_str(&escape_html_text(&decode_html_entities(remainder)));
            break;
        };
        if lower_name == "style" {
            let (content, next_index) = if self_closing {
                (String::new(), tag_end + 1)
            } else {
                let (content, end) = extract_raw_element(input, tag_end + 1, &lower_name);
                (content, end)
            };
            match sanitize_css(&content, state.max_bytes.saturating_sub(state.output.len())) {
                Ok(css) => {
                    state.removed += css.removed_count;
                    for warning in css.warnings {
                        state.removed(format!("style: {warning}"));
                    }
                    if !css.output.is_empty() {
                        state.push_str("<style>");
                        state.push_str(&css.output);
                        state.push_str("</style>");
                    }
                }
                Err(_) => state.overflow = true,
            }
            index = next_index;
            continue;
        }
        if matches!(
            lower_name.as_str(),
            "script"
                | "foreignobject"
                | "iframe"
                | "object"
                | "embed"
                | "applet"
                | "handler"
                | "listener"
        ) {
            state.removed(format!("removed SVG <{raw_name}> element"));
            index = if self_closing {
                tag_end + 1
            } else {
                skip_raw_element(input, tag_end + 1, &lower_name)
            };
            continue;
        }
        if matches!(
            lower_name.as_str(),
            "animate" | "set" | "animatetransform" | "animatemotion" | "mpath" | "image" | "a"
        ) {
            state.removed(format!("removed SVG <{raw_name}> element"));
            index = if self_closing {
                tag_end + 1
            } else {
                skip_raw_element(input, tag_end + 1, &lower_name)
            };
            continue;
        }
        let Some(canonical) = canonical_svg_element(raw_name) else {
            state.removed(format!("removed SVG <{raw_name}> element"));
            index = if self_closing {
                tag_end + 1
            } else {
                skip_raw_element(input, tag_end + 1, &lower_name)
            };
            continue;
        };
        let mut emitted_attrs: Vec<(String, String)> = Vec::new();
        for (attr_name, raw_value) in attributes {
            let attr_lower = attr_name.to_ascii_lowercase();
            if attr_lower.starts_with("on") {
                state.removed("removed SVG event handler attribute");
                continue;
            }
            if !is_allowed_svg_attr(&attr_lower) {
                state.removed(format!("removed SVG attribute `{attr_name}`"));
                continue;
            }
            let decoded = decode_html_entities(&raw_value);
            if matches!(attr_lower.as_str(), "href" | "xlink:href" | "src") {
                if !is_safe_svg_fragment_ref(&decoded) {
                    state.removed("stripped external SVG reference");
                    continue;
                }
                emitted_attrs.push((canonical_svg_attr(&attr_name), decoded.trim().to_owned()));
                continue;
            }
            if attr_lower == "style" {
                match sanitize_css_declarations(
                    &decoded,
                    state.max_bytes.saturating_sub(state.output.len()),
                ) {
                    Ok((declarations, outcome)) => {
                        state.removed += outcome.removed_count;
                        for warning in outcome.warnings {
                            state.removed(format!("style attribute: {warning}"));
                        }
                        if !declarations.is_empty() {
                            emitted_attrs.push(("style".to_owned(), declarations));
                        }
                    }
                    Err(_) => state.overflow = true,
                }
                continue;
            }
            if matches!(
                attr_lower.as_str(),
                "fill"
                    | "stroke"
                    | "filter"
                    | "clip-path"
                    | "mask"
                    | "marker-start"
                    | "marker-mid"
                    | "marker-end"
            ) && !is_safe_svg_paint(&decoded)
            {
                state.removed("stripped unsafe SVG paint/reference value");
                continue;
            }
            if is_numeric_html_attr(&attr_lower) && !is_safe_numeric_attr(&decoded) {
                state.removed("removed invalid SVG numeric attribute");
                continue;
            }
            emitted_attrs.push((canonical_svg_attr(&attr_name), decoded.trim().to_owned()));
        }
        state.push_str("<");
        state.push_str(canonical);
        for (attr_name, value) in emitted_attrs {
            state.push(' ');
            state.push_str(&attr_name);
            state.push_str("=\"");
            state.push_str(&escape_attr(&value));
            state.push('"');
        }
        if self_closing || is_svg_self_closing(canonical) {
            state.push_str("/>");
        } else {
            state.push('>');
        }
        index = tag_end + 1;
    }
    state.finish(input)
}

fn canonical_svg_element(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    Some(match lower.as_str() {
        "svg" => "svg",
        "g" => "g",
        "defs" => "defs",
        "title" => "title",
        "desc" => "desc",
        "path" => "path",
        "rect" => "rect",
        "circle" => "circle",
        "ellipse" => "ellipse",
        "line" => "line",
        "polyline" => "polyline",
        "polygon" => "polygon",
        "text" => "text",
        "tspan" => "tspan",
        "lineargradient" => "linearGradient",
        "radialgradient" => "radialGradient",
        "stop" => "stop",
        "clippath" => "clipPath",
        "mask" => "mask",
        "pattern" => "pattern",
        "symbol" => "symbol",
        "use" => "use",
        "marker" => "marker",
        _ => return None,
    })
}

fn is_svg_self_closing(tag: &str) -> bool {
    matches!(
        tag,
        "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "stop" | "use"
    )
}

fn canonical_svg_attr(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "viewbox" => "viewBox".to_owned(),
        "preserveaspectratio" => "preserveAspectRatio".to_owned(),
        "gradientunits" => "gradientUnits".to_owned(),
        "gradienttransform" => "gradientTransform".to_owned(),
        "patternunits" => "patternUnits".to_owned(),
        "patterntransform" => "patternTransform".to_owned(),
        "clippathunits" => "clipPathUnits".to_owned(),
        "maskunits" => "maskUnits".to_owned(),
        _ => name.to_owned(),
    }
}

fn is_allowed_svg_attr(attr: &str) -> bool {
    matches!(
        attr,
        "xmlns"
            | "version"
            | "viewbox"
            | "width"
            | "height"
            | "x"
            | "y"
            | "x1"
            | "y1"
            | "x2"
            | "y2"
            | "cx"
            | "cy"
            | "r"
            | "rx"
            | "ry"
            | "d"
            | "points"
            | "fill"
            | "fill-opacity"
            | "fill-rule"
            | "stroke"
            | "stroke-width"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stroke-opacity"
            | "opacity"
            | "transform"
            | "offset"
            | "stop-color"
            | "stop-opacity"
            | "id"
            | "class"
            | "style"
            | "preserveaspectratio"
            | "gradientunits"
            | "gradienttransform"
            | "patternunits"
            | "patterntransform"
            | "clippathunits"
            | "maskunits"
            | "text-anchor"
            | "dominant-baseline"
            | "font-size"
            | "font-family"
            | "font-weight"
            | "dx"
            | "dy"
            | "rotate"
            | "href"
            | "xlink:href"
            | "refx"
            | "refy"
            | "markerwidth"
            | "markerheight"
            | "orient"
            | "markerunits"
    )
}

fn is_safe_svg_fragment_ref(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.len() > 1
        && trimmed.starts_with('#')
        && trimmed[1..]
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ':' | '.'))
}

fn is_safe_svg_paint(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("javascript:")
        || lower.contains("vbscript:")
        || lower.contains("data:")
        || lower.contains("expression")
        || lower.contains('\\')
        || lower.contains(';')
    {
        return false;
    }
    let mut rest = lower.as_str();
    while let Some(position) = rest.find("url(") {
        let after = &rest[position + 4..];
        let Some(close) = after.find(')') else {
            return false;
        };
        let inner = after[..close].trim().trim_matches(['"', '\'']);
        if !is_safe_svg_fragment_ref(inner) {
            return false;
        }
        rest = &after[close + 1..];
    }
    !lower.contains("http:")
        && !lower.contains("https:")
        && !lower.contains("@import")
        && !lower.contains("image-set(")
}
