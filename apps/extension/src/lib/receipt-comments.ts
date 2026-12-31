import { isUuidV7 } from "@atrium/annotations";
import { ApiError, type AtriumApi } from "./api.ts";
import type { ConnectionConfig } from "./config.ts";
import { isRecord } from "./messages.ts";
import type { UploadReceipt } from "./offline.ts";
import { redactSecrets } from "./redaction.ts";

interface Target {
  project_id: string;
  target_kind: "task" | "round";
  target_id: string;
}

export interface Comment extends Target {
  id: string;
  parent_id?: string;
  author_account_id?: string;
  author_display_name: string;
  body?: string;
  deleted: boolean;
  edited_at?: string;
  created_at: string;
  updated_at: string;
  revision: number;
}

type Result = { page: { items: Comment[]; next_cursor?: string | null } } | { comment: Comment };

function invalidResponse(): never {
  throw new ApiError({ status: 502, code: "invalid_response", message: "Invalid comment response." });
}

function validTimestamp(value: unknown): value is string {
  return typeof value === "string" && value.length === 24 && Number.isFinite(Date.parse(value)) &&
    new Date(value).toISOString() === value;
}

function validCursor(value: unknown, token: string): value is string {
  return typeof value === "string" && /^[A-Za-z0-9_-]{1,1024}$/.test(value) &&
    redactSecrets(value, [token]) === value;
}

function validText(value: unknown, limit: number): value is string {
  // Match Rust's chars().count() for supplementary Unicode characters.
  return typeof value === "string" && value.length <= limit * 2 && value.trim() !== "" &&
    !/[\uD800-\uDFFF]/u.test(value) && [...value].length <= limit;
}

export function validCommentBody(body: unknown, token = ""): body is string {
  return validText(body, 4000) && body === redactSecrets(body, token ? [token] : []);
}

function parseComment(
  value: unknown, target: Target, token: string, posted?: { author: string; parent: string | undefined },
): Comment {
  if (!isRecord(value) || "error" in value || value.project_id !== target.project_id ||
      value.target_kind !== target.target_kind || value.target_id !== target.target_id) invalidResponse();
  const { id, parent_id, author_account_id, author_display_name, body, deleted,
    edited_at, created_at, updated_at, revision } = value;
  if (!isUuidV7(id) || (parent_id != null && (!isUuidV7(parent_id) || parent_id === id)) ||
      (author_account_id != null && !isUuidV7(author_account_id)) ||
      !validText(author_display_name, 120) ||
      typeof deleted !== "boolean" || (deleted ? body != null : !validText(body, 4000)) ||
      (posted && (deleted || author_account_id !== posted.author || (parent_id ?? undefined) !== posted.parent)) ||
      !validTimestamp(created_at) || !validTimestamp(updated_at) ||
      (edited_at != null && !validTimestamp(edited_at)) ||
      typeof revision !== "number" || !Number.isSafeInteger(revision) || revision < 1) invalidResponse();

  return {
    ...target, id, deleted, created_at, updated_at, revision,
    author_display_name: redactSecrets(author_display_name, [token]),
    ...(parent_id != null && { parent_id }),
    ...(author_account_id != null && { author_account_id }),
    ...(edited_at != null && { edited_at }),
    ...(!deleted && typeof body === "string" && { body: redactSecrets(body, [token]) }),
  };
}

export async function receiptCommentRequest(
  api: AtriumApi, config: ConnectionConfig, receipt: UploadReceipt, raw: Record<string, unknown>,
): Promise<Result> {
  const { projectId, accountId, captureId, targetKind, targetId, body, cursor, parentId } = raw;
  const { token } = config;
  if (!isUuidV7(projectId) || projectId !== config.project_id || projectId !== receipt.project_id ||
      !isUuidV7(accountId) || accountId !== config.profile?.account_id || accountId !== receipt.account_id ||
      !isUuidV7(captureId) || captureId !== receipt.capture_id ||
      (targetKind !== "task" && targetKind !== "round") || !isUuidV7(targetId) ||
      targetId !== (targetKind === "task" ? receipt.task_id : receipt.task_round_id ?? receipt.round_id) ||
      (cursor !== undefined && (body !== undefined || !validCursor(cursor, token))) ||
      (parentId !== undefined && (body === undefined || !isUuidV7(parentId))) ||
      (body !== undefined && !validCommentBody(body, token))) {
    throw new ApiError({ status: 422, code: "validation_failed", message: "Invalid comment request." });
  }

  const target: Target = { project_id: projectId, target_kind: targetKind, target_id: targetId };
  const path = `/api/v1/${targetKind}s/${targetId}/comments`;
  if (body !== undefined) {
    const data = await api.request<unknown>(path, {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ body, parent_id: parentId }),
    });
    return { comment: parseComment(data, target, token, { author: accountId, parent: parentId }) };
  }

  const data = await api.request<unknown>(`${path}?limit=50`, { commentCursor: cursor });
  if (!isRecord(data) || "error" in data || !Array.isArray(data.items) || data.items.length > 50 ||
      data.has_more !== (data.next_cursor != null)) invalidResponse();
  const next = data.next_cursor;
  if (next != null && (!validCursor(next, token) || next === cursor)) invalidResponse();
  const items = data.items.map(item => parseComment(item, target, token));
  if (new Set(items.map(item => item.id)).size !== items.length) invalidResponse();
  return { page: { items, ...(next != null && { next_cursor: next }) } };
}
