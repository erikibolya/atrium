// Opt-in: node apps/extension/tests/limits/chromium/storage.mjs (Node 24,
// built annotations, Playwright Chromium, FFmpeg with libvpx and ffprobe).
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, mkdtempSync, rmSync, statfsSync, unlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { build } from "esbuild";
import { chromium } from "playwright";
import { connectPanel } from "../../browser/panel.mjs";
import { BASE_TIME, IDS, validViewport } from "../../helpers.ts";
import { generate, limit, timing, verify } from "../transfer/webm.mjs";

const root = resolve(import.meta.dirname, "../../..");
const dist = join(root, "dist");
execFileSync(process.execPath, ["scripts/build.mjs"], { cwd: root, stdio: "inherit" });

// Expose the original source exports to Playwright in the panel's JS realm.
// The installed extension, manifest, IndexedDB and chrome.storage remain unchanged.
const bundle = await build({
  stdin: { resolveDir: root, contents: `
    export * from "./src/lib/recording-drafts.ts";
    export { mediaDigest } from "./src/lib/media-digest.ts";
  ` },
  bundle: true, write: false, platform: "browser", format: "iife", globalName: "storageTest",
});
const draft = {
  schema_version: 1, draft_id: IDS.draft, created_at: BASE_TIME, updated_at: BASE_TIME,
  source: "extension", kind: "video", project_id: null, task_id: null, url: "",
  page_title: "Synthetic VP8", viewport: validViewport({ width: timing.width, height: timing.height }),
  summary: "", upload_state: "local", annotations: [],
  media: { mime: "video/webm", size_bytes: limit, ...timing },
};

// Never use an existing profile. A constrained runner may provide a larger
// private scratch volume through RUNNER_TEMP or TMPDIR.
const scratch = mkdtempSync(join(process.env.RUNNER_TEMP || tmpdir(), "atrium-idb-"));
const source = join(scratch, "fixture.webm");
const profile = join(scratch, "profile");
let extensionId;
async function openPanel(run) {
  const context = await chromium.launchPersistentContext(profile, {
    channel: "chromium", headless: true, offline: true,
    args: [`--disable-extensions-except=${dist}`, `--load-extension=${dist}`],
  });
  context.setDefaultTimeout(15_000);
  const deadline = setTimeout(() => void context.close({ reason: "storage test deadline" }), 120_000);
  try {
    if (!extensionId) {
      const worker = context.serviceWorkers()[0] ?? await context.waitForEvent("serviceworker");
      extensionId = new URL(worker.url()).hostname;
      assert.equal(worker.url(), `chrome-extension://${extensionId}/background.js`);
      console.log(`Chromium ${context.browser().version()}`);
    }
    const page = context.pages()[0];
    await page.goto(`chrome-extension://${extensionId}/sidepanel.html#storage-probe`);
    assert.deepEqual(await page.evaluate(() => {
      const manifest = chrome.runtime.getManifest();
      return [chrome.runtime.id, manifest.manifest_version, manifest.permissions.includes("unlimitedStorage")];
    }), [extensionId, 3, false]);
    await page.evaluate(`(() => {${bundle.outputFiles[0].text}
      globalThis.storageTest = storageTest;
    })()`);
    await run(page);
  } finally {
    clearTimeout(deadline);
    await context.close();
  }
}

async function capacity(page, label) {
  const estimate = await page.evaluate(() => navigator.storage.estimate());
  console.log(label, JSON.stringify(estimate));
  assert.ok(Number.isFinite(estimate.quota) && estimate.quota > 0);
  return estimate;
}

async function write(page) {
  await capacity(page, "before");
  await page.evaluate(() => {
    const input = document.createElement("input");
    input.type = "file";
    input.id = "synthetic-source";
    document.body.append(input);
  });
  // Pass only a local path through CDP. Never serialize the video via Playwright.
  await page.locator("#synthetic-source").setInputFiles(source);
  const result = await page.evaluate(async draft => {
    const api = globalThis.storageTest;
    const store = new api.IndexedDbRecordingMediaStore();
    const file = document.querySelector("#synthetic-source").files[0];
    const blob = file.slice(0, file.size, draft.media.mime);
    if (blob.size !== api.MAX_VIDEO_BYTES) throw new Error("unexpected input size");
    const id = draft.draft_id;
    await store.put(id, blob);
    const revision = await store.revision(id);
    await api.saveRecordingItem({ ...draft, media_revision: revision });
    // The byte cap belongs to draft validation, not the low-level IDB adapter.
    const tooBig = new Blob([blob, "x"], { type: blob.type });
    try {
      await api.saveRecordingItem({ ...draft, media: { ...draft.media, size_bytes: tooBig.size } });
      throw new Error("oversized draft accepted");
    } catch (error) {
      if (!error.issues?.some(i => i.path === "/media/size_bytes" && i.code === "out_of_range")) throw error;
    }
    return { revision, size: (await store.get(id))?.size, rejected: tooBig.size };
  }, draft);
  assert.equal(result.size, limit);
  assert.equal(result.rejected, limit + 1);
  assert.ok(result.revision);
  await capacity(page, "written");
  return result.revision;
}

async function preview(page) {
  await page.waitForFunction(() => document.querySelector("#record-video").readyState >= 2);
  const video = page.locator("#record-video");
  assert.ok(await video.isVisible());
  assert.deepEqual(await video.evaluate(v => [
    v.src.startsWith(`blob:${location.origin}/`), v.videoWidth, v.videoHeight, v.duration,
  ]), [true, timing.width, timing.height, timing.duration_ms / 1000]);
  const samples = [];
  for (const ms of [20, 920]) {
    await page.locator("#timeline-scrub").fill(String(ms));
    await page.waitForFunction(ms => {
      const v = document.querySelector("#record-video");
      return !v.seeking && v.paused && v.readyState >= 2 && Math.abs(v.currentTime * 1000 - ms) < 1;
    }, ms);
    const pixels = await video.evaluate(v => {
      const ctx = new OffscreenCanvas(16, 9).getContext("2d");
      ctx.drawImage(v, 0, 0, 16, 9);
      return Array.from(ctx.getImageData(0, 0, 16, 9).data);
    });
    assert.ok(pixels.some((red, i) => i % 4 === 0 && red > 180 && pixels[i + 1] < 80));
    assert.ok(pixels.some((blue, i) => i % 4 === 2 && blue > 180 && pixels[i - 2] < 80));
    samples.push(pixels);
  }
  assert.ok(samples[0].some((value, i) => Math.abs(samples[1][i] - value) > 40));
}

async function discard(page) {
  // Only a genuine side panel (no sender.tab) can dispatch recordingDelete.
  const cdp = await page.context().browser().newBrowserCDPSession();
  const { targetInfos } = await cdp.send("Target.getTargets", { filter: [{ type: "tab" }] });
  assert.equal(targetInfos.length, 1);
  await cdp.send("Extensions.triggerAction", { id: extensionId, targetId: targetInfos[0].targetId });
  const panel = await connectPanel(cdp, `chrome-extension://${extensionId}/sidepanel.html`);
  await panel.waitFor(id => innerWidth >= 280 && innerHeight >= 400 &&
    document.querySelector("#record-detail")?.dataset.draftId === id &&
    document.querySelector("#record-video").readyState >= 2, IDS.draft);
  await panel.click("#record-discard");
  await panel.waitFor(id => document.querySelector("#record-detail")?.dataset.draftId === id &&
    document.querySelector("#record-discard")?.classList.contains("is-armed"), IDS.draft);
  await panel.click("#record-discard.is-armed");
  await panel.waitFor(() => document.querySelector("#record-detail").hidden);
  await page.waitForFunction(async id => {
    const store = new globalThis.storageTest.IndexedDbRecordingMediaStore();
    return await store.revision(id) === null && await store.get(id) === null;
  }, IDS.draft);
}

try {
  const disk = statfsSync(scratch);
  assert.ok(disk.bavail * disk.bsize > 3 * limit, "insufficient sandbox scratch space");
  generate(source);
  verify(source);
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(source)) hash.update(chunk);
  const expected = `sha256:${hash.digest("hex")}`;
  let revision;
  await openPanel(async page => { revision = await write(page); });
  unlinkSync(source);

  await openPanel(async page => {
    await capacity(page, "reopened");
    const saved = await page.evaluate(async id => {
      const api = globalThis.storageTest;
      const store = new api.IndexedDbRecordingMediaStore();
      const metadata = await api.loadRecordingStore();
      const item = await api.loadRecordingItem(id);
      const blob = await api.recordingItemBlob(item, store);
      return {
        metadata, revision: await store.revision(id), size: blob.size,
        type: blob.type, digest: await api.mediaDigest(blob),
      };
    }, IDS.draft);
    assert.deepEqual(saved.metadata.recordings, [{ ...draft, media_revision: revision }]);
    assert.equal(saved.metadata.active_id, IDS.draft);
    assert.equal(saved.revision, revision);
    assert.equal(saved.size, limit);
    assert.equal(saved.type, draft.media.mime);
    assert.equal(saved.digest, expected);
    console.log("Reopened metadata, revision, Blob and SHA-256 verified:", expected);
    await preview(page);
    await discard(page);
  });

  await openPanel(async page => {
    assert.deepEqual(await page.evaluate(async id => {
      const api = globalThis.storageTest;
      const store = new api.IndexedDbRecordingMediaStore();
      const raw = (await chrome.storage.local.get(api.RECORDINGS_STORAGE_KEY))[api.RECORDINGS_STORAGE_KEY];
      return [raw.recordings, raw.active_id, await store.get(id), await store.revision(id)];
    }, IDS.draft), [[], null, null, null]);
    assert.equal(await page.locator("#record-video").getAttribute("src"), null);
    await capacity(page, "after discard and restart");
  });
  console.log("500 MiB stored; +1 metadata rejected; seeks, pixels and durable UI discard verified");
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
