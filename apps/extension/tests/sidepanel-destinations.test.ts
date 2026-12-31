import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test, { type TestContext } from "node:test";
import { newUuidV7 } from "@atrium/annotations";
import { RecordingManager } from "../src/background/recording.ts";
import { scrubTraceDocument } from "../src/background/recording-trace.ts";
import { loadConfig, saveConfig } from "../src/lib/config.ts";
import { loadDraftStore, saveDraft } from "../src/lib/drafts.ts";
import { MSG } from "../src/lib/messages.ts";
import { loadQueueStore, loadReceiptStore } from "../src/lib/offline.ts";
import { loadRecordingStore, MemoryRecordingMediaStore, saveRecordingItem } from "../src/lib/recording-drafts.ts";
import { createRouter } from "../src/lib/router.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { FakeDocument, FakeElement, FakeEvent, parseHtmlIntoDocument } from "./fake-dom.ts";
import { BASE_TIME, IDS, intakeResponse, makeDraft, VALID_PAT, VALID_SCOPES, validViewport } from "./helpers.ts";

const other = newUuidV7();
const html = readFileSync(new URL("../src/sidepanel/sidepanel.html", import.meta.url), "utf8");

async function panel(t: TestContext, mode: "mixed" | "edit" | "external" | "page" | "error" | "project") {
  const storage = createMemoryStorage();
  await saveConfig({
    server_url: "https://atrium.test", token: VALID_PAT, connected: true, connected_at: BASE_TIME,
    project_id: IDS.project, projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    profile: { account_id: IDS.user, display_name: "Operator", email: null, scopes: VALID_SCOPES, read_only: false },
  }, storage);
  await saveDraft(makeDraft({ project_id: mode === "project" ? other : IDS.project, task_id: IDS.task }), {}, storage);
  if (mode === "mixed" || mode === "edit") {
    const paymentTask = mode === "edit" ? IDS.task : other;
    for (const [id, task, title] of [[IDS.draft2, paymentTask, "Payment"], [newUuidV7(), IDS.task, "Search"]] as const) {
      await saveRecordingItem({
        schema_version: 1, draft_id: id, created_at: BASE_TIME, updated_at: BASE_TIME,
        kind: "trace", source: "extension", project_id: IDS.project, task_id: task,
        url: "https://example.test/", page_title: title, viewport: validViewport(),
        media: { width: 1440, height: 900 }, annotations: [], summary: title, upload_state: "local",
        trace: scrubTraceDocument({ version: 1, actions: [{ kind: "click", timestamp_ms: 5, target: "button" }] }).document,
      }, { activate: true }, storage);
    }
  }
  const ids = mode === "page" ? Array.from({ length: 50 }, () => newUuidV7()) : [IDS.task, other];
  const taskReads: string[] = [];
  const older = new Map<string, Record<string, unknown>>();
  const sent: { kind: string; task_id?: string }[] = [];
  const requests: { body: unknown; key: string | null }[] = [];
  const unused = async (): Promise<never> => { throw new Error("unexpected tab operation"); };
  const router = createRouter({
    recording: new RecordingManager({ storage, mediaStore: new MemoryRecordingMediaStore() }),
    storage, sessionStorage: createMemoryStorage(), getActiveTab: unused, captureVisibleTab: unused,
    injectOverlayHost: unused, sendToTab: unused, readViewport: unused,
    async fetchImpl(input, init) {
      const url = String(input);
      if (url.endsWith(`/captures/${IDS.capture}/task`) && init?.method === "POST") {
        const body = JSON.parse(String(init.body));
        requests.push({ body, key: new Headers(init.headers).get("Idempotency-Key") });
        if (requests.length === 1) throw new TypeError("response lost");
        const data = intakeResponse(body.title);
        return Response.json({ ...data, task: { ...data.task, ...body } });
      }
      if (url.includes("/tasks?") || url.includes("/api/v1/tasks/")) taskReads.push(url);
      if (url.includes("/api/v1/tasks/")) {
        const detail = older.get(url.split("/").at(-1)!);
        return detail ? Response.json(detail) : new Response(null, { status: 404 });
      }
      if (url.includes("/tasks?limit=50&q=")) {
        const query = new URL(url).searchParams.get("q");
        return Response.json({ items: query === "Číslo + číslo" ? [{
          id: other, title: "Číslo + číslo", project_id: IDS.project, kind: "visual_task", status: "backlog",
        }] : [] });
      }
      if (url.endsWith("/tasks?limit=50")) {
        if (mode === "error") return Response.json({ error: { code: "unavailable", message: "Unavailable" } }, { status: 503 });
        return Response.json({ items: ids.map((id, i) => ({ id, project_id: IDS.project, title: `Issue ${i}`, kind: "visual_task", status: "backlog" })) });
      }
      if (url.endsWith("/captures/uploads")) return Response.json({
        max_metadata_bytes: 2000000, max_video_bytes: 500000000, max_trace_bytes: 5000000,
        max_media_bytes_for_kind: 500000000, max_dimension: 16384, max_duration_ms: 3600000,
        max_fps: 240, max_frame_count: 3600000, allowed_media_mimes: ["video/webm"], allowed_trace_mimes: ["application/json"],
      });
      if (url.endsWith(`/projects/${IDS.project}/captures`) && init?.method === "POST") {
        const metadata = JSON.parse(String((init.body as FormData).get("metadata")));
        sent.push(metadata);
        return Response.json({ capture: { id: IDS.capture, kind: metadata.kind }, round: { id: IDS.round, round_number: 1 }, uploaded_parts: [] }, { status: 201 });
      }
      return new Response(null, { status: 404 });
    },
  });
  let changed: (changes: Record<string, unknown>, area: string) => void;
  const write = storage.set;
  storage.set = async values => {
    await write(values);
    changed(Object.fromEntries(Object.entries(values).map(([k, newValue]) => [k, { newValue }])), "local");
  };
  const listener = { addListener() {} };
  const doc = new FakeDocument();
  parseHtmlIntoDocument(html, doc);
  Object.assign(globalThis, {
    document: doc, CustomEvent: FakeEvent, localStorage: { getItem: () => null, setItem() {} },
    window: { addEventListener() {}, dispatchEvent() {}, setTimeout, clearTimeout },
    chrome: {
      runtime: { sendMessage: router.handleMessage, getManifest: () => ({ version: "1" }) },
      storage: { local: storage, onChanged: { addListener(fn: typeof changed) { changed = fn; } } },
      tabs: { query: async () => [], onActivated: listener, onUpdated: listener },
      permissions: { contains: async () => true },
    },
  });
  const el = (id: string) => doc.getElementById(id)!;
  await import(new URL(`../src/sidepanel/sidepanel.ts?${encodeURIComponent(t.name)}`, import.meta.url).href);
  await t.waitFor(() => mode === "error" ? assert.match(el("tasks-status").textContent, /unavailable/i)
    : assert.match(el("task-select").textContent, /Issue 1/));
  if (mode === "mixed" || mode === "edit") {
    assert.equal(el("record-summary").value, "Search");
    const row = el("record-draft-list").children.find(row => row instanceof FakeElement && row.dataset.recordingId === IDS.draft2);
    assert.ok(row instanceof FakeElement);
    row.click();
    await t.waitFor(() => assert.equal(el("record-summary").value, "Payment"));
  }
  async function submit(kind: "trace" | "screenshot", expected: string) {
    const shown = el(kind === "trace" ? "record-task-select" : "task-select").value;
    const button = el(kind === "trace" ? "record-submit" : "submit-capture");
    await t.waitFor(() => assert.equal(button.disabled, false));
    button.click();
    const status = el(kind === "trace" ? "record-detail-status" : "draft-status");
    await t.waitFor(() => assert.equal(el("receipt-card").hidden, false, status.textContent));
    const [receipt] = (await loadReceiptStore(storage)).receipts;
    assert.ok(receipt);
    assert.equal(receipt.draft_id, kind === "trace" ? IDS.draft2 : IDS.draft);
    assert.equal(receipt.kind, kind);
    assert.equal(sent.length, 1);
    assert.equal(sent[0]!.kind, kind);
    assert.deepEqual({ shown, posted: sent[0]!.task_id, receipt: receipt.task_id },
      { shown: expected, posted: expected, receipt: expected });
  }
  return { storage, router, el, submit, sent, ids, taskReads, older, requests };
}

for (const prefix of ["", "record-"]) {
  test(`create from ${prefix || "screen"}: validate before upload, keep the exact manual fields for receipt retry`, async t => {
    const { el, storage, requests, sent } = await panel(t, "edit");
    const choose = el(`${prefix}task-select`);
    choose.value = "";
    choose.dispatchEvent(new FakeEvent("change"));
    const create = el(`${prefix}create-task-checkbox`);
    await t.waitFor(() => assert.equal(create.disabled, false));
    create.checked = true;
    create.dispatchEvent(new FakeEvent("change"));
    const root = el(`${prefix}task-details`);
    assert.ok(root && !root.hidden);
    const field = (name: string) => root.querySelector(`#${prefix}task-${name}`)!;
    assert.match(root.textContent, /Backlog/);
    assert.equal(field("description").value, prefix ? "Payment" : "");
    assert.equal(field("role").value, "");
    el(`${prefix}task-title-input`).value = "Payment button";
    field("description").value = "Move button under the form.";
    field("criteria").value = "At 360 px the button is fully visible.";
    field("priority").value = "-1000001";
    const send = el(prefix ? "record-submit" : "submit-capture");
    const status = el(prefix ? "record-detail-status" : "draft-status");
    send.click();
    await t.waitFor(() => assert.match(status.textContent, /priority/i));
    assert.equal(root.open, true);
    assert.equal(field("priority").getAttribute("aria-invalid"), "true");
    field("priority").value = "-9";
    field("role").value = "2invalid";
    el("language-select").value = "cs";
    el("language-select").dispatchEvent(new FakeEvent("change"));
    assert.match(root.textContent, /Kritéria přijetí/);
    send.click();
    await t.waitFor(() => assert.match(status.textContent, /role/i));
    assert.equal(sent.length, 0);
    assert.deepEqual((await loadQueueStore(storage)).items, []);
    assert.equal(field("description").value, "Move button under the form.");
    field("role").value = "frontend_2";
    send.click();
    const receipt = el("receipt-task-details");
    const retry = el("receipt-create-task");
    await t.waitFor(() => {
      assert.equal(requests.length, 1);
      assert.ok(!retry.disabled && !el("receipt-card").hidden && el("receipt-status").textContent);
    });
    const first = { key: `extension-task:${IDS.capture}`, body: {
      title: "Payment button", description: "Move button under the form.",
      acceptance_criteria: "At 360 px the button is fully visible.", priority: -9, role_key: "frontend_2",
    } };
    assert.deepEqual(requests[0], first);
    assert.equal(receipt.open, true);
    assert.equal(el("receipt-task-title").value, first.body.title);
    assert.equal(receipt.querySelector("#receipt-task-criteria")!.value, first.body.acceptance_criteria);
    assert.equal(receipt.querySelector("#receipt-task-priority")!.value, "-9");
    assert.equal(receipt.querySelector("#receipt-task-role")!.value, "frontend_2");
    assert.ok(!JSON.stringify(await storage.get(null)).includes("360 px"));
    retry.click();
    await t.waitFor(() => assert.equal(el("receipt-actions").hidden, true));
    assert.deepEqual(requests, [first, first]);
    assert.equal(sent.length, 1);
    assert.equal((await loadReceiptStore(storage)).receipts[0]!.task_round_id, IDS.taskRound);
    assert.equal(receipt.querySelector("#receipt-task-description")!.value, "");
    assert.equal(receipt.querySelector("#receipt-task-criteria")!.value, "");
  });
}

for (const restriction of ["tester", "viewer", "no-write", "no-read", "archived"] as const) {
  test(`access change: ${restriction} protects saved targets and explains actions in both languages`, async t => {
    const { storage, el, sent, taskReads } = await panel(t, "edit");
    const config = await loadConfig(storage);
    const project = config.projects[0]!;
    const profile = config.profile!;
    const archived = restriction === "archived";
    const createOnly = restriction === "no-read";
    if (restriction === "tester" || restriction === "viewer") project.role = restriction;
    if (archived) project.status = "archived";
    if (restriction === "no-write" || createOnly) {
      profile.scopes = profile.scopes.filter(s => s !== (createOnly ? "task:read" : "task:write"));
    }
    const reads = taskReads.length;
    await saveConfig(config, storage);
    await t.waitFor(() => assert.equal(el("submit-capture").disabled, true));
    const hint = el("destination-access");
    assert.equal(hint.hidden, false);
    assert.match(hint.textContent, archived ? /archived/ : createOnly ? /task:read/ :
      restriction === "no-write" ? /task:write/ : /project role/);
    assert.equal(el("task-search-button").disabled, true);
    assert.equal(el("refresh-tasks").disabled, true);
    assert.equal(taskReads.length, reads);
    assert.equal(el("record-submit").disabled, true);
    assert.equal(sent.length, 0);
    assert.equal((await loadDraftStore(storage)).drafts[0]!.task_id, IDS.task);
    const language = el("language-select");
    language.value = "cs";
    language.dispatchEvent(new FakeEvent("change"));
    await t.waitFor(() => assert.match(hint.textContent, archived ? /archiv/i :
      createOnly ? /task:read/ : restriction === "no-write" ? /task:write/ : /role v projektu/i));
    if (archived) {
      assert.equal(el("task-select").disabled, true);
      assert.equal(el("capture-button").disabled, false);
      return;
    }
    // Permission loss never silently changes an intended task to a project upload.
    const select = el("task-select");
    assert.equal(select.disabled, false);
    assert.doesNotMatch(select.textContent, /Issue/);
    select.value = "";
    select.dispatchEvent(new FakeEvent("change"));
    await t.waitFor(() => assert.equal(el("submit-capture").disabled, false));
    assert.equal(el("create-task-checkbox").disabled, !createOnly);
    assert.equal(select.disabled, true);
    assert.equal((await loadDraftStore(storage)).drafts[0]!.task_id, null);
    assert.equal(el("record-submit").disabled, true);
    el("submit-capture").click();
    await t.waitFor(() => assert.equal(el("receipt-card").hidden, false));
    assert.equal(sent.length, 1);
    assert.ok(!sent[0]!.task_id);
    assert.equal(el("receipt-create-task").disabled, !createOnly);
    assert.equal(el("receipt-task-select").disabled, true);
    assert.equal(el("receipt-attach-task").disabled, true);
    assert.equal(el("chat-open").hidden, true);
    assert.equal(el("receipt-comments").hidden, false);
    const comment = (id: string) => el("receipt-comments").querySelector(`#receipt-comments-${id}`)!;
    assert.equal(comment("load").disabled, false);
    const body = comment("body");
    body.value = "Still allowed";
    body.dispatchEvent(new FakeEvent("input"));
    assert.equal(comment("send").disabled, false);
    project.status = "archived";
    await saveConfig(config, storage);
    await t.waitFor(() => {
      assert.equal(body.disabled, true);
      assert.equal(comment("load").disabled, false);
    });
    assert.equal(body.value, "");
    assert.equal(comment("send").disabled, true);
    assert.equal(el("receipt-create-task").disabled, true);
  });
}

test("selecting a trace alongside a screenshot restores the trace's own task for submission", async t => {
  const { storage, el, submit } = await panel(t, "mixed");
  assert.equal((await loadRecordingStore(storage)).traces.find(item => item.draft_id === IDS.draft2)?.task_id, other);
  assert.equal(el("task-select").value, IDS.task);
  assert.equal(el("record-task-select").value, other);
  await submit("trace", other);
});

test("choosing a task after selecting a trace leaves the screenshot's task intact", async t => {
  const { storage, el, submit } = await panel(t, "edit");
  const select = el("record-task-select");
  assert.equal(select.disabled, false);
  assert.equal(select.value, IDS.task);
  select.value = other;
  select.dispatchEvent(new FakeEvent("change"));
  const saved = await t.waitFor(async () => {
    const screenshot = (await loadDraftStore(storage)).drafts[0]!.task_id;
    const trace = (await loadRecordingStore(storage)).traces.find(item => item.draft_id === IDS.draft2)!.task_id;
    assert.ok(screenshot === other || trace === other);
    return { screenshot, trace };
  });
  await submit("trace", other);
  assert.deepEqual(saved, { screenshot: IDS.task, trace: other });
});

test("the optional new task title belongs only to the draft that supplied it", async t => {
  const { el, submit, storage, router } = await panel(t, "edit");
  const choose = el("record-task-select");
  choose.value = "";
  choose.dispatchEvent(new FakeEvent("change"));
  const create = el("record-create-task-checkbox");
  await t.waitFor(() => assert.equal(create.disabled, false));
  create.checked = true;
  create.dispatchEvent(new FakeEvent("change"));
  assert.equal(el("record-task-title-input").value, "Payment");
  assert.equal(el("record-create-task-fields").hidden, false);
  assert.equal(el("create-task-checkbox").checked, false);
  assert.equal(el("task-title-input").value, "");
  const next = (await loadRecordingStore(storage)).traces.find(item => item.draft_id !== IDS.draft2)!;
  await router.handleMessage({ type: MSG.recordingSetActive, recordingId: next.draft_id });
  await t.waitFor(() => assert.equal(el("record-summary").value, "Search"));
  assert.equal(create.checked, false);
  assert.equal(el("record-task-title-input").value, "");
  assert.equal(el("record-create-task-fields").hidden, true);
  assert.equal(choose.value, IDS.task);
  await submit("screenshot", IDS.task);
});

test("changing the same screenshot's task in another panel updates the open panel before submission", async t => {
  const { storage, router, el, submit } = await panel(t, "external");
  assert.equal(el("task-select").value, IDS.task);
  const result = await router.handleMessage({ type: MSG.draftSetDestination, draftId: IDS.draft, projectId: IDS.project, taskId: other });
  assert.ok(result.ok);
  assert.equal((await loadDraftStore(storage)).drafts[0]?.task_id, other);
  // Observe the next edit to prove the open panel has re-read the changed draft.
  await router.handleMessage({ type: MSG.draftSetSummary, draftId: IDS.draft, summary: "Updated elsewhere" });
  await t.waitFor(() => assert.equal(el("draft-summary").value, "Updated elsewhere"));
  await submit("screenshot", other);
});

for (const mode of ["page", "error", "project"] as const) {
  test(`reopening a screenshot when its task is missing (${mode}) must not silently unlink it`, async t => {
    const { el, storage, sent } = await panel(t, mode);
    assert.equal(el("submit-capture").disabled, true);
    assert.equal(el("create-task-checkbox").disabled, true);
    assert.match(el("task-warning").textContent, /saved (task|project)/i);
    assert.equal(el("task-select").disabled, false);
    el("submit-capture").click();
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(sent.length, 0);
    assert.equal((await loadDraftStore(storage)).drafts[0]?.task_id, IDS.task);
    el("task-select").value = "";
    el("task-select").dispatchEvent(new FakeEvent("change"));
    await t.waitFor(() => assert.equal(el("submit-capture").disabled, false));
    const saved = (await loadDraftStore(storage)).drafts[0]!;
    assert.equal(saved.project_id, IDS.project);
    assert.equal(saved.task_id, null);
    assert.equal(el("task-warning").textContent, "");
  });
}

test("refreshing the task list can verify the missing selection without editing it", async t => {
  const { el, storage, ids, submit } = await panel(t, "page");
  assert.equal(el("submit-capture").disabled, true);
  const saved = await loadDraftStore(storage);
  ids.splice(0, 1, IDS.task);
  el("refresh-tasks").click();
  await t.waitFor(() => assert.equal(el("submit-capture").disabled, false));
  assert.equal(el("task-warning").textContent, "");
  assert.deepEqual(await loadDraftStore(storage), saved);
  await submit("screenshot", IDS.task);
});

test("refresh checks the saved task beyond the first 50 only on request, with no draft writes", async t => {
  const { taskReads, older, el, storage, submit } = await panel(t, "page");
  assert.equal(taskReads.length, 1);
  const saved = await loadDraftStore(storage);
  const task = { id: IDS.task, title: "Older issue", project_id: IDS.project, kind: "visual_task", status: "backlog" };
  older.set(task.id, task);
  const lang = el("language-select");
  lang.value = "cs";
  lang.dispatchEvent(new FakeEvent("change"));
  assert.match(el("task-warning").textContent, /Uložený úkol/);
  el("refresh-tasks").click();
  await t.waitFor(() => assert.equal(el("refresh-tasks").disabled, false));
  assert.deepEqual(taskReads.slice(1), [
    `https://atrium.test/api/v1/projects/${IDS.project}/tasks?limit=50`,
    `https://atrium.test/api/v1/tasks/${IDS.task}`,
  ]);
  assert.equal(el("task-select").value, IDS.task);
  assert.match(el("task-select").textContent, /Older issue/);
  assert.equal(el("task-warning").textContent, "");
  assert.deepEqual(await loadDraftStore(storage), saved);
  await submit("screenshot", IDS.task);
});

for (const mode of ["page", "project"] as const) {
  test(`refresh cannot authorize a saved task from another project (${mode})`, async t => {
    const { taskReads, older, el, storage } = await panel(t, mode);
    older.set(IDS.task, { id: IDS.task, title: "Other project", project_id: other, kind: "visual_task", status: "backlog" });
    const before = await loadDraftStore(storage);
    el("refresh-tasks").click();
    await t.waitFor(() => assert.equal(el("refresh-tasks").disabled, false));
    assert.equal(taskReads.filter(value => value.includes("/api/v1/tasks/")).length, mode === "page" ? 1 : 0);
    assert.doesNotMatch(el("task-select").textContent, /Other project/);
    assert.equal(el("submit-capture").disabled, true);
    assert.deepEqual(await loadDraftStore(storage), before);
  });
}

test("explicit task search keeps saved destinations, deduplicates lookups and never sends typed secrets", async t => {
  const { el, taskReads, older, storage, submit } = await panel(t, "edit");
  older.set(IDS.task, { id: IDS.task, title: "Previously chosen", project_id: IDS.project, kind: "visual_task", status: "backlog" });
  const query = el("task-search");
  const form = el("task-search-form");
  const before = [await loadDraftStore(storage), await loadRecordingStore(storage)];
  query.value = VALID_PAT;
  form.dispatchEvent(new FakeEvent("submit"));
  await t.waitFor(() => assert.match(el("tasks-status").textContent, /search/i));
  assert.equal(taskReads.length, 1);
  assert.ok(!el("tasks-status").textContent.includes(VALID_PAT));
  query.value = "Číslo + číslo";
  query.dispatchEvent(new FakeEvent("input"));
  assert.equal(taskReads.length, 1);
  form.dispatchEvent(new FakeEvent("submit"));
  await t.waitFor(() => assert.equal(el("refresh-tasks").disabled, false));
  assert.equal(taskReads.length, 3);
  assert.equal(new URL(taskReads[1]!).searchParams.get("q"), query.value);
  assert.equal(taskReads[2], `https://atrium.test/api/v1/tasks/${IDS.task}`);
  for (const selector of ["task-select", "record-task-select"]) {
    assert.equal(el(selector).value, IDS.task);
    assert.match(el(selector).textContent, /Previously chosen/);
    assert.match(el(selector).textContent, /Číslo \+ číslo/);
  }
  assert.deepEqual([await loadDraftStore(storage), await loadRecordingStore(storage)], before);
  const record = el("record-task-select");
  record.value = other;
  record.dispatchEvent(new FakeEvent("change"));
  await t.waitFor(() => assert.equal(el("record-submit").disabled, false));
  assert.equal(el("task-select").value, IDS.task);
  el("refresh-tasks").click();
  await t.waitFor(() => assert.equal(el("refresh-tasks").disabled, false));
  assert.equal(query.value, "");
  assert.equal(record.value, other);
  await submit("trace", other);
});

test("rapid arrow-key selections wait for the full chain of saves and send only the last choice", async t => {
  const { el, storage, submit, router } = await panel(t, "edit");
  const select = el("task-select");
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  const writes: unknown[] = [];
  Object.assign(chrome.runtime, {
    async sendMessage(message: { type: string; taskId?: string }) {
      if (message.type === MSG.draftSetDestination) {
        writes.push(message.taskId);
        await gate;
      }
      return router.handleMessage(message);
    },
  });
  for (const id of ["", IDS.task, other]) {
    select.value = id;
    select.dispatchEvent(new FakeEvent("change"));
    assert.equal(el("submit-capture").disabled, true);
  }
  await t.waitFor(() => assert.equal(writes.length, 1));
  assert.equal(select.value, other);
  assert.equal((await loadDraftStore(storage)).drafts[0]?.task_id, IDS.task);
  release();
  await t.waitFor(() => assert.equal(el("submit-capture").disabled, false));
  assert.deepEqual(writes, [null, IDS.task, other]);
  assert.equal((await loadDraftStore(storage)).drafts[0]?.task_id, other);
  await submit("screenshot", other);
});

test("a failed destination save restores the persisted choice and announces the failure", async t => {
  const { el, storage, router, submit } = await panel(t, "edit");
  Object.assign(chrome.runtime, {
    async sendMessage(message: { type: string }) {
      if (message.type === MSG.recordingSetDestination) throw new Error("local save failed");
      return router.handleMessage(message);
    },
  });
  const select = el("record-task-select");
  select.value = other;
  select.dispatchEvent(new FakeEvent("change"));
  await t.waitFor(() => assert.equal(el("record-detail-status").dataset.tone, "error"));
  assert.equal(select.value, IDS.task);
  assert.equal((await loadRecordingStore(storage)).traces.find(item => item.draft_id === IDS.draft2)?.task_id, IDS.task);
  await submit("trace", IDS.task);
});

for (const kind of ["trace", "screenshot"] as const) {
  test(`another panel changes the ${kind} task while Send is in transit`, async t => {
    const { el, router, storage, sent } = await panel(t, "edit");
    const trace = kind === "trace";
    let release!: () => void;
    const blocked = new Promise<void>(resolve => { release = resolve; });
    let waiting = false;
    Object.assign(chrome.runtime, {
      async sendMessage(message: { type: string }) {
        if (message.type === (trace ? MSG.apiSubmitRecording : MSG.apiSubmitCapture)) {
          waiting = true;
          await blocked;
        }
        return router.handleMessage(message);
      },
    });
    const button = el(trace ? "record-submit" : "submit-capture");
    button.click();
    await t.waitFor(() => assert.ok(waiting));
    assert.ok((await router.handleMessage({
      ...(trace ? { type: MSG.recordingSetDestination, recordingId: IDS.draft2 }
        : { type: MSG.draftSetDestination, draftId: IDS.draft }),
      projectId: IDS.project, taskId: other,
    })).ok);
    release();
    await t.waitFor(() => assert.equal(el("capture-button").disabled, false));
    assert.deepEqual(sent, []);
    assert.match(el(trace ? "record-detail-status" : "draft-status").textContent, /check the destination/i);
    assert.equal(el(trace ? "record-task-select" : "task-select").value, other);
    assert.deepEqual((await loadQueueStore(storage)).items, []);
    assert.deepEqual((await loadReceiptStore(storage)).receipts, []);
  });
}
