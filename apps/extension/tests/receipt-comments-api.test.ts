import assert from "node:assert/strict";
import test from "node:test";
import { ApiError, AtriumApi } from "../src/lib/api.ts";
import type { ConnectionConfig } from "../src/lib/config.ts";
import type { UploadReceipt } from "../src/lib/offline.ts";
import { receiptCommentRequest } from "../src/lib/receipt-comments.ts";
import { BASE_TIME, IDS, OTHER_PAT, VALID_PAT } from "./helpers.ts";

const config: ConnectionConfig = {
  schema_version: 1, server_url: "https://atrium.test", token: VALID_PAT,
  connected: true, connected_at: BASE_TIME, project_id: IDS.project,
  projects: [{ id: IDS.project, name: "Test", role: "owner" }],
  profile: { account_id: IDS.user, display_name: "Test", email: null, scopes: ["task:read", "task:write"], read_only: false },
};
const receipt: UploadReceipt = {
  schema_version: 1, draft_id: IDS.draft, capture_id: IDS.capture, project_id: IDS.project,
  account_id: IDS.user, task_id: IDS.task, round_id: IDS.round, server_origin: config.server_url,
  server_path: "/", page_title: "", url: "", created_at: BASE_TIME,
};
const raw = {
  projectId: IDS.project, captureId: IDS.capture, accountId: IDS.user, targetKind: "task", targetId: IDS.task,
};
const comment = {
  id: IDS.draft2, project_id: IDS.project, target_kind: "task", target_id: IDS.task,
  author_account_id: IDS.user, author_display_name: "Test", body: "Hello", deleted: false,
  created_at: BASE_TIME, updated_at: BASE_TIME, revision: 1,
};
const page = { items: [comment], has_more: false };

function client(response: unknown, status = 200) {
  const calls: Request[] = [];
  const api = new AtriumApi({
    serverUrl: config.server_url, token: config.token,
    fetchImpl: async (input, init) => {
      calls.push(new Request(input, init));
      return Response.json(response, { status });
    },
  });
  return { api, calls };
}

test("task page uses authenticated GET and exposes only redacted CommentView fields", async () => {
  const reply = { ...comment, author_account_id: IDS.draft, parent_id: IDS.round, edited_at: BASE_TIME };
  const deleted = {
    id: IDS.round, project_id: IDS.project, target_kind: "task", target_id: IDS.task,
    author_display_name: "Deleted account", deleted: true, created_at: BASE_TIME, updated_at: BASE_TIME, revision: 2,
  };
  const cursor = "abc_DEF-123";
  const { api, calls } = client({
    items: [{ ...reply, body: VALID_PAT, author_display_name: OTHER_PAT, private: "hidden" }, deleted],
    next_cursor: cursor, has_more: true, private: "hidden",
  });
  assert.deepEqual(await receiptCommentRequest(api, config, receipt, raw), {
    page: { items: [{ ...reply, body: "[REDACTED]", author_display_name: "[REDACTED]" }, deleted], next_cursor: cursor },
  });
  assert.equal(calls.length, 1);
  const request = calls[0]!;
  assert.equal(request.url, `${config.server_url}/api/v1/tasks/${IDS.task}/comments?limit=50`);
  assert.equal(request.method, "GET");
  assert.equal(request.headers.get("Authorization"), `Bearer ${VALID_PAT}`);
  assert.equal(request.credentials, "omit");
  assert.equal(request.body, null);
});

test("round GET follows the task round first, falling back to the upload round", async () => {
  for (const task_round_id of [IDS.draft, null]) {
    const targetId = task_round_id ?? IDS.round;
    const item = { ...comment, target_id: targetId, target_kind: "round" };
    const { api, calls } = client({ items: [item], has_more: false });
    assert.deepEqual(await receiptCommentRequest(api, config, { ...receipt, task_round_id },
      { ...raw, targetKind: "round", targetId, cursor: "abc_DEF-123" }), { page: { items: [item] } });
    assert.equal(calls[0]?.url, `${config.server_url}/api/v1/rounds/${targetId}/comments?limit=50&cursor=abc_DEF-123`);
  }
});

test("task and round POST send only the body, with no query or retries", async () => {
  for (const [targetKind, targetId] of [["task", IDS.task], ["round", IDS.round]] as const) {
    const body = "🙂".repeat(4000);
    const item = { ...comment, target_kind: targetKind, target_id: targetId, body };
    const { api, calls } = client({ ...item, private: "hidden" }, 201);
    assert.deepEqual(await receiptCommentRequest(api, config, receipt,
      { ...raw, targetKind, targetId, body, extra: "hidden" }), { comment: item });
    assert.equal(calls.length, 1);
    const request = calls[0]!;
    assert.equal(request.url, `${config.server_url}/api/v1/${targetKind}s/${targetId}/comments`);
    assert.equal(request.method, "POST");
    assert.equal(request.headers.get("Content-Type"), "application/json");
    assert.equal(request.headers.get("Authorization"), `Bearer ${VALID_PAT}`);
    assert.deepEqual(await request.json(), { body });
  }
  const { api, calls } = client({ error: { code: "busy", retryable: true } }, 503);
  await assert.rejects(receiptCommentRequest(api, config, receipt, { ...raw, body: "Hello" }),
    { name: "ApiError", status: 503, code: "busy" });
  assert.equal(calls.length, 1);
});

test("a reply sends its exact parent and cannot accept a top-level or different reply", async () => {
  const body = "Thanks";
  const expected = { ...comment, body, parent_id: IDS.draft };
  const request = { ...raw, body, parentId: IDS.draft };
  const { api, calls } = client(expected);
  assert.deepEqual(await receiptCommentRequest(api, config, receipt, request), { comment: expected });
  assert.deepEqual(await calls[0]!.json(), { body, parent_id: IDS.draft });
  for (const bad of [comment, { ...expected, parent_id: IDS.user }, { ...expected, revision: 0 }]) {
    await assert.rejects(receiptCommentRequest(client(bad).api, config, receipt, request), { code: "invalid_response" });
  }
  await assert.rejects(receiptCommentRequest(client(expected).api, config, receipt, { ...raw, body }),
    { code: "invalid_response" });
});

test("invalid identity, destination, body or cursor fails locally without echoing input", async () => {
  const { api, calls } = client(page);
  for (const change of [
    { accountId: IDS.draft }, { projectId: IDS.draft }, { captureId: IDS.draft },
    { targetKind: "run" }, { targetId: IDS.round }, { targetKind: "round", targetId: IDS.round },
    { body: "Hello", cursor: "abc" }, { body: null }, { body: "  " }, { body: "a".repeat(4001) },
    { body: VALID_PAT }, { body: OTHER_PAT }, { body: "password=hidden" }, { body: "\uD800" },
    { parentId: IDS.draft }, { body: "Hello", parentId: null }, { body: "Hello", parentId: "unknown" },
    { body: "Hello", parentId: IDS.draft, cursor: "abc" },
    { cursor: "" }, { cursor: null }, { cursor: "a".repeat(1025) }, { cursor: "abc&limit=2" }, { cursor: VALID_PAT },
  ]) {
    await assert.rejects(receiptCommentRequest(api, config, { ...receipt, task_round_id: IDS.draft }, { ...raw, ...change }),
      error => error instanceof ApiError && error.status === 422 && !/hidden|atr_pat_/.test(error.message));
  }
  const v4 = IDS.task.replace("-7", "-4");
  await assert.rejects(receiptCommentRequest(api, config, { ...receipt, task_id: v4 }, { ...raw, targetId: v4 }), ApiError);
  await assert.rejects(receiptCommentRequest(api, { ...config, project_id: IDS.draft }, receipt, raw), ApiError);
  await assert.rejects(receiptCommentRequest(api, { ...config, profile: null }, receipt, raw), ApiError);
  assert.equal(calls.length, 0);
});

test("page limit is inclusive and pagination cannot return the current cursor", async () => {
  const items = Array.from({ length: 51 }, (_, i) => ({
    ...comment, id: IDS.draft.slice(0, -2) + i.toString(16).padStart(2, "0"),
  }));
  const full = { items: items.slice(0, 50), next_cursor: "abc" };
  const { api } = client({ ...full, has_more: true });
  assert.deepEqual(await receiptCommentRequest(api, config, receipt, raw), { page: full });
  await assert.rejects(receiptCommentRequest(api, config, receipt, { ...raw, cursor: "abc" }), { code: "invalid_response" });
  await assert.rejects(receiptCommentRequest(client({ ...page, items }).api, config, receipt, raw), { code: "invalid_response" });
});

test("rejects malformed or mixed pages atomically and invalid creation receipts", async () => {
  const invalid = { name: "ApiError", code: "invalid_response", status: 502 };
  for (const response of [
    null, { items: [] }, { ...page, has_more: true }, { ...page, next_cursor: "abc" },
    { ...page, has_more: true, next_cursor: "a/b" }, { ...page, has_more: true, next_cursor: VALID_PAT },
    { ...page, items: [comment, comment] },
  ]) {
    await assert.rejects(receiptCommentRequest(client(response).api, config, receipt, raw), invalid);
  }
  for (const change of [
    { project_id: IDS.draft }, { target_kind: "round" }, { target_id: IDS.round }, { id: "invalid" },
    { parent_id: 1 }, { author_account_id: "invalid" }, { author_display_name: null },
    { author_display_name: "a".repeat(121) }, { created_at: "2026-02-31T12:00:00.000Z" },
    { created_at: "invalid" }, { updated_at: null }, { edited_at: 4 }, { revision: 1.5 },
    { deleted: 1 }, { body: null }, { body: "a".repeat(4001) }, { deleted: true, body: "hidden" },
  ]) {
    const items = [comment, { ...comment, id: IDS.draft, ...change }];
    await assert.rejects(receiptCommentRequest(client({ ...page, items }).api, config, receipt, raw), invalid);
  }
  for (const change of [{ author_account_id: IDS.draft }, { author_account_id: null },
    { target_id: IDS.round }, { project_id: IDS.draft }, { deleted: true, body: null }]) {
    await assert.rejects(receiptCommentRequest(client({ ...comment, ...change }).api, config, receipt,
      { ...raw, body: "Hello" }), invalid);
  }
});
