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
  media: { mime: "video/webm", size_bytes: 3, width: 640, height: 480, duration_ms: 1000, fps: 30, frame_count: 30 },
  annotations: [], summary: "", upload_state: "local",
};
const tick = () => new Promise<void>(resolve => setImmediate(resolve));

test("late media reads cannot replace a newer draft, recreate a closed preview or leak URLs", async ctx => {
  const pending: Array<(blob: Blob) => void> = [];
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
  video.dispatchEvent(new FakeEvent("loadedmetadata"));
  ctx.mock.method(video, "play", async () => { throw new Error("blocked"); }, { times: 1 });
  await preview.toggle();
  assert.equal(preview.state, "blocked");
  assert.equal(preview.playing(), false);
  await preview.toggle();
  assert.equal(preview.playing(), true);
  preview.close();
});
