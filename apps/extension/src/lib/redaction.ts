/** Redaction helpers: never put tokens into errors, logs or exported drafts. */

const TOKEN_PATTERN = /\batr_(pat|agt)_[A-Za-z0-9_-]+/g;

/** Display-safe token marker; never includes token characters. */
export function redactToken(token: string): string {
  if (token.startsWith("atr_pat_")) return "atr_pat_…";
  if (token.startsWith("atr_agt_")) return "atr_agt_…";
  return token ? "…" : "";
}

/** Replace exact secrets and any embedded Atrium token-like strings with a marker. */
export function redactSecrets(text: string, secrets: readonly string[] = []): string {
  let output = String(text ?? "");
  for (const secret of secrets) {
    if (secret && secret.length >= 4) output = output.split(secret).join("[redacted]");
  }
  return output.replace(TOKEN_PATTERN, (_match, kind: string) => `atr_${kind}_[redacted]`);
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
