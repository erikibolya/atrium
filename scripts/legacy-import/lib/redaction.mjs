// Secret and host-path redaction for legacy import text, artifact content and reports.
// Patterns mirror docs/SECURITY.md §4.7 using deliberately fake fixture secrets in tests.
// Redaction happens before hashing/storing text artifacts and before writing any output.

const SECRET_FIELD_EXACT = new Set([
  "password",
  "passwordhash",
  "passwd",
  "pwd",
  "securitystamp",
  "tokenhash",
  "refreshtoken",
  "accesstoken",
  "idtoken",
  "apitoken",
  "apikey",
  "secret",
  "clientsecret",
  "smtppassword",
  "authorization",
  "cookie",
  "cookies",
  "setcookie",
  "privatekey",
  "passphrase",
  "connectionstring",
  "databaseurl",
  "secretkey",
  "signingkey",
  "webhooksecret",
  "rawtoken",
  "personaltoken",
  "agenttoken",
  "pattoken",
  "bearer",
  "credentials",
  "credential",
  "smtpcredentials",
  "sessionsecret",
  "jwtsecret",
  "encryptionkey",
  "masterkey",
  "oauthclientsecret",
  "tokenfile",
]);

const SECRET_FIELD_SUBSTRINGS = [
  "password",
  "passwd",
  "secret",
  "privatekey",
  "apikey",
  "tokenhash",
  "securitystamp",
  "connectionstring",
  "databaseurl",
  "authorization",
  "setcookie",
  "credential",
  "bearertoken",
];

export function isSecretFieldName(name) {
  const normalized = String(name).toLowerCase().replace(/[^a-z0-9]/g, "");
  if (!normalized) return false;
  if (normalized.endsWith("token") || SECRET_FIELD_EXACT.has(normalized)) return true;
  return SECRET_FIELD_SUBSTRINGS.some((part) => normalized.includes(part));
}

const TEXT_PATTERNS = [
  {
    kind: "private_key",
    regex: /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----/g,
    replace: () => "[REDACTED_PRIVATE_KEY]",
  },
  {
    kind: "authorization_header",
    regex: /\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{6,}/gi,
    replace: () => "Bearer [REDACTED]",
  },
  {
    kind: "authorization_header",
    regex: /\bAuthorization\s*:(?!\s*\[REDACTED\])[^\r\n,;]+/gi,
    replace: () => "Authorization: [REDACTED]",
  },
  {
    kind: "cookie_header",
    regex: /\b(?:Set-Cookie|Cookie)\s*:(?!\s*\[REDACTED\])[^\r\n]+/gi,
    replace: () => "Cookie: [REDACTED]",
  },
  {
    kind: "database_url",
    regex: /\b(?:postgres(?:ql)?|mysql|redis|mongodb(?:\+srv)?):\/\/[^\s"'<>]+/gi,
    replace: () => "[REDACTED_DATABASE_URL]",
  },
  {
    kind: "url_credentials",
    regex: /\b([a-z][a-z0-9+.-]*:\/\/)([^\s/:@]+):([^\s/@]+)@/gi,
    replace: (_match, scheme) => `${scheme}[REDACTED]@`,
  },
  {
    kind: "file_url",
    regex: /\bfile:\/\/[^\s"'<>]+/gi,
    replace: () => "[REDACTED_FILE_URL]",
  },
  {
    kind: "token_prefix",
    regex: /\b(?:atr_pat_|atr_agt_|rl_pat_|rl_agt_|rl_inv_|rl_rst_|ghp_|gho_|ghu_|ghs_|ghr_|github_pat_)[A-Za-z0-9_-]{6,}/g,
    replace: () => "[REDACTED_TOKEN]",
  },
  {
    kind: "jwt",
    regex: /\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b/g,
    replace: () => "[REDACTED_JWT]",
  },
  {
    kind: "aws_access_key",
    regex: /\b(?:AKIA|ASIA)[0-9A-Z]{16}\b/g,
    replace: () => "[REDACTED_AWS_KEY]",
  },
  {
    kind: "api_key",
    regex: /\bsk[-_][A-Za-z0-9_-]{10,}\b/g,
    replace: () => "[REDACTED_API_KEY]",
  },
  {
    kind: "key_value",
    regex: /\b(password|passwd|pwd|secret|token|access_token|refresh_token|id_token|api_key|apikey|auth|authorization|signature|sig|key)=(?!\[REDACTED\])[^&#\s"',;]+/gi,
    replace: (_match, key) => `${key}=[REDACTED]`,
  },
  {
    kind: "json_secret_value",
    regex: /"(password|password_hash|secret|token|access_token|refresh_token|api_key|apikey|private_key|authorization|cookie)"\s*:(?!\s*"\[REDACTED\]")\s*"[^"]*"/gi,
    replace: (_match, key) => `"${key}":"[REDACTED]"`,
  },
  {
    kind: "generic_assignment",
    regex: /\b((?:[a-z0-9]+_)*(?:password|passwd|secret|token|api_key|apikey|pwd|private_key|password_hash))\s*[:=](?!\s*\[REDACTED\])\s*(?:"[^"\r\n]*"|'[^'\r\n]*'|[^\s,;]+)/gi,
    replace: (_match, key) => `${key}=[REDACTED]`,
  },
];

const HOST_PATH_PATTERNS = [
  {
    kind: "windows_drive_path",
    regex: /\b[A-Za-z]:[\\/][^\s"'`;,)<>|]*/g,
    replace: () => "[REDACTED_HOST_PATH]",
  },
  {
    kind: "unc_path",
    regex: /\\\\[A-Za-z0-9._$-]+\\[^\s"'`;,)<>|]*/g,
    replace: () => "[REDACTED_HOST_PATH]",
  },
  {
    kind: "posix_host_path",
    regex: /(^|[\s"'(=,:])\/(?:home|Users|mnt|root|var|etc|opt|srv|tmp)\/[^\s"'`,;)<>\]]*/g,
    replace: (_match, prefix) => `${prefix}[REDACTED_HOST_PATH]`,
  },
];

export function createRedactor() {
  const counters = {
    secret_fields_dropped: 0,
    secret_patterns: {},
    host_paths_redacted: 0,
    strings_redacted: 0,
  };

  function bumpPattern(kind, count = 1) {
    counters.secret_patterns[kind] = (counters.secret_patterns[kind] ?? 0) + count;
  }

  function redactHostPathsInString(text) {
    let current = String(text);
    for (const pattern of HOST_PATH_PATTERNS) {
      current = current.replace(pattern.regex, (...args) => {
        counters.host_paths_redacted += 1;
        return pattern.replace(...args);
      });
    }
    return current;
  }

  function redactTextInternal(text, applyHostPaths) {
    let current = String(text).replace(/\0/g, "");
    const before = current;
    for (const pattern of TEXT_PATTERNS) {
      current = current.replace(pattern.regex, (...args) => {
        bumpPattern(pattern.kind, 1);
        return pattern.replace(...args);
      });
    }
    if (applyHostPaths) {
      current = redactHostPathsInString(current);
    }
    if (current !== before) {
      counters.strings_redacted += 1;
    }
    return current;
  }

  return {
    counters,
    isSecretFieldName,
    redactText(value) {
      return redactTextInternal(value, true);
    },
    redactTextKeepRelativePaths(value) {
      // Used for already-validated relative artifact paths and URLs; still strips secrets/host paths
      // only when a pattern matches. Relative paths that do not look like host paths pass through.
      return redactTextInternal(value, true);
    },
    redactHostPaths(value) {
      return redactHostPathsInString(value);
    },
    noteDroppedSecretField() {
      counters.secret_fields_dropped += 1;
    },
    summary() {
      const secret_patterns = Object.fromEntries(
        Object.entries(counters.secret_patterns).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
      );
      const totalPatterns = Object.values(secret_patterns).reduce((sum, count) => sum + count, 0);
      return {
        total:
          counters.secret_fields_dropped + totalPatterns + counters.host_paths_redacted,
        secret_fields_dropped: counters.secret_fields_dropped,
        secret_patterns,
        secret_pattern_matches: totalPatterns,
        host_paths_redacted: counters.host_paths_redacted,
        strings_redacted: counters.strings_redacted,
      };
    },
  };
}

/** Returns pattern kinds still matching in text. Used to fail closed before writing outputs. */
export function scanTextForSecrets(text) {
  const hits = [];
  const value = String(text);
  for (const pattern of TEXT_PATTERNS) {
    const regex = new RegExp(pattern.regex.source, pattern.regex.flags);
    if (regex.test(value)) {
      hits.push(pattern.kind);
    }
  }
  return hits;
}

// Inspect decoded strings as well as serialized reports: JSON escaping can hide
// credentials. Some fixed report keys describe redaction counters themselves.
const inspector = createRedactor();
const redactionKinds = new Set(TEXT_PATTERNS.map(pattern => pattern.kind));
export const isRedactionKind = key => redactionKinds.has(key);
export function unsafeJson(value, depth = 0) {
  if (depth > 72) return true;
  if (typeof value === "number") return !Number.isFinite(value);
  if (typeof value === "string") return !value.isWellFormed() || inspector.redactText(value) !== value;
  if (Array.isArray(value)) return value.some(item => unsafeJson(item, depth + 1));
  if (!value || typeof value !== "object") return false;
  return Object.keys(value).some(key => isSecretFieldName(key) ||
    unsafeJson(key, depth + 1) || unsafeJson(value[key], depth + 1));
}
