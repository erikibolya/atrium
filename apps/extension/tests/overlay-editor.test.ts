import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { setImmediate } from "node:timers/promises";
import type { Annotation } from "@atrium/annotations";
import { MSG, type RuntimeMessage } from "../src/lib/messages.ts";
import { FakeDocument, FakeEvent, parseHtmlIntoDocument } from "./fake-dom.ts";
import { IDS, makeDraft } from "./helpers.ts";

test("editor scopes every message, queues rapid pins and flushes before Escape closes", async () => {
  const document = new FakeDocument();
  const window = new FakeDocument();
  parseHtmlIntoDocument(readFileSync(new URL("../src/overlay/overlay.html", import.meta.url), "utf8"), document);
  const canvas = document.getElementById("overlay-canvas")!;
  canvas.getContext = () => null;
  canvas.getBoundingClientRect = () => ({ left: 0, top: 0, width: 1440, height: 900 });
  const sent: RuntimeMessage[] = [];
  let stored = makeDraft();
  let resume!: () => void;
  const wait = new Promise<void>(resolve => { resume = resolve; });
  let attempts = 0;
  const runtime = { async sendMessage(message: RuntimeMessage) {
    sent.push(message);
    if (message.type === MSG.draftSetAnnotations) {
      if (++attempts === 1) await wait;
      if (attempts === 2) return { ok: false, error: { code: "busy", message: "busy" } };
      stored = { ...stored, annotations: message.annotations as Annotation[] };
    }
    return { ok: true, draft: stored, closed: true };
  } };
  const location = { hash: `#draft=${IDS.draft}&grant=${IDS.round}`, pathname: "/overlay.html" };
  Object.assign(globalThis, {
    document, window, location, chrome: { runtime },
    history: { replaceState() { location.hash = ""; } },
    createImageBitmap: async () => ({}), getComputedStyle: () => ({ getPropertyValue: () => "#abcdef" }),
  });
  await import("../src/overlay/overlay.ts");
  await setImmediate();
  assert.equal(sent[0]?.grant, IDS.round);
  assert.equal(location.hash, "");
  const last = document.querySelectorAll("button").filter(button => !button.disabled).at(-1)!;
  assert.equal(document.activeElement, canvas);
  window.dispatchEvent(new FakeEvent("keydown", { key: "Tab", shiftKey: true }));
  assert.equal(document.activeElement, last);
  window.dispatchEvent(new FakeEvent("keydown", { key: "Tab" }));
  assert.equal(document.activeElement, canvas);
  const key = (key: string) => window.dispatchEvent(new FakeEvent("keydown", { key }));
  key("n");
  for (const clientX of [30, 60]) canvas.dispatchEvent(new FakeEvent("pointerdown", {
    button: 0, clientX, clientY: 40,
  }));
  await setImmediate();
  assert.deepEqual(sent.map(m => m.type), [MSG.draftGet, MSG.draftSetAnnotations]);
  document.getElementById("overlay-close")!.click();
  await setImmediate();
  assert.equal(sent.length, 2);
  resume();
  await setImmediate();
  assert.equal(stored.annotations.length, 1);
  assert.equal(sent.length, 3);
  assert.equal(document.getElementById("overlay-status")!.dataset.tone, "error");
  assert.equal(document.getElementById("overlay-close")!.disabled, false);
  key("Escape");
  await setImmediate();
  assert.deepEqual(stored.annotations.map(a => a.type === "pin" && a.number), [1, 2]);
  assert.equal(sent.at(-1)?.type, MSG.overlayClose);
  assert.ok(sent.every(m => m.grant === IDS.round && m.draftId === IDS.draft));
});

test("Escape can dismiss an authorized overlay even if the draft could not be restored", async () => {
  const document = new FakeDocument();
  const window = new FakeDocument();
  parseHtmlIntoDocument(readFileSync(new URL("../src/overlay/overlay.html", import.meta.url), "utf8"), document);
  const sent: RuntimeMessage[] = [];
  const runtime = { async sendMessage(message: RuntimeMessage) {
    sent.push(message);
    if (message.type === MSG.draftGet) return { ok: false, error: { message: `error ${IDS.round}` } };
    return { ok: true, closed: true };
  } };
  Object.assign(globalThis, {
    document, window, chrome: { runtime }, history: { replaceState() {} },
    location: { hash: `#draft=${IDS.draft}&grant=${IDS.round}`, pathname: "/overlay.html" },
  });
  await import(new URL("../src/overlay/overlay.ts?unavailable", import.meta.url).href);
  await setImmediate();
  const status = document.getElementById("overlay-status")!;
  assert.equal(status.dataset.tone, "error");
  assert.ok(!status.textContent.includes(IDS.round));
  window.dispatchEvent(new FakeEvent("keydown", { key: "Escape" }));
  await setImmediate();
  assert.deepEqual(sent.at(-1), { type: MSG.overlayClose, draftId: IDS.draft, grant: IDS.round });
});
