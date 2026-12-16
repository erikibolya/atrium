/**
 * Deterministic secret redaction for desktop capture drafts, trace text and offline export.
 *
 * Mirrors the shared P1-08 rules in a dependency-free form for the WebView bundle: known token
 * prefixes (`atr_pat_`, `atr_agt_`, provider tokens), Bearer/Basic headers, cookies, PEM keys,
 * URL userinfo/query secrets and sensitive key/value assignments are replaced with `[REDACTED]`.
 * Applied before local draft persistence, upload and offline export. Tokens are never stored in
 * drafts in the first place; this is defence in depth.
 */
import {
  MAX_LAST_ERROR_LENGTH,
  MAX_NOTE_LENGTH,
  MAX_PAGE_TITLE_LENGTH,
  MAX_SUMMARY_LENGTH,
  MAX_URL_LENGTH,
  type Annotation,
} from "@atrium/annotations";

export const REDACTED = "[REDACTED]";
export const MAX_CAPTURE_SOURCE_NAME_LENGTH = 200;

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

export function truncateText(value: string, maxLength: number): string {
  return value.length > maxLength ? value.slice(0, maxLength) : value;
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function compactKey(key: string): string {
  return key.toLowerCase().replace(/[-_.\s]/g, "");
}

export function isSensitiveKey(key: string): boolean {
  const normalized = key.toLowerCase();
  const compact = compactKey(key);
  return (
    SENSITIVE_KEYS.includes(normalized) ||
    SENSITIVE_KEYS.includes(compact) ||
    SENSITIVE_KEYS.some((suffix) => compact.endsWith(suffix))
  );
}

export function isQuerySensitiveKey(key: string): boolean {
  const normalized = key.toLowerCase();
  const compact = compactKey(key);
  return (
    isSensitiveKey(key) ||
    QUERY_SENSITIVE_KEYS.has(normalized) ||
    QUERY_SENSITIVE_KEYS.has(compact)
  );
}

function redactPrefixedAndKnownTokens(input: string, extraSecrets: readonly string[]): string {
  let output = input;
  for (const secret of extraSecrets) {
    if (secret && secret.length >= 4) output = output.split(secret).join(REDACTED);
  }
  output = output.replace(
    /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----/g,
    REDACTED,
  );
  output = output.replace(
    /\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{2,}/gi,
    (_match, scheme: string) => `${scheme} ${REDACTED}`,
  );
  output = output.replace(
    /^(\s*(?:Authorization|Proxy-Authorization|Cookie|Set-Cookie|X-Api-Key|Api-Key|X-Auth-Token|X-CSRF-Token|X-Session-Token|X-Access-Token|X-Secret)\s*:\s*).+$/gim,
    (_match, prefix: string) => `${prefix}${REDACTED}`,
  );
  for (const [prefix, minBody] of PREFIXED_TOKENS) {
    const pattern = new RegExp(
      `(?<![A-Za-z0-9_])${escapeRegExp(prefix)}[A-Za-z0-9_-]{${minBody},}`,
      "g",
    );
    output = output.replace(pattern, REDACTED);
  }
  output = output.replace(/\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\b/g, REDACTED);
  output = output.replace(
    /(\b[a-z][a-z0-9+.-]*:\/\/)([^/\s@]+)@/gi,
    (_match, scheme: string) => `${scheme}${REDACTED}@`,
  );
  output = output.replace(
    /([?&])([A-Za-z0-9_.-]+)=([^&#\s"']+)/g,
    (match, separator: string, key: string) => {
      if (!isQuerySensitiveKey(key)) return match;
      return `${separator}${key}=${REDACTED}`;
    },
  );
  output = output.replace(
    /(["']?)([A-Za-z0-9_.-]*(?:password|passwd|passphrase|secret|token|api[_-]?key|authorization|cookie|credential|private[_-]?key|signing[_-]?key|encryption[_-]?key|session|csrf|xsrf)[A-Za-z0-9_.-]*)\1(\s*[:=]\s*)(?:"[^"]*"|'[^']*'|[^\s,;'"&}]+)/gi,
    (match, quote: string, key: string, separator: string) => {
      if (!isSensitiveKey(key)) return match;
      return `${quote}${key}${quote}${separator}${REDACTED}`;
    },
  );
  return output;
}

/** Redact free-form text (tokens, credentials, headers, query secrets); deterministic. */
export function redactSecrets(text: string, secrets: readonly string[] = []): string {
  return redactPrefixedAndKnownTokens(String(text ?? ""), secrets);
}

export function redactText(text: string, secrets: readonly string[] = []): string {
  return redactSecrets(text, secrets);
}

/** Recursively redact JSON-like values: sensitive keys and all string values are scrubbed. */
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

function redactAnnotationNote(annotation: Annotation): Annotation {
  if (annotation.note === undefined) return annotation;
  const note = truncateText(redactSecrets(annotation.note), MAX_NOTE_LENGTH);
  return { ...annotation, note };
}

/** Redacts the free-text fields of a desktop draft (media bytes/geometry stay intact). */
export function redactDesktopDraft<T extends {
  url: string;
  page_title: string;
  summary: string;
  capture_source_name: string;
  annotations: Annotation[];
  trace_json: string | null;
  last_error: { code: string; message: string; status: number | null; retryable: boolean } | null;
}>(draft: T): T {
  let traceJson = draft.trace_json;
  if (traceJson !== null) {
    traceJson = redactTraceJson(traceJson);
  }
  return {
    ...draft,
    url: truncateText(redactSecrets(draft.url), MAX_URL_LENGTH),
    page_title: truncateText(redactSecrets(draft.page_title), MAX_PAGE_TITLE_LENGTH),
    summary: truncateText(redactSecrets(draft.summary), MAX_SUMMARY_LENGTH),
    capture_source_name: truncateText(
      redactSecrets(draft.capture_source_name),
      MAX_CAPTURE_SOURCE_NAME_LENGTH,
    ),
    annotations: draft.annotations.map(redactAnnotationNote),
    trace_json: traceJson,
    last_error: draft.last_error
      ? {
          ...draft.last_error,
          code: truncateText(redactSecrets(draft.last_error.code), 64),
          message: truncateText(redactSecrets(draft.last_error.message), MAX_LAST_ERROR_LENGTH),
        }
      : null,
  };
}

/** Parse and recursively redact a trace JSON string; returns null when invalid. */
export function redactTraceJson(raw: string): string | null {
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
    return JSON.stringify(redactJsonValue(parsed));
  } catch {
    return null;
  }
}

export { PREFIXED_TOKENS as SECRET_PREFIXES };
