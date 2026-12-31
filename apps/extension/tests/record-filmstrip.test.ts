import assert from "node:assert/strict";
import test from "node:test";
import { bindFilmstrip } from "../src/sidepanel/record-filmstrip.ts";
import { FakeDocument, FakeEvent, FakeVideo } from "./fake-dom.ts";

const info = { mime: "video/webm" as const, size_bytes: 3, width: 1280, height: 720, duration_ms: 1000 };

function setup(legacy = false) {
  const doc = new FakeDocument();
  Object.assign(globalThis, { document: doc, window: globalThis });
  const player = new FakeVideo("video");
  player.src = "blob:local";
  const toggle = doc.createElement("button");
  const frames = doc.createElement("div");
  const strip = bindFilmstrip({
    player, toggle, frames, panel: doc.createElement("div"), status: doc.createElement("span"),
  } as unknown as Parameters<typeof bindFilmstrip>[0], () => {});
  strip.show(legacy ? { ...info, fps: 25, frame_count: 25 } : info, "en");
  toggle.click();
  const decoder = doc.allElements.find(el => el instanceof FakeVideo) as FakeVideo;
  decoder.dispatchEvent(new FakeEvent("loadeddata"));
  return { doc, decoder, player, frames, strip };
}

test("sample by elapsed time without frame count; drop thumbnails when the source changes", () => {
  const { decoder, frames, player, strip } = setup();
  for (let i = 0; i < 5; i++) decoder.dispatchEvent(new FakeEvent("seeked"));
  assert.deepEqual(frames.children.map(el => el.textContent),
    ["00:00.100", "00:00.300", "00:00.500", "00:00.700", "00:00.900"]);
  player.src = "blob:replacement";
  strip.show(info, "en");
  assert.equal(frames.children.length, 0);
});

test("never draw from a resized decoder or a replaced player", () => {
  for (const change of ["resize", "replace"]) {
    const { doc, player, decoder } = setup(true);
    if (change === "resize") decoder.videoWidth = 1279;
    else player.src = "blob:replacement";
    decoder.dispatchEvent(new FakeEvent("seeked"));
    assert.equal(doc.allElements.some(el => el.tagName === "CANVAS"), false);
    assert.equal(decoder.src, "");
  }
});
