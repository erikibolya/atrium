/**
 * Component test for the real side panel script running against a minimal DOM shim, mocked
 * chrome.* APIs (permissions, tabs, storage events) and the real background router over an
 * in-memory storage adapter + fake fetch. No jsdom dependency and no real browser needed.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { CaptureDraft } from "@atrium/annotations";
import { createAnnotationForDraft } from "../src/lib/annotation-bridge.ts";
import { CONFIG_STORAGE_KEY, loadConfig } from "../src/lib/config.ts";
import { loadDraftStore } from "../src/lib/drafts.ts";
import { MSG } from "../src/lib/messages.ts";
import { appendReceipt, loadQueueStore, loadReceiptStore } from "../src/lib/offline.ts";
import { createRouter } from "../src/lib/router.ts";
import { createMemoryStorage, type StorageAreaLike } from "../src/lib/storage.ts";
import {
  FakeDocument,
  FakeElement,
  FakeEvent,
  parseHtmlIntoDocument,
} from "./fake-dom.ts";
import {
  BASE_TIME,
  IDS,
  VALID_PAT,
  makePngDataUrl,
  validAuthMe,
  validViewport,
} from "./helpers.ts";

const extensionRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

async function flush(): Promise<void> {
  for (let i = 0; i < 8; i += 1) await Promise.resolve();
}

async function waitFor(
  predicate: () => boolean,
  label: string,
  timeoutMs = 3_000,
): Promise<void> {
  const started = Date.now();
  for (;;) {
    await flush();
    if (predicate()) return;
    if (Date.now() - started > timeoutMs) {
      throw new Error(`Timed out waiting for: ${label}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
}

test("side panel component flow: connect, capture, annotate, offline queue/retry, task intake, settings, disconnect", async () => {
  const baseStorage = createMemoryStorage();
  const changeListeners: Array<
    (changes: Record<string, { newValue?: unknown; oldValue?: unknown }>, area: string) => void
  > = [];
  const storage: StorageAreaLike = {
    async get(keys) {
      return baseStorage.get(keys);
    },
    async set(values) {
      await baseStorage.set(values);
      const changes: Record<string, { newValue?: unknown }> = {};
      for (const [key, value] of Object.entries(values)) changes[key] = { newValue: value };
      for (const listener of changeListeners) listener(changes, "local");
    },
    async remove(keys) {
      await baseStorage.remove?.(keys);
    },
  };

  let doc = new FakeDocument();
  const html = readFileSync(path.join(extensionRoot, "src/sidepanel/sidepanel.html"), "utf8");
  parseHtmlIntoDocument(html, doc);

  let fetchMode: "normal" | "offline" = "normal";
  let chatOffline = true;
  const turns: object[] = [];
  let chatReads = 0;
  const secondCapture = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32";
  const fallbackTask = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e33";
  const fallbackBodies: unknown[] = [];
  let secondChatAttempts = 0;
  const fetchImpl = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
    if (url.endsWith("/health/live")) return jsonResponse({ status: "ok", server_time: BASE_TIME });
    if (url.endsWith("/api/v1/auth/me")) return jsonResponse(validAuthMe());
    if (url.endsWith("/api/v1/projects?limit=50")) {
      return jsonResponse({
        items: [{ id: IDS.project, name: "Atrium", slug: "atrium", status: "active" }],
      });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/tasks?limit=50`)) {
      return jsonResponse({
        items: [{ id: IDS.task, title: "Fix overlap", kind: "visual_task", status: "backlog" }],
      });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures`)) {
      if (fetchMode === "offline") throw new TypeError("offline");
      assert.equal(init?.method, "POST");
      assert.equal(String((init?.headers as Record<string, string>).Authorization), `Bearer ${VALID_PAT}`);
      const form = init?.body as FormData;
      const metadata = JSON.parse(String(form.get("metadata"))) as Record<string, unknown>;
      assert.equal(metadata.schema_version, 1);
      assert.equal(metadata.kind, "screenshot");
      assert.equal("image_data_url" in metadata, false);
      const annotations = metadata.annotations as Array<{ note?: string }>;
      if (annotations[0]?.note) {
        assert.equal(annotations[0].note.includes(VALID_PAT), false);
        assert.equal(annotations[0].note.includes("<img"), true);
      }
      return jsonResponse(
        {
          capture: { id: IDS.capture, kind: "screenshot" },
          round: { id: IDS.round, round_number: 1 },
          uploaded_parts: [],
        },
        201,
      );
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures/${IDS.capture}/conversation`)) {
      assert.equal(String((init?.headers as Record<string, string>).Authorization), `Bearer ${VALID_PAT}`);
      if (chatOffline) throw new TypeError("offline");
      if (init?.method === "POST") {
        const body = JSON.parse(String(init.body));
        assert.ok(body.request_id);
        assert.equal(body.question, "What changed?");
        turns.push({ question: body.question, draft: true, turn_id: IDS.round, answer: "Review this <img> change", status: "completed", documentation: "Original", acceptance_criteria: "Test" });
      } else chatReads++;
      return jsonResponse({ project_id: IDS.project, capture_id: IDS.capture, turns });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures/${secondCapture}/conversation`)) {
      secondChatAttempts++;
      throw new TypeError("AI offline");
    }
    if (url.endsWith(`/api/v1/captures/${secondCapture}/task`) && init?.method === "POST") {
      const body = JSON.parse(String(init.body));
      fallbackBodies.push(body);
      return jsonResponse({ task: { id: fallbackTask, title: body.title }, round: { id: IDS.round }, link: { kind: "created_task" } }, 201);
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/task`)) {
      assert.equal(init?.method, "POST");
      const body = JSON.parse(String(init?.body)) as { title: string };
      assert.equal(body.title, "Fix overlap task");
      assert.deepEqual(body, { title: "Fix overlap task", approved_draft: { turn_id: IDS.round, documentation: "Reviewed", acceptance_criteria: "Check size" } });
      return jsonResponse(
        {
          task: { id: IDS.task, title: body.title },
          round: { id: IDS.round },
          link: { kind: "created_task" },
        },
        201,
      );
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/attach`)) {
      return jsonResponse({ round: { id: IDS.round } });
    }
    return jsonResponse({ error: { code: "not_found", message: "no route" } }, 404);
  }) as typeof fetch;

  const router = createRouter({
    storage,
    sessionStorage: createMemoryStorage(),
    now: () => new Date(BASE_TIME),
    fetchImpl: (input, init) => fetchImpl(input, init),
    getActiveTab: async () => ({
      id: 7,
      windowId: 3,
      url: "https://example.test/checkout",
      title: "Checkout",
    }),
    captureVisibleTab: async () => makePngDataUrl(1440, 900),
    readViewport: async () => validViewport(),
    injectOverlayHost: async () => {},
    sendToTab: async () => {},
  });

  const localValues = new Map<string, string>();
  const globalObject = globalThis as Record<string, unknown>;
  globalObject.document = doc;
  globalObject.localStorage = {
    getItem: (key: string) => (localValues.has(key) ? (localValues.get(key) as string) : null),
    setItem: (key: string, value: string) => {
      localValues.set(key, String(value));
    },
    removeItem: (key: string) => {
      localValues.delete(key);
    },
  };
  globalObject.window = {
    setTimeout: (fn: () => void, ms: number) => {
      const timer = setTimeout(fn, ms);
      (timer as { unref?: () => void }).unref?.();
      return timer;
    },
    clearTimeout: (timer: ReturnType<typeof setTimeout>) => clearTimeout(timer),
    dispatchEvent: () => true,
    addEventListener: () => {},
  };
  globalObject.CustomEvent = FakeEvent;
  globalObject.chrome = {
    runtime: {
      getManifest: () => ({ version: "0.1.0" }),
      sendMessage: (message: unknown) => router.handleMessage(message),
    },
    storage: {
      local: storage,
      onChanged: {
        addListener: (listener: (typeof changeListeners)[number]) => changeListeners.push(listener),
      },
    },
    permissions: {
      contains: async () => true,
      request: async () => true,
      remove: async () => true,
    },
    tabs: {
      query: async () => [
        { id: 7, windowId: 3, url: "https://example.test/checkout", title: "Checkout" },
      ],
      onActivated: { addListener: () => {} },
      onUpdated: { addListener: () => {} },
    },
  };
  if (typeof URL.createObjectURL !== "function") {
    (URL as unknown as { createObjectURL: () => string }).createObjectURL = () => "blob:fake";
    (URL as unknown as { revokeObjectURL: () => void }).revokeObjectURL = () => {};
  }

  await import("../src/sidepanel/sidepanel.ts");
  const byId = <T extends FakeElement>(id: string): T => {
    const element = doc.getElementById(id);
    assert.ok(element, `missing element #${id}`);
    return element as unknown as T;
  };
  const change = (element: FakeElement, value?: string): void => {
    if (value !== undefined) element.value = value;
    element.dispatchEvent(new FakeEvent("change"));
  };
  const submit = (form: FakeElement): void => {
    form.dispatchEvent(new FakeEvent("submit"));
  };

  const connectionPill = byId("connection-pill");
  const serverInput = byId("server-url");
  const patInput = byId("pat-token");
  const connectionForm = byId("connection-form");
  const connectionStatus = byId("connection-status");
  const profileSummary = byId("profile-summary");
  const profileLine = byId("profile-line");
  const profileScopes = byId("profile-scopes");
  const projectSelect = byId("project-select");
  const projectRole = byId("project-role");
  const taskSelect = byId("task-select");
  const tasksStatus = byId("tasks-status");
  const createTaskCheckbox = byId("create-task-checkbox");
  const createTaskFields = byId("create-task-fields");
  const taskTitleInput = byId("task-title-input");
  const captureButton = byId("capture-button");
  const captureStatus = byId("capture-status");
  const draftCard = byId("draft-card");
  const draftList = byId("draft-list");
  const draftStatusBadge = byId("draft-status-badge");
  const draftQueueNote = byId("draft-queue-note");
  const annotationList = byId("annotation-list");
  const draftSummary = byId("draft-summary");
  const submitButton = byId("submit-capture");
  const draftStatus = byId("draft-status");
  const receiptCard = byId("receipt-card");
  const receiptLine = byId("receipt-line");
  const receiptCreateTask = byId("receipt-create-task");
  const queueSummary = byId("queue-summary");
  const retryQueueButton = byId("retry-queue");
  const disconnectButton = byId("disconnect-button");

  await waitFor(() => connectionPill.textContent === "Offline", "initial offline render");
  assert.equal(serverInput.value, "http://127.0.0.1:8080");
  assert.equal(draftCard.hidden, true);
  assert.equal(connectionPill.className, "pill pill--neutral");
  assert.equal(disconnectButton.hidden, true);
  assert.match(projectRole.textContent, /No projects/i);

  // ---------------------------------------------------------------- connect
  serverInput.value = "https://atrium.test/";
  patInput.value = VALID_PAT;
  submit(connectionForm);
  await waitFor(() => connectionPill.textContent === "Connected", "connected pill");
  assert.equal(connectionPill.className, "pill pill--ok");
  assert.equal(patInput.value, "");
  assert.equal(serverInput.value, "https://atrium.test");
  assert.equal(profileSummary.hidden, false);
  assert.equal(profileLine.textContent, "Erik Example · erik@atrium.test");
  assert.match(profileScopes.textContent, /capture:write/);
  assert.match(connectionStatus.textContent, /Connected to atrium\.test/);
  assert.equal(disconnectButton.hidden, false);
  assert.equal(projectSelect.value, IDS.project);
  assert.match(projectSelect.textContent, /Atrium · member/);
  assert.equal(projectRole.textContent, "Role: member");
  await waitFor(() => taskSelect.textContent.includes("Fix overlap"), "tasks loaded");
  assert.match(tasksStatus.textContent, /1 task/);
  const storedConfig = await loadConfig(storage);
  assert.equal(storedConfig.connected, true);
  assert.equal(storedConfig.project_id, IDS.project);
  assert.equal(storedConfig.profile?.email, "erik@atrium.test");

  // Token is never rendered into any element text/value/placeholder/title.
  const renderedText = doc.allElements
    .map((element) =>
      [
        String(element.textContent ?? ""),
        String(element.value ?? ""),
        String(element.placeholder ?? ""),
        String(element.title ?? ""),
      ].join(" "),
    )
    .join("\n");
  assert.equal(renderedText.includes(VALID_PAT), false);

  // ---------------------------------------------------------------- capture + annotate
  captureButton.click();
  await waitFor(() => draftCard.hidden === false, "draft card visible");
  assert.equal(draftStatusBadge.textContent, "Local");
  assert.equal(draftStatusBadge.className, "pill pill--neutral");
  assert.match(draftList.textContent, /Checkout · Local · selected/);
  assert.equal(draftList.children.length, 1);
  assert.match(captureStatus.textContent, /Overlay opened/);
  const draftStore = await loadDraftStore(storage);
  assert.equal(draftStore.drafts.length, 1);
  const draft = draftStore.drafts[0]!;

  // Annotation added via background message triggers storage change and renders a note textarea.
  const annotation = createAnnotationForDraft(
    draft,
    { type: "pin", point: { x: 0.5, y: 0.5 } },
    { color: "#f43f5e" },
  );
  await router.handleMessage({
    type: MSG.draftSetAnnotations,
    draftId: draft.draft_id,
    annotations: [annotation],
  });
  await waitFor(() => annotationList.children.length === 1, "annotation row rendered");
  const row = annotationList.children[0] as unknown as FakeElement;
  assert.match(row.textContent, /Pin 1/);
  const noteArea = row.querySelector("textarea")!;
  assert.equal(noteArea.placeholder, "Add a note for this annotation…");
  assert.equal(noteArea.getAttribute("aria-label"), "Note for Pin 1");
  const xssPayload = `<img src=x onerror=alert(1)> ${VALID_PAT}`;
  noteArea.value = xssPayload;
  noteArea.dispatchEvent(new FakeEvent("change"));
  // Wait for note persistence via router result in storage.
  const notePersisted = async (): Promise<boolean> => {
    const store = await loadDraftStore(storage);
    return store.drafts[0]?.annotations[0]?.note === xssPayload;
  };
  let persisted = false;
  for (let i = 0; i < 80 && !persisted; i += 1) {
    persisted = await notePersisted();
    if (!persisted) await new Promise((resolve) => setTimeout(resolve, 5));
  }
  assert.equal(persisted, true, "note persisted as plain text");
  assert.equal(doc.allElements.some((element) => element.tagName === "IMG"), false);
  assert.equal(JSON.stringify(await baseStorage.get(null)).includes(VALID_PAT), true); // draft note stored locally

  draftSummary.value = "Fix <b>overlap</b>";
  change(draftSummary);
  await waitFor(
    () => draftStatus.textContent === "Saved locally.",
    "summary saved status",
  );

  // Task selection persists on the draft; project selection persists in config.
  await waitFor(() => taskSelect.children.length >= 2, "task select options");
  change(taskSelect, IDS.task);
  let taskLinked = false;
  for (let i = 0; i < 60 && !taskLinked; i += 1) {
    const store = await loadDraftStore(storage);
    taskLinked = store.drafts[0]?.task_id === IDS.task;
    if (!taskLinked) await new Promise((resolve) => setTimeout(resolve, 5));
  }
  assert.equal(taskLinked, true);
  change(taskSelect, "");
  await flush();
  change(projectSelect, IDS.project);
  await flush();

  createTaskCheckbox.checked = true;
  change(createTaskCheckbox);
  assert.equal(createTaskFields.hidden, false);
  assert.equal(taskTitleInput.value, "Fix <b>overlap</b>");
  taskTitleInput.value = "Fix overlap task";

  // ---------------------------------------------------------------- offline submit + queue + retry
  fetchMode = "offline";
  submitButton.click();
  await waitFor(
    () => draftStatusBadge.textContent === "Retry queued",
    "retry queued badge",
  );
  assert.equal(draftStatusBadge.className, "pill pill--warn");
  assert.match(draftStatus.textContent, /unreachable/i);
  assert.equal(draftQueueNote.hidden, false);
  assert.match(draftQueueNote.textContent, /Retry queued/);
  assert.match(draftList.textContent, /Retry queued/);
  assert.match(queueSummary.textContent, /1 queued/);
  assert.equal(retryQueueButton.disabled, false);
  assert.equal((await loadQueueStore(storage)).items.length, 1);
  const uploadsBeforeOffline = await loadDraftStore(storage);
  assert.equal(uploadsBeforeOffline.drafts.length, 1);

  fetchMode = "normal";
  retryQueueButton.click();
  await waitFor(() => draftCard.hidden === true, "draft removed after retry upload");
  await waitFor(() => receiptCard.hidden === false, "receipt visible");
  assert.match(receiptLine.textContent, new RegExp(IDS.capture));
  assert.match(receiptLine.textContent, new RegExp(IDS.round));
  assert.equal((await loadDraftStore(storage)).drafts.length, 0);
  assert.equal((await loadQueueStore(storage)).items.length, 0);
  byId("chat-open").click();
  await waitFor(() => byId("chat-status").textContent.includes("AI unavailable"), "AI failure");
  assert.equal(receiptCreateTask.disabled, false);
  chatOffline = false;
  turns.push({ question: "Cancelled earlier", draft: false, turn_id: IDS.capture, status: "cancelled" });
  byId("chat-retry").click();
  await waitFor(() => !byId("chat-draft").disabled, "history loaded");
  assert.equal(byId("chat-status").textContent, "Question cancelled.");
  assert.equal(byId("chat-retry").hidden, true);
  byId("chat-question").value = "What changed?";
  byId("chat-draft").click();
  await waitFor(() => byId("chat-documentation").value === "Original", "draft rendered");
  // Tear down the side panel, including its storage listener. The service worker
  // and its saved upload receipt survive. Re-import the entry point in a new DOM.
  byId("chat-documentation").value = "Unsaved local draft";
  byId("chat-approve").checked = true;
  const previousPanel = doc;
  changeListeners.length = 0;
  doc = new FakeDocument();
  parseHtmlIntoDocument(html, doc);
  globalObject.document = doc;
  await import(new URL("../src/sidepanel/sidepanel.ts?reopened", import.meta.url).href);
  await waitFor(() => byId("receipt-card").dataset.captureId === IDS.capture, "receipt restored on panel initialization");
  assert.notEqual(byId("chat-panel"), previousPanel.getElementById("chat-panel"));
  assert.equal(byId("chat-log").textContent, "");
  assert.equal(byId("chat-approve").checked, false);
  byId("chat-open").click();
  await waitFor(() => byId("chat-log").textContent.includes("Review this <img> change"), "reopened history");
  assert.equal(byId("chat-documentation").value, "Original");
  assert.equal(byId("chat-approve").checked, false);
  // Replace the active receipt while there is an approved, edited draft.
  const first = (await loadReceiptStore(storage)).receipts[0]!;
  byId("chat-approve").checked = true;
  byId("chat-question").value = "Unsent private context";
  assert.equal(byId("receipt-task-title").value, "Checkout");
  byId("receipt-task-title").value = "Private title";
  await appendReceipt({ ...first, draft_id: IDS.draft2, capture_id: secondCapture, page_title: "Other screenshot" }, storage);
  await waitFor(() => byId("receipt-card").dataset.captureId === secondCapture, "new capture selected");
  assert.equal(byId("receipt-task-title").value, "Other screenshot");
  assert.equal(byId("chat-panel").hidden, true);
  assert.equal(byId("chat-log").textContent, "");
  assert.equal(byId("chat-question").value, "");
  assert.equal(byId("chat-documentation").value, "");
  assert.equal(byId("chat-criteria").value, "");
  assert.equal(byId("chat-approve").checked, false);
  byId("chat-open").click();
  await waitFor(() => byId("chat-status").textContent.includes("AI unavailable"), "second chat offline");
  byId("receipt-task-title").value = "Without AI";
  byId("receipt-create-task").click();
  await waitFor(() => byId("receipt-status").textContent.includes("Task created"), "fallback task created");
  assert.equal(secondChatAttempts, 1);
  assert.deepEqual(fallbackBodies, [{ title: "Without AI" }]);
  const saved = (await loadReceiptStore(storage)).receipts;
  assert.equal(saved[0]?.capture_id, secondCapture);
  assert.equal(saved[0]?.task_id, fallbackTask);
  assert.ok(!saved[1]?.task_id);
  await appendReceipt(first, storage);
  await waitFor(() => byId("receipt-card").dataset.captureId === IDS.capture, "first receipt selected");
  byId("chat-open").click();
  await waitFor(() => byId("chat-documentation").value === "Original", "first draft restored");
  assert.equal(byId("chat-approve").checked, false);
  assert.equal(chatReads, 3);
  assert.equal(byId("receipt-status").textContent, "");

  assert.equal(byId("chat-log").children.length, 0);
  byId("chat-documentation").value = "Reviewed";
  byId("chat-criteria").value = "Check size";
  byId("chat-approve").checked = true;
  assert.equal(byId("receipt-task-title").value, "Checkout");
  byId("receipt-task-title").value = "Fix overlap task";
  byId("receipt-create-task").click();
  await waitFor(() => byId("receipt-status").textContent.includes("Task created"), "task created from capture");
  await waitFor(() => byId("receipt-line").textContent.includes("Fix overlap task"), "receipt task link");
  const receipts = await loadReceiptStore(storage);
  assert.equal(receipts.receipts.length, 2);
  assert.equal(receipts.receipts[0]!.task_id, IDS.task);
  assert.match(byId("queue-summary").textContent, /queue is empty/i);

  // ---------------------------------------------------------------- language + theme settings
  change(byId("language-select"), "cs");
  await waitFor(() => byId("chat-open").textContent === "Probrat s AI", "Czech chat");
  assert.equal(doc.documentElement.lang, "cs");
  assert.equal(localValues.get("atrium:lang"), "cs");
  assert.equal(byId("connection-pill").textContent, "Připojeno");
  assert.equal(byId("connection-heading").textContent, "Připojení");
  assert.equal(byId("destination-heading").textContent, "Cíl");
  assert.equal(byId("status-bar-text").textContent, "Žádné místní koncepty");
  change(byId("theme-select"), "atrium-light");
  assert.equal(doc.documentElement.dataset.atriumTheme, "atrium-light");
  assert.equal(doc.documentElement.style.getPropertyValue("colorScheme") || doc.documentElement.style.colorScheme, "light");
  assert.equal(localValues.get("atrium:theme"), "atrium-light");

  // ---------------------------------------------------------------- clear drafts confirmation (CS)
  byId("capture-button").click();
  await waitFor(() => byId("draft-card").hidden === false, "second draft captured");
  byId("clear-drafts").click();
  assert.equal(byId("clear-drafts").textContent, "Potvrdit vymazání konceptů");
  assert.equal(byId("clear-drafts").classList.contains("is-armed"), true);
  assert.equal((await loadDraftStore(storage)).drafts.length, 1);
  byId("clear-drafts").click();
  let cleared = false;
  for (let i = 0; i < 60 && !cleared; i += 1) {
    cleared = (await loadDraftStore(storage)).drafts.length === 0;
    if (!cleared) await new Promise((resolve) => setTimeout(resolve, 5));
  }
  assert.equal(cleared, true);
  assert.equal(byId("settings-status").textContent, "Místní koncepty vymazány.");

  // ---------------------------------------------------------------- disconnect clears token
  byId("disconnect-button").click();
  await waitFor(() => byId("connection-pill").textContent === "Offline", "disconnected pill");
  assert.equal(byId("profile-summary").hidden, true);
  const afterDisconnect = await loadConfig(storage);
  assert.equal(afterDisconnect.token, "");
  assert.equal(afterDisconnect.connected, false);
  const storedJson = JSON.stringify(await baseStorage.get(null));
  assert.equal(storedJson.includes(VALID_PAT), false);
  assert.equal(JSON.stringify(await storage.get(CONFIG_STORAGE_KEY)).includes(VALID_PAT), false);
  assert.equal(byId("settings-status").textContent.length > 0, true);
  assert.equal(byId("receipt-card").hidden, false);
});
