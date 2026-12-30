// Opt-in: python3 -Bu .tools/next-check.py e2e node apps/extension/tests/limits/panels/recording.mjs
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { mediaDigest } from "../../browser/capture.mjs";
import { withBrowser } from "../../browser/chromium.mjs";
import { connectPanel } from "../../browser/panel.mjs";

execFileSync(process.execPath, ["scripts/build.mjs"], {
  cwd: resolve(import.meta.dirname, "../../.."), stdio: "inherit",
});

const sessionKey = "atrium.recording.session.v1";
const local = (panel, key) => panel.evaluate(async key => (await chrome.storage.local.get(key))[key], key);
const drafts = panel => local(panel, "atrium.recordings.v1");
const session = panel => panel.evaluate(async key => (await chrome.storage.session.get(key))[key], sessionKey);
const digest = (panel, id) => mediaDigest(panel, "atrium-capture-media", "recordings", id);

async function secondPanel({ cdp, context, page, base }) {
  const url = `${base}sidepanel.html`;
  const targets = async type => (await cdp.send("Target.getTargets", { filter: [{ type }] })).targetInfos;
  const [original] = (await targets("page")).filter(info => info.url === url);
  const prior = new Set((await targets("tab")).map(info => info.targetId));
  const [other] = await Promise.all([
    context.waitForEvent("page", p => p !== page),
    cdp.send("Target.createTarget", { url: page.url(), newWindow: true }),
  ]);
  await other.bringToFront();
  await other.waitForFunction(() => document.hasFocus() && document.title === "Sample checkout");
  const next = (await targets("tab")).filter(info => !prior.has(info.targetId) && info.url === page.url());
  assert.equal(next.length, 1);
  await cdp.send("Extensions.triggerAction", { id: new URL(base).hostname, targetId: next[0].targetId });
  // Both panels have the same URL. Exclude the existing target from discovery.
  const peer = await connectPanel({
    on: cdp.on.bind(cdp), off: cdp.off.bind(cdp),
    async send(method, params) {
      const result = await cdp.send(method, params);
      if (method === "Target.getTargets") {
        result.targetInfos = result.targetInfos.filter(info => info.targetId !== original.targetId);
      }
      return result;
    },
  }, url);
  await peer.waitFor(() => document.querySelector("#tab-context")?.textContent.includes("Sample checkout"));
  return peer;
}

async function start(panel) {
  await panel.click("#record-start");
  await panel.click("#record-confirm");
  await panel.waitFor(() => !document.querySelector("#record-stop").disabled ||
    document.querySelector("#record-status").dataset.tone === "error");
  assert.equal(await panel.text("#record-state-badge"), "Recording", await panel.text("#record-status"));
  const id = (await session(panel)).recording_id;
  assert.ok(id);
  return id;
}

async function progress(page, panel, id) {
  const before = (await session(panel)).bytes_received;
  await page.evaluate(async () => {
    const ctx = document.querySelector("canvas").getContext("2d");
    for (let frame = 0; frame < 24; frame++) {
      ctx.fillStyle = `hsl(${frame * 15} 80% 50%)`;
      ctx.fillRect(0, 0, ctx.canvas.width, ctx.canvas.height);
      await new Promise(resolve => setTimeout(resolve, 80));
    }
  });
  await panel.waitFor(async ({ key, id, before }) => {
    const current = (await chrome.storage.session.get(key))[key];
    return current?.recording_id === id && current.bytes_received > before;
  }, { key: sessionKey, id, before });
}

async function stop(panel, id) {
  await panel.click("#record-stop");
  await panel.waitFor(() => ["Ready", "Error"].includes(document.querySelector("#record-state-badge").textContent));
  assert.equal(await panel.text("#record-state-badge"), "Ready", await panel.text("#record-status"));
  await panel.waitFor(async key => !(await chrome.storage.session.get(key))[key] &&
    !(await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length &&
    !(await chrome.permissions.contains({ permissions: ["offscreen"] })), sessionKey);
  const store = await drafts(panel);
  assert.equal(store.active_id, id);
  assert.equal((await local(panel, "atrium.recording.state.v1")).draft_id, id);
  return store;
}

async function replay(panel, id) {
  await panel.waitFor(id => {
    const video = document.querySelector("#record-video");
    return document.querySelector("#record-detail").dataset.draftId === id &&
      video.readyState >= 2 && video.videoWidth > 0 && video.getBoundingClientRect().width > 0 &&
      video.src.startsWith(`blob:${location.origin}/`) && video.paused && video.currentTime === 0;
  }, id);
  await panel.click("#timeline-play");
  await panel.waitFor(() => document.querySelector("#record-video").currentTime > 0.3);
}

await withBrowser(async browser => {
  const { page, context, panel } = browser;
  console.log("Chromium", context.browser().version());
  const old = await start(panel);
  await progress(page, panel, old);
  const saved = await stop(panel, old);
  assert.equal(saved.recordings.length, 1);
  const original = await digest(panel, old);
  assert.ok(original.size > 0);
  assert.equal(original.size, saved.recordings[0].media.size_bytes);
  const peer = await secondPanel(browser);
  const windows = panel => panel.evaluate(async () => (await chrome.windows.getCurrent()).id);
  const owner = await windows(panel);
  assert.notEqual(await windows(peer), owner);
  await peer.waitFor(() => !document.querySelector("#clear-drafts").disabled);
  await replay(peer, old);
  console.log("Two side panels; first WebM replayed", original);

  await page.bringToFront();
  const id = await start(panel);
  assert.notEqual(id, old);
  await peer.waitFor(() => document.querySelector("#record-state-badge").textContent === "Recording" &&
    !document.querySelector("#record-stop").disabled && !document.querySelector("#record-cancel").disabled);
  for (const view of [panel, peer]) {
    assert.ok(await view.evaluate(() => document.querySelector("#clear-drafts").disabled));
  }
  await progress(page, peer, id);
  for (const [message, code] of [
    [{ type: "atrium.recording.stop", recordingId: old }, "recording_changed"],
    [{ type: "atrium.recording.cancel", recordingId: old }, "recording_changed"],
    [{ type: "atrium.draft.clearAll" }, "already_recording"],
  ]) {
    const response = await peer.evaluate(message => chrome.runtime.sendMessage(message), message);
    assert.equal(response.ok, false);
    assert.equal(response.error.code, code);
    assert.equal((await session(peer)).recording_id, id);
    assert.equal((await local(peer, "atrium.recording.state.v1")).state, "recording");
    assert.deepEqual(await drafts(peer), saved);
    assert.deepEqual(await digest(peer, old), original);
    console.log(message.type, code, "active ID and saved WebM unchanged");
  }

  await peer.evaluate(windowId => chrome.sidePanel.close({ windowId }), owner);
  await peer.waitFor(async () => (await chrome.runtime.getContexts({ contextTypes: ["SIDE_PANEL"] })).length === 1);
  await progress(page, peer, id);
  const result = await stop(peer, id);
  assert.equal(result.recordings.length, 2);
  assert.deepEqual(result.recordings.find(item => item.draft_id === old), saved.recordings[0]);
  const latest = result.recordings.find(item => item.draft_id === id);
  assert.equal(latest.media.mime, "video/webm");
  await peer.reload();
  await replay(peer, id);
  assert.deepEqual(await drafts(peer), result);
  assert.deepEqual(await digest(peer, old), original);
  const media = await digest(peer, id);
  assert.equal(media.size, latest.media.size_bytes);
  assert.notEqual(media.sha256, original.sha256);
  console.log("Owner closed, capture continued, peer UI Stop, cleanup, reload and replay verified", media);
});
