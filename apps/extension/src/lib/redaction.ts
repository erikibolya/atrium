/**
 * Deterministic secret redaction for Atrium Capture (mirrors the shared P1-08 core rules in
 * `crates/atrium-core/src/redaction.rs` in a dependency-free form suitable for the MV3 extension
 * service worker and content-free unit tests).
 *
 * Applied before upload and before offline export; never used as the only control for tokens
 * (tokens are never placed in exports/messages/logs in the first place).
 */
import {
  MAX_LAST_ERROR_LENGTH,
  MAX_NOTE_LENGTH,
  MAX_PAGE_TITLE_LENGTH,
  MAX_SUMMARY_LENGTH,
  MAX_URL_LENGTH,
  type Annotation,
  type CaptureDraft,
} from "@atrium/annotations";

export const REDACTED = "[REDACTED]";

const TOKEN_PATTERN = /\batr_(pat|agt)_[A-Za-z0-9_-]+/g;

const PREFIXED_TOKENS: ReadonlyArray<readonly [string, number]> = [
  ["github_pat_", 8],
  ["atr_pat_", 1],
  ["atr_agt_", 1],
  ["atr_ses_", 1],
  ["atr_inv_", 1],
  ["atr_rst_", 1],
  ["ghp_", 4],
  ["gho_", 4],
  ["ghu_", 4],
  ["ghs_", 4],
  ["ghr_", 4],
  ["gha_", 4],
  ["xoxb-", 6],
  ["xoxp-", 6],
  ["xoxa-", 6],
  ["xoxr-", 6],
  ["sk_live_", 8],
  ["sk_test_", 8],
  ["rk_live_", 8],
  ["rk_test_", 8],
  ["glpat-", 8],
  ["npm_", 12],
  ["pypi-", 12],
  ["hf_", 12],
  ["sk-", 16],
];

const SENSITIVE_KEYS = [
  "password",
  "passwd",
  "pwd",
  "passphrase",
  "secret",
  "client_secret",
  "clientsecret",
  "secret_key",
  "secretkey",
  "secret_access_key",
  "secretaccesskey",
  "api_key",
  "apikey",
  "x_api_key",
  "token",
  "access_token",
  "accesstoken",
  "refresh_token",
  "refreshtoken",
  "id_token",
  "idtoken",
  "auth_token",
  "authtoken",
  "bearer_token",
  "bearertoken",
  "session_token",
  "sessiontoken",
  "csrf_token",
  "csrftoken",
  "xsrf_token",
  "xsrftoken",
  "authorization",
  "proxy_authorization",
  "proxyauthorization",
  "cookie",
  "set_cookie",
  "setcookie",
  "credential",
  "credentials",
  "private_key",
  "privatekey",
  "access_key",
  "accesskey",
  "access_key_id",
  "accesskeyid",
  "aws_access_key_id",
  "awsaccesskeyid",
  "aws_secret_access_key",
  "awssecretaccesskey",
  "signing_key",
  "signingkey",
  "encryption_key",
  "encryptionkey",
  "hmac_key",
  "hmackey",
  "master_key",
  "masterkey",
  "auth_key",
  "authkey",
  "session",
  "csrf",
  "xsrf",
];

const QUERY_SENSITIVE_KEYS = new Set([
  ...SENSITIVE_KEYS,
  "key",
  "code",
  "sig",
  "auth",
  "signature",
  "ticket",
  "policy",
]);

function truncate(value: string, maxLength: number): string {
  return value.length > maxLength ? value.slice(0, maxLength) : value;
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function compactKey(key: string): string {
  return key.toLowerCase().replace(/[-_.\s]/g, "");
}

function isSensitiveKey(key: string): boolean {
  const normalized = key.toLowerCase();
  const compact = compactKey(key);
  return (
    SENSITIVE_KEYS.includes(normalized) ||
    SENSITIVE_KEYS.includes(compact) ||
    SENSITIVE_KEYS.some((suffix) => compact.endsWith(suffix))
  );
}

function isQuerySensitiveKey(key: string): boolean {
  const normalized = key.toLowerCase();
  const compact = compactKey(key);
  return isSensitiveKey(key) || QUERY_SENSITIVE_KEYS.has(normalized) || QUERY_SENSITIVE_KEYS.has(compact);
}

function redactPrefixedAndKnownTokens(input: string, extraSecrets: readonly string[]): string {
  let output = input;
  for (const secret of extraSecrets) {
    if (secret && secret.length >= 4) output = output.split(secret).join(REDACTED);
  }
  // PEM private key blocks.
  output = output.replace(
    /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----/g,
    REDACTED,
  );
  // Authorization schemes (Bearer/Basic/Token).
  output = output.replace(
    /\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{2,}/gi,
    (_match, scheme: string) => `${scheme} ${REDACTED}`,
  );
  // Header-style lines: keep the field name, redact the whole value.
  output = output.replace(
    /^(\s*(?:Authorization|Proxy-Authorization|Cookie|Set-Cookie|X-Api-Key|Api-Key|X-Auth-Token|X-CSRF-Token|X-Session-Token|X-Access-Token|X-Secret)\s*:\s*).+$/gim,
    (_match, prefix: string) => `${prefix}${REDACTED}`,
  );
  // Atrium / provider prefixed tokens.
  for (const [prefix, minBody] of PREFIXED_TOKENS) {
    const pattern = new RegExp(
      `(?<![A-Za-z0-9_])${escapeRegExp(prefix)}[A-Za-z0-9_-]{${minBody},}`,
      "g",
    );
    output = output.replace(pattern, REDACTED);
  }
  // JWT-shaped tokens (three base64url segments).
  output = output.replace(/\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\b/g, REDACTED);
  // URL userinfo credentials: scheme://user:pass@host -> scheme://[REDACTED]@host
  output = output.replace(/(\b[a-z][a-z0-9+.-]*:\/\/)([^/\s@]+)@/gi, (_match, scheme: string) => `${scheme}${REDACTED}@`);
  // Query-string sensitive parameters: ?token=...&x=... (and URL-encoded forms in text).
  output = output.replace(
    /([?&])([A-Za-z0-9_.-]+)=([^&#\s"']+)/g,
    (match, separator: string, key: string) => {
      if (!isQuerySensitiveKey(key)) return match;
      return `${separator}${key}=${REDACTED}`;
    },
  );
  // Key/value assignments and JSON-like fields with sensitive keys (quoted or bare keys).
  output = output.replace(
    /(["']?)([A-Za-z0-9_.-]*(?:password|passwd|passphrase|secret|token|api[_-]?key|authorization|cookie|credential|private[_-]?key|signing[_-]?key|encryption[_-]?key|session|csrf|xsrf)[A-Za-z0-9_.-]*)\1(\s*[:=]\s*)(?:"[^"]*"|'[^']*'|[^\s,;'"&}]+)/gi,
    (match, quote: string, key: string, separator: string) => {
      if (!isSensitiveKey(key)) return match;
      return `${quote}${key}${quote}${separator}${REDACTED}`;
    },
  );
  return output;
}

/**
 * Redact free-form text. Replaces known Atrium token shapes, provider tokens, Bearer/Basic
 * credentials, header values, URL userinfo, sensitive query values and sensitive key/value
 * assignments with the stable `[REDACTED]` marker.
 */
export function redactSecrets(text: string, secrets: readonly string[] = []): string {
  return redactPrefixedAndKnownTokens(String(text ?? ""), secrets);
}

/** Backwards-compatible alias with a clearer name for draft/export redaction. */
export const redactText = redactSecrets;

/** Display-safe token marker; never includes token characters. */
export function redactToken(token: string): string {
  if (token.startsWith("atr_pat_")) return "atr_pat_…";
  if (token.startsWith("atr_agt_")) return "atr_agt_…";
  return token ? "…" : "";
}

/** URL safe for status/log output: drops credentials, query values and fragment. */
export function redactUrl(value: string): string {
  try {
    const url = new URL(value);
    url.username = "";
    url.password = "";
    url.hash = "";
    for (const key of [...url.searchParams.keys()]) {
      url.searchParams.set(key, "redacted");
    }
    return url.toString();
  } catch {
    return "";
  }
}

function redactNote(note: string): string {
  return truncate(redactSecrets(note), MAX_NOTE_LENGTH);
}

function redactAnnotation(annotation: Annotation): Annotation {
  if (annotation.note === undefined) return annotation;
  return { ...annotation, note: redactNote(annotation.note) };
}

/**
 * Return a validated copy of the draft with secret-like content in text fields scrubbed before
 * upload/export: URL, page title, summary, annotation notes and the last error. The screenshot
 * bytes and normalized annotation geometry are preserved.
 */
export function redactDraftForUpload(draft: CaptureDraft): CaptureDraft {
  return {
    ...draft,
    url: truncate(redactSecrets(draft.url), MAX_URL_LENGTH),
    page_title: truncate(redactSecrets(draft.page_title), MAX_PAGE_TITLE_LENGTH),
    summary: truncate(redactSecrets(draft.summary), MAX_SUMMARY_LENGTH),
    annotations: draft.annotations.map(redactAnnotation),
    ...(draft.last_error !== undefined
      ? { last_error: truncate(redactSecrets(draft.last_error), MAX_LAST_ERROR_LENGTH) }
      : {}),
  };
}

/**
 * Recursively redact JSON-like values. Sensitive object keys have their values replaced with
 * `[REDACTED]`; every string is passed through `redactSecrets`.
 */
export function redactJsonValue(value: unknown, depth = 0): unknown {
  if (depth > 64) return REDACTED;
  if (typeof value === "string") return redactSecrets(value);
  if (Array.isArray(value)) return value.map((item) => redactJsonValue(item, depth + 1));
  if (value && typeof value === "object") {
    const result: Record<string, unknown> = {};
    for (const [key, item] of Object.entries(value as Record<string, unknown>)) {
      if (isSensitiveKey(key) && item !== null && item !== undefined) {
        result[key] = REDACTED;
      } else {
        result[key] = redactJsonValue(item, depth + 1);
      }
    }
    return result;
  }
  return value;
}

export { TOKEN_PATTERN as SECRET_TOKEN_PATTERN };
