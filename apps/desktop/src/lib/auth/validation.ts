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

const MAX_EMAIL_LEN = 254;
const MAX_RECOVERY_TOKEN_LEN = 512;
const MAX_PASSWORD_LEN = 1024;
/** Default server password policy minimum (Rust/server remains authoritative). */
export const MIN_PASSWORD_CHARS = 12;

/** Validates an email for recovery/invite forms without echoing the value in errors. */
export function validateRecoveryEmail(raw: string): ValidationResult<string> {
  const email = raw.trim();
  if (
    email.length === 0 ||
    Array.from(email).length > MAX_EMAIL_LEN ||
    /[\s\u0000-\u001f\u007f]/.test(email)
  ) {
    return {
      ok: false,
      code: "invalid_email",
      message: "Enter a valid email address.",
    };
  }
  const parts = email.split("@");
  const local = parts[0] ?? "";
  const domain = parts[1] ?? "";
  if (
    parts.length !== 2 ||
    local.length === 0 ||
    domain.length === 0 ||
    !domain.includes(".") ||
    domain.startsWith(".") ||
    domain.endsWith(".")
  ) {
    return {
      ok: false,
      code: "invalid_email",
      message: "Enter a valid email address.",
    };
  }
  return { ok: true, value: email };
}

/** Validates a one-time reset/invite token shape (no whitespace/control characters). */
export function validateRecoveryToken(raw: string): ValidationResult<string> {
  const token = raw.trim();
  if (
    token.length === 0 ||
    token.length > MAX_RECOVERY_TOKEN_LEN ||
    /[\s\u0000-\u001f\u007f]/.test(token)
  ) {
    return {
      ok: false,
      code: "invalid_token_input",
      message: "The token is invalid or no longer usable.",
    };
  }
  return { ok: true, value: token };
}

/** Validates a chosen new password for UX; the server enforces its full policy. */
export function validateNewPassword(raw: string): ValidationResult<string> {
  const length = Array.from(raw).length;
  if (length === 0 || length > MAX_PASSWORD_LEN || raw.includes("\u0000")) {
    return {
      ok: false,
      code: "invalid_password",
      message: "Enter a valid new password.",
    };
  }
  if (length < MIN_PASSWORD_CHARS) {
    return {
      ok: false,
      code: "password_too_short",
      message: `Password must be at least ${MIN_PASSWORD_CHARS} characters.`,
    };
  }
  return { ok: true, value: raw };
}

export type RecoveryMode = "login" | "reset" | "invite";

export interface RecoveryLinkRequest {
  mode: RecoveryMode;
  token: string;
}

function sanitizeRecoveryToken(raw: string | null): string {
  if (!raw) return "";
  let decoded = raw;
  try {
    decoded = decodeURIComponent(raw);
  } catch {
    return "";
  }
  const result = validateRecoveryToken(decoded);
  return result.ok ? (result.value ?? "") : "";
}

/**
 * Extracts a reset/invite token from an in-app location path, hash or explicit query parameter
 * (`reset_token` / `invite_token`). Invalid/oversized tokens are ignored, never echoed.
 */
export function parseRecoveryLink(
  location:
    | { pathname?: string; search?: string; hash?: string }
    | null
    | undefined,
): RecoveryLinkRequest {
  if (!location) return { mode: "login", token: "" };
  const pathname = location.pathname ?? "";
  const hash = (location.hash ?? "").replace(/^#/, "");
  let mode: RecoveryMode = "login";
  let token = "";
  const pathMatch = /^\/(reset|invite)\/([^/]+)\/?$/.exec(pathname);
  if (pathMatch) {
    mode = pathMatch[1] === "reset" ? "reset" : "invite";
    token = sanitizeRecoveryToken(pathMatch[2] ?? "");
  } else {
    const hashMatch = /^\/(reset|invite)\/([^/]+)\/?$/.exec(hash);
    if (hashMatch) {
      mode = hashMatch[1] === "reset" ? "reset" : "invite";
      token = sanitizeRecoveryToken(hashMatch[2] ?? "");
    }
  }
  if (location.search) {
    const params = new URLSearchParams(location.search);
    const resetToken = sanitizeRecoveryToken(params.get("reset_token"));
    const inviteToken = sanitizeRecoveryToken(params.get("invite_token"));
    if (resetToken) {
      mode = "reset";
      token = resetToken;
    } else if (inviteToken) {
      mode = "invite";
      token = inviteToken;
    }
  }
  return { mode, token };
}

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function isUuid(value: unknown): value is string {
  return typeof value === "string" && UUID_PATTERN.test(value);
}

const BRIEF_NODE_ID_PATTERN = /^[A-Za-z0-9._-]{1,64}$/;
const SCREEN_ID_PATTERN = /^[A-Za-z0-9._:-]{1,64}$/;

/** Validates a deep link payload received from the Rust core before navigating (defense in depth). */
export function normalizeDeepLinkAction(raw: unknown): DeepLinkAction | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  const window = record.window;
  if (typeof window !== "string" || !isWindowLabel(window)) return null;
  const action: DeepLinkAction = { window: window as WindowLabel };
  for (const key of [
    "task_id",
    "run_id",
    "round_id",
    "project_id",
    "study_id",
    "brief_id",
    "variant_id",
  ] as const) {
    const value = record[key];
    if (value === undefined || value === null) continue;
    if (!isUuid(value)) return null;
    action[key] = value.toLowerCase();
  }
  const revision = record.brief_revision;
  if (revision !== undefined && revision !== null) {
    if (
      typeof revision !== "number" ||
      !Number.isSafeInteger(revision) ||
      revision < 1
    ) {
      return null;
    }
    action.brief_revision = revision;
  }
  const nodeId = record.node_id;
  if (nodeId !== undefined && nodeId !== null) {
    if (typeof nodeId !== "string" || !BRIEF_NODE_ID_PATTERN.test(nodeId)) return null;
    action.node_id = nodeId;
  }
  const screen = record.screen;
  if (screen !== undefined && screen !== null) {
    if (typeof screen !== "string" || !SCREEN_ID_PATTERN.test(screen)) return null;
    action.screen = screen;
  }
  const selectedNodeIds = record.selected_node_ids;
  if (selectedNodeIds !== undefined && selectedNodeIds !== null) {
    if (!Array.isArray(selectedNodeIds) || selectedNodeIds.length > 32) return null;
    const unique: string[] = [];
    for (const value of selectedNodeIds) {
      if (typeof value !== "string" || !BRIEF_NODE_ID_PATTERN.test(value)) return null;
      if (!unique.includes(value)) unique.push(value);
    }
    if (unique.length > 0) action.selected_node_ids = unique;
  }
  const selectedSketchId = record.selected_sketch_id;
  if (selectedSketchId !== undefined && selectedSketchId !== null) {
    if (typeof selectedSketchId !== "string" || !BRIEF_NODE_ID_PATTERN.test(selectedSketchId)) {
      return null;
    }
    action.selected_sketch_id = selectedSketchId;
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
