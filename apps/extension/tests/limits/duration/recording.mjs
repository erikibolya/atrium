// Opt-in: node apps/extension/tests/limits/duration/recording.mjs (~2 minutes).
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { withBrowser } from "../../browser/chromium.mjs";
import { mediaDigest } from "../../browser/capture.mjs";

execFileSync(process.execPath, ["scripts/build.mjs"], {
  cwd: resolve(import.meta.dirname, "../../.."), stdio: "inherit",
});

const cap = 120_000;
const sessionKey = "atrium.recording.session.v1";
const stateKey = "atrium.recording.state.v1";
const draftsKey = "atrium.recordings.v1";
const local = (panel, key) => panel.evaluate(async key => (await chrome.storage.local.get(key))[key], key);

async function resources(panel) {
  return panel.evaluate(async key => {
    const session = (await chrome.storage.session.get(key))[key];
    const permissions = await chrome.permissions.getAll();
    return {
      session: session?.recording_id ?? null,
      bytes: session?.bytes_received ?? 0,
      trace: session?.attach_trace ?? false,
      captures: (await chrome.tabCapture.getCapturedTabs()).map(({ tabId, status }) => ({ tabId, status })),
      documents: (await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length,
      permissions: permissions.permissions.sort(),
      origins: permissions.origins.sort(),
    };
  }, sessionKey);
}

async function preview(panel, id, media) {
  await panel.waitFor(id => {
    const v = document.querySelector("#record-video");
    return document.querySelector("#record-detail").dataset.draftId === id &&
      v.src.startsWith(`blob:${location.origin}/`) && v.readyState >= 2 &&
      v.videoWidth > 0 && v.videoHeight > 0 && v.getBoundingClientRect().width > 0;
  }, id);
  assert.equal(await panel.text("#timeline-timecode"), "00:00.000");
  assert.equal(await panel.evaluate(() => Number(document.querySelector("#timeline-scrub").max)), media.duration_ms);
  assert.deepEqual(await panel.evaluate(() => {
    const video = document.querySelector("#record-video");
    return [video.videoWidth, video.videoHeight];
  }), [media.width, media.height]);
}

await withBrowser(async ({ panel, page, context }) => {
  console.log("Chromium", context.browser().version());
  const baseline = await resources(panel);
  assert.equal(baseline.session, null);
  assert.deepEqual(baseline.captures, []);
  assert.equal(baseline.documents, 0);
  assert.ok(!baseline.permissions.includes("offscreen"));
  // Replace the noisy specimen with a tiny low-entropy animation at 4 Hz.
  await page.evaluate(() => {
    const canvas = document.querySelector("canvas");
    canvas.width = 160;
    canvas.height = 64;
    const ctx = canvas.getContext("2d");
    let frame = 0;
    const timer = setInterval(() => {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.fillRect(frame++ % 128, 16, 32, 32);
      if (frame >= 540) clearInterval(timer);
    }, 250);
  });
  await panel.click("#record-start");
  assert.ok((await panel.text("#record-target")).includes(`${new URL(page.url()).origin} without audio`));
  const start = performance.now();
  await panel.click("#record-confirm");
  await panel.waitFor(() => !document.querySelector("#record-stop").disabled ||
    document.querySelector("#record-status").dataset.tone === "error");
  const active = await local(panel, stateKey);
  assert.equal(active.state, "recording", await panel.text("#record-status"));
  assert.equal(active.max_duration_ms, cap);
  const id = active.recording_id;
  let bytes = 0;
  for (const at of [5_000, 60_000, cap - 2_000]) {
    await delay(start + at - performance.now());
    const live = await resources(panel);
    const state = await local(panel, stateKey);
    console.log("Live ms / bytes / warnings", Math.round(performance.now() - start), live.bytes, state.warnings);
    assert.equal(await panel.text("#record-state-badge"), "Recording", await panel.text("#record-status"));
    assert.equal(live.session, id);
    assert.deepEqual(live.captures, [{ tabId: active.tab_id, status: "active" }]);
    assert.equal(live.documents, 1);
    assert.deepEqual(live.permissions, [...baseline.permissions, "offscreen"].sort());
    assert.deepEqual(live.origins, baseline.origins);
    assert.equal(live.trace, false);
    assert.equal(state.debugger_active, false);
    assert.ok(live.bytes > bytes && live.bytes < 8 * 1024 * 1024);
    bytes = live.bytes;
  }

  // Never send Stop. Allow the final chunk and cleanup to complete after the cap.
  try {
    await panel.waitFor(() => ["Ready", "Error"].includes(document.querySelector("#record-state-badge").textContent));
  } finally {
    console.log("Automatic stop check", Math.round(performance.now() - start), await panel.text("#record-status"),
      await local(panel, stateKey), await resources(panel));
  }
  const ready = await local(panel, stateKey);
  // The recorder requests stop 100 ms before the cap so normal timer jitter
  // can be accounted for without shortening the reported elapsed time.
  assert.ok(performance.now() - start >= cap - 101);
  assert.equal(await panel.text("#record-state-badge"), "Ready");
  assert.equal(ready.state, "ready");
  assert.equal(ready.error, null);
  assert.equal(ready.debugger_active, false);
  assert.deepEqual(ready.trace_entries, { actions: 0, console: 0, network: 0 });
  assert.equal(ready.draft_id, id);
  assert.ok(Number.isInteger(ready.elapsed_ms) && ready.elapsed_ms >= cap - 101 && ready.elapsed_ms <= cap);
  assert.ok(ready.warnings.some(w => w.startsWith("duration_warning:")));
  assert.ok(ready.warnings.some(w => w.startsWith("cap_reached:Duration")));
  assert.match(await panel.text("#record-status"), /Recording stopped at the time limit/);
  assert.doesNotMatch(await panel.text("#record-status"), /cap_reached|duration_warning|stop soon/);
  // Chromium retains the terminal status until the captured tab closes.
  const released = { ...baseline, captures: [{ tabId: active.tab_id, status: "stopped" }] };
  await panel.waitFor(async key => !(await chrome.storage.session.get(key))[key] &&
    (await chrome.tabCapture.getCapturedTabs()).some(tab => tab.status === "stopped") &&
    !(await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length &&
    !(await chrome.permissions.contains({ permissions: ["offscreen"] })), sessionKey);
  assert.deepEqual(await resources(panel), released);
  const drafts = await local(panel, draftsKey);
  assert.equal(drafts.active_id, id);
  assert.deepEqual(drafts.traces, []);
  assert.equal(drafts.recordings.length, 1);
  const [draft] = drafts.recordings;
  assert.equal(draft.draft_id, id);
  assert.equal(draft.upload_state, "local");
  assert.ok(!draft.trace && !draft.media_data_url && !draft.media_omitted);
  assert.equal(draft.media.mime, "video/webm");
  assert.equal(draft.capture_elapsed_ms, ready.elapsed_ms);
  assert.equal(draft.timeline_estimated, undefined);
  assert.ok(Number.isInteger(draft.media.duration_ms) && draft.media.duration_ms > 117000 &&
    draft.media.duration_ms <= cap);
  assert.equal(ready.warnings.includes("recording_timeline_estimated"), false);
  assert.equal(ready.warnings.includes(`recording_timeline_difference:${draft.media.duration_ms}`),
    Math.abs(draft.media.duration_ms - ready.elapsed_ms) >= 1000);
  assert.equal("fps" in draft.media, false);
  assert.equal("frame_count" in draft.media, false);
  assert.ok(draft.media.size_bytes >= bytes && draft.media.size_bytes < 8 * 1024 * 1024);
  const digest = () => mediaDigest(panel, "atrium-capture-media", "recordings", id);
  const saved = await digest();
  assert.equal(saved.size, draft.media.size_bytes);
  console.log("Local WebM", draft.media, saved.sha256);
  await preview(panel, id, draft.media);
  await panel.reload();
  await preview(panel, id, draft.media);
  assert.deepEqual(await resources(panel), released);
  assert.deepEqual(await local(panel, draftsKey), drafts);
  assert.deepEqual(await digest(), saved);
  await panel.click("#timeline-play");
  await panel.waitFor(() => document.querySelector("#record-video").currentTime > 0.5);
  await panel.click("#timeline-play");
  await panel.evaluate(() => {
    const scrub = document.querySelector("#timeline-scrub");
    scrub.value = "117000";
    scrub.dispatchEvent(new Event("input"));
  });
  await panel.waitFor(() => {
    const v = document.querySelector("#record-video");
    return !v.seeking && v.currentTime >= 117 && v.readyState >= 2;
  });
  await panel.click("#timeline-play");
  await panel.waitFor(() => document.querySelector("#record-video").ended);
  const end = await panel.evaluate(() => document.querySelector("#record-video").currentTime);
  console.log("Reloaded WebM ended at", end, "s; timeline", await panel.text("#timeline-timecode"));
  // WebM timestamps reflect delivered frames, not the recorder's wall clock.
  assert.ok(end * 1000 <= cap && Math.abs(end * 1000 - draft.media.duration_ms) < 1000);
});
