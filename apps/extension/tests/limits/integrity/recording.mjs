// Opt-in: node apps/extension/tests/limits/integrity/recording.mjs (ffmpeg, private Xvfb).
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { on, once } from "node:events";
import { readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import test from "node:test";
import { buildOfflineBundle } from "../../../src/lib/offline.ts";
import { createVideoMarkerAnnotation } from "../../../src/overlay/timeline.ts";
import { BASE_TIME, IDS, VALID_PAT, VALID_SCOPES, validViewport } from "../../helpers.ts";
import { withBrowser } from "../../browser/chromium.mjs";
import { mediaDigest } from "../../browser/capture.mjs";

execFileSync(process.execPath, ["scripts/build.mjs"], {
  cwd: resolve(import.meta.dirname, "../../.."), stdio: "inherit",
});

const draftsKey = "atrium.recordings.v1";
const drafts = panel => panel.evaluate(async key => (await chrome.storage.local.get(key))[key], draftsKey);

// Give Send a valid local destination so the disconnected state cannot mask a
// broken media gate. The only origin is the private specimen; never click Send.
async function destination({ panel, page, context }) {
  console.log("Chromium", context.browser().version());
  await panel.evaluate(config => chrome.storage.local.set({ "atrium.config.v1": config }), {
    schema_version: 1, server_url: new URL(page.url()).origin, token: VALID_PAT,
    connected: true, connected_at: BASE_TIME, project_id: IDS.project,
    projects: [{ id: IDS.project, name: "Specimen", role: "member" }],
    profile: { account_id: IDS.user, display_name: "Operator", email: null,
      scopes: VALID_SCOPES, read_only: false },
  });
  await panel.reload();
}

async function settled(panel, id) {
  await panel.waitFor(id => {
    const state = document.querySelector("#record-media-status").dataset.state;
    return document.querySelector("#record-detail").dataset.draftId === id &&
      state && !["empty", "loading"].includes(state) && !document.querySelector("#record-discard").disabled;
  }, id);
  return panel.evaluate(() => {
    const status = document.querySelector("#record-media-status");
    const video = document.querySelector("#record-video");
    return {
      state: status.dataset.state, message: status.innerText, visible: status.getBoundingClientRect().height > 0,
      disabled: document.querySelector("#record-submit").disabled,
      preview: video.checkVisibility(), src: !!(video.src || video.currentSrc || video.srcObject),
    };
  });
}

async function playable(panel, draft) {
  const result = await settled(panel, draft.draft_id);
  assert.equal(result.state, "ready", result.message);
  assert.equal(result.disabled, false, "Send must be available for the matching recording");
  await panel.waitFor(() => {
    const video = document.querySelector("#record-video");
    return video.checkVisibility() && video.readyState >= 2 && video.src.startsWith(`blob:${location.origin}/`);
  });
  assert.deepEqual(await panel.evaluate(() => {
    const v = document.querySelector("#record-video");
    const scrub = document.querySelector("#timeline-scrub");
    return [v.videoWidth, v.videoHeight, scrub.checkVisibility(), Number(scrub.max)];
  }), [draft.media.width, draft.media.height, true, draft.media.duration_ms]);
}

async function importVideo({ panel, home }, bytes, draft_id, duration_ms, at) {
  const color = await panel.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--atrium-annotation-red").trim());
  const marker = createVideoMarkerAnnotation({ annotations: [] }, at, duration_ms, { color, note: "Check frame" });
  const draft = {
    schema_version: 1, draft_id, created_at: BASE_TIME, updated_at: BASE_TIME,
    source: "extension", kind: "video", project_id: null, task_id: null,
    url: "", page_title: "Synthetic motion", viewport: validViewport(), summary: "",
    upload_state: "local", annotations: [marker],
    media: { mime: "video/webm", size_bytes: bytes.length, width: 320, height: 180, duration_ms },
    media_data_url: `data:video/webm;base64,${bytes.toString("base64")}`,
  };
  const bundle = buildOfflineBundle([], { now: BASE_TIME, recordings: [draft] });
  const path = join(home, `${draft_id}.json`);
  await writeFile(path, JSON.stringify(bundle), { flag: "wx" });
  const { root } = await panel.send("DOM.getDocument");
  const { nodeId } = await panel.send("DOM.querySelector", { nodeId: root.nodeId, selector: "#import-file" });
  await panel.send("DOM.setFileInputFiles", { files: [path], nodeId });
  await panel.waitFor(id => document.querySelector("#record-detail").dataset.draftId === id ||
    document.querySelector("#settings-status").dataset.tone === "error", draft_id);
  const saved = await drafts(panel);
  assert.equal(saved?.active_id, draft_id, await panel.text("#settings-status"));
  const item = saved.recordings.find(r => r.draft_id === draft_id);
  assert.deepEqual(item.media, draft.media);
  assert.deepEqual(item.annotations, [marker]);
  assert.ok(item.media_data_url === draft.media_data_url);
  return saved;
}

test("finite WebM: matching timeline plays; longer declaration and out-of-media pin block Send", () =>
  withBrowser(async browser => {
    const { panel, home, env } = browser;
    await destination(browser);
    // A seekable output lets the WebM muxer finalize the duration.
    const file = join(home, "motion.webm");
    execFileSync("ffmpeg", ["-nostdin", "-v", "error", "-f", "lavfi", "-i",
      "testsrc2=size=320x180:rate=10:duration=2", "-an", "-c:v", "libvpx", file], { env });
    const bytes = await readFile(file);
    const good = await importVideo(browser, bytes, IDS.draft, 2000, 1000);
    await playable(panel, good.recordings[0]);
    assert.equal(await panel.evaluate(() => document.querySelector("#record-video").duration), 2);
    assert.equal(await panel.text("#timeline-timecode"), "00:00.000");
    await panel.click("#timeline-track .timeline-marker");
    await panel.waitFor(() => {
      const v = document.querySelector("#record-video");
      return !v.seeking && v.currentTime === 1 && document.querySelector("#timeline-timecode").innerText === "00:01.000";
    });
    await panel.click("#timeline-play");
    await panel.waitFor(() => document.querySelector("#record-video").ended);
    assert.equal(await panel.text("#timeline-timecode"), "00:02.000");
    await panel.reload();
    await playable(panel, good.recordings[0]);
    assert.deepEqual(await drafts(panel), good);
    console.log("Matching WebM: 2 s, seek, playback, reload and original draft verified.");

    const bad = await importVideo(browser, bytes, IDS.draft2, 10000, 8000);
    for (const [language, pattern] of [["en", /duration/i], ["cs", /délka/i]]) {
      await panel.evaluate(language => {
        const select = document.querySelector("#language-select");
        select.value = language;
        select.dispatchEvent(new Event("change"));
      }, language);
      const status = await settled(panel, IDS.draft2);
      console.log(language, status.message);
      assert.equal(status.state, "mismatch");
      assert.ok(status.disabled && status.visible);
      assert.match(status.message, pattern);
      assert.deepEqual(await drafts(panel), bad);
    }
  }));

async function revision(panel, id, replacement) {
  return panel.evaluate(async ({ id, replacement }) => {
    const read = request => new Promise((ok, fail) => {
      request.onsuccess = () => ok(request.result);
      request.onerror = () => fail(request.error);
    });
    const db = await read(indexedDB.open("atrium-capture-media"));
    try {
      const tx = db.transaction("recordings", replacement ? "readwrite" : "readonly");
      const store = tx.objectStore("recordings");
      const key = ["revision", id];
      if (!replacement) return await read(store.get(key));
      const parts = await read(store.get(id));
      store.put(parts.map(part => new Blob([part], { type: part.type })), id);
      store.put(replacement, key);
      await new Promise((ok, fail) => {
        tx.oncomplete = ok;
        tx.onabort = () => fail(tx.error);
      });
    } finally {
      db.close();
    }
  }, { id, replacement });
}

async function exportJson({ panel, cdp, home, base }) {
  await cdp.send("Browser.setDownloadBehavior", {
    behavior: "allowAndName", downloadPath: home, eventsEnabled: true,
  });
  const options = { signal: AbortSignal.timeout(20_000) };
  const progress = on(cdp, "Browser.downloadProgress", options);
  try {
    const [[file]] = await Promise.all([
      once(cdp, "Browser.downloadWillBegin", options), panel.click("#export-bundle"),
    ]);
    assert.ok(file.url.startsWith(`blob:${base}`));
    assert.match(file.suggestedFilename, /^atrium-capture-offline-.*\.json$/);
    assert.match(file.guid, /^[\da-f-]{36}$/);
    for await (const [event] of progress) {
      if (event.guid !== file.guid || event.state === "inProgress") continue;
      assert.equal(event.state, "completed");
      return JSON.parse(await readFile(join(home, file.guid), "utf8"));
    }
  } finally {
    await progress.return();
  }
}

test("finished capture: replaced revision cannot be previewed, exported or deleted with its old draft", () =>
  withBrowser(async browser => {
    const { panel, page } = browser;
    await destination(browser);
    await panel.click("#record-start");
    assert.ok((await panel.text("#record-target")).includes(`${new URL(page.url()).origin} without audio`));
    await panel.click("#record-confirm");
    await panel.waitFor(() => !document.querySelector("#record-stop").disabled);
    await page.evaluate(async () => {
      const ctx = document.querySelector("canvas").getContext("2d");
      for (let i = 0; i < 20; i++) {
        ctx.fillStyle = `hsl(${i * 17} 80% 50%)`;
        ctx.fillRect(0, 0, 620, 360);
        await new Promise(resolve => setTimeout(resolve, 100));
      }
    });
    await panel.click("#record-stop");
    await panel.waitFor(() => ["Ready", "Error"].includes(document.querySelector("#record-state-badge").textContent));
    assert.equal(await panel.text("#record-state-badge"), "Ready", await panel.text("#record-status"));
    const original = await drafts(panel);
    const [draft] = original.recordings;
    const id = draft.draft_id;
    await playable(panel, draft);
    const digest = () => mediaDigest(panel, "atrium-capture-media", "recordings", id);
    const saved = await digest();
    assert.ok(saved.size > 0 && saved.size < 2 * 1024 * 1024);
    assert.equal(saved.size, draft.media.size_bytes);
    const initial = await revision(panel, id);
    assert.match(initial, /^[\da-f]{8}-[\da-f]{4}-7[\da-f]{3}-[89ab][\da-f]{3}-[\da-f]{12}$/);
    assert.equal(draft.media_revision, initial);
    // The exact same bytes must fit the inline export before the swap.
    const [before] = (await exportJson(browser)).recordings;
    assert.equal(before.draft_id, id);
    const bytes = Buffer.from(before.media_data_url.split(",")[1], "base64");
    assert.equal(createHash("sha256").update(bytes).digest("hex"), saved.sha256);
    const foreign = IDS.draft2;
    assert.notEqual(foreign, initial);
    await revision(panel, id, foreign);
    assert.equal(await revision(panel, id), foreign);
    assert.deepEqual(await digest(), saved);
    // Observe the entire reload, including any transient decoded preview.
    await panel.send("Page.addScriptToEvaluateOnNewDocument", {
      source: `globalThis.previewLoaded = false;
        document.addEventListener("loadeddata", event => {
          if (event.target.id === "record-video") globalThis.previewLoaded = true;
        }, true);`,
    });
    await panel.reload();
    const status = await settled(panel, id);
    console.log("Replaced revision", status);
    assert.deepEqual(await drafts(panel), original);
    const bundle = await exportJson(browser);
    assert.equal(await panel.evaluate(() => globalThis.previewLoaded), false);
    await panel.click("#record-discard");
    await panel.click("#record-discard.is-armed");
    await panel.waitFor(() => document.querySelector("#record-detail").hidden);
    const retained = await revision(panel, id);
    console.log("JSON omitted:", bundle.recordings?.[0]?.media_omitted, "foreign revision retained:", retained === foreign);
    assert.ok(status.disabled && !status.preview && !status.src);
    assert.equal(bundle.recordings.length, 1);
    for (const item of [bundle.recordings[0], JSON.parse(bundle.files["recordings.json"]).recordings[0]]) {
      assert.equal(item.draft_id, id);
      assert.equal(item.media_omitted, true);
      assert.ok(!("media_data_url" in item));
    }
    assert.ok(!JSON.stringify(bundle).includes("data:video/"));
    assert.deepEqual((await drafts(panel)).recordings, []);
    assert.equal(retained, foreign);
    assert.deepEqual(await digest(), saved);
    console.log("JSON omitted media; discard retained the replacement revision and digest.");
  }));
