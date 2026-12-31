import type { MessageKey } from "./i18n.ts";
import { redactSecrets } from "./redaction.ts";

/** Manual fields stay in the panel until the user sends them. The background
 * validates them again and only forwards these fields to the Backlog endpoint. */
export interface TaskFields {
  title: string;
  description?: string;
  acceptanceCriteria?: string;
  priority?: number;
  roleKey?: string;
}

type FieldResult = { data: TaskFields } | { field: keyof TaskFields; error: MessageKey };
export const MAX_TASK_TEXT = 16_000;

function text(value: unknown, limit: number, token: string): string | null {
  if (typeof value !== "string" || value.length > limit * 2 || /[\u0000\uD800-\uDFFF]/u.test(value)) return null;
  const trimmed = value.trim();
  if ([...trimmed].length > limit) return null;
  const clean = redactSecrets(trimmed, [token]);
  return [...clean].length <= limit ? clean : null;
}

export function parseTaskFields(input: Record<string, unknown>, token: string): FieldResult {
  const title = text(input.title, 200, token);
  if (!title) return { field: "title", error: "task.invalidTitle" };
  const data: TaskFields = { title };
  for (const field of ["description", "acceptanceCriteria"] as const) {
    if (input[field] === undefined) continue;
    const value = text(input[field], MAX_TASK_TEXT, token);
    if (value === null) return { field, error: "task.invalidText" };
    if (!value) continue;
    if (field === "acceptanceCriteria" && input.approvedDraft !== undefined) {
      return { field, error: "task.conflictingCriteria" };
    }
    data[field] = value;
  }
  const { priority, roleKey } = input;
  if (priority !== undefined) {
    if (typeof priority !== "number" || !Number.isInteger(priority) || Math.abs(priority) > 1_000_000) {
      return { field: "priority", error: "task.invalidPriority" };
    }
    data.priority = priority;
  }
  if (roleKey !== undefined) {
    const key = text(roleKey, 64, token);
    // Keep in sync with teams::valid_role_key. The server verifies availability
    // in the actual project's default team after its idempotency lookup.
    if (key === null || (key && !/^[a-z_][a-z0-9_]{0,63}$/.test(key))) {
      return { field: "roleKey", error: "task.invalidRole" };
    }
    if (key) data.roleKey = key;
  }
  return { data };
}
