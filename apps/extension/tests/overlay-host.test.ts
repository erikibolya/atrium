import assert from "node:assert/strict";
import test from "node:test";
import { MSG } from "../src/lib/messages.ts";
import { FakeDocument, FakeElement, FakeEvent } from "./fake-dom.ts";
import { IDS } from "./helpers.ts";

test("host isolates the fragment, handles grant rotation, restores initial focus and scroll styles", async () => {
  const document = new FakeDocument();
  const window = new FakeDocument();
  const previous = document.createElement("button");
  document.activeElement = previous;
  const id = "a".repeat(32);
  const roots: string[] = [];
  const create = document.createElement.bind(document);
  document.createElement = tag => {
    const element = create(tag);
    element.attachShadow = ({ mode }: ShadowRootInit) => {
      roots.push(mode);
      return new FakeElement("shadow");
    };
    Object.defineProperty(element, "isConnected", { get: () => !!element.parentNode });
    return element;
  };
  for (const target of [document, window]) Object.assign(target, {
    removeEventListener: FakeElement.prototype.removeEventListener,
  });
  for (const node of [document.documentElement, document.body]) {
    node.style.getPropertyPriority = () => "";
    node.style.setProperty("overflow-x", "auto");
    node.style.setProperty("overflow-y", "scroll");
  }
  let dispatch!: (message: unknown, sender: chrome.runtime.MessageSender, respond: (value: unknown) => void) => void;
  const runtime = {
    id, getURL: (path: string) => `chrome-extension://${id}/${path}`,
    onMessage: { addListener(listener: typeof dispatch) { dispatch = listener; } },
  };
  Object.assign(globalThis, { document, window, chrome: { runtime }, MutationObserver: class {
    observe() {}
    disconnect() {}
  } });
  await import("../src/content/overlay-host.ts");
  const data = { type: MSG.hostOpen, draftId: IDS.draft, grant: IDS.round };
  const send = (message: unknown, sender = { id }) => dispatch(message, sender, value => {
    assert.ok(!JSON.stringify(value).includes(IDS.round));
  });
  send(data, { id: "foreign" });
  send({ ...data, grant: "" });
  assert.equal(roots.length, 0);
  send(data);
  const host = document.documentElement.children.at(-1) as FakeElement;
  assert.equal(host.id, "atrium-capture-overlay-host");
  assert.deepEqual(host.dataset, {});
  assert.deepEqual(roots, ["closed"]);
  const frame = document.querySelectorAll("iframe")[0]!;
  assert.equal(frame.src, runtime.getURL(`overlay.html#draft=${IDS.draft}&grant=${IDS.round}`));
  assert.equal(document.body.style.getPropertyValue("overflow-y"), "hidden");
  send(data);
  assert.equal(roots.length, 1);
  send({ ...data, grant: IDS.task });
  assert.equal(host.parentNode, null);
  assert.deepEqual(roots, ["closed", "closed"]);
  send({ ...data, type: MSG.hostClose });
  assert.equal(document.body.style.getPropertyValue("overflow-y"), "hidden");
  const next = document.querySelectorAll("iframe")[1]!;
  next.dispatchEvent(new FakeEvent("load"));
  frame.dispatchEvent(new FakeEvent("load"));
  assert.equal(document.activeElement, next);
  send({ ...data, type: MSG.hostClose, grant: IDS.task });
  assert.equal(document.activeElement, previous);
  for (const node of [document.documentElement, document.body]) {
    assert.equal(node.style.getPropertyValue("overflow-x"), "auto");
    assert.equal(node.style.getPropertyValue("overflow-y"), "scroll");
  }
});
