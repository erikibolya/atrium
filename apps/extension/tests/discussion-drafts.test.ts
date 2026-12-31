import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { bindDiscussion } from "../src/sidepanel/discussion.ts";
import { MSG, type RuntimeMessage } from "../src/lib/messages.ts";
import type { UploadReceipt } from "../src/lib/offline.ts";
import type { Question } from "../src/lib/api.ts";
import { FakeDocument, FakeEvent, parseHtmlIntoDocument } from "./fake-dom.ts";

for (const mode of ["send", "network retry", "history retry", "edit back", "switch", "switch server", "wrong response"]) {
  test(`protects the current question during ${mode}`, async t => {
    const doc = new FakeDocument();
    parseHtmlIntoDocument(readFileSync(new URL("../src/sidepanel/sidepanel.html", import.meta.url), "utf8"), doc);
    const previous = globalThis.document;
    Object.assign(globalThis, { document: doc });
    t.after(() => { Object.assign(globalThis, { document: previous }); });
    const field = (id: string) => doc.getElementById(`chat-${id}`)!;
    const type = (value: string) => {
      field("question").value = value;
      field("question").dispatchEvent(new FakeEvent("input"));
    };
    const messages: RuntimeMessage[] = [];
    const pending: ((value: unknown) => void)[] = [];
    const chat = bindDiscussion(((message: RuntimeMessage) => {
      messages.push(message);
      return new Promise<unknown>(resolve => pending.push(resolve));
    }) as Parameters<typeof bindDiscussion>[0]);
    const reply = async (turns: unknown[], capture_id = "c") => {
      pending.shift()!({ ok: true, view: { project_id: "p", capture_id, turns } });
      await Promise.resolve();
    };
    const open = (capture_id: string, server_path = "/one") => {
      chat.render({ capture_id, project_id: "p", server_path } as UploadReceipt, "user", "en");
      field("open").click();
    };
    open("c");
    await reply(mode === "history retry" ? [{ turn_id: "1", question: "A", draft: true, status: "budget" }] : []);
    type(" A ");
    if (mode === "network retry") {
      field("send").click();
      pending.shift()!({ ok: false });
      await Promise.resolve();
      type(" B ");
    }
    if (mode === "history retry") type(" B ");
    if (mode.includes("retry")) assert.equal(field("retry").hidden, false);
    field(mode.includes("retry") ? "retry" : "send").click();
    const request = messages.at(-1)!.request as Question;
    assert.ok(request.request_id);
    assert.deepEqual(request, { question: "A", draft: mode === "history retry", request_id: request.request_id });
    if (mode === "network retry") assert.deepEqual(messages[1], messages[2]);
    const captureId = mode === "switch" ? "other" : "c";
    const switched = mode.startsWith("switch");
    if (switched) {
      open(captureId, mode === "switch server" ? "/two" : "/one");
      assert.equal(field("question").value, "");
    }
    if (!mode.includes("retry")) type(" B ");
    if (mode === "edit back") type(" A ");
    await reply([{ ...request, turn_id: "2", status: "completed", answer: "Answer A" }],
      mode === "wrong response" ? "wrong" : "c");
    if (switched) await reply([], captureId);
    assert.equal(field("log").textContent, switched || mode === "wrong response" ? "" : "A\nAnswer A");
    const next = mode === "edit back" ? " A " : " B ";
    assert.equal(field("question").value, next);
    assert.equal(field("send").disabled, false);
    field("send").click();
    const id = (messages.at(-1)!.request as Question).request_id;
    assert.notEqual(id, request.request_id);
    assert.deepEqual(messages.at(-1), { type: MSG.apiConversation, projectId: "p", captureId, accountId: "user",
      request: { question: next.trim(), draft: false, request_id: id } });
    await reply([], captureId);
    assert.equal(field("question").value, "");
  });
}
