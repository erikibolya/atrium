import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { FakeDocument, FakeEvent, parseHtmlIntoDocument } from "./fake-dom.ts";

const source = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");

test("diagnostics groups trace controls separately from video and shared stop controls", () => {
  const panel = source("sidepanel/sidepanel.html");
  const group = panel.match(/<fieldset class="diagnostics">([\s\S]*?)<\/fieldset>/)?.[1] ?? "";
  assert.match(group, /<legend data-i18n="record.diagnostics">/);
  assert.match(group, /id="record-trace-consent"/);
  assert.match(group, /id="trace-start"/);
  assert.doesNotMatch(group, /id="record-(start|stop|cancel)"/);
  assert.doesNotMatch(source("sidepanel/sidepanel.css"), /min-width: 260px/);
});

test("overlay announces selected tool and shortcut, navigates by keyboard and allows Space activation", async () => {
  const document = new FakeDocument();
  parseHtmlIntoDocument(source("overlay/overlay.html"), document);
  document.getElementById("overlay-canvas")!.getContext = () => null;
  const window = new FakeDocument();
  Object.assign(globalThis, { document, window, location: { hash: "" } });
  await import("../src/overlay/overlay.ts");
  const label = document.getElementById("overlay-selected-tool");
  assert.equal(label?.textContent, "Rectangle (R)");
  window.dispatchEvent(new FakeEvent("keydown", { key: "a" }));
  assert.equal(label.textContent, "Arrow (A)");
  const arrow = document.querySelectorAll("[data-tool]").find(b => b.dataset.tool === "arrow")!;
  assert.equal(arrow.getAttribute("aria-pressed"), "true");
  arrow.focus();
  const space = new FakeEvent("keydown", { key: " ", target: arrow });
  window.dispatchEvent(space);
  assert.equal(space.defaultPrevented, false);
  arrow.dispatchEvent(new FakeEvent("keydown", { key: "ArrowDown" }));
  assert.equal(document.activeElement?.dataset.tool, "freehand");
  document.activeElement!.click();
  assert.equal(label.textContent, "Freehand (P)");
});
