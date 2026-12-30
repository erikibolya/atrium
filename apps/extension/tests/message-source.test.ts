import test from "node:test";
import assert from "node:assert/strict";
import { authorizeMessage } from "../src/background/message-source.ts";
import { MSG } from "../src/lib/messages.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { IDS } from "./helpers.ts";

const id = "a".repeat(32);
const origin = `chrome-extension://${id}`;
const getURL = (path: string) => `${origin}/${path}`;
Object.assign(globalThis, { chrome: { runtime: { id, getURL } } });
const tab = { id: 7 } as chrome.tabs.Tab;
const panel = { id, origin, url: getURL("sidepanel.html") };
const recorder = { id, origin, url: getURL("offscreen.html") };
const page = { id, origin: "https://example.test", url: "https://example.test/path", tab, frameId: 0 };
const overlay = { id, origin, url: getURL("overlay.html"), frameId: 6, tab };
const active = { schema_version: 1, tab_id: 7, draft_id: IDS.draft, grant: IDS.round };
const session = createMemoryStorage({ "atrium.active.v1": active });
const request = { type: MSG.draftGet, draftId: IDS.draft, grant: IDS.round };

test("privileged requests are confined to the exact extension panel", async () => {
  for (const type of [MSG.captureScreenshot, MSG.draftList, MSG.apiProcessQueue, MSG.recordingStart, MSG.contactSheet,
    MSG.apiReceiptComments, MSG.apiListTasks, MSG.apiCreateTaskFromCapture, MSG.apiAttachCapture,
    MSG.traceStart, MSG.recordingReleaseUnused, MSG.draftDelete, MSG.apiSubmitRecording, MSG.draftImportBundle]) {
    assert.ok(await authorizeMessage({ type }, panel, session));
    for (const sender of [page, recorder, overlay, { ...panel, tab }, { ...panel, id: "foreign" },
      { ...panel, origin: "null" }, { ...panel, origin: page.origin }, { ...panel, frameId: 2 },
      { ...panel, url: getURL("sidepanel.html?other") }, { ...panel, url: getURL("sidepanel.html#fragment") },
      { ...panel, url: getURL("nested/../sidepanel.html") }, { ...panel, url: "https://example.test/sidepanel.html" },
      { ...panel, url: `chrome-extension://${id}.example/sidepanel.html` }, { id }]) {
      assert.equal(await authorizeMessage({ type }, sender, session), false);
    }
  }
  for (const message of [null, [], {}, { type: "unexpected" }, { type: MSG.hostOpen },
    { type: MSG.offscreenRecordingStart }, { type: MSG.traceStopInTab }]) {
    assert.equal(await authorizeMessage(message, panel, session), false);
  }
});

test("offscreen events and top-level content trace messages have distinct sources", async () => {
  for (const type of [MSG.recordingChunk, MSG.recordingCompleteEvent, MSG.recordingErrorEvent,
    MSG.recordingWarningEvent, MSG.recordingStateEvent]) {
    assert.ok(await authorizeMessage({ type }, recorder, session));
    for (const sender of [page, panel, overlay, { ...recorder, url: getURL("offscreen.html?x") }]) {
      assert.equal(await authorizeMessage({ type }, sender, session), false);
    }
  }
  const action = { type: MSG.traceAction };
  assert.ok(await authorizeMessage(action, page, session));
  assert.ok(await authorizeMessage(action, { ...page, origin: "http://localhost", url: "http://localhost/" }, session));
  for (const sender of [panel, recorder, overlay, { ...page, frameId: 1 }, { ...page, id: "" },
    { ...page, tab: undefined }, { ...page, tab: { id: -1 } as chrome.tabs.Tab },
    { ...page, origin: "null" }, { ...page, url: "not a URL" }, { ...page, url: "file:///local" }]) {
    assert.equal(await authorizeMessage(action, sender, session), false);
  }
});

test("overlay requires a live tab, subframe, draft and fresh grant for every operation", async () => {
  for (const type of Object.values(MSG)) {
    const allowed = new Set<string>([MSG.draftGet, MSG.draftSetAnnotations, MSG.overlayClose]);
    assert.equal(await authorizeMessage({ ...request, type }, overlay, session), allowed.has(type));
  }
  const url = `${overlay.url}#draft=${request.draftId}&grant=${request.grant}`;
  assert.ok(await authorizeMessage(request, { ...overlay, url }, session));
  for (const sender of [{ ...overlay, frameId: 0 }, { ...overlay, tab: undefined },
    { ...overlay, tab: { id: 1 } as chrome.tabs.Tab }, { ...overlay, url: `${overlay.url}?x` },
    { ...overlay, id: "other" }, { ...overlay, origin: page.origin }]) {
    assert.equal(await authorizeMessage(request, sender, session), false);
  }
  for (const change of [{ draftId: IDS.draft2 }, { grant: IDS.user }, { grant: undefined },
    { draftId: null }, { grant: "" }]) {
    assert.equal(await authorizeMessage({ ...request, ...change }, overlay, session), false);
  }
  assert.equal(await authorizeMessage(request, overlay, { ...session, async get() { throw new Error(); } }), false);
  assert.equal(await authorizeMessage(request, overlay, createMemoryStorage()), false);
  for (const change of [{ schema_version: 2 }, { grant: IDS.user }, { tab_id: 19 }, { draft_id: IDS.task }]) {
    await session.set({ "atrium.active.v1": { ...active, ...change } });
    assert.equal(await authorizeMessage(request, overlay, session), false);
  }
});
