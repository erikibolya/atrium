import assert from "node:assert/strict";
import { choose } from "./receipts.mjs";

const original = `Tester note <img src=x> <script>example()</script> ${"x".repeat(90)}`;
const reply = "Panel reply: I verified the button.";
const note = "Round note: Toto kolo jsem zkontroloval.";
const unsent = "Unsent discussion text";
const root = "#receipt-comments";
const target = `${root}-target`;
const body = `${root}-body`;
const status = `${root}-status`;

// Only touch this run's loopback fixture. The second account stays outside
// the member's profile, extension messages and browser storage.
async function server({ serverUrl }, token, path, input) {
  const response = await fetch(`${serverUrl}/api/v1/${path}`, {
    redirect: "error", method: input ? "POST" : "GET",
    headers: { authorization: `Bearer ${token}`, ...(input && { "content-type": "application/json" }) },
    body: JSON.stringify(input),
  });
  assert.equal(response.status, 200);
  return response.json();
}

async function checkGeometry(panel, locale) {
  const result = await panel.evaluate(() => {
    const root = document.getElementById("receipt-comments");
    const controls = [...root.querySelectorAll("textarea,select,button,.comment-reference,.annotation-note")]
      .filter(el => el.checkVisibility());
    const overflow = controls.filter(el => {
      const { left, right, width, height } = el.getBoundingClientRect();
      return left < 0 || right > innerWidth || width < 1 || height < 1 || el.scrollWidth > el.clientWidth + 1;
    }).map(el => el.id || el.className);
    return {
      overflow, pageFits: document.documentElement.scrollWidth <= innerWidth,
      reply: root.querySelector(".comment-reply")?.textContent,
      plain: !root.querySelector("script,img") && root.textContent.includes("<script>example()</script>"),
      labelled: controls.filter(el => el.matches("textarea,select")).every(el => el.labels.length === 1),
      lang: document.documentElement.lang,
    };
  });
  assert.deepEqual(result, {
    overflow: [], pageFits: true, reply: locale === "cs" ? "Odpovědět" : "Reply",
    plain: true, labelled: true, lang: locale,
  });
}

async function verifyPrivateNotification(credentials, taskId, author) {
  const { testerToken, token, projectId } = credentials;
  for (const key of [testerToken, token]) {
    const { items } = await server(credentials, key, "me/notifications");
    const count = await server(credentials, key, "me/notifications/unread-count");
    assert.equal(items.length, key === testerToken ? 1 : 0);
    assert.equal(count.unread_count, items.length);
    if (key === testerToken) {
      const [n] = items;
      assert.deepEqual([n.account_id, n.kind, n.task_id, n.project_id], [author, "comment_reply", taskId, projectId]);
      assert.ok(!n.read_at && !n.round_id && !/Tester note|Panel reply|Round note/.test(JSON.stringify(n)));
    }
  }
}

export async function verifyDiscussion({ panel, context }, credentials, task, round, uploaded) {
  const { serverUrl, testerToken, projectId } = credentials;
  const tasks = `tasks/${task.id}/comments`;
  const rounds = `rounds/${round.id}/comments`;
  const parent = await server(credentials, testerToken, tasks, { body: original });
  assert.equal(parent.project_id, projectId);
  assert.equal(parent.body, original);
  const calls = [];
  const api = `${serverUrl}/api/v1/`;
  const observe = r => {
    if (r.url().startsWith(api) && r.url().includes("/comments")) {
      calls.push([r.request().method(), r.url().slice(api.length)]);
    }
  };
  async function load(path, items) {
    const [response] = await Promise.all([
      context.waitForEvent("response", r => r.url() === `${api}${path}?limit=50`),
      panel.click(`${root}-load`),
    ]);
    assert.equal(response.status(), 200);
    assert.deepEqual((await response.json()).items.map(c => c.body), items);
    await panel.waitFor(items => {
      const list = document.getElementById("receipt-comments-list");
      const notes = [...list.querySelectorAll(".annotation-note")].map(el => el.textContent);
      return list.ariaBusy === "false" && JSON.stringify(notes) === JSON.stringify(items) &&
        document.getElementById("receipt-comments-load").textContent === "Refresh comments";
    }, items);
  }
  async function post(path, payload) {
    const [response] = await Promise.all([
      context.waitForEvent("response", r => r.url() === `${api}${path}` && r.request().method() === "POST"),
      panel.click(`${root}-send`),
    ]);
    assert.deepEqual(response.request().postDataJSON(), payload);
    assert.equal(response.status(), 200);
    const result = await response.json();
    assert.equal(result.body, payload.body);
    assert.equal(result.parent_id ?? undefined, payload.parent_id);
    assert.notEqual(result.author_account_id, parent.author_account_id);
    await panel.waitFor(text => document.getElementById("receipt-comments-status").textContent === "Comment posted." &&
      !document.getElementById("receipt-comments-body").value &&
      document.querySelector("#receipt-comments-list .annotation-note")?.textContent === text, payload.body);
    return result;
  }
  context.on("response", observe);
  try {
    await load(tasks, [original]);
    await panel.click(`${root} .comment-reply`);
    assert.ok(await panel.evaluate(() => document.activeElement === document.getElementById("receipt-comments-body") &&
      document.getElementById("receipt-comments-parent").textContent.includes("Tester note")));
    await panel.fill(body, "password=TEST_PrivateComment");
    assert.match(await panel.text(status), /secrets/);
    assert.ok(await panel.evaluate(() => document.getElementById("receipt-comments-send").disabled));
    await panel.fill(body, reply);
    await checkGeometry(panel, "en");
    await choose(panel, "#language-select", "next", "cs");
    await checkGeometry(panel, "cs");
    await choose(panel, "#language-select", "previous", "en");
    await choose(panel, target, "next", "round");
    await load(rounds, []);
    assert.equal(await panel.evaluate(() => document.getElementById("receipt-comments-body").value), "");
    await panel.fill(body, note);
    await choose(panel, target, "previous", "task");
    assert.equal(await panel.evaluate(() => document.getElementById("receipt-comments-body").value), reply);
    const response = await post(tasks, { body: reply, parent_id: parent.id });
    assert.equal(response.target_id, task.id);
    await checkGeometry(panel, "en");
    await choose(panel, target, "next", "round");
    const annotation = await post(rounds, { body: note });
    assert.equal(annotation.target_id, round.id);
    assert.notEqual(round.id, uploaded.round_id);
    assert.deepEqual((await server(credentials, testerToken, `rounds/${uploaded.round_id}/comments`)).items, []);
    await verifyPrivateNotification(credentials, task.id, parent.author_account_id);
    await panel.fill(body, unsent);
    assert.ok(await panel.evaluate(async texts => {
      const stored = JSON.stringify([await chrome.storage.local.get(null), localStorage, sessionStorage]);
      return texts.every(text => !stored.includes(text));
    }, [original, reply, note, unsent, "TEST_PrivateComment", "TEST_PrivateSearch"]));
    await choose(panel, "#receipt-history", "next", "1");
    assert.ok(await panel.evaluate(() => !document.getElementById("receipt-comments").checkVisibility() &&
      !document.getElementById("receipt-comments-body").value &&
      !document.getElementById("receipt-comments-list").textContent));
    await choose(panel, "#receipt-history", "previous", "0");
    await panel.reload();
    await panel.waitFor(() => document.getElementById("receipt-comments").checkVisibility() &&
      document.getElementById("receipt-comments-target").value === "task" &&
      !document.getElementById("receipt-comments-body").value &&
      !document.getElementById("receipt-comments-list").textContent);
    await load(tasks, [reply, original]);
    await choose(panel, target, "next", "round");
    await load(rounds, [note]);
    assert.deepEqual(calls, [
      ["GET", `${tasks}?limit=50`], ["GET", `${rounds}?limit=50`],
      ["POST", tasks], ["POST", rounds],
      ["GET", `${tasks}?limit=50`], ["GET", `${rounds}?limit=50`],
    ]);
    console.log("Discussion: search, plain text, isolated replies and round comments, EN/CS, reload and one private notification verified.");
  } finally {
    context.off("response", observe);
  }
}
