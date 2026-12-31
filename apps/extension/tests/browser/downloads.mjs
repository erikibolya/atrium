import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import { assertScrubbed } from "./capture.mjs";

async function download({ cdp, panel, base }, folder, button, pattern) {
  const { promise, resolve, reject } = Promise.withResolvers();
  let guid;
  const begin = event => {
    if (event.url.startsWith(`blob:${base}`) && pattern.test(event.suggestedFilename)) guid = event.guid;
  };
  const changed = event => {
    if (!guid || event.guid !== guid) return;
    if (event.state === "completed" && event.receivedBytes > 0) resolve(guid);
    if (event.state === "canceled") reject(new Error("Download cancelled"));
  };
  cdp.on("Browser.downloadWillBegin", begin);
  cdp.on("Browser.downloadProgress", changed);
  const timer = setTimeout(() => reject(new Error(`Download did not finish: ${button}`)), 20_000);
  try {
    await Promise.all([promise, panel.click(button)]);
    assert.match(guid, /^[\da-f-]{36}$/);
    return join(folder, guid);
  } finally {
    cdp.off("Browser.downloadWillBegin", begin);
    cdp.off("Browser.downloadProgress", changed);
    clearTimeout(timer);
  }
}

function verifyInline(url, media) {
  const bytes = Buffer.from(url.split(",")[1], "base64");
  assert.equal(bytes.length, media.size);
  assert.equal(createHash("sha256").update(bytes).digest("hex"), media.sha256);
}

export async function exportDrafts(browser, { screenshot, video, trace }) {
  const folder = join(browser.home, "downloads");
  await mkdir(folder, { mode: 0o700 });
  await browser.cdp.send("Browser.setDownloadBehavior", {
    behavior: "allowAndName", downloadPath: folder, eventsEnabled: true,
  });
  const json = await download(browser, folder, "#export-bundle", /^atrium-capture-offline-\d{8}T\d{6}Z\.json$/);
  const text = await readFile(json, "utf8");
  assertScrubbed(text);
  assert.doesNotMatch(text, /media_revision/);
  const offline = JSON.parse(text);
  const { drafts, recordings, traces } = offline;
  assert.deepEqual([...drafts, ...recordings, ...traces].map(item => item.draft_id), [screenshot.id, video.id, trace.id]);
  assert.equal(drafts[0].annotations[0].note, screenshot.note);
  assert.equal(recordings[0].annotations[0].note, video.note);
  verifyInline(drafts[0].image_data_url, screenshot);
  if (video.size > 2 * 1024 * 1024) assert.equal(recordings[0].media_omitted, true);
  else verifyInline(recordings[0].media_data_url, video);
  const zip = await download(browser, folder, "#export-review", /^atrium-capture-review-\d{8}T\d{6}Z\.zip$/);
  // Use an independent reader. Check each CRC and match the original bytes
  // from the two IndexedDB stores without unpacking anything to disk.
  const result = execFileSync("python3", ["-ISB", "-c", `
import hashlib,json,sys,zipfile
with zipfile.ZipFile(sys.argv[1]) as archive:
    if archive.testzip() is not None or len(archive.infolist()) != 7:
        raise ValueError("Invalid archive")
    print(json.dumps({entry.filename: hashlib.sha256(archive.read(entry)).hexdigest()
      if entry.filename.startswith("media/") else archive.read(entry).decode("utf8")
      for entry in archive.infolist()}))`, zip], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  assertScrubbed(result);
  assert.doesNotMatch(result, /media_revision/);
  const files = JSON.parse(result);
  assert.deepEqual(Object.keys(files).sort(), [
    "AI-PROMPT.md", "annotations.json", "recordings.json", "review.md", "traces.json",
    `media/${screenshot.id}.png`, `media/${video.id}.webm`,
  ].sort());
  assert.equal(files[`media/${screenshot.id}.png`], screenshot.sha256);
  assert.equal(files[`media/${video.id}.webm`], video.sha256);
  for (const filename of ["AI-PROMPT.md", "review.md"]) {
    assert.ok(files[filename].includes(screenshot.note) && files[filename].includes(video.note));
  }
  assert.deepEqual(JSON.parse(files["traces.json"]).traces[0].trace, traces[0].trace);
  console.log("Downloads: offline JSON and review ZIP with original PNG, WebM and scrubbed trace verified.");
}
