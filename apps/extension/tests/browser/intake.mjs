import assert from "node:assert/strict";
import { assertMediaRemoved, assertScrubbed } from "./capture.mjs";
import { uploadToExistingTask } from "./existing-task.mjs";
import { choose, reviewHistory } from "./receipts.mjs";
import { cancelAndReplayVideo } from "./upload.mjs";

async function showConnection(panel) {
  if (!await panel.evaluate(() => document.getElementById("connection-details").open)) {
    await panel.click("#connection-details > summary");
  }
}

async function connect({ panel, input }, { serverUrl, projectId, token }, denyFirst) {
  await showConnection(panel);
  await panel.fill("#server-url", serverUrl);
  await panel.fill("#pat-token", token);
  const prompt = async approve => {
    await panel.click("#connect-button");
    // Permission prompts are browser UI. After debugger capture Chrome can
    // still report renderer focus while the native prompt owns the keyboard.
    // Wait out Chromium's click protection on this private X display, then
    // require the request to be pending and the token still unsaved.
    // Chrome may remember the previous approval after permissions.remove().
    // Never send native keys if the scoped grant is already back.
    if (denyFirst) await panel.waitFor(() => document.getElementById("connect-button").disabled);
    await panel.evaluate(() => new Promise(resolve => setTimeout(resolve, 750)));
    if (!denyFirst && await panel.evaluate(origin =>
      chrome.permissions.contains({ origins: [origin] }), `${serverUrl}/*`)) {
      await panel.waitFor(() => !document.getElementById("connect-button").disabled);
      return;
    }
    assert.ok(await panel.evaluate(async () => document.getElementById("connect-button").disabled &&
      !(await chrome.storage.local.get("atrium.config.v1"))["atrium.config.v1"]?.token));
    assert.match(input("getwindowfocus", "getwindowname"), /^Sample checkout - /);
    input("key", ...(approve ? ["Tab", "Return"] : ["Return"]));
    await panel.waitFor(() => !document.getElementById("connect-button").disabled);
  };
  if (denyFirst) {
    await prompt(false);
    assert.deepEqual(await panel.evaluate(async () => (await chrome.permissions.getAll()).origins), []);
    assert.ok(await panel.evaluate(() => document.getElementById("destination-card").hidden));
    assert.ok(await panel.evaluate(async () => !JSON.stringify(await chrome.storage.local.get(null)).includes("atr_pat_")));
  }
  await prompt(true);
  assert.deepEqual(await panel.evaluate(async () => (await chrome.permissions.getAll()).origins), [`${serverUrl}/*`]);
  const status = await panel.text("#connection-status");
  assertScrubbed(status);
  assert.match(status, /^Connected to /);
  assert.equal(await panel.evaluate(() => document.getElementById("project-select").value), projectId);
  assert.equal(await panel.evaluate(() => document.getElementById("pat-token").value.length), 0);
  await showConnection(panel);
  return panel.evaluate(async () => {
    const config = (await chrome.storage.local.get("atrium.config.v1"))["atrium.config.v1"];
    const line = document.getElementById("profile-line");
    const profile = config.profile;
    if (!config.connected || !config.token || !profile?.account_id || !line.checkVisibility() ||
        !line.textContent.includes(profile.display_name || profile.account_id)) return null;
    return { id: profile.account_id, label: line.textContent };
  });
}

async function disconnected(panel) {
  await panel.waitFor(() => document.getElementById("connection-pill").textContent === "Offline" &&
    document.getElementById("connection-summary").textContent === "Not connected" &&
    document.getElementById("destination-card").hidden && document.getElementById("disconnect-button").hidden &&
    document.getElementById("profile-summary").hidden && !document.getElementById("profile-line").textContent &&
    document.getElementById("receipt-card").hidden && !document.getElementById("pat-token").value);
  assert.ok(await panel.evaluate(async () => {
    const stored = await chrome.storage.local.get(null);
    const config = stored["atrium.config.v1"];
    return config.token === "" && config.connected === false && config.profile === null &&
      !JSON.stringify(stored).includes("atr_pat_") && !(await chrome.permissions.getAll()).origins.length;
  }));
}

async function revokeAndReconnect(browser, credentials, { screenshot, video, trace }) {
  const { panel } = browser;
  const original = await connect(browser, credentials, true);
  assert.ok(original, "Missing visible paired account");
  assert.ok(await panel.evaluate(origin => chrome.permissions.remove({ origins: [origin] }), `${credentials.serverUrl}/*`));
  // Wake via the normal panel protocol; never terminate a running worker.
  assert.ok(await panel.evaluate(async id => {
    const reply = await chrome.runtime.sendMessage({ type: "atrium.draft.list" });
    return reply.ok && reply.store.drafts.some(draft => draft.draft_id === id);
  }, screenshot.id));
  await disconnected(panel);
  assert.ok(await panel.evaluate(async ({ image, video, trace, imageNote, videoNote }) => {
    const stored = await chrome.storage.local.get(["atrium.drafts.v1", "atrium.recordings.v1"]);
    const recordings = stored["atrium.recordings.v1"];
    return stored["atrium.drafts.v1"].drafts.some(d => d.draft_id === image && d.annotations[0]?.note === imageNote) &&
      recordings.recordings.some(d => d.draft_id === video && d.annotations[0]?.note === videoNote) &&
      recordings.traces.some(d => d.draft_id === trace && d.trace.actions.length > 0);
  }, { image: screenshot.id, video: video.id, trace: trace.id, imageNote: screenshot.note, videoNote: video.note }));
  const restored = await connect(browser, credentials, false);
  assert.ok(restored?.id === original.id && restored.label === original.label, "Original account not visible after pairing");
  console.log("Connection: denial, grant, revocation, offline drafts and original account after re-pairing verified.");
}

async function retryScreenshot({ context, panel }, { serverUrl, projectId }, draft) {
  const url = `${serverUrl}/api/v1/projects/${projectId}/captures`;
  // Examine the suggestions, then explicitly choose project-only intake.
  await panel.click("#create-task-checkbox");
  assert.ok(await panel.evaluate(note => document.getElementById("task-details").open &&
    document.getElementById("task-title-input").value === note &&
    document.getElementById("task-criteria").value === `#1: ${note}` &&
    document.getElementById("task-select").disabled, draft.note));
  await panel.click("#create-task-checkbox");
  assert.ok(await panel.evaluate(() => !document.getElementById("task-details").checkVisibility()));
  const keys = [];
  // Fail before delivery. Only the retry reaches Postgres; this checks client
  // key reuse and a single receipt, not replay of an already committed POST.
  const intercept = async route => {
    const request = route.request();
    if (request.method() !== "POST") return route.continue();
    keys.push(await request.headerValue("idempotency-key"));
    return keys.length === 1 ? route.abort("internetdisconnected") : route.continue();
  };
  await context.route(url, intercept);
  try {
    await panel.click("#submit-capture");
    await panel.waitFor(() => !document.getElementById("retry-queue").disabled &&
      !document.getElementById("queue-items").hidden);
    assert.ok(keys.length === 1 && keys[0], "Expected one interrupted upload with a key");
    assert.ok(await panel.evaluate(async ({ id, key }) => {
      const stored = await chrome.storage.local.get(["atrium.queue.v1", "atrium.receipts.v1", "atrium.drafts.v1"]);
      const items = stored["atrium.queue.v1"].items;
      const row = items[0];
      return items.length === 1 && row.draft_id === id && row.idempotency_key === key &&
        row.status === "retry_wait" && row.attempts === 1 && row.next_retry_at > 0 &&
        !stored["atrium.receipts.v1"]?.receipts.length && stored["atrium.drafts.v1"].drafts[0]?.draft_id === id;
    }, { id: draft.id, key: keys[0] }));
    await panel.click("#retry-queue");
    await panel.waitFor(() => !document.getElementById("receipt-card").hidden);
    assert.ok(keys.length === 2 && keys[0] === keys[1], "Retry must reuse the queued key");
  } finally {
    await context.unroute(url, intercept);
  }
}

// Revoke while the worker is waiting for limits, before any trace can reach
// the server. Keep that request paused until the panel has left the busy state.
async function revokeDuringTrace(browser, credentials, trace) {
  const { context, panel } = browser;
  const { serverUrl, projectId } = credentials;
  const url = `${serverUrl}/api/v1/projects/${projectId}/captures`;
  const limits = `${url}/uploads`;
  let posts = 0;
  const observe = request => {
    if (request.method() === "POST" && request.url() === url) posts++;
  };
  const intercept = route => {
    if (route.request().method() !== "POST") return route.continue();
    // Leave the POST paused. Only the extension's AbortController can release
    // it; calling route.abort after revocation would handle the route twice.
  };
  context.on("request", observe);
  await context.route(limits, intercept);
  let original;
  try {
    const [request] = await Promise.all([
      context.waitForEvent("request", request => request.method() === "POST" && request.url() === limits),
      panel.click("#record-submit"),
    ]);
    await panel.waitFor(() => document.getElementById("record-upload-status").dataset.phase === "preparing" &&
      document.getElementById("record-upload-cancel").checkVisibility());
    original = await panel.evaluate(async () => {
      const state = await chrome.storage.local.get(["atrium.queue.v1", "atrium.config.v1"]);
      return { item: state["atrium.queue.v1"].items[0], account: state["atrium.config.v1"].profile.account_id };
    });
    assert.equal(original.item.draft_id, trace.id);
    assert.ok(original.item.idempotency_key && original.item.account_id === original.account);
    const [failed, revoked] = await Promise.all([
      context.waitForEvent("requestfailed", candidate => candidate === request),
      panel.evaluate(origin => chrome.permissions.remove({ origins: [origin] }), `${serverUrl}/*`),
    ]);
    assert.ok(revoked);
    assert.match(failed.failure()?.errorText ?? "", /ERR_ABORTED/);
    await disconnected(panel);
    await panel.waitFor(() => !document.getElementById("connect-button").disabled &&
      !document.getElementById("record-upload-cancel").checkVisibility() &&
      !document.getElementById("record-upload-retry").checkVisibility() &&
      !document.getElementById("record-upload-status").textContent);
    assert.ok(await panel.evaluate(async ({ draft_id, idempotency_key }) => {
      const stored = await chrome.storage.local.get(["atrium.queue.v1", "atrium.recordings.v1"]);
      const row = stored["atrium.queue.v1"].items[0];
      return row.draft_id === draft_id && row.idempotency_key === idempotency_key && row.status === "failed" &&
        row.next_retry_at === null && stored["atrium.recordings.v1"].traces.some(d => d.draft_id === draft_id);
    }, original.item));
  } finally {
    await context.unroute(limits, intercept);
    context.off("request", observe);
  }
  assert.equal(posts, 0, "Revoked trace must not reach multipart upload");
  const restored = await connect(browser, credentials, false);
  assert.equal(restored?.id, original.account);
  await panel.waitFor(() => document.getElementById("record-upload-status").textContent.includes("interrupted"));
  const [request] = await Promise.all([
    context.waitForEvent("request", request => request.method() === "POST" && request.url() === url),
    panel.click("#record-upload-retry"),
  ]);
  assert.ok(await request.headerValue("idempotency-key") === original.item.idempotency_key);
  console.log("Trace: revoked grant during preparation, no POST, explicit same-key retry after re-pairing.");
}

async function submit(browser, draft, selector, credentials) {
  const { panel } = browser;
  const { projectId } = credentials;
  const screen = selector === "#submit-capture";
  await panel.waitFor(({ screen, id }) =>
    document.getElementById(screen ? "draft-card" : "record-detail").dataset.draftId === id,
  { screen, id: draft.id });
  if (screen) await retryScreenshot(browser, credentials, draft);
  else if (draft.sha256) await cancelAndReplayVideo(browser, credentials, draft);
  else await revokeDuringTrace(browser, credentials, draft);
  await panel.waitFor(() => !document.getElementById("connect-button").disabled);
  const message = await panel.text(screen ? "#draft-status" : "#record-detail-status");
  assertScrubbed(message);
  const receipt = await panel.evaluate(async id => {
    const key = "atrium.receipts.v1";
    return (await chrome.storage.local.get(key))[key]?.receipts.find(row => row.draft_id === id) ?? null;
  }, draft.id);
  assert.ok(receipt, `Missing upload receipt: ${message}`);
  assert.equal(receipt.project_id, projectId);
  assert.match(receipt.capture_id, /^[0-9a-f-]{36}$/);
  assert.match(receipt.round_id, /^[0-9a-f-]{36}$/);
  await panel.waitFor(id => document.getElementById("receipt-card").dataset.captureId === id, receipt.capture_id);
}

export async function intake(browser, credentials, { screenshot, video, trace }) {
  const { panel } = browser;
  await revokeAndReconnect(browser, credentials, { screenshot, video, trace });
  await submit(browser, screenshot, "#submit-capture", credentials);
  const title = "Check the payment button layout";
  await panel.fill("#receipt-task-title", title);
  const description = "Keep the button under the payment form.";
  const criteria = "Button stays visible at 360 px and 1280 px.";
  await panel.click("#receipt-task-details > summary");
  await panel.fill("#receipt-task-description", description);
  await panel.fill("#receipt-task-criteria", criteria);
  await panel.fill("#receipt-task-priority", "1000001");
  await panel.fill("#receipt-task-role", "designer");
  await panel.click("#receipt-create-task");
  await panel.waitFor(() => document.activeElement?.id === "receipt-task-priority" &&
    document.activeElement.getAttribute("aria-invalid") === "true");
  assert.match(await panel.text("#receipt-status"), /Priority/);
  await panel.fill("#receipt-task-priority", "-12");
  await choose(panel, "#language-select", "next", "cs");
  assert.match(await panel.text("#receipt-task-details"), /Kritéria přijetí/);
  assert.ok(await panel.evaluate(() => {
    const root = document.getElementById("receipt-task-details");
    const fields = [...root.querySelectorAll("textarea, input")];
    return root.open && root.scrollWidth <= root.clientWidth && fields.length === 4 &&
      fields.every(el => el.checkVisibility() && el.labels.length === 1 && el.labels[0].textContent &&
        el.getBoundingClientRect().width > 60 && el.getBoundingClientRect().right <= innerWidth);
  }));
  await choose(panel, "#language-select", "previous", "en");
  const captureId = await panel.evaluate(() => document.getElementById("receipt-card").dataset.captureId);
  const [created] = await Promise.all([
    browser.context.waitForEvent("response", r => r.request().method() === "POST" &&
      r.url() === `${credentials.serverUrl}/api/v1/captures/${captureId}/task`),
    panel.click("#receipt-create-task"),
  ]);
  const { task, round } = await created.json();
  assert.equal(task.status, "backlog");
  assert.equal(task.title, title);
  assert.equal(task.kind, "visual_task");
  assert.equal(task.priority, -12);
  assert.equal(task.role_key, "designer");
  assert.equal(task.description, description);
  assert.equal(task.acceptance_criteria, criteria);
  assert.deepEqual(created.request().postDataJSON(), {
    title, description, priority: -12, role_key: "designer", acceptance_criteria: criteria,
  });
  assert.equal(round.task_id, task.id);
  assert.equal(round.capture_id, captureId);
  assert.equal(round.round_number, 1);
  assert.equal(await created.request().headerValue("idempotency-key"), `extension-task:${captureId}`);
  await panel.waitFor(() => !document.getElementById("connect-button").disabled &&
    document.getElementById("receipt-create-task").disabled &&
    !document.getElementById("receipt-actions").checkVisibility());
  assert.equal(await panel.text("#receipt-status"), `Task created: ${title}`);
  assert.ok(await panel.evaluate(async fields => {
    const serialized = JSON.stringify(await chrome.storage.local.get(null));
    return fields.every(text => !serialized.includes(text)) &&
      [...document.querySelectorAll("#receipt-task-details input, #receipt-task-details textarea")]
        .every(field => !field.value && field.disabled);
  }, [description, criteria]));
  console.log("Backlog: annotation suggestions, validation, EN/CS fields and project role verified.");
  // Leave the video in history after the last upload. Its original WebM must
  // be gone locally when we ask the server for the derived frames.
  await panel.click(`#record-draft-list [data-recording-id="${video.id}"]`);
  await submit(browser, video, "#record-submit", credentials);
  await submit(browser, trace, "#record-submit", credentials);
  await panel.reload();
  await panel.waitFor(() => !document.getElementById("receipt-card").hidden);
  const stored = await panel.evaluate(async () => {
    const items = await chrome.storage.local.get([
      "atrium.receipts.v1", "atrium.queue.v1", "atrium.recordings.v1", "atrium.drafts.v1",
    ]);
    return {
      receipts: items["atrium.receipts.v1"].receipts,
      queued: items["atrium.queue.v1"].items.length,
      images: items["atrium.drafts.v1"].drafts.length,
      videos: items["atrium.recordings.v1"].recordings.length,
      traces: items["atrium.recordings.v1"].traces.length,
    };
  });
  assertScrubbed(JSON.stringify(stored));
  const { receipts, ...counts } = stored;
  assert.deepEqual(counts, { queued: 0, images: 0, videos: 0, traces: 0 });
  assert.deepEqual(receipts.map(r => r.draft_id).sort(), [video.id, trace.id, screenshot.id].sort());
  assert.equal(receipts.find(r => r.draft_id === screenshot.id).task_title, title);
  assert.equal(receipts.find(r => r.draft_id === screenshot.id).task_round_id, round.id);
  assert.equal(new Set(receipts.map(r => r.capture_id)).size, 3);
  await assertMediaRemoved(panel, screenshot, video);
  await reviewHistory(browser, credentials.serverUrl, receipts, video, title);
  await uploadToExistingTask(browser, credentials, receipts, task, round);
  if (credentials.attachReceipt) {
    const { attachReceipt } = await import("./attach-receipt.mjs");
    await attachReceipt(browser, credentials, task);
  }
  await showConnection(panel);
  await panel.click("#disconnect-button");
  await panel.waitFor(async () => (await chrome.permissions.getAll()).origins.length === 0);
  await disconnected(panel);
  if (credentials.attachReceipt) {
    const { verifyTester } = await import("./tester.mjs");
    const account = await connect(browser, { ...credentials, token: credentials.testerToken }, false);
    assert.ok(account && account.id !== receipts[0].account_id);
    await verifyTester(browser, credentials, account.id, task);
    await showConnection(panel);
    await panel.click("#disconnect-button");
    await disconnected(panel);
  }
  console.log(`Intake: ${credentials.attachReceipt ? "five member and one tester" : "four"} receipts, one task, cleared media and disconnected profile verified.`);
}
