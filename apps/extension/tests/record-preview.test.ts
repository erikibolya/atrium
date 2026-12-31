import { resolveObjectURL } from "node:buffer";
import assert from "node:assert/strict";
import test from "node:test";
import { IndexedDbRecordingMediaStore, type RecordingDraft } from "../src/lib/recording-drafts.ts";
import { bindRecordingPreview } from "../src/sidepanel/record-preview.ts";
import { FakeEvent, FakeVideo } from "./fake-dom.ts";
import { BASE_TIME, IDS, validViewport } from "./helpers.ts";

const draft: RecordingDraft = {
  schema_version: 1, draft_id: IDS.capture, kind: "video", source: "extension",
  created_at: BASE_TIME, updated_at: BASE_TIME, project_id: null, task_id: null,
  page_title: "Test", url: "https://example.test/", viewport: validViewport(),
  media: { mime: "video/webm", size_bytes: 3, width: 1280, height: 720, duration_ms: 1000, fps: 30, frame_count: 30 },
  annotations: [], summary: "", upload_state: "local",
};
const tick = () => new Promise<void>(resolve => setImmediate(resolve));
const inline = { ...draft, media_data_url: "data:video/webm;base64,YWJj" };

test("wait for playable data, reject changed dimensions and revoke the local URL", () => {
  const video = new FakeVideo("video");
  const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
  video.readyState = 1;
  preview.select(inline);
  const url = video.src;
  video.dispatchEvent(new FakeEvent("loadedmetadata"));
  assert.equal(preview.ready(), false);
  assert.equal(preview.hasMedia, false);
  assert.equal(video.hidden, true);
  video.readyState = 2;
  video.dispatchEvent(new FakeEvent("loadeddata"));
  assert.equal(preview.ready(), true);
  assert.equal(preview.hasMedia, true);
  video.videoHeight = 719;
  video.dispatchEvent(new FakeEvent("resize"));
  assert.equal(preview.state, "mismatch");
  assert.equal(video.hidden, true);
  assert.equal(preview.hasMedia, false);
  assert.equal(resolveObjectURL(url), undefined);
  preview.close();
});

test("invalid first dimensions never reveal pixels or enable upload", () => {
  for (const width of [0, -1, 1280.1, NaN, 640]) {
    const video = new FakeVideo("video");
    const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
    preview.select(inline);
    video.videoWidth = width;
    video.dispatchEvent(new FakeEvent("loadeddata"));
    assert.equal(preview.state, "mismatch");
    assert.equal(preview.hasMedia, false);
    assert.equal(video.hidden, true);
    assert.equal(video.src, "");
    preview.close();
  }
});

test("same ID with different dimensions or source cannot reuse a previous result", () => {
  const video = new FakeVideo("video");
  const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
  preview.select(inline);
  const url = video.src;
  video.dispatchEvent(new FakeEvent("loadeddata"));
  preview.select({ ...inline, media: { ...draft.media, width: 640 } });
  assert.equal(resolveObjectURL(url), undefined);
  assert.equal(preview.hasMedia, false);
  const next = video.src;
  video.videoWidth = 640;
  video.src = "blob:unrelated";
  video.dispatchEvent(new FakeEvent("loadeddata"));
  assert.equal(preview.hasMedia, false);
  assert.equal(video.hidden, true);
  assert.equal(resolveObjectURL(next), undefined);
  preview.close();
});

test("timeout releases decoder but leaves valid local bytes available for upload", ctx => {
  ctx.mock.timers.enable({ apis: ["setTimeout"] });
  const video = new FakeVideo("video");
  const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
  preview.select(inline);
  const url = video.src;
  ctx.mock.timers.tick(15_000);
  assert.equal(preview.state, "failed");
  assert.equal(preview.hasMedia, true);
  assert.equal(resolveObjectURL(url), undefined);
  video.dispatchEvent(new FakeEvent("loadeddata"));
  assert.equal(video.hidden, true);
  preview.close();
});

test("late media reads cannot replace a newer draft, recreate a closed preview or leak URLs", async ctx => {
  const pending: Array<(blob: Blob) => void> = [];
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "revision", async () => null);
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "get", () => new Promise<Blob>(resolve => pending.push(resolve)));
  const urls = ctx.mock.method(URL, "createObjectURL");
  const video = new FakeVideo("video");
  const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
  preview.select(draft);
  preview.select(null);
  preview.select(draft);
  pending[1]!(new Blob(["new"], { type: "video/webm" }));
  await tick();
  const url = video.src;
  assert.equal(await resolveObjectURL(url)?.text(), "new");
  pending[0]!(new Blob(["old"], { type: "video/webm" }));
  await tick();
  assert.equal(video.src, url);
  preview.select({ ...draft, draft_id: IDS.task });
  assert.equal(resolveObjectURL(url), undefined);
  preview.close();
  pending[2]!(new Blob(["end"], { type: "video/webm" }));
  await tick();
  assert.equal(urls.mock.callCount(), 1);
  assert.equal(video.src, "");
  assert.equal(video.hidden, true);
});

test("a legacy unbound IndexedDB replacement of the same size invalidates the previous preview", async ctx => {
  let bytes = "abc";
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "revision", async () => bytes);
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "get", async () => new Blob([bytes], { type: "video/webm" }));
  const video = new FakeVideo("video");
  const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
  preview.select(draft);
  await tick();
  video.dispatchEvent(new FakeEvent("loadeddata"));
  const url = video.src;
  assert.equal(preview.ready(), true);
  bytes = "xyz";
  preview.select(draft);
  await tick();
  assert.equal(resolveObjectURL(url), undefined);
  assert.equal(video.hidden, true);
  assert.equal(preview.hasMedia, false);
  assert.equal(await resolveObjectURL(video.src)?.text(), "xyz");
  preview.close();
});

test("a saved revision blocks a different or missing blob before rendering, including on reopen", async ctx => {
  let revision: string | null = IDS.round;
  const pinned = { ...draft, media_revision: IDS.round };
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "revision", async () => revision);
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "get", async () =>
    new Blob([revision === IDS.round ? "abc" : "xyz"], { type: "video/webm" }));
  const urls = ctx.mock.method(URL, "createObjectURL");
  const video = new FakeVideo("video");
  const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
  preview.select(pinned);
  await tick();
  video.dispatchEvent(new FakeEvent("loadeddata"));
  const url = video.src;
  assert.equal(await preview.verifyUpload(pinned), true);
  revision = IDS.task;
  assert.equal(await preview.verifyUpload(pinned), false);
  await tick();
  assert.equal(resolveObjectURL(url), undefined);
  for (revision of [IDS.task, null]) {
    preview.select(null);
    preview.select(pinned);
    await tick();
    assert.equal(preview.state, "mismatch");
    assert.equal(video.src, "");
    assert.equal(video.hidden, true);
    assert.equal(preview.hasMedia, false);
  }
  assert.equal(urls.mock.callCount(), 1);
  preview.close();
});

test("a known duration inconsistent with inline video metadata blocks upload before and after ready", async () => {
  for (const late of [false, true]) {
    const video = new FakeVideo("video");
    const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
    const imported = { ...inline, media: { ...inline.media, duration_ms: 10_000 } };
    preview.select(imported);
    const url = video.src;
    if (late) {
      video.dispatchEvent(new FakeEvent("loadeddata"));
      assert.equal(preview.canUpload(imported), true);
    }
    video.duration = 2;
    video.dispatchEvent(new FakeEvent(late ? "durationchange" : "loadeddata"));
    assert.equal(preview.state, "mismatch");
    assert.equal(await preview.verifyUpload(imported), false);
    assert.equal(resolveObjectURL(url), undefined);
    preview.close();
  }
});

test("reject non-video bytes, handle storage failure and recover from a rejected play promise", async ctx => {
  const video = new FakeVideo("video");
  const preview = bindRecordingPreview(video as unknown as HTMLVideoElement, () => {});
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "get", async () => { throw new Error("storage"); });
  preview.select(draft);
  await tick();
  assert.equal(preview.state, "failed");
  preview.select({ ...draft, media_data_url: "data:text/html;base64,YWJj" });
  await tick();
  assert.equal(preview.state, "failed");
  assert.equal(video.src, "");
  preview.select({ ...draft, media_data_url: "data:video/webm;base64,YWJj" });
  await tick();
  video.dispatchEvent(new FakeEvent("loadeddata"));
  ctx.mock.method(video, "play", async () => { throw new Error("blocked"); }, { times: 1 });
  await preview.toggle();
  assert.equal(preview.state, "blocked");
  assert.equal(preview.playing(), false);
  await preview.toggle();
  assert.equal(preview.playing(), true);
  preview.close();
});
