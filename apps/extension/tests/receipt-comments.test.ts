import test, { type TestContext } from "node:test";
import assert from "node:assert/strict";
import { MSG, type RuntimeMessage, type MessageResponse } from "../src/lib/messages.ts";
import type { UploadReceipt } from "../src/lib/offline.ts";
import { receiptComments } from "../src/sidepanel/receipt-comments.ts";
import { FakeDocument, FakeEvent } from "./fake-dom.ts";
import { BASE_TIME, IDS } from "./helpers.ts";

const receipt: UploadReceipt = {
  schema_version: 1, draft_id: IDS.draft, capture_id: IDS.capture, project_id: IDS.project,
  account_id: IDS.user, server_origin: "https://atrium.test", server_path: "/",
  task_id: IDS.task, round_id: IDS.round, task_round_id: IDS.draft2,
  page_title: "private title", url: "private url", created_at: BASE_TIME,
};
const task = {
  type: MSG.apiReceiptComments, captureId: IDS.capture, accountId: IDS.user,
  projectId: IDS.project, targetKind: "task", targetId: IDS.task,
};
const comment = {
  id: IDS.draft, project_id: IDS.project, target_kind: "task", target_id: IDS.task,
  author_display_name: "<img src=x>", author_account_id: IDS.user,
  created_at: BASE_TIME, updated_at: BASE_TIME, revision: 1, deleted: false,
  body: "<script>alert(1)</script>",
};
const empty = { ok: true, page: { items: [] } };

function setup(t: TestContext) {
  const document = new FakeDocument();
  Object.assign(globalThis, { document });
  t.after(() => { Reflect.deleteProperty(globalThis, "document"); });
  const root = document.createElement("section");
  const calls: RuntimeMessage[] = [];
  const pending: ((response: object) => void)[] = [];
  const { render } = receiptComments(root as unknown as HTMLElement, <T extends object>(message: RuntimeMessage) => {
    calls.push(message);
    return new Promise<MessageResponse<T>>((resolve, reject) => {
      pending.push(value => value instanceof Error ? reject(value) : resolve(value as MessageResponse<T>));
    });
  });
  const get = (name: string) => {
    const node = root.querySelector(`#receipt-comments-${name}`);
    assert.ok(node, name);
    return node;
  };
  function edit(value: string) {
    get("body").value = value;
    get("body").dispatchEvent(new FakeEvent("input"));
  }
  function select(kind: string) {
    get("target").value = kind;
    get("target").dispatchEvent(new FakeEvent("change"));
  }
  async function reply(value: object) {
    pending.shift()!(value);
    await Promise.resolve();
  }
  render(receipt, IDS.user, "en");
  return { render, root, calls, get, edit, select, reply };
}

test("manual scoped pages, accessible controls, plain text, tombstones and live translation", async t => {
  const { get, root, calls, reply, render } = setup(t);
  assert.equal(calls.length, 0);
  assert.equal(get("load").textContent, "Show comments");
  assert.equal(get("status").getAttribute("role"), "status");
  for (const name of ["target", "body"]) assert.ok(root.querySelector(`[for="${get(name).id}"]`));
  assert.ok(get("body").classList.contains("input"));
  assert.equal(get("send").disabled, true);
  get("load").click();
  get("load").click();
  assert.deepEqual(calls, [task]);
  assert.equal(get("list").getAttribute("aria-busy"), "true");
  await reply({ ok: true, page: { items: [comment], next_cursor: "opaque/+==" } });
  assert.ok(root.textContent.includes(comment.author_display_name));
  assert.ok(root.textContent.includes(comment.body));
  assert.equal(root.querySelector("script,img"), null);
  assert.equal(get("more").hidden, false);
  assert.equal(calls.length, 1);
  get("more").click();
  assert.deepEqual(calls[1], { ...task, cursor: "opaque/+==" });
  await reply({ ok: true, page: { items: [comment,
    { ...comment, id: IDS.draft2, deleted: true, body: "hidden body" }], next_cursor: null } });
  assert.equal(get("list").children.length, 2);
  assert.equal(get("more").hidden, true);
  assert.match(root.textContent, /Comment deleted/);
  render(receipt, IDS.user, "cs");
  assert.match(root.textContent, /Komentář byl smazán/);
  assert.equal(get("load").textContent, "Obnovit komentáře");
  assert.doesNotMatch(root.textContent, /hidden body|private|0193b7|opaque/);
  assert.equal(calls.length, 2);
});

test("drafts, pending writes and results belong to one target; no implicit submit", async t => {
  const { get, edit, select, calls, reply, render, root } = setup(t);
  for (const invalid of ["  ", "x".repeat(4001)]) {
    edit(invalid);
    get("send").click();
  }
  edit("  first  ");
  get("send").click();
  edit("second");
  get("send").click();
  select("round");
  assert.equal(get("body").value, "");
  edit("round draft");
  await reply({ ok: true, comment: { ...comment, body: "first" } });
  assert.deepEqual(calls, [{ ...task, body: "first" }]);
  assert.doesNotMatch(root.textContent, /first/);
  assert.equal(get("body").value, "round draft");
  get("load").click();
  assert.deepEqual(calls[1], { ...task, targetKind: "round", targetId: IDS.draft2 });
  await reply(empty);
  assert.match(root.textContent, /No comments/);
  select("task");
  assert.equal(get("body").value, "second");
  assert.match(root.textContent, /first/);
  get("send").click();
  render({ ...receipt }, IDS.user, "cs");
  await reply({ ok: true, comment: { ...comment, id: IDS.draft2, body: "second" } });
  assert.equal(get("body").value, "");
  assert.match(root.textContent, /second/);
  select("round");
  assert.equal(get("body").value, "round draft");
});

test("uncertain POST requires refresh; failed or foreign reads cannot unlock or leak", async t => {
  const { get, edit, calls, reply, root } = setup(t);
  edit("keep");
  get("send").click();
  await reply(new Error("secret"));
  assert.match(get("status").textContent, /refresh/i);
  for (const response of [
    { ok: false, error: { code: "offline", message: "secret" } },
    { ok: true, page: { items: [{ ...comment, project_id: IDS.draft }] } },
    { ok: true, page: { items: [{ ...comment, target_id: IDS.round }] } },
  ]) {
    get("send").click();
    get("load").click();
    await reply(response);
    assert.equal(get("send").disabled, true);
    assert.doesNotMatch(root.textContent, /secret|script/);
    assert.match(get("status").textContent, /could not load/i);
    assert.match(get("status").textContent, /refresh/i);
  }
  get("load").click();
  await reply(empty);
  assert.equal(get("send").disabled, false);
  assert.equal(get("body").value, "keep");
  assert.deepEqual(calls, [{ ...task, body: "keep" }, task, task, task, task]);
});

test("replies follow the visible parent and the current target; cancelling keeps the typed text", async t => {
  const { get, edit, select, calls, reply, render, root } = setup(t);
  get("load").click();
  await reply({ ok: true, page: { items: [comment, { ...comment, id: IDS.draft2, deleted: true, body: null }] } });
  const buttons = get("list").querySelectorAll(".comment-reply");
  assert.equal(buttons.length, 1);
  buttons[0]!.click();
  assert.equal(document.activeElement, get("body"));
  assert.ok(get("parent").textContent.includes(comment.author_display_name));
  assert.equal(root.querySelector("script,img"), null);
  edit("Thanks");
  select("round");
  assert.equal(get("parent").hidden, true);
  select("task");
  assert.equal(get("body").value, "Thanks");
  assert.equal(get("parent").hidden, false);
  get("cancel-reply").click();
  assert.equal(get("parent").hidden, true);
  assert.equal(get("body").value, "Thanks");
  get("list").querySelector(".comment-reply")!.click();
  get("send").click();
  assert.deepEqual(calls, [task, { ...task, parentId: IDS.draft, body: "Thanks" }]);
  edit("Following up");
  await reply({ ok: true, comment: { ...comment, id: IDS.round, parent_id: IDS.draft, body: "Thanks" } });
  assert.equal(get("body").value, "Following up");
  assert.equal(get("parent").hidden, false);
  assert.match(get("list").querySelector(".comment-reference")!.textContent, /Reply to/);
  render(receipt, IDS.user, "cs");
  assert.match(get("list").querySelector(".comment-reference")!.textContent, /Odpověď/);
  get("send").click();
  await reply({ ok: true, comment: { ...comment, id: IDS.user, parent_id: IDS.draft, body: "Following up" } });
  assert.equal(get("parent").hidden, true);
  assert.equal(get("body").value, "");
});

test("a disappeared parent cannot silently turn a reply into a top-level post", async t => {
  const { get, edit, calls, reply } = setup(t);
  get("load").click();
  await reply({ ok: true, page: { items: [comment] } });
  get("list").querySelector(".comment-reply")!.click();
  edit("Only in thread");
  get("load").click();
  await reply(empty);
  assert.match(get("parent").textContent, /unavailable/);
  assert.equal(get("send").disabled, true);
  get("send").click();
  assert.deepEqual(calls, [task, task]);
  get("cancel-reply").click();
  assert.equal(get("body").value, "Only in thread");
  assert.equal(get("send").disabled, false);
});

test("suspected secrets stay local; losing read access purges both threads and late responses", async t => {
  const { get, edit, calls, reply, select, root } = setup(t);
  edit("password=hidden");
  assert.equal(get("send").disabled, true);
  get("send").click();
  assert.match(get("status").textContent, /secret/i);
  edit("Task draft");
  get("load").click();
  await reply({ ok: true, page: { items: [comment] } });
  get("load").click();
  select("round");
  edit("Round draft");
  get("load").click();
  assert.equal(calls.length, 3);
  await reply({ ok: false, error: { code: "forbidden", status: 403, message: "private" } });
  await reply({ ok: true, page: { items: [{ ...comment, target_id: IDS.draft2, target_kind: "round" }] } });
  for (const name of ["task", "round"]) {
    select(name);
    assert.equal(get("body").value, "");
    assert.equal(get("list").textContent, "");
    assert.doesNotMatch(root.textContent, /script|private/);
    assert.match(get("status").textContent, /access/i);
    edit("Retry");
    assert.equal(get("send").disabled, true);
  }
  get("load").click();
  await reply(empty);
  assert.equal(get("send").disabled, false);
});

test("round POST accepts 4,000 Unicode characters and preserves retyped text", async t => {
  const { get, edit, select, calls, reply } = setup(t);
  select("round");
  const body = "🙂".repeat(4000);
  edit(body);
  get("send").click();
  assert.deepEqual(calls, [{ ...task, targetKind: "round", targetId: IDS.draft2, body }]);
  edit("");
  edit(body);
  await reply({ ok: true, comment: { ...comment, target_kind: "round", target_id: IDS.draft2, body } });
  assert.equal(get("body").value, body);
  assert.ok(get("list").textContent.includes(body));
});

test("only verified targets; fallback round, no task option without task", async t => {
  const { render, root, get, calls, reply } = setup(t);
  for (const account of [null, IDS.task]) {
    render(receipt, account, "en");
    assert.ok(root.hidden);
  }
  for (const change of [{ account_id: null }, { server_path: undefined },
    { task_id: null, round_id: null, task_round_id: null }]) {
    render({ ...receipt, ...change }, IDS.user, "en");
    assert.ok(root.hidden);
  }
  render({ ...receipt, task_id: null, task_round_id: null }, IDS.user, "en");
  assert.equal(root.hidden, false);
  assert.deepEqual(root.querySelectorAll("option").map(o => o.value), ["round"]);
  get("load").click();
  assert.deepEqual(calls, [{ ...task, targetKind: "round", targetId: IDS.round }]);
  await reply(empty);
});

test("scope loss clears DOM and invalidates late responses even after returning", async t => {
  const { render, root, get, edit, reply } = setup(t);
  for (const change of [{ server_origin: "https://other.test" }, { server_path: "/other" },
    { project_id: IDS.draft }, { capture_id: IDS.draft }, { task_id: IDS.draft },
    { round_id: IDS.draft }, { task_round_id: IDS.draft }, { account_id: IDS.draft }]) {
    edit("private");
    get("load").click();
    const other = { ...receipt, ...change };
    render(other, other.account_id!, "en");
    render(receipt, IDS.user, "en");
    await reply({ ok: true, page: { items: [comment] } });
    assert.equal(get("body").value, "");
    assert.equal(get("list").textContent, "");
  }
  edit("private");
  get("send").click();
  render(undefined, null, "en");
  assert.ok(root.hidden);
  assert.equal(root.querySelector("textarea")?.value ?? "", "");
  render(receipt, IDS.user, "en");
  await reply({ ok: true, comment });
  assert.equal(get("list").textContent, "");
});
