/** Client-side validation mirroring Rust guards (UX only; Rust enforces authoritatively). */

import type { DeepLinkAction } from "../runtime/types";
import { WINDOW_LABELS, isWindowLabel, type WindowLabel } from "../../app/window";

export interface ValidationResult<T> {
  ok: boolean;
  value?: T;
  code?: string;
  message?: string;
}

const MAX_URL_LEN = 2048;
const MAX_PAT_LEN = 512;

/** Validates/normalizes a server origin: http/https only, no credentials, path, query or hash. */
export function normalizeServerUrl(raw: string): ValidationResult<string> {
  const trimmed = raw.trim();
  if (trimmed.length === 0 || trimmed.length > MAX_URL_LEN) {
    return { ok: false, code: "invalid_url", message: "Enter a valid server URL." };
  }
  if (/[\s\u0000-\u001f\u007f]/.test(trimmed)) {
    return { ok: false, code: "invalid_url", message: "URL contains invalid characters." };
  }
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { ok: false, code: "invalid_url", message: "Enter a valid server URL." };
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return { ok: false, code: "invalid_scheme", message: "Only http and https server URLs are allowed." };
  }
  if (parsed.username || parsed.password) {
    return { ok: false, code: "invalid_url", message: "Server URL must not contain credentials." };
  }
  if (!parsed.hostname) {
    return { ok: false, code: "invalid_url", message: "Server URL must include a host." };
  }
  if (parsed.search || parsed.hash) {
    return { ok: false, code: "invalid_url", message: "Server URL must be an origin without query or fragment." };
  }
  if (parsed.pathname && parsed.pathname !== "/") {
    return { ok: false, code: "invalid_url", message: "Server URL must be an origin without a path." };
  }
  const origin = parsed.origin.replace(/\/$/, "");
  return { ok: true, value: origin };
}

/** Validates a PAT input without ever echoing the token in error messages. */
export function validatePatInput(raw: string): ValidationResult<string> {
  const trimmed = raw.trim();
  if (trimmed.length === 0 || trimmed.length > MAX_PAT_LEN) {
    return {
      ok: false,
      code: "invalid_token_format",
      message: "Personal access token is empty or too long.",
    };
  }
  if (/[\s\u0000-\u001f\u007f]/.test(trimmed)) {
    return {
      ok: false,
      code: "invalid_token_format",
      message: "Personal access token contains whitespace or control characters.",
    };
  }
  if (trimmed.startsWith("atr_agt_")) {
    return {
      ok: false,
      code: "invalid_token_format",
      message: "Agent tokens cannot be used to sign in to Atrium Desktop.",
    };
  }
  if (!trimmed.startsWith("atr_pat_") || trimmed.length < "atr_pat_".length + 8) {
    return {
      ok: false,
      code: "invalid_token_format",
      message: "Personal access token must start with atr_pat_.",
    };
  }
  return { ok: true, value: trimmed };
}

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function isUuid(value: unknown): value is string {
  return typeof value === "string" && UUID_PATTERN.test(value);
}

/** Validates a deep link payload received from the Rust core before navigating (defense in depth). */
export function normalizeDeepLinkAction(raw: unknown): DeepLinkAction | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  const window = record.window;
  if (typeof window !== "string" || !isWindowLabel(window)) return null;
  const action: DeepLinkAction = { window: window as WindowLabel };
  for (const key of ["task_id", "run_id", "round_id", "project_id"] as const) {
    const value = record[key];
    if (value === undefined || value === null) continue;
    if (!isUuid(value)) return null;
    action[key] = value.toLowerCase();
  }
  return action;
}

/** Validates window labels accepted from external inputs. */
export function normalizeWindowLabel(raw: unknown): WindowLabel | null {
  if (typeof raw !== "string") return null;
  const normalized = raw.trim().toLowerCase();
  if (normalized === "design") return "studio";
  return (WINDOW_LABELS as readonly string[]).includes(normalized)
    ? (normalized as WindowLabel)
    : null;
}

/** Returns a safe, generic error key fragment for localization. */
export function authErrorKey(code: string | null | undefined): string {
  const safe = (code ?? "").replace(/[^a-z_]/g, "");
  return safe || "generic";
}
