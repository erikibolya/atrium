import test from "node:test";
import assert from "node:assert/strict";
import { MSG } from "../src/lib/messages.ts";

test("action-trace content script reports minimal click/key events with no keystroke text and cleans up on stop", async () => {
  const listeners = new Map<string, Set<(event: unknown) => void>>();
  const fakeDocument = {
    addEventListener(type: string, listener: (event: unknown) => void) {
      const set = listeners.get(type) ?? new Set();
      set.add(listener);
      listeners.set(type, set);
    },
    removeEventListener(type: string, listener: (event: unknown) => void) {
      listeners.get(type)?.delete(listener);
    },
  };
  const dispatch = (type: string, event: Record<string, unknown>): void => {
    for (const listener of [...(listeners.get(type) ?? [])]) listener(event);
  };
  const sent: unknown[] = [];
  let runtimeListener:
    | ((message: unknown, sender: unknown, sendResponse: (response: unknown) => void) => boolean | void)
    | null = null;
  const globals = globalThis as Record<string, unknown>;
  globals.document = fakeDocument;
  globals.chrome = {
    runtime: {
      sendMessage: (message: unknown) => {
        sent.push(message);
        return Promise.resolve({ ok: true });
      },
      onMessage: {
        addListener: (
          listener: (
            message: unknown,
            sender: unknown,
            sendResponse: (response: unknown) => void,
          ) => boolean | void,
        ) => {
          runtimeListener = listener;
        },
      },
    },
  };
  await import("../src/content/action-trace.ts");
  assert.ok(runtimeListener);
  assert.equal(listeners.get("click")?.size, 1);
  assert.equal(listeners.get("keydown")?.size, 1);

  dispatch("click", { target: { tagName: "BUTTON", id: "pay-button" } });
  dispatch("click", { target: { tagName: "DIV", id: "bad id<script>" } });
  dispatch("keydown", {
    key: "a",
    code: "KeyA",
    repeat: false,
    target: { tagName: "INPUT", id: "card", value: "4242424242424242", textContent: "secret text" },
  });
  dispatch("keydown", { key: "Enter", repeat: true, target: { tagName: "INPUT", id: "card" } });
  assert.equal(sent.length, 3);
  if (!runtimeListener) throw new Error("listener missing");
  const typedMessages = sent as Array<Record<string, unknown>>;
  assert.deepEqual(typedMessages[0], { type: MSG.traceAction, kind: "click", target: "button#pay-button" });
  assert.deepEqual(typedMessages[1], { type: MSG.traceAction, kind: "click", target: "div#badidscript" });
  assert.deepEqual(typedMessages[2], { type: MSG.traceAction, kind: "key" });
  const json = JSON.stringify(typedMessages);
  for (const forbidden of ["KeyA", "4242424242424242", "secret text", "card", "\"key\":\"a\""]) {
    assert.equal(json.includes(forbidden), false, `action message leaked ${forbidden}: ${json}`);
  }
  let stopped = false;
  const stopListener = runtimeListener as unknown as (
    message: unknown,
    sender: unknown,
    sendResponse: (response: unknown) => void,
  ) => void;
  stopListener({ type: MSG.traceStopInTab }, null, () => {
    stopped = true;
  });
  assert.equal(stopped, true);
  assert.equal(listeners.get("click")?.size ?? 0, 0);
  assert.equal(listeners.get("keydown")?.size ?? 0, 0);
  dispatch("click", { target: { tagName: "BUTTON", id: "after-stop" } });
  assert.equal(sent.length, 3);
});
