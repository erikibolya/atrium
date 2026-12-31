import assert from "node:assert/strict";
import { mediaDigest } from "./capture.mjs";
import { attachTarget } from "./panel.mjs";
import { restartWorker } from "./worker-restart.mjs";

async function checkControls(panel, phase, label) {
  const action = phase ? "cancel" : "retry";
  await panel.waitFor(({ phase, action }) => {
    const status = document.getElementById("record-upload-status");
    const button = document.getElementById(`record-upload-${action}`);
    return (status.dataset.phase ?? null) === phase && button.checkVisibility() && !button.disabled;
  }, { phase, action });
  const controls = await panel.evaluate(action => {
    const status = document.getElementById("record-upload-status");
    const button = document.getElementById(`record-upload-${action}`);
    const other = document.getElementById(`record-upload-${action === "cancel" ? "retry" : "cancel"}`);
    const fits = el => {
      const rect = el.getBoundingClientRect();
      return el.checkVisibility() && rect.left >= 0 && rect.right <= innerWidth &&
        rect.height > 0 && el.scrollWidth <= el.clientWidth;
    };
    button.focus();
    return {
      visible: fits(status) && fits(button) && !other.checkVisibility(),
      fitsPanel: innerWidth >= 280 && document.documentElement.scrollWidth <= innerWidth,
      live: [status.role, status.ariaLive, status.ariaAtomic],
      button: button instanceof HTMLButtonElement && button.tabIndex >= 0 && document.activeElement === button,
      name: button.textContent.trim(),
      submitDisabled: document.getElementById("record-submit").disabled,
    };
  }, action);
  assert.deepEqual(controls, {
    visible: true, fitsPanel: true, live: ["status", "polite", "true"], button: true,
    name: phase ? "Cancel upload" : "Retry upload", submitDisabled: true,
  });
  const text = await panel.text("#record-upload-status");
  assert.match(text, label);
  assert.doesNotMatch(text, /%/);
}

async function checkStopped(panel, video, key) {
  await checkControls(panel, null, /^Upload cancelled\. Draft kept\./);
  const snapshot = await panel.evaluate(async ({ id, note, key }) => {
    const stored = await chrome.storage.local.get(["atrium.queue.v1", "atrium.recordings.v1", "atrium.receipts.v1"]);
    const items = stored["atrium.queue.v1"].items;
    const row = items[0];
    const draft = stored["atrium.recordings.v1"].recordings.find(item => item.draft_id === id);
    const stopped = items.length === 1 && row.draft_id === id && row.hold === "cancelled" &&
      row.idempotency_key === key && row.next_retry_at === null && draft?.annotations[0]?.note === note &&
      !stored["atrium.receipts.v1"].receipts.some(receipt => receipt.draft_id === id) &&
      document.getElementById("retry-queue").disabled && !document.body.innerText.includes(key);
    return stopped ? { row, draft } : null;
  }, { id: video.id, note: video.note, key });
  assert.ok(snapshot, "Expected one cancelled video, no receipt and disabled queue retry");
  assert.deepEqual(await mediaDigest(panel, "atrium-capture-media", "recordings", video.id),
    { size: video.size, sha256: video.sha256 });
  return snapshot;
}

async function checkHeldQueue(panel) {
  for (const retryAll of [false, true]) {
    assert.ok(await panel.evaluate(async retryAll => {
      const reply = await chrome.runtime.sendMessage({ type: "atrium.api.processQueue", retryAll });
      return reply.ok && reply.processed === 0 && reply.remaining === 1 && reply.sent.length === 0;
    }, retryAll));
  }
}

async function paused(event, stage) {
  let timeout;
  try {
    return await Promise.race([event.promise, new Promise((_, reject) => {
      timeout = setTimeout(() => reject(new Error(`Missing ${stage} interception`)), 15_000);
    })]);
  } finally {
    clearTimeout(timeout);
  }
}

// Intercept on the worker target. Let Chromium transmit the original multipart
// Blob; only the response from the real server is withheld from the extension.
export async function cancelAndReplayVideo(browser, { serverUrl, projectId }, video) {
  const { cdp, panel, context, base } = browser;
  const url = `${serverUrl}/api/v1/projects/${projectId}/captures`;
  const init = `${url}/uploads`;
  const targets = (await cdp.send("Target.getTargets")).targetInfos.filter(
    target => target.type === "service_worker" && target.url === `${base}background.js`);
  assert.equal(targets.length, 1);
  const preparing = Promise.withResolvers();
  const committed = Promise.withResolvers();
  const keys = [];
  const observe = ({ method, params }) => {
    const request = params.request;
    if (request?.method !== "POST") return;
    if (method === "Network.requestWillBeSent" && request.url === url) {
      keys.push(Object.entries(request.headers).find(([name]) => name.toLowerCase() === "idempotency-key")?.[1]);
    }
    if (method !== "Fetch.requestPaused") return;
    if (request.url === init) preparing.resolve(params.requestId);
    if (request.url === url) committed.resolve({ id: params.requestId, status: params.responseStatusCode });
  };
  let first;
  let cancelled;
  const { send, detach } = await attachTarget(cdp, targets[0].targetId, observe);
  try {
    await send("Network.enable");
    await send("Fetch.enable", { patterns: [
      { urlPattern: init, requestStage: "Request" },
      { urlPattern: url, requestStage: "Response" },
    ] });
    await panel.click("#record-submit");
    const requestId = await paused(preparing, "upload limits");
    await checkControls(panel, "preparing", /^Preparing upload/);
    await send("Fetch.continueRequest", { requestId });
    const response = await paused(committed, "committed video");
    assert.ok(response.status >= 200 && response.status < 300, `Upload returned HTTP ${response.status}`);
    const { body, base64Encoded } = await send("Fetch.getResponseBody", { requestId: response.id });
    first = JSON.parse(base64Encoded ? Buffer.from(body, "base64").toString("utf8") : body);
    assert.equal(first.capture.kind, "video");
    const media = first.capture.media;
    for (const field of ["width", "height", "duration_ms", "size_bytes", "mime"]) {
      assert.equal(media[field], video.metadata[field], `Unexpected video ${field}`);
    }
    assert.equal(media.fps, null);
    assert.equal(media.frame_count, null);
    assert.ok(first.capture.id && first.round.id && keys.length === 1 && keys[0]);
    await checkControls(panel, "sending", /^Sending to Atrium/);
    await panel.click("#record-upload-cancel");
    cancelled = await checkStopped(panel, video, keys[0]);
    await send("Fetch.disable");
    await panel.reload();
    assert.deepEqual(await checkStopped(panel, video, keys[0]), cancelled);
    await checkHeldQueue(panel);
    assert.equal(keys.length, 1);
  } finally {
    await detach();
  }

  // Cover boot traffic before a fresh Network session can be attached.
  const posts = [];
  const watch = request => {
    if (request.method() === "POST" && [init, url].includes(request.url())) posts.push(request.url());
  };
  context.on("request", watch);
  try {
    const targetId = await restartWorker(browser, targets[0].targetId);
    assert.deepEqual(await checkStopped(panel, video, keys[0]), cancelled);
    await checkHeldQueue(panel);
    assert.deepEqual(await checkStopped(panel, video, keys[0]), cancelled);
    assert.deepEqual(posts, [], "Cancelled video must not start any upload after restart");
    const replay = await attachTarget(cdp, targetId, observe);
    try {
      await replay.send("Network.enable");
      await replayVideo(panel, video, keys, first);
      assert.deepEqual(posts, [init, url]);
    } finally {
      await replay.detach();
    }
  } finally {
    context.off("request", watch);
  }
}

async function replayVideo(panel, video, keys, first) {
  assert.equal(keys.length, 1);
  await panel.click("#record-upload-retry");
  await panel.waitFor(async id => {
    const data = await chrome.storage.local.get("atrium.receipts.v1");
    return data["atrium.receipts.v1"].receipts.some(item => item.draft_id === id);
  }, video.id);
  assert.ok(keys.length === 2 && keys[0] === keys[1], "Expected exactly one same-key replay");
  assert.ok(await panel.evaluate(async ({ id, capture, round }) => {
    const data = await chrome.storage.local.get(["atrium.receipts.v1", "atrium.queue.v1"]);
    const receipts = data["atrium.receipts.v1"].receipts.filter(item => item.draft_id === id);
    return receipts.length === 1 && receipts[0].capture_id === capture && receipts[0].round_id === round &&
      data["atrium.queue.v1"].items.length === 0;
  }, { id: video.id, capture: first.capture.id, round: first.round.id }));
  console.log("Video: cancelled after commit, retained WebM through MV3 restart, manually replayed original capture and round.");
}
