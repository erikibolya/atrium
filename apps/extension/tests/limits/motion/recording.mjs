// Manual Linux stress test. See README.md for isolation and measurement scope.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { withBrowser } from "../../browser/chromium.mjs";
import { mediaDigest } from "../../browser/capture.mjs";
import { decode, observe, report } from "./diagnostics.mjs";

execFileSync(process.execPath, ["scripts/build.mjs"], {
  cwd: resolve(import.meta.dirname, "../../.."), stdio: "inherit",
});

// Follow only this runner's descendants, including children of non-main threads.
function sample() {
  const tree = new Set([process.pid]);
  let rssKiB = 0;
  for (const pid of tree) {
    const root = `/proc/${pid}`;
    try {
      const status = readFileSync(`${root}/status`, "utf8");
      rssKiB += Number(status.match(/^VmRSS:\s+(\d+) kB/m)?.[1] ?? 0);
      for (const tid of readdirSync(`${root}/task`)) {
        try {
          const children = readFileSync(`${root}/task/${tid}/children`, "utf8");
          for (const child of children.match(/\d+/g) ?? []) tree.add(Number(child));
        } catch (error) {
          if (!["ENOENT", "ESRCH"].includes(error.code)) throw error;
        }
      }
    } catch (error) {
      if (!["ENOENT", "ESRCH"].includes(error.code)) throw error;
    }
  }
  assert.ok(tree.size >= 3 && rssKiB > 0);
  return { rssKiB, processes: tree.size };
}

const sessionKey = "atrium.recording.session.v1";
const stateKey = "atrium.recording.state.v1";
const draftsKey = "atrium.recordings.v1";
const local = (panel, key) => panel.evaluate(async key => (await chrome.storage.local.get(key))[key], key);
const resources = panel => panel.evaluate(async key => ({
  session: Boolean((await chrome.storage.session.get(key))[key]),
  captures: (await chrome.tabCapture.getCapturedTabs()).map(tab => tab.status),
  documents: (await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length,
  offscreen: await chrome.permissions.contains({ permissions: ["offscreen"] }),
}), sessionKey);

async function record(browser, mark) {
  const { page, panel, context } = browser;
  console.log("Chromium", context.browser().version());
  const initial = { session: false, captures: [], documents: 0, offscreen: false };
  assert.deepEqual(await resources(panel), initial);
  await page.evaluate(() => {
    const canvas = document.querySelector("canvas");
    document.body.replaceChildren(canvas);
    canvas.style.cssText = "position:fixed;inset:0;width:100vw;height:100vh";
    canvas.width = 320;
    canvas.height = 180;
    const ctx = canvas.getContext("2d");
    const image = ctx.createImageData(canvas.width, canvas.height);
    const pixels = new Uint32Array(image.data.buffer);
    let seed = 1559;
    window.framesDrawn = 0;
    window.drawTimes = [];
    const start = performance.now();
    window.motion = setInterval(() => {
      for (let i = 0; i < pixels.length; i++) {
        seed = Math.imul(seed, 1664525) + 1013904223;
        pixels[i] = 0xff000000 | (seed >>> 8);
      }
      ctx.putImageData(image, 0, 0);
      ctx.fillStyle = performance.now() - start < 60_000 ? "black" : "white";
      ctx.fillRect(120, 70, 80, 40);
      window.framesDrawn++;
      // 12-bit draw number, with a gap for the original centre marker.
      for (let bit = 0; bit < 12; bit++) {
        ctx.fillStyle = window.framesDrawn & (1 << bit) ? "white" : "black";
        ctx.fillRect(160 + (bit < 6 ? bit - 7 : bit - 5) * 16, 78, 16, 24);
      }
      window.drawTimes.push(Date.now());
    }, 50);
  });
  await panel.click("#record-start");
  assert.ok((await panel.text("#record-target")).includes(`${new URL(page.url()).origin} without audio`));
  mark("record");
  const start = performance.now();
  const elapsed = () => Math.round(performance.now() - start);
  await panel.click("#record-confirm");
  await panel.waitFor(() => !document.querySelector("#record-stop").disabled ||
    document.querySelector("#record-status").dataset.tone === "error");
  const active = await local(panel, stateKey);
  assert.equal(active.state, "recording", await panel.text("#record-status"));
  assert.equal(active.max_duration_ms, 120_000);
  const id = active.recording_id;
  const events = [];
  await delay(1500 - elapsed());
  await observe(browser, events).catch(error => console.warn("Recorder observation unavailable", error.message));
  let bytes = 0;
  let frames = 0;
  for (const at of [5000, 20000, 40000, 60000, 80000, 100000, 118000]) {
    await delay(at - elapsed());
    const live = await panel.evaluate(async key => {
      const session = (await chrome.storage.session.get(key))[key];
      return { id: session?.recording_id, bytes: session?.bytes_received };
    }, sessionKey);
    const drawn = await page.evaluate(() => window.framesDrawn);
    console.log("Live", { ms: elapsed(), bytes: live.bytes, drawn, ...sample() });
    assert.equal(await panel.text("#record-state-badge"), "Recording", await panel.text("#record-status"));
    assert.equal(live.id, id);
    assert.deepEqual(await resources(panel), { session: true, captures: ["active"], documents: 1, offscreen: true });
    assert.ok(live.bytes > bytes && drawn > frames);
    bytes = live.bytes;
    frames = drawn;
  }
  mark("finish");
  try {
    await panel.waitFor(() => ["Ready", "Error"].includes(document.querySelector("#record-state-badge").textContent));
  } finally {
    console.log("Automatic stop", elapsed(), await panel.text("#record-status"), await resources(panel));
  }
  const ready = await local(panel, stateKey);
  assert.equal(ready.state, "ready");
  assert.equal(ready.error, null);
  assert.equal(ready.draft_id, id);
  assert.ok(elapsed() >= 119899 && ready.elapsed_ms >= 119899 && ready.elapsed_ms <= 120000);
  assert.ok(ready.warnings.some(w => w.startsWith("cap_reached:Duration")));
  assert.match(await panel.text("#record-status"), /Recording stopped at the time limit/);
  assert.doesNotMatch(await panel.text("#record-status"), /cap_reached|duration_warning/);
  const source = await page.evaluate(() => {
    clearInterval(window.motion);
    return { times: window.drawTimes, viewport: [innerWidth, innerHeight] };
  });
  report(events, source, active.started_at, ready.elapsed_ms);
  await panel.waitFor(async key => !(await chrome.storage.session.get(key))[key] &&
    !(await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length &&
    !(await chrome.permissions.contains({ permissions: ["offscreen"] })), sessionKey);
  const released = { ...initial, captures: ["stopped"] };
  assert.deepEqual(await resources(panel), released);
  const drafts = await local(panel, draftsKey);
  assert.equal(drafts.active_id, id);
  assert.equal(drafts.recordings.length, 1);
  const [draft] = drafts.recordings;
  assert.equal(draft.draft_id, id);
  assert.equal(draft.upload_state, "local");
  assert.ok(!draft.media_data_url && !draft.media_omitted);
  const media = draft.media;
  assert.equal(media.mime, "video/webm");
  assert.equal(draft.capture_elapsed_ms, ready.elapsed_ms);
  assert.equal(draft.timeline_estimated, undefined);
  assert.ok(Number.isInteger(media.duration_ms) && media.duration_ms > 117000 && media.duration_ms <= 120000);
  assert.equal(ready.warnings.includes("recording_timeline_estimated"), false);
  assert.equal(ready.warnings.includes(`recording_timeline_difference:${media.duration_ms}`),
    Math.abs(media.duration_ms - ready.elapsed_ms) >= 1000);
  const kbps = Math.round(media.size_bytes * 8 / media.duration_ms);
  console.log("WebM", { ...media, elapsed_ms: ready.elapsed_ms, frame_gap: draft.frame_gap, kbps, drawn: source.times.length });
  assert.ok(media.size_bytes >= bytes && kbps >= 1000, "Expected sustained motion above 1 Mbit/s");
  mark("digest");
  const digest = () => mediaDigest(panel, "atrium-capture-media", "recordings", id);
  const saved = await digest();
  assert.equal(saved.size, media.size_bytes);
  assert.match(saved.sha256, /^[0-9a-f]{64}$/);
  console.log("SHA-256", saved.sha256);
  mark("offline");
  await context.setOffline(true);
  await panel.send("Network.enable");
  await panel.send("Network.emulateNetworkConditions", {
    offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0,
  });
  await panel.reload();
  await panel.waitFor(id => {
    const video = document.querySelector("#record-video");
    return document.querySelector("#record-detail").dataset.draftId === id &&
      video.src.startsWith(`blob:${location.origin}/`) && video.readyState >= 2 &&
      video.getBoundingClientRect().width > 0;
  }, id);
  assert.equal(await panel.evaluate(() => navigator.onLine), false);
  assert.equal(await panel.evaluate(() => Number(document.querySelector("#timeline-scrub").max)), media.duration_ms);
  assert.deepEqual(await local(panel, draftsKey), drafts);
  assert.deepEqual(await digest(), saved);
  assert.deepEqual(await resources(panel), released);
  mark("playback");
  try {
    await play(panel, media);
    await reviewGap(panel, draft.frame_gap);
    assert.deepEqual(await local(panel, draftsKey), drafts);
  } finally {
    mark("diagnostics");
    await decode(browser, saved, source, draft);
  }
}

async function reviewGap(panel, gap) {
  assert.equal(await panel.evaluate(() => document.getElementById("record-frame-gap").checkVisibility()), !!gap);
  if (!gap) return;
  const time = ms => new Date(ms).toISOString().slice(14, 23);
  const interval = `${time(gap.start_ms)}–${time(gap.end_ms)}`;
  assert.ok((await panel.text("#record-frame-interval")).includes(interval));
  assert.ok(await panel.evaluate(() => {
    const b = document.getElementById("record-review-gap");
    const rect = b.getBoundingClientRect();
    return b.checkVisibility() && !b.disabled && b.getAttribute("aria-describedby") === "record-frame-interval" &&
      rect.width > 0 && rect.left >= 0 && rect.right <= innerWidth;
  }));
  await panel.click("#record-review-gap");
  await panel.waitFor(start => {
    const v = document.querySelector("#record-video");
    return v.paused && !v.seeking && v.readyState >= 2 && Math.round(v.currentTime * 1000) === start;
  }, gap.start_ms);
  assert.equal(await panel.text("#timeline-timecode"), time(gap.start_ms));
  console.log("Frame interval displayed and reached offline", interval);
}

async function play(panel, media) {
  const center = () => panel.evaluate(() => {
    const v = document.querySelector("#record-video");
    const ctx = document.createElement("canvas").getContext("2d");
    ctx.drawImage(v, v.videoWidth / 2, v.videoHeight / 2, 1, 1, 0, 0, 1, 1);
    return ctx.getImageData(0, 0, 1, 1).data[0];
  });
  await panel.click("#timeline-play");
  await panel.waitFor(() => document.querySelector("#record-video").currentTime > 0.5);
  await panel.click("#timeline-play");
  assert.ok(await center() < 40, "Expected dark start marker");
  const playback = () => panel.evaluate(() => {
    const v = document.querySelector("#record-video");
    const ranges = r => Array.from({ length: r.length }, (_, i) => [r.start(i), String(r.end(i))]);
    return {
      time: v.currentTime, duration: String(v.duration), paused: v.paused, seeking: v.seeking,
      ready: v.readyState, error: v.error?.code, buffered: ranges(v.buffered), seekable: ranges(v.seekable),
      timeline: document.querySelector("#timeline-scrub").value,
    };
  });
  console.log("Before seek", await playback());
  const seek = performance.now();
  await panel.evaluate(() => {
    const scrub = document.querySelector("#timeline-scrub");
    scrub.value = "117000";
    scrub.dispatchEvent(new Event("input"));
  });
  console.log("Requested 117 s", await playback());
  try {
    await panel.waitFor(() => {
      const v = document.querySelector("#record-video");
      return !v.seeking && v.currentTime >= 117 && v.readyState >= 2;
    });
  } finally {
    console.log("After seek", await playback());
  }
  assert.ok(await center() > 215, "Expected bright end marker");
  console.log("Seek ms", Math.round(performance.now() - seek));
  await panel.click("#timeline-play");
  await panel.waitFor(() => document.querySelector("#record-video").ended);
  const end = await panel.evaluate(() => document.querySelector("#record-video").currentTime);
  console.log("Ended s", end, "timeline", await panel.text("#timeline-timecode"));
  assert.ok(end * 1000 <= 120000 && Math.abs(end * 1000 - media.duration_ms) < 1000);
}

await withBrowser(async browser => {
  let phase = "baseline";
  const peaks = {};
  const tick = () => {
    const { rssKiB } = sample();
    peaks[phase] = Math.max(peaks[phase] ?? 0, rssKiB);
  };
  tick();
  const timer = setInterval(tick, 500);
  try {
    await record(browser, name => { phase = name; tick(); });
  } finally {
    clearInterval(timer);
    console.log("Tree peak KiB by phase", peaks);
  }
});
