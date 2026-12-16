/**
 * Security constants and URL guards for sanitized design previews.
 *
 * Variants are active-content-risky (HTML/CSS/SVG). The Studio UI renders previews only through
 * the P4-07 sanitized preview endpoint inside a maximally restricted iframe: no `allow-scripts`,
 * no `allow-same-origin`, empty `sandbox` (no forms/popups/top-navigation/downloads), and
 * `referrerPolicy="no-referrer"`. Stored variant HTML is never injected into the app WebView.
 */

/** Empty sandbox token list: all restrictions apply (no scripts, same-origin, forms, popups). */
export const PREVIEW_SANDBOX = "";

export const PREVIEW_REFERRER_POLICY = "no-referrer";

/**
 * Defense-in-depth CSP matching the P4-07/SECURITY §4.5 baseline. The authoritative policy is
 * the response header from the preview host; this attribute documents/enforces the same intent.
 */
export const PREVIEW_CSP =
  "default-src 'none'; img-src 'self' data:; style-src 'self'; font-src 'self'; script-src 'none'; connect-src 'none'; base-uri 'none'; form-action 'none'";

const CONTROL_OR_SPACE = /[\u0000-\u0020\u007f]/;
const ALLOWED_ABSOLUTE = /^https?:\/\/[^/]/i;

/**
 * Returns a safe preview URL or `null`. Only same-origin absolute paths (`/...`, never `//...`)
 * and explicit `http:`/`https:` URLs are accepted; `javascript:`, `data:`, `blob:`, `file:`,
 * `atrium:`, protocol-relative, whitespace/control-character and credential-bearing URLs are
 * rejected. Never accepts stored HTML or inline document content.
 */
export function sanitizePreviewUrl(raw: string | null | undefined): string | null {
  if (typeof raw !== "string") return null;
  const value = raw.trim();
  if (!value) return null;
  if (CONTROL_OR_SPACE.test(value)) return null;
  // Backslashes are normalized inconsistently by browsers; reject them outright.
  if (value.includes("\\")) return null;

  if (value.startsWith("/")) {
    // Reject protocol-relative URLs (`//host`) and path confusion.
    if (value.startsWith("//")) return null;
    return value;
  }

  if (!ALLOWED_ABSOLUTE.test(value)) return null;
  try {
    const parsed = new URL(value);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (!parsed.hostname) return null;
    if (parsed.username || parsed.password) return null;
    return parsed.toString();
  } catch {
    return null;
  }
}

export function isSafePreviewUrl(raw: string | null | undefined): boolean {
  return sanitizePreviewUrl(raw) !== null;
}

/** Validates an external documentation link before it can be opened in the system browser. */
export function sanitizeExternalUrl(raw: string | null | undefined): string | null {
  if (typeof raw !== "string") return null;
  const value = raw.trim();
  if (!ALLOWED_ABSOLUTE.test(value)) return null;
  if (CONTROL_OR_SPACE.test(value)) return null;
  try {
    const parsed = new URL(value);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (!parsed.hostname || parsed.username || parsed.password) return null;
    return parsed.toString();
  } catch {
    return null;
  }
}
