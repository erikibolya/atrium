import assert from "node:assert/strict";
import test from "node:test";
import { mountContactSheet } from "../src/sidepanel/contact-sheet.ts";
import { FakeDocument, FakeElement } from "./fake-dom.ts";

const labels = { show: "Zobrazit", hide: "Skrýt", loading: "Načítání", unavailable: "Nedostupné", alt: "Čtyři snímky" };
const sheet = { state: "available" as const, png: "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADElEQVR4nGNgIB0AAAA0AAF2Xq7DAAAAAElFTkSuQmCC",
  times: [0, 130, 234, 509] };
const tick = () => new Promise<void>(resolve => setImmediate(resolve));

function panel(load: Parameters<typeof mountContactSheet>[1]) {
  const doc = new FakeDocument();
  Object.assign(globalThis, { document: doc });
  const root = doc.body;
  const mount = () => mountContactSheet(root as unknown as HTMLElement, load, labels);
  const destroy = mount();
  const first = (tag: string) => doc.allElements.find(el => el.tagName === tag)!;
  return { root, destroy, mount, first, button: first("BUTTON") };
}

test("native disclosure requests only on click; four visible, ordered, precise times and alt text", async () => {
  let count = 0;
  const { root, first, button } = panel(async () => { count++; return sheet; });
  assert.equal(count, 0);
  assert.equal(button.type, "button");
  assert.equal(button.textContent, labels.show);
  assert.equal(button.getAttribute("aria-expanded"), "false");
  button.click();
  assert.equal(count, 1);
  assert.ok(root.textContent.includes(labels.loading));
  await tick();
  assert.equal(button.getAttribute("aria-expanded"), "true");
  assert.equal(button.textContent, labels.hide);
  assert.equal(first("IMG").getAttribute("alt"), labels.alt);
  assert.equal(first("IMG").getAttribute("src"), `data:image/png;base64,${sheet.png}`);
  const list = first("OL");
  assert.equal(list.hidden, false);
  assert.deepEqual(list.children.map(el => el.textContent), ["00:00.000", "00:00.130", "00:00.234", "00:00.509"]);
  button.click();
  assert.equal(root.textContent, labels.show);
  assert.equal(button.getAttribute("aria-expanded"), "false");
});

test("close, destruction and replacing the receipt ignore late replies", async () => {
  for (const action of ["close", "destroy", "replace"]) {
    let finish!: (value: typeof sheet) => void;
    const { button, root, destroy, mount } = panel(() => new Promise(resolve => { finish = resolve; }));
    button.click();
    if (action === "close") button.click();
    if (action === "destroy") destroy();
    if (action === "replace") { mount(); destroy(); }
    finish(sheet);
    await tick();
    assert.equal(root.textContent, action === "destroy" ? "" : labels.show);
  }
});

test("errors and invalid callback payloads expose only a local status and allow retry", async () => {
  for (const bad of [undefined, { state: "unavailable" as const }, { ...sheet, png: "https://evil.test" },
    { ...sheet, times: [0, 1, 1, 2] }]) {
    let attempts = 0;
    const { root, button } = panel(async () => {
      if (attempts++) return sheet;
      if (!bad) throw Error("secret");
      return bad;
    });
    button.click();
    await tick();
    assert.equal(root.textContent, labels.show + labels.unavailable);
    assert.ok(root.children.some(el => el instanceof FakeElement && el.getAttribute("role") === "status"));
    button.click();
    await tick();
    assert.ok(root.textContent.includes("00:00.509"));
  }
});
