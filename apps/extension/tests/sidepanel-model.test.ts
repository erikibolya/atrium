import test from "node:test";
import assert from "node:assert/strict";
import type { CaptureDraft } from "@atrium/annotations";
import {
  backoffPreview,
  connectionStatusModel,
  connectErrorMessage,
  draftBadgeModel,
  draftCountLabel,
  draftListItemLabel,
  draftMetaLabel,
  pillClass,
  projectRoleLabel,
  projectSelectOptions,
  queueSummaryModel,
  receiptSummaryLines,
  shapeBadge,
  shapeLabel,
  suggestedTaskTitle,
  taskSelectOptions,
  uploadStatusLabel,
  validateConnectInput,
} from "../src/lib/sidepanel-model.ts";
import { ConfigError, validatePatProfile, type ConnectionConfig } from "../src/lib/config.ts";
import {
  emptyQueueStore,
  enqueueDraft,
  recordUploadFailure,
  type QueueStore,
  type UploadReceipt,
} from "../src/lib/offline.ts";
import { createAnnotationForDraft } from "../src/lib/annotation-bridge.ts";
import { BASE_TIME, IDS, VALID_PAT, VALID_SCOPES, makeDraft } from "./helpers.ts";

function config(overrides: Partial<ConnectionConfig> = {}): ConnectionConfig {
  return {
    schema_version: 1,
    server_url: "https://atrium.test",
    token: "",
    connected: false,
    connected_at: null,
    project_id: null,
    profile: null,
    projects: [],
    ...overrides,
  };
}

test("connect input validation reuses only the saved token for the same server", () => {
  const fresh = validateConnectInput({
    serverUrl: "https://atrium.test/",
    token: VALID_PAT,
  });
  assert.deepEqual(fresh, { serverUrl: "https://atrium.test", token: VALID_PAT });
  const reused = validateConnectInput({
    serverUrl: "https://atrium.test",
    token: "",
    savedToken: VALID_PAT,
    savedServerUrl: "https://atrium.test/",
  });
  assert.equal(reused.token, VALID_PAT);
  assert.throws(
    () =>
      validateConnectInput({
        serverUrl: "https://other.atrium.test",
        token: "",
        savedToken: VALID_PAT,
        savedServerUrl: "https://atrium.test",
      }),
    /required/i,
  );
  assert.throws(
    () => validateConnectInput({ serverUrl: "ftp://atrium.test", token: VALID_PAT }),
    /http/i,
  );
  assert.throws(
    () => validateConnectInput({ serverUrl: "https://atrium.test", token: "atr_agt_" + "A".repeat(43) }),
    /atr_pat_/,
  );
  // Error messages are redacted before display.
  const redacted = connectErrorMessage(new Error(`failed ${VALID_PAT}`), "en");
  assert.equal(redacted.includes(VALID_PAT), false);
  assert.match(redacted, /\[REDACTED\]/);
  assert.match(
    connectErrorMessage(new ConfigError("read_only_token", "read-only"), "cs"),
    /PAT/,
  );
});

test("connection status pill models offline, unverified and connected states with semantic classes", () => {
  const offline = connectionStatusModel(config(), "en");
  assert.equal(offline.text, "Offline");
  assert.equal(offline.className, "pill pill--neutral");
  assert.equal(offline.tone, "neutral");

  const unverified = connectionStatusModel(config({ token: VALID_PAT }), "en");
  assert.equal(unverified.text, "Unverified");
  assert.equal(unverified.className, "pill pill--warn");
  assert.equal(unverified.tone, "warn");

  const connected = connectionStatusModel(
    config({
      token: VALID_PAT,
      connected: true,
      profile: {
        account_id: IDS.user,
        display_name: "Erik",
        email: "erik@atrium.test",
        scopes: VALID_SCOPES,
        read_only: false,
      },
    }),
    "cs",
  );
  assert.equal(connected.text, "Připojeno");
  assert.equal(connected.className, "pill pill--ok");
  assert.equal(connected.summary, "atrium.test");
  assert.equal(pillClass("error"), "pill pill--error");
  assert.equal(pillClass("info"), "pill pill--info");
});

test("project/role and task selection options are bounded and bounded to the profile", () => {
  const projects = Array.from({ length: 120 }, (_, i) => ({
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(i).padStart(4, "0")}`,
    name: `Project ${i}`,
    role: i === 0 ? "manager" : null,
  }));
  const cfg = config({ connected: true, token: VALID_PAT, project_id: projects[0]!.id, projects });
  const options = projectSelectOptions(cfg, "en");
  assert.equal(options.length, 100);
  assert.equal(options[0]!.selected, true);
  assert.equal(options[0]!.role, "manager");
  assert.equal(projectRoleLabel(projects[0], "en"), "Role: manager");
  assert.equal(projectRoleLabel(projects[1], "en"), "Role: unknown");
  assert.equal(projectRoleLabel(undefined, "cs"), "Není vybrán žádný projekt");
  assert.equal(projectSelectOptions(config(), "en").length, 0);

  const tasks = [
    { id: IDS.task, title: "Fix overlap" },
    { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03", title: "Second" },
  ];
  const taskOptions = taskSelectOptions(tasks, IDS.task);
  assert.equal(taskOptions[0]!.id, "");
  assert.equal(taskOptions[0]!.selected, false);
  assert.equal(taskOptions.find((task) => task.id === IDS.task)!.selected, true);
  assert.equal(taskSelectOptions([], null)[0]!.selected, true);
});

test("draft/upload badges and list labels expose localized status and tone", () => {
  const draft = makeDraft();
  const local = draftBadgeModel(draft, null, "en");
  assert.equal(local.status, "local");
  assert.equal(local.label, "Local");
  assert.equal(local.className, "pill pill--neutral");
  assert.equal(local.detail, null);

  let queue: QueueStore = enqueueDraft(emptyQueueStore(), draft, {
    projectId: IDS.project,
    serverUrl: "https://atrium.test",
    accountId: IDS.user,
    now: BASE_TIME,
  });
  const queued = draftBadgeModel(draft, queue.items[0]!, "en");
  assert.equal(queued.status, "queued");
  assert.equal(queued.label, "Queued");
  assert.equal(queued.className, "pill pill--warn");

  queue = recordUploadFailure(queue, draft.draft_id, {
    retryable: true,
    error: "offline",
    now: BASE_TIME,
  });
  const retrying = draftBadgeModel(draft, queue.items[0]!, "cs");
  assert.equal(retrying.status, "retry_wait");
  assert.equal(retrying.label, "Čeká na opakování");
  assert.equal(retrying.className, "pill pill--warn");
  assert.equal(retrying.detail, "offline");

  const failed = draftBadgeModel({ ...draft, upload_state: "failed", last_error: "bad data" }, null, "en");
  assert.equal(failed.status, "failed");
  assert.equal(failed.label, "Failed");
  assert.equal(failed.className, "pill pill--error");
  assert.equal(failed.detail, "bad data");
  assert.equal(uploadStatusLabel("sent", "cs"), "Odesláno");

  assert.equal(draftListItemLabel(draft, null, "en"), "Checkout · Local");
  assert.match(draftListItemLabel({ ...draft, page_title: "" }, queue.items[0]!, "en"), /Untitled · Retry queued/);
  assert.equal(draftMetaLabel({ ...draft, annotations: [] }, "en"), "1440×900 px · 0 annotations");
  assert.equal(draftCountLabel(1, 3, "cs"), "1 / 3 místní koncept");
  assert.equal(draftCountLabel(2, 3, "en"), "2 / 3 local drafts");
});

test("annotation labels/badges localize shape names and keep pin numbers", () => {
  const draft = makeDraft();
  const rect = createAnnotationForDraft(
    draft,
    { type: "rectangle", start: { x: 0.1, y: 0.1 }, end: { x: 0.4, y: 0.4 } },
    { color: "#f43f5e" },
  );
  const pin = createAnnotationForDraft(
    { annotations: [], kind: "screenshot" },
    { type: "pin", point: { x: 0.5, y: 0.5 } },
    { color: "#f43f5e" },
  );
  assert.equal(shapeLabel(rect, "en"), "Rectangle");
  assert.equal(shapeLabel(rect, "cs"), "Obdélník");
  assert.equal(shapeBadge(rect), "RECT");
  assert.equal(shapeLabel(pin, "en"), "Pin 1");
  assert.equal(shapeLabel(pin, "cs"), "Špendlík 1");
  assert.equal(shapeBadge(pin), "1");
});

test("queue summary, receipt summary and task suggestion drive the intake panel copy", () => {
  const empty = queueSummaryModel(emptyQueueStore(), Date.parse(BASE_TIME), "en");
  assert.equal(empty.count, 0);
  assert.equal(empty.text, "Upload queue is empty.");
  assert.equal(empty.retryEnabled, false);

  const draft = makeDraft();
  let queue = enqueueDraft(emptyQueueStore(), draft, {
    projectId: IDS.project,
    serverUrl: "https://atrium.test",
    fingerprint: "a".repeat(64),
    now: BASE_TIME,
  });
  const t0 = Date.parse(BASE_TIME);
  const ready = queueSummaryModel(queue, t0, "en");
  assert.equal(ready.retryEnabled, true);
  assert.match(ready.text, /1 queued · ready to retry/);
  queue = recordUploadFailure(queue, draft.draft_id, { retryable: true, error: "x", now: t0 });
  const waiting = queueSummaryModel(queue, t0, "en");
  assert.match(waiting.text, /1 queued · next retry in 2s/);
  const held = queueSummaryModel({ ...queue, items: [
    { ...queue.items[0]!, hold: "edited", status: "failed", next_retry_at: null },
  ] }, t0, "cs");
  assert.equal(held.retryEnabled, false);
  assert.match(held.text, /kontrol/i);
  const preview = backoffPreview(2, t0);
  assert.equal(preview.delayMs, 4_000);
  assert.equal(preview.retryAt, t0 + 4_000);

  const receipt: UploadReceipt = {
    schema_version: 1,
    draft_id: IDS.draft,
    capture_id: IDS.capture,
    round_id: IDS.round,
    project_id: IDS.project,
    server_origin: "https://atrium.test",
    page_title: "Checkout",
    url: "https://example.test/checkout",
    created_at: BASE_TIME,
  };
  const lines = receiptSummaryLines(receipt, "en");
  assert.equal(lines.capture, `Capture: ${IDS.capture}`);
  assert.equal(lines.round, `Round: ${IDS.round}`);
  assert.equal(lines.task, null);
  const withTask = receiptSummaryLines({ ...receipt, task_id: IDS.task, task_title: "Fix" }, "cs");
  assert.equal(withTask.task, `Fix (${IDS.task})`);

  assert.equal(suggestedTaskTitle({ ...draft, summary: "  Fix button  " }, "en"), "Fix button");
  assert.equal(suggestedTaskTitle({ ...draft, summary: "" }, "en"), "Checkout");
  assert.equal(suggestedTaskTitle(null, "en"), "");
  assert.doesNotThrow(() => validatePatProfile({ kind: "pat", read_only: false, scopes: VALID_SCOPES }));
});

test("draft model accepts a valid draft shape for fixture stability", () => {
  const draft: CaptureDraft = makeDraft({ summary: "x" });
  assert.equal(draft.draft_id, IDS.draft);
  assert.equal(draft.upload_state, "local");
});
