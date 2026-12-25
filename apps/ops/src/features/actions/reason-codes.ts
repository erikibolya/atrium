import type { OpsMessageKey } from "../../lib/catalog";
import type { OpsActionReasonCode } from "../../lib/types";

/** Server enum values from `crates/atrium-contracts/src/ops_actions.rs` (declaration order). */
export const OPS_ACTION_REASON_CODES = [
  "incident",
  "maintenance",
  "deploy",
  "stuck_lease",
  "worker_compromised",
  "token_leak",
  "session_risk",
  "backup_restore",
  "other",
] as const satisfies readonly OpsActionReasonCode[];

export const OPS_ACTION_NOTE_MAX_CHARS = 500;
export const OPS_IDEMPOTENCY_KEY_MAX_CHARS = 200;

export const OPS_ACTION_REASON_LABEL_KEYS: Record<OpsActionReasonCode, OpsMessageKey> = {
  incident: "actions.reason.incident",
  maintenance: "actions.reason.maintenance",
  deploy: "actions.reason.deploy",
  stuck_lease: "actions.reason.stuck_lease",
  worker_compromised: "actions.reason.worker_compromised",
  token_leak: "actions.reason.token_leak",
  session_risk: "actions.reason.session_risk",
  backup_restore: "actions.reason.backup_restore",
  other: "actions.reason.other",
};

export function isOpsActionReasonCode(value: string): value is OpsActionReasonCode {
  return (OPS_ACTION_REASON_CODES as readonly string[]).includes(value);
}

/** Counts Unicode code points like Rust `chars().count()` (server note limit). */
export function noteCharCount(note: string): number {
  return Array.from(note).length;
}

/** Server `push_optional_text` rejects any Unicode control character (`char::is_control`). */
export function hasControlChars(note: string): boolean {
  for (const char of note) {
    const code = char.codePointAt(0) ?? 0;
    if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) return true;
  }
  return false;
}

export type NoteValidationError = "control_chars" | "too_long" | null;

export function validateActionNote(
  note: string,
  maxChars: number = OPS_ACTION_NOTE_MAX_CHARS,
): NoteValidationError {
  if (hasControlChars(note)) return "control_chars";
  if (noteCharCount(note) > maxChars) return "too_long";
  return null;
}

export interface ReasonedActionBody {
  reason_code: OpsActionReasonCode;
  note?: string;
}
