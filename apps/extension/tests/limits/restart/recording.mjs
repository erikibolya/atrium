import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";
import "../../../scripts/build.mjs";
import { withBrowser } from "../../browser/chromium.mjs";
import { mediaDigest } from "../../browser/capture.mjs";
import { attachTarget } from "../../browser/panel.mjs";

// Listen before stopping: recorder progress can wake MV3 before stopWorker resolves.
async function restart({ context, page, base }) {
  const session = await context.newCDPSession(page);
  const ready = Promise.withResolvers();
  const restarted = Promise.withResolvers();
  let active, stopped = false;
  session.on("ServiceWorker.workerVersionUpdated", ({ versions }) => {
    for (const v of versions) {
      if (v.scriptURL !== `${base}background.js` || v.status !== "activated") continue;
      console.log("MV3", v.versionId, v.runningStatus);
      if (!active && v.runningStatus === "running") ready.resolve(active = v);
      if (active?.versionId !== v.versionId) continue;
      if (v.runningStatus === "stopped") stopped = true;
      if (stopped && v.runningStatus === "running") restarted.resolve(v.targetId);
    }
  });
  const timeout = setTimeout(() => {
    ready.reject(new Error("No running worker"));
    if (active) restarted.reject(new Error("No worker restart"));
  }, 10000);
  try {
    await session.send("ServiceWorker.enable");
    const { versionId } = await ready.promise;
    const [target] = await Promise.all([restarted.promise, session.send("ServiceWorker.stopWorker", { versionId })]);
    assert.ok(target);
    return target;
  } finally {
    clearTimeout(timeout);
    await session.detach();
  }
}

async function record(browser) {
  const { panel } = browser;
  assert.equal(await panel.text("#connection-summary"), "Not connected");
  await panel.click("#record-start");
  await panel.click("#record-confirm");
  await panel.waitFor(() => !document.querySelector("#record-stop").disabled);
  await panel.waitFor(async () =>
    (await chrome.storage.session.get("atrium.recording.session.v1"))["atrium.recording.session.v1"]?.bytes_received > 0);
  const before = await panel.evaluate(async () =>
    (await chrome.storage.session.get("atrium.recording.session.v1"))["atrium.recording.session.v1"]);
  const target = await restart(browser);
  await panel.waitFor(async ({ recording_id, bytes_received }) => {
    const state = (await chrome.storage.local.get("atrium.recording.state.v1"))["atrium.recording.state.v1"];
    const live = (await chrome.storage.session.get("atrium.recording.session.v1"))["atrium.recording.session.v1"];
    return state.state === "recording" && state.recording_id === recording_id &&
      state.warnings.includes("service_worker_recovered") && live?.recording_id === recording_id &&
      live.bytes_received > bytes_received;
  }, before);
  assert.equal(await panel.text("#record-state-badge"), "Recording");
  assert.ok(await panel.evaluate(() => window.originalPanel && !document.querySelector("#record-stop").disabled));
  console.log("Recovered", before.recording_id, "without panel reload");
  return { target, id: before.recording_id };
}

async function closeLast({ cdp, panel }, target) {
  const worker = await attachTarget(cdp, target, () => {});
  async function inspect(close = false) {
    const read = async close => {
      if (close) await chrome.sidePanel.close({ windowId: (await chrome.windows.getLastFocused()).id });
      const contexts = await chrome.runtime.getContexts({});
      const live = (await chrome.storage.session.get("atrium.recording.session.v1"))["atrium.recording.session.v1"];
      const state = (await chrome.storage.local.get("atrium.recording.state.v1"))["atrium.recording.state.v1"];
      return {
        panels: contexts.filter(c => c.contextType === "SIDE_PANEL").length,
        offscreen: contexts.some(c => c.contextType === "OFFSCREEN_DOCUMENT"),
        permission: await chrome.permissions.contains({ permissions: ["offscreen"] }),
        capture: (await chrome.tabCapture.getCapturedTabs()).map(t => t.status),
        state: state.state, session: live?.recording_id ?? null, bytes: live?.bytes_received ?? 0,
      };
    };
    const { result, exceptionDetails } = await worker.send("Runtime.evaluate", {
      expression: `(${read})(${close})`, awaitPromise: true, returnByValue: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception.description);
    return result.value;
  }
  try {
    const before = await inspect();
    console.log("Before close", before);
    assert.equal(before.panels, 1);
    assert.deepEqual(before.capture, ["active"]);
    await inspect(true);
    const end = Date.now() + 5000;
    let after, closed;
    do {
      await delay(100);
      after = await inspect();
      if (!after.panels) closed ??= after;
      if (after.state === "idle" && !after.panels && !after.offscreen && !after.permission && !after.session &&
          !after.capture.includes("active")) break;
    } while (Date.now() < end);
    console.log("First observation without panel", closed, "Final", after);
    assert.equal(after.panels, 0);
    assert.equal(after.capture.includes("active"), false, "Tab still recording after last panel closed");
    assert.equal(after.state, "idle");
    assert.equal(after.session, null);
    assert.equal(after.offscreen || after.permission, false);
  } finally {
    await worker.detach();
  }
}

await withBrowser(async browser => {
  const { panel, page } = browser;
  await panel.evaluate(() => { window.originalPanel = true; });
  await page.evaluate(() => {
    const ctx = document.querySelector("canvas").getContext("2d");
    setInterval(() => {
      ctx.fillStyle = `hsl(${performance.now() / 10} 60% 50%)`;
      ctx.fillRect(0, 0, 400, 200);
    }, 60);
  });
  const first = await record(browser);
  await panel.click("#record-stop");
  await panel.waitFor(() => document.querySelector("#record-state-badge").textContent === "Ready" &&
    document.querySelector("#record-video").readyState >= 2);
  await panel.waitFor(async () => !(await chrome.permissions.contains({ permissions: ["offscreen"] })) &&
    !(await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length &&
    !(await chrome.storage.session.get("atrium.recording.session.v1"))["atrium.recording.session.v1"]);
  const draft = await panel.evaluate(async () =>
    (await chrome.storage.local.get("atrium.recordings.v1"))["atrium.recordings.v1"].recordings[0]);
  assert.equal(draft.draft_id, first.id);
  assert.equal(draft.media.mime, "video/webm");
  const media = await mediaDigest(panel, "atrium-capture-media", "recordings", first.id);
  assert.ok(media.size > 0 && media.size === draft.media.size_bytes);
  console.log("Stop: Ready, decoded WebM, persisted bytes", media.size, "session and offscreen released");
  const second = await record(browser);
  assert.notEqual(first.id, second.id);
  await closeLast(browser, second.target);
});
