import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { CONFIG_STORAGE_KEY, connectionReference, type ConnectionConfig } from "../src/lib/config.ts";
import { readContactSheet, sheetKey } from "../src/lib/contact-sheet.ts";
import { mountContactSheet } from "../src/sidepanel/contact-sheet.ts";
import { FakeDocument, FakeElement } from "./fake-dom.ts";
import {
  RECEIPTS_STORAGE_KEY, appendReceipt, loadReceiptStore, normalizeReceiptStore, updateReceiptTask,
  withReceipt, type UploadReceipt,
} from "../src/lib/offline.ts";
import { MSG } from "../src/lib/messages.ts";
import { createRouter } from "../src/lib/router.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { VALID_PAT, OTHER_PAT, validViewport } from "./helpers.ts";

const id = (n: number) => `01950000-0000-7000-8000-00000000000${n}`;
const png = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADElEQVR4nGNgIB0AAAA0AAF2Xq7DAAAAAElFTkSuQmCC";
const hash = (bytes: Uint8Array) => `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
const unavailable = { state: "unavailable" };
const times = [0, 130, 234, 509];

function fixture(bytes = Buffer.from(png, "base64")) {
  const config: ConnectionConfig = {
    schema_version: 1, connected: true, connected_at: "2026-01-01T00:00:00Z",
    server_url: "https://example.test/team", token: VALID_PAT, project_id: id(1),
    projects: [{ id: id(1), name: "test", role: "owner" }],
    profile: { account_id: id(2), display_name: null, email: null, read_only: false,
      scopes: ["capture:write", "capture:read", "artifact:read"] },
  };
  const receipt: UploadReceipt = {
    schema_version: 1, server_origin: "https://example.test", server_path: "/team",
    account_id: id(2), project_id: id(1), capture_id: id(3), round_id: id(4), draft_id: id(5),
    created_at: config.connected_at!, page_title: "", url: "",
  };
  const media = { artifact_id: id(6), mime: "video/webm" as const, width: 2, height: 2,
    size_bytes: 4096, duration_ms: 510, sha256: `sha256:${"a".repeat(64)}` };
  receipt.kind = "video";
  receipt.media = { ...media };
  const item = { source_artifact_id: media.artifact_id, artifact_id: id(7), kind: "contact_sheet",
    status: "ready", width: 4, height: 4, mime: "image/png", size_bytes: bytes.length,
    sha256: hash(bytes), timestamps_ms: [...times] };
  const capture = { schema_version: 1, id: id(3), project_id: id(1), round_id: id(4),
    created_by: { kind: "user", id: id(2) }, source: "extension", source_client: "extension",
    kind: "video", status: "submitted", media, derivation: { status: "ready", artifacts: [item] } };
  const descriptor = { project_id: id(1), artifact_id: id(7), mime: item.mime, size_bytes: bytes.length,
    sha256: item.sha256, state: "available", preview_url: "https://evil.test/" };
  const headers = new Headers({ "content-type": "image/png", "x-atrium-preview-state": "available",
    "cache-control": "no-store", "content-length": String(bytes.length) });
  const calls: Request[] = [];
  const replies = [
    () => Response.json(capture),
    () => Response.json(descriptor, { headers: { "cache-control": "no-store" } }),
    () => new Response(bytes, { headers }),
  ];
  const expected = connectionReference(config);
  const load = () => readContactSheet(async (input, init) => {
    calls.push(new Request(input, init));
    return replies[calls.length - 1]!();
  }, config, expected, receipt);
  return { config, receipt, capture, media, item, descriptor, headers, calls, replies, expected, load };
}

test("receipt persistence, replay and task edits retain only the matching source", async () => {
  const { config, receipt } = fixture();
  const legacy = { ...receipt, kind: undefined, media: undefined, server_path: "/legacy" };
  const storage = createMemoryStorage();
  await appendReceipt(legacy, storage);
  await appendReceipt(receipt, storage);
  await appendReceipt(receipt, storage);
  await updateReceiptTask(receipt.capture_id, { task_id: id(8), task_title: "Task" }, storage, config);
  const edited = await loadReceiptStore(storage);
  assert.equal(edited.receipts.length, 2);
  assert.equal(edited.receipts[0]?.kind, "video");
  assert.deepEqual(edited.receipts[0]?.media, receipt.media);
  assert.equal(edited.receipts[0]?.task_id, id(8));
  assert.equal(edited.receipts[1]?.task_id, undefined);
  assert.equal(edited.receipts[1]?.media, undefined);
  const replaced = withReceipt(edited, { ...receipt, draft_id: id(9), media: undefined });
  assert.equal(replaced.receipts[0]?.media, undefined);
  assert.equal(sheetKey(config, edited.receipts[1]), undefined);
  assert.equal(sheetKey(config, { ...receipt, kind: "trace" }), undefined);
  assert.equal(sheetKey(config, { ...receipt, media: undefined }), undefined);
  assert.equal(sheetKey(config, { ...receipt, account_id: id(9) }), undefined);
  assert.equal(sheetKey(config, { ...receipt, server_path: "/legacy" }), undefined);
});

test("normalization whitelists WebM metadata per row, even for duplicate identifiers", () => {
  const { receipt, media } = fixture();
  const other = { ...media, artifact_id: id(9), sha256: `sha256:${"b".repeat(64)}` };
  const rows = normalizeReceiptStore({ receipts: [
    { ...receipt, media: { ...media, data_url: "data:image/png;base64,abc", token: VALID_PAT }, png },
    { ...receipt, media: other }, { ...receipt, media: undefined }, { ...receipt, kind: "trace" },
    { ...receipt, kind: "screenshot" }, { ...receipt, kind: "forged" }, { ...receipt, schema_version: 2 },
  ] }).receipts;
  assert.deepEqual(rows[0], receipt);
  assert.deepEqual(rows[1]?.media, other);
  assert.deepEqual(rows.slice(2).map(row => row.kind), ["video", "trace", "screenshot", undefined, undefined]);
  assert.ok(rows.slice(2).every(row => !("media" in row)));
  for (const invalid of [{ artifact_id: "../bad" }, { mime: "image/png" }, { sha256: VALID_PAT },
    { width: 1921 }, { height: 0 }, { duration_ms: 10001 }, { size_bytes: 8388609 }, { width: 1.5 }]) {
    const [row] = normalizeReceiptStore({ receipts: [{ ...receipt, media: { ...media, ...invalid } }] }).receipts;
    assert.ok(row && !("media" in row));
  }
});

test("history previews resolve one stored capture in scope before every GET and after the PNG", async () => {
  for (const conflictAt of [0, 1, 2, 3, null]) {
    const f = fixture();
    const newest = { ...f.receipt, capture_id: id(8), draft_id: id(9), kind: "screenshot" as const };
    const rows = [newest, f.receipt, { ...f.receipt, account_id: id(9) }, { ...f.receipt, project_id: id(9) },
      { ...f.receipt, server_path: "/other" }, { ...f.receipt, server_origin: "https://other.test" }];
    const storage = createMemoryStorage({ [CONFIG_STORAGE_KEY]: f.config });
    const save = (...extra: UploadReceipt[]) => storage.set({
      [RECEIPTS_STORAGE_KEY]: { schema_version: 1, receipts: [...rows, ...extra] },
    });
    const conflict = { ...newest, capture_id: f.receipt.capture_id };
    const router = createRouter({
      storage, hasOriginPermission: async () => true,
      getActiveTab: async () => ({}), captureVisibleTab: async () => "", readViewport: async () => validViewport(),
      injectOverlayHost: async () => {}, sendToTab: async () => {},
      fetchImpl: async (input, init) => {
        f.calls.push(new Request(input, init));
        if (f.calls.length === conflictAt) await save(conflict);
        return f.replies[f.calls.length - 1]!();
      },
    });
    const request = { type: MSG.contactSheet, expected: f.expected, receiptKey: sheetKey(f.config, f.receipt) };
    const denied = { ok: true, sheet: unavailable };
    await save();
    assert.deepEqual(await router.handleMessage({ ...request, captureId: id(8) }), denied);
    assert.deepEqual(await router.handleMessage({ ...request, receiptKey: id(3) }), denied);
    await save(f.receipt);
    assert.deepEqual(await router.handleMessage(request), denied);
    assert.equal(f.calls.length, 0);
    await save(...(conflictAt === 0 ? [conflict] : []));
    assert.deepEqual(await router.handleMessage(request), conflictAt === null
      ? { ok: true, sheet: { state: "available", png, times } } : denied);
    assert.equal(f.calls.length, conflictAt ?? 3);
    if (f.calls.length) assert.equal(f.calls[0]!.url, `${f.config.server_url}/api/v1/captures/${id(3)}`);
  }
});

test("router stops on receipt, token, grant or account changes and rechecks after the last byte", async () => {
  for (const change of ["receipt", "token", "account", "abort", "grant", "final", "none"]) {
    const f = fixture();
    const storage = createMemoryStorage({
      [CONFIG_STORAGE_KEY]: f.config, [RECEIPTS_STORAGE_KEY]: { schema_version: 1, receipts: [f.receipt] },
    });
    let allowed = true;
    const router = createRouter({
      storage, hasOriginPermission: async () => allowed,
      getActiveTab: async () => ({}), captureVisibleTab: async () => "", readViewport: async () => validViewport(),
      injectOverlayHost: async () => {}, sendToTab: async () => {},
      fetchImpl: async (input, init) => {
        f.calls.push(new Request(input, init));
        if (change === "receipt" || (change === "final" && f.calls.length === 3)) {
          await storage.set({ [RECEIPTS_STORAGE_KEY]: { schema_version: 1, receipts: [{ ...f.receipt, draft_id: id(9) }] } });
        }
        if (change === "token") await storage.set({ [CONFIG_STORAGE_KEY]: { ...f.config, token: OTHER_PAT } });
        if (change === "account") await storage.set({ [CONFIG_STORAGE_KEY]: {
          ...f.config, profile: { ...f.config.profile, account_id: id(8) },
        } });
        if (change === "abort") router.invalidateContactSheets();
        if (change === "grant") allowed = false;
        return f.replies[f.calls.length - 1]!();
      },
    });
    const request = { type: MSG.contactSheet, expected: f.expected,
      receiptKey: sheetKey(f.config, f.receipt) };
    const local = await router.handleMessage({ ...request, type: MSG.receiptList, action: "contactSheet" });
    assert.ok(local.ok && "store" in local && !("sheet" in local));
    assert.equal(f.calls.length, 0);
    const denied = { ok: true, sheet: unavailable };
    assert.deepEqual(await router.handleMessage({ ...request, expected: undefined }), denied);
    assert.deepEqual(await router.handleMessage({ ...request, receiptKey: "stale" }), denied);
    assert.equal(f.calls.length, 0);
    assert.deepEqual(await router.handleMessage(request), change === "none"
      ? { ok: true, sheet: { state: "available", png, times } } : denied, change);
    assert.equal(f.calls.length, change === "final" || change === "none" ? 3 : 1, change);
    if (change === "abort") assert.equal(f.calls[0]!.signal.aborted, true);
  }
});

test("reads only fixed scoped routes, returns only PNG and row-major times", async () => {
  const f = fixture();
  const path = `/artifacts/${id(7)}/preview`;
  assert.deepEqual(await f.load(), { state: "available", png, times });
  assert.deepEqual(f.calls.map(r => r.url), [`/captures/${id(3)}`, `${path}/descriptor`, path]
    .map(route => `${f.config.server_url}/api/v1${route}`));
  for (const r of f.calls) {
    assert.equal(r.method, "GET");
    assert.equal(r.headers.get("authorization"), `Bearer ${VALID_PAT}`);
    assert.equal(r.cache, "no-store");
    assert.equal(r.redirect, "error");
    assert.equal(r.credentials, "omit");
  }
  const alternate = fixture();
  alternate.config.profile!.scopes = ["capture:write", "task:read", "design:read"];
  assert.deepEqual(await alternate.load(), { state: "unavailable" });
  assert.equal(alternate.calls.length, 0);
  Object.assign(alternate.expected, connectionReference(alternate.config));
  assert.deepEqual(await alternate.load(), { state: "available", png, times });
});

test("the last WebM frame can start at the stored endpoint, including exactly 10 seconds", async () => {
  for (const duration of [510, 10_000]) {
    const f = fixture();
    f.receipt.media!.duration_ms = f.media.duration_ms = duration;
    f.item.timestamps_ms[3] = duration;
    assert.deepEqual(await f.load(), { state: "available", png, times: [0, 130, 234, duration] });
    assert.equal(f.calls.length, 3);
  }
});

test("the side panel renders the inclusive decoder limit and clears invalid labels", async ctx => {
  const doc = new FakeDocument();
  const original = Object.getOwnPropertyDescriptor(globalThis, "document");
  Object.defineProperty(globalThis, "document", { value: doc, configurable: true });
  ctx.after(() => {
    if (original) Object.defineProperty(globalThis, "document", original);
    else Reflect.deleteProperty(globalThis, "document");
  });
  for (const end of [10_000, 10_001]) {
    const root = doc.createElement("div");
    const unmount = mountContactSheet(root as unknown as HTMLElement,
      async () => ({ state: "available", png, times: [0, 130, 234, end] }),
      { show: "Show", hide: "Hide", loading: "Loading", unavailable: "Unavailable", alt: "Four frames" });
    const button = root.children[0];
    assert.ok(button instanceof FakeElement);
    button.click();
    await Promise.resolve();
    if (end === 10_000) assert.match(root.textContent, /00:10\.000/);
    else assert.match(root.textContent, /Unavailable/);
    unmount();
    assert.equal(root.textContent, "");
  }
});

test("rejects stale connection, unrelated receipt and insufficient read scopes before fetch", async () => {
  for (const mutate of [
    (f: ReturnType<typeof fixture>) => { f.expected.verified = null; },
    f => { f.receipt.server_path = "/other"; }, f => { f.receipt.project_id = id(8); },
    f => { f.receipt.account_id = id(8); }, f => { f.receipt.capture_id = "../escape"; },
    f => { f.receipt.round_id = null; }, f => { f.config.profile!.scopes = ["capture:write", "task:read"]; },
    f => { f.config.profile!.scopes = ["capture:write", "artifact:read"]; },
  ] satisfies Array<(f: ReturnType<typeof fixture>) => void>) {
    const f = fixture();
    mutate(f);
    assert.deepEqual(await f.load(), unavailable);
    assert.equal(f.calls.length, 0);
  }
});

test("rejects foreign capture, broken source, dimensions and times before descriptor", async () => {
  for (const changes of [
    { capture: { id: id(8) } }, { capture: { project_id: id(8) } }, { capture: { round_id: id(8) } },
    { capture: { created_by: { kind: "user", id: id(8) } } }, { capture: { kind: "screenshot" } },
    { capture: { source: "desktop" } }, { capture: { status: "deleted" } },
    { capture: { derivation: { status: "unavailable", artifacts: [] } } },
    { media: { mime: "video/mp4" } }, { media: { duration_ms: 509 } }, { media: { duration_ms: 10001 } },
    { media: { width: 1921 } }, { media: { size_bytes: 8388609 } }, { media: { sha256: "" } },
    { media: { sha256: `sha256:${"e".repeat(64)}` } }, { media: { duration_ms: 511 } },
    { media: { size_bytes: 8192 } }, { media: { artifact_id: id(8) }, item: { source_artifact_id: id(8) } },
    { item: { artifact_id: id(6) } }, { item: { source_artifact_id: id(8) } }, { item: { width: 6 } },
    { item: { size_bytes: 524289 } }, { item: { height: 3 } }, { item: { kind: "poster" } },
    { item: { status: "pending" } }, { item: { timestamps_ms: [1, 2, 2, 4] } },
    { item: { timestamps_ms: [0, 130, 234, 511] } },
    { item: { timestamps_ms: [1, 2, 3] } }, { item: { timestamps_ms: [-1, 2, 3, 4] } },
  ]) {
    const f = fixture();
    Object.assign(f.capture, changes.capture);
    Object.assign(f.media, changes.media);
    Object.assign(f.item, changes.item);
    assert.deepEqual(await f.load(), unavailable, JSON.stringify(changes));
    assert.equal(f.calls.length, 1);
  }
});

test("descriptor must match; no redirects, oversized streams or error details", async () => {
  for (const change of [{ state: "missing" }, { artifact_id: id(8) }, { project_id: id(8) },
    { mime: "text/html" }, { size_bytes: 1 }, { sha256: `sha256:${"b".repeat(64)}` }]) {
    const f = fixture();
    Object.assign(f.descriptor, change);
    assert.deepEqual(await f.load(), unavailable);
    assert.equal(f.calls.length, 2);
  }
  for (const reply of [
    () => { throw Error("secret"); }, () => new Response("secret", { status: 403 }),
    () => Response.redirect("https://evil.test/"), () => new Response(new Uint8Array(8388609),
      { headers: { "content-type": "application/json" } }),
  ]) {
    const f = fixture();
    f.replies[0] = reply;
    assert.deepEqual(await f.load(), unavailable);
    assert.equal(f.calls.length, 1);
  }
});

test("deadline aborts a stalled response stream and discards late data", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const f = fixture();
  let cancelled = false;
  f.replies[0] = () => new Response(new ReadableStream({ cancel() { cancelled = true; } }),
    { headers: { "content-type": "application/json" } });
  const loading = f.load();
  await new Promise<void>(resolve => setImmediate(resolve));
  t.mock.timers.tick(30_000);
  assert.deepEqual(await loading, unavailable);
  assert.equal(f.calls[0]!.signal.aborted, true);
  assert.equal(cancelled, true);
  assert.equal(f.calls.length, 1);
});

test("rejects invalid PNG even with matching hash, wrong headers, length or digest", async () => {
  for (const index of [0, 19, 25, 28, 37, 68]) {
    const bytes = Buffer.from(png, "base64");
    bytes[index] = bytes[index]! ^ 1;
    assert.deepEqual(await fixture(bytes).load(), unavailable);
  }
  for (const [name, value] of Object.entries({ "x-atrium-preview-state": "missing",
    "content-type": "image/svg+xml", "content-length": "1", "cache-control": "public" })) {
    const f = fixture();
    f.headers.set(name, value);
    assert.deepEqual(await f.load(), unavailable);
  }
  const f = fixture();
  f.item.sha256 = f.descriptor.sha256 = `sha256:${"b".repeat(64)}`;
  assert.deepEqual(await f.load(), unavailable);
});
