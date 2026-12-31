import assert from "node:assert/strict";

const screenNote = "Align the payment button";
const videoNote = "Review this transition";

export async function mediaDigest(panel, db, store, key) {
  return panel.evaluate(async ({ db, store, key }) => {
    const read = request => new Promise((ok, fail) => {
      request.onsuccess = () => ok(request.result);
      request.onerror = () => fail(request.error);
    });
    const connection = await read(indexedDB.open(db));
    try {
      const value = await read(connection.transaction(store).objectStore(store).get(key));
      if (!value) return null;
      const file = value instanceof Blob ? value : new Blob(value);
      const bytes = await file.arrayBuffer();
      const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
      return { size: file.size, sha256: hash.toHex() };
    } finally {
      connection.close();
    }
  }, { db, store, key });
}

export async function assertMediaRemoved(panel, screenshot, video) {
  assert.equal(await mediaDigest(panel, "atrium-screenshot-media", "png", screenshot.sha256), null);
  assert.equal(await mediaDigest(panel, "atrium-capture-media", "recordings", video.id), null);
}

export async function screenshot({ page, panel, base }, note = screenNote) {
  await panel.click("#capture-button");
  await panel.waitFor(() => !document.getElementById("draft-card").hidden);
  // The editor removes the single-use grant from the URL as soon as it boots.
  const overlay = url => url.href.split("#")[0] === `${base}overlay.html`;
  const frame = page.frame({ url: overlay }) ??
    await page.waitForEvent("framenavigated", frame => overlay(new URL(frame.url())));
  await frame.waitForFunction(() => document.querySelector("#overlay-canvas")?.width > 500);
  const bounds = await frame.locator("#overlay-canvas").boundingBox();
  assert.ok(bounds && bounds.height > 400);
  await page.mouse.move(bounds.x + bounds.width * 0.3, bounds.y + bounds.height * 0.3);
  await page.mouse.down();
  await page.mouse.move(bounds.x + bounds.width * 0.6, bounds.y + bounds.height * 0.65, { steps: 6 });
  await page.mouse.up();
  await panel.waitFor(() => document.querySelector("#annotation-list textarea"));
  await Promise.all([
    page.waitForEvent("framedetached", item => item === frame),
    frame.locator("#overlay-close").click(),
  ]);
  await panel.fill("#annotation-list textarea", note);
  await panel.waitFor(async text => {
    const key = "atrium.drafts.v1";
    return (await chrome.storage.local.get(key))[key].drafts[0].annotations[0].note === text;
  }, note);
  const draft = await panel.evaluate(async () => (await chrome.storage.local.get("atrium.drafts.v1"))["atrium.drafts.v1"].drafts[0]);
  assert.equal(draft.annotations.length, 1);
  assert.equal(draft.annotations[0].type, "rectangle");
  assert.ok(draft.annotations[0].width > 0.2 && draft.annotations[0].height > 0.2);
  assert.ok(draft.media.size_bytes > 256 * 1024);
  assert.equal("image_data_url" in draft, false);
  assert.match(draft.image_sha256, /^[0-9a-f]{64}$/);
  const media = await mediaDigest(panel, "atrium-screenshot-media", "png", draft.image_sha256);
  assert.deepEqual(media, { sha256: draft.image_sha256, size: draft.media.size_bytes });
  await panel.reload();
  await panel.waitFor(note => document.querySelector("#annotation-list textarea")?.value === note, note);
  console.log("Screenshot: PNG in IndexedDB, overlay rectangle, note and panel reload verified.");
  return { ...media, id: draft.draft_id, note };
}

async function start(panel, trace) {
  await panel.click(trace ? "#trace-start" : "#record-start");
  await panel.waitFor(() => !document.getElementById("record-confirmation").hidden);
  const prompt = await panel.text("#record-target");
  assert.match(prompt, /http:\/\/127\.0\.0\.1:\d+/);
  assert.equal(prompt.includes("debugger"), trace);
  assert.equal(prompt.includes("sensitive data"), trace);
  assert.equal(prompt.includes("without audio"), !trace);
  await panel.click("#record-confirm");
  await panel.waitFor(() => !document.getElementById("record-stop").disabled ||
    document.getElementById("record-status").dataset.tone === "error");
  assert.equal(await panel.text("#record-state-badge"), "Recording", await panel.text("#record-status"));
  assert.equal(await panel.evaluate(() => !document.getElementById("record-debugger-banner").hidden), trace);
}

async function stop(panel) {
  await panel.click("#record-stop");
  await panel.waitFor(() => ["Ready", "Error"].includes(document.getElementById("record-state-badge").textContent));
  assert.equal(await panel.text("#record-state-badge"), "Ready", await panel.text("#record-status"));
  assert.ok(await panel.evaluate(() => document.getElementById("record-debugger-banner").hidden));
  await panel.waitFor(async () => {
    const result = await chrome.permissions.getAll();
    const documents = await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] });
    return !result.permissions.includes("offscreen") && !documents.length;
  });
}

async function video({ panel, page }) {
  await panel.click("#record-start");
  await panel.click("#record-back");
  assert.equal(await panel.text("#record-state-badge"), "Idle");
  assert.equal(await panel.evaluate(() => chrome.permissions.contains({ permissions: ["offscreen"] })), false);
  await start(panel, false);
  // Keep the specimen moving even on Chromium builds that suppress duplicate frames.
  await page.evaluate(() => new Promise(resolve => {
    const ctx = document.querySelector("canvas").getContext("2d");
    const start = performance.now();
    function move(now) {
      ctx.fillStyle = `hsl(${Math.floor((now - start) / 10)} 60% 50%)`;
      ctx.fillRect(0, 0, ctx.canvas.width * 0.75, ctx.canvas.height * 0.5);
      if (now - start < 2400) requestAnimationFrame(move);
      else resolve();
    }
    requestAnimationFrame(move);
  }));
  await panel.waitFor(async () => {
    const key = "atrium.recording.session.v1";
    return (await chrome.storage.session.get(key))[key]?.bytes_received > 0;
  });
  await stop(panel);
  await panel.waitFor(() => document.getElementById("record-video").readyState >= 2);
  await panel.click("#timeline-play");
  await panel.waitFor(() => document.getElementById("record-video").currentTime > 0.3);
  await panel.click("#timeline-play");
  assert.ok(await panel.evaluate(() => {
    const v = document.getElementById("record-video");
    return v.paused && v.videoWidth > 0 && v.videoWidth <= 1920 && v.videoHeight > 0 &&
      v.videoHeight <= 1080 && v.src.startsWith("blob:chrome-extension://");
  }));
  await panel.click("#timeline-add-marker");
  await panel.fill("#record-annotation-list textarea", videoNote);
  await panel.waitFor(async text => {
    const key = "atrium.recordings.v1";
    return (await chrome.storage.local.get(key))[key].recordings[0].annotations[0]?.note === text;
  }, videoNote);
  const draft = await panel.evaluate(async () =>
    (await chrome.storage.local.get("atrium.recordings.v1"))["atrium.recordings.v1"].recordings[0]);
  assert.equal(draft.media.mime, "video/webm");
  assert.match(draft.media_revision, /^[a-f\d]{8}-[a-f\d]{4}-7[a-f\d]{3}-[89ab][a-f\d]{3}-[a-f\d]{12}$/);
  assert.equal(draft.timeline_estimated, undefined);
  const status = await panel.evaluate(async () =>
    (await chrome.storage.local.get("atrium.recording.state.v1"))["atrium.recording.state.v1"]);
  assert.equal(status.draft_id, draft.draft_id);
  assert.equal(status.elapsed_ms, draft.capture_elapsed_ms);
  assert.equal(status.warnings.includes("recording_timeline_estimated"), false);
  assert.equal(await panel.evaluate(() => Number(document.querySelector("#timeline-scrub").max)),
    draft.media.duration_ms);
  assert.deepEqual(await panel.evaluate(() => {
    const video = document.getElementById("record-video");
    return [video.videoWidth, video.videoHeight];
  }), [draft.media.width, draft.media.height]);
  assert.equal("fps" in draft.media, false);
  assert.equal("frame_count" in draft.media, false);
  assert.ok(!draft.media_data_url && !draft.media_omitted && !draft.trace);
  assert.equal(await panel.evaluate(() => document.getElementById("record-trace-preview").hidden), true);
  assert.ok(draft.annotations[0].time.at_ms >= 300 && draft.annotations[0].time.at_ms < draft.media.duration_ms);
  const media = await mediaDigest(panel, "atrium-capture-media", "recordings", draft.draft_id);
  assert.equal(media.size, draft.media.size_bytes);
  await panel.click("#record-frames-toggle");
  await panel.waitFor(() => document.querySelectorAll("#record-frames button").length === 5);
  const middle = "#record-frames button:nth-child(3)";
  // The decoded WebM may be shorter than the canvas animation. Validate
  // the actual five seek positions, including a sub-second midpoint.
  const labels = await panel.evaluate(() =>
    Array.from(document.querySelectorAll("#record-frames button"), button => button.textContent));
  const positions = labels.map(label => {
    assert.match(label, /^00:[0-5]\d\.\d{3}$/);
    return Math.round(Number(label.slice(3)) * 1000);
  });
  assert.equal(positions.length, 5);
  assert.ok(positions.every((ms, i) => ms > (positions[i - 1] ?? 0) && ms < draft.media.duration_ms));
  for (const index of [1, 2, 3]) {
    assert.ok(Math.abs(positions[index] * 2 - positions[index - 1] - positions[index + 1]) <= 2,
      `Uneven filmstrip positions: ${positions.join(", ")} ms for ${draft.media.duration_ms} ms`);
  }
  await panel.click(middle);
  await panel.waitFor(value => {
    const video = document.getElementById("record-video");
    return !video.seeking && video.paused && Math.abs(video.currentTime - value) < 0.001;
  }, positions[2] / 1000);
  await panel.reload();
  await panel.waitFor(note => document.querySelector("#record-annotation-list textarea")?.value === note &&
    document.getElementById("record-video").readyState >= 2, videoNote);
  console.log("Video: offscreen WebM, playback, timed note, local frames and reload verified.");
  return { ...media, id: draft.draft_id, note: videoNote, metadata: draft.media };
}

export function assertScrubbed(text) {
  for (const secret of ["TEST_TracePassword", "TEST_QueryToken", "TEST_HeaderSecret", "TEST_BodyPassword",
    "TEST_Cookie", "TEST_TypedSecret", "atr_pat_"]) {
    assert.ok(!text.includes(secret), "Unredacted credential in persisted data");
  }
}

async function trace({ panel, page }) {
  // Playwright is also attached, so TargetInfo.attached alone cannot tell
  // whether this extension still owns a debugger session.
  const ownsDebugger = () => panel.evaluate(async () => {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    try {
      const { frameTree } = await chrome.debugger.sendCommand({ tabId: tab.id }, "Page.getFrameTree");
      return frameTree.frame.url === tab.url;
    } catch (error) {
      if (!/not attached/i.test(error.message)) throw error;
      return false;
    }
  });
  assert.equal(await ownsDebugger(), false);
  await start(panel, true);
  assert.equal(await ownsDebugger(), true);
  await page.evaluate(() => {
    for (let index = 0; index < 10; index++) console.info(`trace row ${index} <b>text</b>`);
  });
  await page.getByLabel("Test password").pressSequentially("TEST_TypedSecret");
  await page.locator("#submit").click();
  await page.getByText("Recorded interaction").waitFor();
  await stop(panel);
  await panel.waitFor(() => !document.getElementById("record-trace-preview").hidden);
  const draft = await panel.evaluate(async () =>
    (await chrome.storage.local.get("atrium.recordings.v1"))["atrium.recordings.v1"].traces[0]);
  assert.ok(draft.trace.console.length > 0 && draft.trace.actions.length > 0);
  assert.ok(draft.trace.network.some(n => n.url.endsWith("/confirm")));
  assertScrubbed(JSON.stringify(draft));
  const count = draft.trace.console.length + draft.trace.actions.length + draft.trace.network.length;
  const contents = [];
  for (let offset = 0; offset < count; offset += 8) {
    assert.equal(await panel.text("#record-trace-page"), `Entries ${offset + 1}–${Math.min(count, offset + 8)} of ${count}`);
    const text = await panel.text("#record-trace-lines");
    assertScrubbed(text);
    contents.push(...text.split("\n"));
    assert.ok(await panel.evaluate(() => {
      const el = document.getElementById("record-trace-lines");
      return !el.children.length && el.scrollWidth <= el.clientWidth && document.documentElement.scrollWidth <= innerWidth;
    }));
    if (offset + 8 < count) await panel.click("#record-trace-next");
  }
  assert.equal(contents.length, count);
  assert.ok(contents.some(line => line.includes("trace row 9 <b>text</b>")));
  assert.ok(contents.some(line => line.includes("/confirm")));
  assert.ok(await panel.evaluate(() => document.getElementById("record-trace-next").disabled));
  await panel.click("#record-trace-prev");
  assert.ok(await panel.evaluate(() => !document.getElementById("record-trace-next").disabled));
  assert.deepEqual(await panel.evaluate(async () =>
    (await chrome.storage.local.get("atrium.recordings.v1"))["atrium.recordings.v1"].traces[0]), draft);
  assert.equal(await ownsDebugger(), false);
  console.log("Trace: network, actions, console, paged local review and secret filtering verified.");
  return { id: draft.draft_id };
}

export async function capture(browser) {
  const { panel } = browser;
  assert.deepEqual(await panel.evaluate(async () => (await chrome.permissions.getAll()).origins), []);
  const result = { screenshot: await screenshot(browser), video: await video(browser), trace: await trace(browser) };
  assert.deepEqual(await panel.evaluate(async () => (await chrome.permissions.getAll()).origins), []);
  assert.ok(await panel.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  return result;
}
