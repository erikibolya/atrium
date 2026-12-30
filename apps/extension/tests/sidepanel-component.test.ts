/**
 * Component test for the real side panel script running against a minimal DOM shim, mocked
 * chrome.* APIs (permissions, tabs, storage events) and the real background router over an
 * in-memory storage adapter + fake fetch. No jsdom dependency and no real browser needed.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolveObjectURL } from "node:buffer";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { CaptureDraft } from "@atrium/annotations";
import { createAnnotationForDraft } from "../src/lib/annotation-bridge.ts";
import { CONFIG_STORAGE_KEY, loadConfig, saveConfig } from "../src/lib/config.ts";
import { DRAFTS_STORAGE_KEY, loadDraftStore } from "../src/lib/drafts.ts";
import { MSG } from "../src/lib/messages.ts";
import { appendReceipt, loadQueueStore, loadReceiptStore, MAX_BUNDLE_BYTES, persistQueueStore, persistReceiptStore, REPLAY_WINDOW_MS } from "../src/lib/offline.ts";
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
  OTHER_PAT,
  VALID_PAT,
  intakeResponse,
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
  let delayNextConfigRead: Promise<void> | undefined;
  const changeListeners: Array<
    (changes: Record<string, { newValue?: unknown; oldValue?: unknown }>, area: string) => void
  > = [];
  const storage: StorageAreaLike = {
    async get(keys) {
      const values = await baseStorage.get(keys);
      if (keys === CONFIG_STORAGE_KEY && delayNextConfigRead) {
        const delay = delayNextConfigRead;
        delayNextConfigRead = undefined;
        await delay;
      }
      return values;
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
    if (url.endsWith("/api/v1/auth/me")) {
      const auth = validAuthMe();
      auth.principal.scopes = [...auth.principal.scopes, "capture:read"];
      return jsonResponse(auth);
    }
    if (url.endsWith("/api/v1/projects?limit=50")) {
      return jsonResponse({
        items: [{ id: IDS.project, name: "Atrium", slug: "atrium", status: "active" }],
      });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/tasks?limit=50`)) {
      return jsonResponse({
        items: [{ id: IDS.task, project_id: IDS.project, title: "Fix overlap", kind: "visual_task", status: "backlog" }],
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
      return jsonResponse(intakeResponse(body.title, secondCapture, fallbackTask), 201);
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/task`)) {
      assert.equal(init?.method, "POST");
      const body = JSON.parse(String(init?.body)) as { title: string };
      assert.equal(body.title, "Fix overlap task");
      assert.deepEqual(body, { title: "Fix overlap task", approved_draft: { turn_id: IDS.round, documentation: "Reviewed", acceptance_criteria: "Check size" } });
      assert.equal(new Headers(init?.headers).get("Idempotency-Key"), `extension-task:${IDS.capture}`);
      return jsonResponse(intakeResponse(body.title), 201);
    }
    if (url.endsWith(`/api/v1/captures/${IDS.capture}/attach`)) {
      return jsonResponse({ round: { id: IDS.round } });
    }
    return jsonResponse({ error: { code: "not_found", message: "no route" } }, 404);
  }) as typeof fetch;

  const png = readFileSync(path.join(extensionRoot, "icons/128.png"));
  const router = createRouter({
    storage,
    sessionStorage: createMemoryStorage(),
    now: () => new Date(),
    fetchImpl: (input, init) => fetchImpl(input, init),
    getActiveTab: async () => ({
      id: 7,
      windowId: 3,
      url: "https://example.test/checkout",
      title: "Checkout",
    }),
    captureVisibleTab: async () => `data:image/png;base64,${png.toString("base64")}`,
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
  let intercept: ((message: { type: string }) => Promise<unknown> | undefined) | undefined;
  globalObject.chrome = {
    runtime: {
      getManifest: () => ({ version: "0.1.0" }),
      sendMessage: (message: { type: string }) => intercept?.(message) ?? router.handleMessage(message),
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
  assert.equal(captureButton.disabled, false);
  assert.equal(byId("record-start").disabled, false);
  assert.equal(byId("record-stop").hidden, true);
  assert.equal(byId("record-cancel").hidden, true);
  assert.equal(byId("destination-card").hidden, true);
  assert.ok(doc.allElements.indexOf(captureButton) < doc.allElements.indexOf(connectionForm));
  assert.ok(doc.allElements.indexOf(byId("record-start")) < doc.allElements.indexOf(byId("pairing-card")));
  assert.equal(disconnectButton.hidden, true);
  assert.match(projectRole.textContent, /No projects/i);

  // ---------------------------------------------------------------- connect
  serverInput.value = "https://atrium.test/";
  patInput.value = VALID_PAT;
  // The token is intended for the address the operator just entered. A
  // background save while typing it must not redirect this connection.
  patInput.focus();
  await persistQueueStore({ schema_version: 1, items: [] }, storage);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(serverInput.value, "https://atrium.test/");
  assert.ok(patInput.value === VALID_PAT);
  submit(connectionForm);
  await waitFor(() => connectionPill.textContent === "Connected", "connected pill");
  assert.equal(connectionPill.className, "pill pill--ok");
  assert.equal(byId("destination-card").hidden, false);
  assert.equal(byId("connection-details").open, false);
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
  const otherAccount = { ...storedConfig, token: OTHER_PAT, profile: { ...storedConfig.profile!, account_id: IDS.draft2, display_name: "New operator" } };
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
  const fileInput = byId("import-file");
  let readCount = 0;
  const oversized = { size: MAX_BUNDLE_BYTES + 1, async text() { readCount++; return "{}"; } };
  fileInput.files = [oversized];
  change(fileInput);
  await waitFor(() => byId("settings-status").textContent.includes("48 MiB"), "oversized JSON rejected");
  assert.equal(readCount, 0);

  const downloaded = (suffix: string) => doc.allElements.find(el => el.tagName === "A" && el.download.endsWith(suffix));
  for (const id of ["export-review", "export-bundle"]) {
    let resume!: () => void;
    delayNextConfigRead = new Promise<void>(resolve => { resume = resolve; });
    byId(id).click();
    await waitFor(() => !delayNextConfigRead, "export reading original account");
    await saveConfig(otherAccount, storage);
    if (id === "export-bundle") await saveConfig(storedConfig, storage);
    resume();
    await waitFor(() => !byId(id).disabled, "export interrupted");
    assert.equal(Boolean(downloaded("." + (id === "export-review" ? "zip" : "json"))), false, id);
    assert.equal(byId("settings-status").textContent, "");
    await saveConfig(storedConfig, storage);
    await waitFor(() => taskSelect.textContent.includes("Fix overlap"), "tasks restored");
  }
  intercept = message => message.type === MSG.draftSetSummary
    ? Promise.resolve({ ok: false, error: { code: "extension_error", message: "Save failed" } }) : undefined;
  change(draftSummary, "Keep on failure");
  byId("export-review").click();
  await waitFor(() => !byId("export-review").disabled, "failed screenshot edit");
  assert.equal(Boolean(downloaded(".zip")), false);
  assert.equal(draftSummary.value, "Keep on failure");
  intercept = undefined;
  change(draftSummary, "Fix <b>overlap</b>");
  await waitFor(() => draftStatus.textContent === "Saved locally.", "save retry");
  let releaseNote!: () => void;
  const pendingNote = new Promise<void>(resolve => { releaseNote = resolve; });
  intercept = message => message.type === MSG.draftUpdateNote ? pendingNote.then(() => router.handleMessage(message)) : undefined;
  change(annotationList.querySelector("textarea")!, `Latest note ${xssPayload}`);
  byId("export-review").click();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(Boolean(downloaded(".zip")), false);
  releaseNote();
  await waitFor(() => !byId("export-review").disabled, "ZIP complete");
  const link = downloaded(".zip");
  assert.ok(link, byId("settings-status").textContent);
  const zip = resolveObjectURL(link.href)!;
  assert.equal(zip.type, "application/zip");
  const bytes = Buffer.from(await zip.arrayBuffer());
  assert.equal(bytes.readUInt32LE(0), 0x04034b50);
  assert.ok(bytes.includes(png));
  assert.ok(bytes.includes("Latest note"));
  assert.ok(bytes.includes("review.md") && bytes.includes("annotations.json") && bytes.includes("AI-PROMPT.md"));
  assert.ok(!bytes.includes(VALID_PAT) && !bytes.includes(IDS.task));
  let releaseSummary!: () => void;
  const pendingSummary = new Promise<void>(resolve => { releaseSummary = resolve; });
  intercept = message => message.type === MSG.draftSetSummary ? pendingSummary.then(() => router.handleMessage(message)) : undefined;
  change(draftSummary, "Latest summary");
  byId("export-bundle").click();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(Boolean(downloaded(".json")), false);
  releaseSummary();
  await waitFor(() => !byId("export-bundle").disabled, "JSON complete");
  const bundle = resolveObjectURL(downloaded(".json")!.href)!;
  assert.equal(bundle.type, "application/json");
  assert.ok(!(await bundle.text()).includes(VALID_PAT));
  assert.ok((await bundle.text()).includes("Latest summary"));
  intercept = undefined;
  change(draftSummary, "Fix <b>overlap</b>");
  await waitFor(() => draftStatus.textContent === "Saved locally.", "summary restored");
  fileInput.files = [bundle];
  change(fileInput);
  await waitFor(() => byId("settings-status").textContent.includes("would replace"), "import conflict");
  assert.deepEqual((await loadDraftStore(storage)).drafts.map(item => item.draft_id), [draft.draft_id]);
  assert.equal((await loadDraftStore(storage)).drafts[0]?.task_id, IDS.task);
  URL.revokeObjectURL(link.href);
  URL.revokeObjectURL(downloaded(".json")!.href);
  change(taskSelect, "");
  await waitFor(() => !createTaskCheckbox.disabled && taskSelect.value === "", "unlinked screenshot");
  change(projectSelect, IDS.project);
  await flush();

  createTaskCheckbox.checked = true;
  change(createTaskCheckbox);
  assert.equal(createTaskFields.hidden, false);
  assert.equal(taskTitleInput.value, "Fix <b>overlap</b>");
  const taskFields = byId("task-details");
  assert.equal(taskFields.querySelector("#task-description")!.value, "Fix <b>overlap</b>");
  const criteria = taskFields.querySelector("#task-criteria")!;
  assert.match(criteria.value, /Latest note <img src=x onerror=alert\(1\)> \[REDACTED\]/);
  assert.ok(!criteria.value.includes(VALID_PAT) && !taskFields.querySelector("img"));
  criteria.value = "Only in this task form";
  taskTitleInput.value = "Fix overlap task";

  // ---------------------------------------------------------------- offline submit + queue + retry
  fetchMode = "offline";
  assert.equal(submitButton.disabled, false);
  submitButton.click();
  await waitFor(() => !submitButton.disabled, "offline attempt completed");
  assert.equal(draftStatusBadge.textContent, "Retry queued", draftStatus.textContent);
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
  assert.equal(criteria.value, "Only in this task form");
  assert.ok(!JSON.stringify(await baseStorage.get(null)).includes("Only in this task form"));
  const uploadsBeforeOffline = await loadDraftStore(storage);
  assert.equal(uploadsBeforeOffline.drafts.length, 1);
  const pending = await loadQueueStore(storage);
  const firstItem = pending.items[0]!;
  // A read from before pairing changed finishes after the new account is selected.
  let releaseRead!: () => void;
  delayNextConfigRead = new Promise<void>(resolve => { releaseRead = resolve; });
  await persistQueueStore(pending, storage);
  await waitFor(() => !delayNextConfigRead, "started old read");
  await saveConfig(otherAccount, storage);
  await new Promise(resolve => setImmediate(resolve));
  releaseRead();
  await new Promise(resolve => setImmediate(resolve));
  await waitFor(() => profileLine.textContent.includes("New operator"), "different account");
  assert.match(queueSummary.textContent, /queue is empty/i);
  assert.equal(retryQueueButton.disabled, true);
  assert.equal(byId("queue-items").textContent, "");
  assert.equal(draftCard.hidden, true);
  assert.equal(draftList.textContent, "");
  assert.equal(taskTitleInput.value, "");
  assert.equal(criteria.value, "");
  assert.equal(taskFields.querySelector("#task-description")!.value, "");
  assert.equal(taskSelect.value, "");
  assert.equal(byId("export-review").disabled, true);
  assert.equal(byId("clear-drafts").disabled, true);
  assert.equal(byId("queue-other").hidden, false);
  assert.deepEqual(await loadQueueStore(storage), pending);
  await saveConfig(storedConfig, storage);
  await waitFor(() => !draftCard.hidden && !retryQueueButton.disabled, "original account");
  assert.match(byId("queue-items").textContent, /Checkout/);
  assert.equal(byId("queue-items").textContent.includes(firstItem.idempotency_key), false);
  // No later change to storage or background alarm is required to expire a
  // retry, including when its next retry time is outside the replay window.
  const expiring = { ...firstItem, created_at: new Date(Date.now() - REPLAY_WINDOW_MS + 250).toISOString() };
  await persistQueueStore({ ...pending, items: [expiring] }, storage);
  await waitFor(() => draftQueueNote.textContent.includes("already"), "automatic expiry in an open panel");
  assert.match(byId("queue-items").textContent, /already/);
  assert.match(queueSummary.textContent, /1 paused/);
  assert.doesNotMatch(draftList.textContent, /Retry queued/);
  assert.equal(retryQueueButton.disabled, true);
  assert.equal(submitButton.disabled, true);
  assert.deepEqual((await loadQueueStore(storage)).items, [expiring]);
  await persistQueueStore({ ...pending, items: [{ ...firstItem, hold: "expired", status: "failed", next_retry_at: null }] }, storage);
  await waitFor(() => byId("queue-items").textContent.includes("already"), "expired key warning");
  assert.equal(retryQueueButton.disabled, true);
  assert.equal(submitButton.disabled, true);
  const cancel = byId("queue-items").querySelector("button")!;
  cancel.click();
  assert.match(cancel.textContent, /Confirm/);
  assert.equal((await loadQueueStore(storage)).items.length, 1);
  cancel.click();
  await waitFor(() => !submitButton.disabled && draftQueueNote.hidden, "returned to local");
  assert.equal((await loadQueueStore(storage)).items.length, 0);
  assert.deepEqual(await loadDraftStore(storage), uploadsBeforeOffline);
  await persistQueueStore(pending, storage);
  await waitFor(() => !retryQueueButton.disabled, "pending retry after restore");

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
  const manual = byId("receipt-task-details");
  const manualCriteria = manual.querySelector("#receipt-task-criteria")!;
  manualCriteria.value = "Manual criteria";
  byId("receipt-create-task").click();
  await waitFor(() => byId("receipt-status").textContent.includes("approved"), "ambiguous criteria rejected");
  assert.equal(manualCriteria.value, "Manual criteria");
  assert.equal(byId("chat-approve").checked, true);
  assert.equal(manual.open, true);
  assert.equal((await loadReceiptStore(storage)).receipts[0]!.task_id, undefined);
  await appendReceipt({ ...first, draft_id: IDS.draft2, capture_id: secondCapture, page_title: "Other screenshot" }, storage);
  await waitFor(() => byId("receipt-card").dataset.captureId === secondCapture, "new capture selected");
  assert.equal(byId("receipt-task-title").value, "Other screenshot");
  assert.equal(manualCriteria.value, "");
  assert.equal(manual.open, false);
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
  assert.equal(byId("receipt-create-task").disabled, true);
  assert.equal(byId("receipt-attach-task").disabled, true);
  assert.equal(byId("receipt-actions").hidden, true);
  assert.ok(!saved[1]?.task_id);
  const history = byId("receipt-history");
  assert.equal(history.children.length, 2);
  assert.match(byId("receipt-count").textContent, /project: 2/);
  assert.match(byId("receipt-capacity").textContent, /10/);
  assert.equal(history.value, "0");
  assert.match(history.textContent, /Checkout/);
  assert.ok(!history.textContent.includes(IDS.capture));
  change(history, "1");
  assert.match(byId("receipt-line").textContent, /Checkout/);
  assert.equal(byId("receipt-create-task").disabled, true);
  assert.equal(byId("receipt-attach-task").disabled, true);
  assert.equal(byId("receipt-task-title").value, "");
  assert.equal(byId("receipt-status").textContent, "");
  assert.equal(byId("chat-open").hidden, true);
  assert.deepEqual((await loadReceiptStore(storage)).receipts, saved);
  await appendReceipt(first, storage);
  await waitFor(() => byId("receipt-card").dataset.captureId === IDS.capture, "first receipt selected");
  assert.equal(history.value, "0");
  let finishChat!: (result: unknown) => void;
  intercept = message => message.type === MSG.apiConversation
    ? new Promise(resolve => { finishChat = resolve; }) : undefined;
  byId("chat-open").click();
  await waitFor(() => Boolean(finishChat), "chat request in flight");
  byId("chat-question").value = "Private question";
  change(history, "1");
  assert.equal(byId("chat-question").value, "");
  assert.equal(byId("chat-panel").hidden, true);
  change(history, "0");
  finishChat({ ok: true, view: { turns: [{ question: "Stale question", answer: "Stale answer" }] } });
  await flush();
  assert.equal(byId("chat-log").textContent, "");
  intercept = undefined;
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
  assert.equal(receipts.receipts[0]!.task_round_id, IDS.taskRound);
  assert.equal(byId("receipt-actions").hidden, true);
  assert.equal(byId("receipt-task-title").value, "");
  assert.equal(byId("receipt-task-select").disabled, true);
  // Only an unlinked upload can start a new action. Restore the earlier
  // snapshot to exercise navigating away while that request is in flight.
  const unlinked = { ...receipts, receipts: [first, saved[0]!] };
  await persistReceiptStore(unlinked, storage);
  await waitFor(() => !byId("receipt-create-task").disabled, "unlinked upload restored");
  let finishHistory!: (result: unknown) => void;
  intercept = message => message.type === MSG.apiCreateTaskFromCapture
    ? new Promise(resolve => { finishHistory = resolve; }) : undefined;
  byId("receipt-create-task").click();
  await waitFor(() => Boolean(finishHistory), "request for latest capture");
  change(history, "1");
  assert.match(byId("receipt-line").textContent, /Without AI/);
  change(history, "0");
  finishHistory({ ok: true, result: { task_title: "Stale result" } });
  await waitFor(() => !byId("receipt-create-task").disabled, "latest request settled");
  assert.equal(byId("receipt-status").textContent, "");
  intercept = undefined;
  const video = { ...saved[0]!, kind: "video" as const, page_title: `Video ${VALID_PAT}`,
    media: { artifact_id: IDS.draft, mime: "video/webm" as const, sha256: `sha256:${"a".repeat(64)}`,
      size_bytes: 4096, duration_ms: 5000, width: 640, height: 360 } };
  await persistReceiptStore({ ...receipts, receipts: [receipts.receipts[0]!, video,
    ...[{ account_id: IDS.draft }, { project_id: IDS.draft }, { server_path: "/other" },
      { server_origin: "https://other.test" }].map(fields => ({ ...video, ...fields, page_title: "Foreign" }))] }, storage);
  await waitFor(() => history.textContent.includes("Video"), "video available");
  assert.equal(history.children.length, 2);
  assert.doesNotMatch(history.textContent, /Foreign|atr_pat_|sha256/);
  const sheet = byId("receipt-contact-sheet");
  const previewReply = { ok: true, sheet: { state: "available", times: [0, 1, 2, 3],
    png: "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADElEQVR4nGNgIB0AAAA0AAF2Xq7DAAAAAElFTkSuQmCC" } };
  const previews: unknown[] = [];
  intercept = message => {
    if (message.type !== MSG.contactSheet) return;
    previews.push(message);
    return Promise.resolve(previewReply);
  };
  change(history, "1");
  assert.match(byId("receipt-video").textContent, /640 × 360/);
  assert.equal(sheet.hidden, false);
  assert.equal(previews.length, 0);
  assert.equal(byId("receipt-create-task").disabled, true);
  (sheet.children[0] as FakeElement).click();
  await waitFor(() => Boolean(sheet.querySelector("img")), "older video frames shown after click");
  assert.equal(previews.length, 1);
  assert.match(JSON.stringify(previews[0]), new RegExp(secondCapture));
  assert.equal(byId("receipt-actions").hidden, true);
  change(byId("language-select"), "cs");
  await waitFor(() => byId("receipt-line").textContent.includes("Úkol:"), "Czech history");
  assert.equal(history.value, "1");
  assert.equal(sheet.querySelector("img"), null);
  assert.match(sheet.textContent, /Zobrazit snímky videa/);
  assert.equal(previews.length, 1);
  change(byId("language-select"), "en");
  await waitFor(() => byId("receipt-line").textContent.includes("Task:"), "English history");
  await persistReceiptStore({ ...receipts, receipts: [video, receipts.receipts[0]!] }, storage);
  await waitFor(() => !sheet.hidden && history.value === "0", "latest video with preview");
  let finishSheet!: (result: unknown) => void;
  intercept = message => message.type === MSG.contactSheet
    ? new Promise(resolve => { finishSheet = resolve; }) : undefined;
  (sheet.children[0] as FakeElement).click();
  await waitFor(() => Boolean(finishSheet), "preview requested");
  change(history, "1");
  finishSheet(previewReply);
  await flush();
  assert.equal(sheet.hidden, true);
  assert.equal(sheet.children.length, 0);
  assert.equal(byId("receipt-video").textContent, "");
  intercept = undefined;
  await persistReceiptStore(unlinked, storage);
  await waitFor(() => history.value === "0", "removed video selection reset");
  assert.equal(byId("receipt-video").textContent, "");
  for (const create of [true, false]) {
    for (const success of [true, false]) {
      await waitFor(() => !byId("receipt-create-task").disabled && byId("receipt-task-select").textContent.includes("Fix overlap"), "tasks ready");
      change(byId("receipt-task-select"), IDS.task);
      assert.equal(byId("task-select").value, "");
      assert.equal(byId("receipt-attach-task").disabled, false);
      let finish!: (result: unknown) => void;
      intercept = message => message.type === (create ? MSG.apiCreateTaskFromCapture : MSG.apiAttachCapture)
        ? new Promise(resolve => { finish = resolve; }) : undefined;
      byId(create ? "receipt-create-task" : "receipt-attach-task").click();
      await waitFor(() => Boolean(finish), "task request started");
      await saveConfig(otherAccount, storage);
      await waitFor(() => byId("receipt-card").hidden, "new account hides receipt");
      finish(success ? { ok: true, result: { task_title: "Private title" } }
        : { ok: false, error: { code: "extension_error", message: "Private error" } });
      await waitFor(() => !byId("capture-button").disabled, "task settled");
      assert.equal(byId("receipt-status").textContent, "");
      assert.equal(byId("receipt-line").textContent, "");
      intercept = undefined;
      await saveConfig(storedConfig, storage);
    }
  }
  assert.match(byId("queue-summary").textContent, /queue is empty/i);
  await saveConfig({ ...storedConfig, server_url: "https://atrium.test/another" }, storage);
  await waitFor(() => byId("server-url").value.endsWith("/another"), "different installation");
  assert.equal(history.children.length, 0);
  assert.equal(byId("receipt-card").hidden, true);
  assert.equal(byId("receipt-line").textContent, "");
  assert.equal(byId("receipt-task-title").value, "");
  assert.equal(byId("chat-documentation").value, "");
  await saveConfig(storedConfig, storage);
  await waitFor(() => !byId("receipt-card").hidden, "receipt restored for installation");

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

  // An unreadable PNG is not equivalent to an empty store.
  await storage.set({ [DRAFTS_STORAGE_KEY]: { schema_version: 1, drafts: [{ image_sha256: "lost" }] } });
  await waitFor(() => !byId("storage-warning").hidden, "missing media warning");
  assert.match(byId("storage-warning").textContent, /snímk/i);
  assert.equal(byId("capture-button").disabled, true);
  assert.equal(byId("export-bundle").disabled, true);
  assert.equal(byId("export-review").disabled, true);
  assert.equal(byId("import-file").disabled, true);
  assert.equal(byId("clear-drafts").disabled, false);
  byId("clear-drafts").click();
  byId("clear-drafts").click();
  await waitFor(() => byId("storage-warning").hidden && !byId("capture-button").disabled, "unreadable index cleared explicitly");
  assert.equal((await loadDraftStore(storage)).unavailable_count, undefined);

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
  assert.equal(byId("receipt-card").hidden, true);
  assert.equal(byId("receipt-line").textContent, "");
  assert.equal(byId("receipt-task-title").value, "");
  assert.equal(byId("chat-question").value, "");
  assert.equal((await loadReceiptStore(storage)).receipts.length, 2);
});
