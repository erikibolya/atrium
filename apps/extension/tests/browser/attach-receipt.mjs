import assert from "node:assert/strict";
import { assertScrubbed, mediaDigest, screenshot } from "./capture.mjs";
import { attachTarget } from "./panel.mjs";
import { choose } from "./receipts.mjs";
import { verifyDiscussion } from "./discussion.mjs";

async function receipts(panel) {
  const rows = await panel.evaluate(async () =>
    (await chrome.storage.local.get("atrium.receipts.v1"))["atrium.receipts.v1"].receipts);
  assertScrubbed(JSON.stringify(rows));
  return rows;
}

async function selectTarget(panel, { id, title }) {
  await panel.waitFor(({ id, title }) => {
    const select = document.getElementById("receipt-task-select");
    return select.checkVisibility() && !select.disabled && select.value === "" &&
      select.options.length === 2 && select.options[1].value === id && select.options[1].textContent === title &&
      document.getElementById("receipt-attach-task").disabled;
  }, { id, title });
  await choose(panel, "#receipt-task-select", "next", id);
  assert.ok(await panel.evaluate(() => !document.getElementById("receipt-attach-task").disabled &&
    document.getElementById("task-select").value === "" && document.getElementById("record-task-select").value === ""));
}

async function findTask({ panel, context }, { serverUrl, projectId }, task) {
  const path = `${serverUrl}/api/v1/projects/${projectId}/tasks?`;
  const requests = [];
  const observe = request => {
    if (request.url().startsWith(path)) requests.push(new URL(request.url()).searchParams);
  };
  await panel.waitFor(() => !document.getElementById("task-search-button").disabled);
  context.on("request", observe);
  try {
    await panel.fill("#task-search", "password=TEST_PrivateSearch");
    await panel.click("#task-search-button");
    await panel.waitFor(() => document.getElementById("task-search").ariaInvalid === "true" &&
      document.getElementById("tasks-status").textContent.includes("secrets"));
    for (const [q, matches] of [["no such task", 0], ["payment button", 1]]) {
      await panel.fill("#task-search", q);
      const before = requests.length;
      const [response] = await Promise.all([
        context.waitForEvent("response", r => r.url().startsWith(path) && new URL(r.url()).searchParams.get("q") === q),
        panel.click("#task-search-button"),
      ]);
      assert.equal(response.status(), 200);
      assert.deepEqual((await response.json()).items.map(item => item.id), matches ? [task.id] : []);
      await panel.waitFor(count => {
        const select = document.getElementById("receipt-task-select");
        return document.getElementById("tasks-status").textContent.startsWith(`Matches shown: ${count}.`) &&
          select.options.length === count + 1 && select.disabled === (count === 0);
      }, matches);
      assert.equal(requests.length, before + 1);
      assert.deepEqual(Object.fromEntries(requests.at(-1)), { limit: "50", q });
    }
    assert.equal(requests.length, 2, "Search is explicit and sensitive input must stay local");
  } finally {
    context.off("request", observe);
  }
}

// Only drop the response. The original worker POST must have returned a real
// RoundView from the loopback server before we disconnect it from the caller.
async function loseResponse({ cdp, base, panel }, url) {
  const workers = (await cdp.send("Target.getTargets")).targetInfos.filter(
    target => target.type === "service_worker" && target.url === `${base}background.js`);
  assert.equal(workers.length, 1);
  const paused = Promise.withResolvers();
  const { send, detach } = await attachTarget(cdp, workers[0].targetId, ({ method, params }) => {
    if (method === "Fetch.requestPaused" && params.request.method === "POST") paused.resolve(params);
  });
  let timeout;
  try {
    await send("Fetch.enable", { patterns: [{ urlPattern: url, requestStage: "Response" }] });
    await panel.click("#receipt-attach-task");
    const response = await Promise.race([paused.promise, new Promise((_, reject) => {
      timeout = setTimeout(() => reject(new Error("Missing committed attach response")), 15_000);
    })]);
    assert.equal(response.responseStatusCode, 200);
    assert.ok(!response.responseHeaders.some(h => h.name.toLowerCase() === "x-atrium-idempotent-replay"));
    const requestId = response.requestId;
    const { body, base64Encoded } = await send("Fetch.getResponseBody", { requestId });
    const round = JSON.parse(base64Encoded ? Buffer.from(body, "base64").toString("utf8") : body);
    await send("Fetch.failRequest", { requestId, errorReason: "ConnectionReset" });
    await panel.waitFor(() => document.getElementById("receipt-status").dataset.tone === "error" &&
      !document.getElementById("connect-button").disabled);
    assertScrubbed(await panel.text("#receipt-status"));
    return round;
  } finally {
    clearTimeout(timeout);
    await detach();
  }
}

async function checkLinked(panel, task, original, attached, history) {
  await panel.waitFor(title => document.getElementById("receipt-line").textContent.includes(`Task: ${title}`) &&
    !document.getElementById("connect-button").disabled && !document.getElementById("refresh-tasks").disabled, task.title);
  assert.equal(await panel.text("#receipt-count"), "Successful uploads in this project: 5");
  assert.ok(await panel.evaluate(() => document.getElementById("receipt-history").options.length === 5 &&
    ["receipt-create-task", "receipt-attach-task", "receipt-task-select"].every(id => {
      const control = document.getElementById(id);
      return control.disabled || !control.checkVisibility();
    })));
  const [linked, ...older] = await receipts(panel);
  assert.deepEqual(older, history);
  assert.deepEqual(linked, { ...original, task_id: task.id, task_title: task.title, task_round_id: attached.id });
}

export async function attachReceipt(browser, credentials, task) {
  const { serverUrl, projectId } = credentials;
  const { panel, context, page } = browser;
  const history = await receipts(panel);
  assert.equal(history.length, 4);
  assert.equal(history[0].task_id, task.id);
  await page.locator("h1").evaluate(el => { el.textContent = "Payment reviewed"; });
  const shot = await screenshot(browser, "Review the final payment state");
  await panel.waitFor(() => !document.getElementById("task-select").disabled &&
    !document.getElementById("submit-capture").disabled);
  assert.ok(await panel.evaluate(() => !document.getElementById("task-select").value &&
    !document.getElementById("create-task-checkbox").checked));
  const uploads = `${serverUrl}/api/v1/projects/${projectId}/captures`;
  const [submitted] = await Promise.all([
    context.waitForEvent("response", r => r.url() === uploads && r.request().method() === "POST"),
    panel.click("#submit-capture"),
  ]);
  assert.equal(submitted.status(), 200);
  const { capture, round } = await submitted.json();
  assert.equal(capture.media.sha256, `sha256:${shot.sha256}`);
  assert.equal(capture.round_id, round.id);
  assert.equal(capture.project_id, projectId);
  assert.equal(round.project_id, projectId);
  assert.equal(capture.task_id, null);
  assert.equal(round.task_id, null);
  assert.equal(round.capture_id, capture.id);
  assert.ok(!history.some(row => row.capture_id === capture.id || row.round_id === round.id));
  await panel.waitFor(id => document.getElementById("receipt-card").dataset.captureId === id &&
    !document.getElementById("connect-button").disabled, capture.id);
  assert.equal(await mediaDigest(panel, "atrium-screenshot-media", "png", shot.sha256), null);
  const [original, ...older] = await receipts(panel);
  assert.deepEqual(older, history);
  assert.deepEqual([original.draft_id, original.project_id, original.capture_id, original.round_id],
    [shot.id, projectId, capture.id, round.id]);
  assert.ok(!original.task_id && !original.task_round_id);
  assert.match(await panel.text("#receipt-line"), /No linked task recorded/);

  const url = `${serverUrl}/api/v1/captures/${capture.id}/attach`;
  const key = `extension-task:${capture.id}`;
  const posts = [];
  const observe = request => {
    if (request.method() === "POST" && request.url() === url) posts.push(request);
  };
  context.on("request", observe);
  try {
    await findTask(browser, credentials, task);
    await selectTarget(panel, task);
    const attached = await loseResponse(browser, url);
    assert.equal(posts.length, 1);
    assert.equal(posts[0].postDataJSON().task_id, task.id);
    assert.deepEqual([attached.project_id, attached.capture_id, attached.task_id, attached.round_number, attached.previous_round_id],
      [projectId, capture.id, task.id, 3, history[0].round_id]);
    assert.match(attached.id, /^[0-9a-f-]{36}$/);
    assert.notEqual(attached.id, round.id);
    await panel.reload();
    await selectTarget(panel, task);
    assert.deepEqual(await receipts(panel), [original, ...history]);
    const [replay] = await Promise.all([
      context.waitForEvent("response", r => r.url() === url && r.request().method() === "POST"),
      panel.click("#receipt-attach-task"),
    ]);
    assert.equal(posts.length, 2);
    assert.deepEqual(posts[1].postDataJSON(), posts[0].postDataJSON());
    assert.deepEqual(await Promise.all(posts.map(post => post.headerValue("idempotency-key"))), [key, key]);
    assert.equal(replay.status(), 200);
    assert.equal(await replay.headerValue("x-atrium-idempotent-replay"), "true");
    assert.deepEqual(await replay.json(), attached);
    await checkLinked(panel, task, original, attached, history);
    await panel.reload();
    await checkLinked(panel, task, original, attached, history);
    await verifyDiscussion(browser, credentials, task, attached, original);
    await checkLinked(panel, task, original, attached, history);
    assert.equal(posts.length, 2);
    console.log("Attach: lost committed response, same-key replay, original and task rounds, five receipts and locked actions verified.");
  } finally {
    context.off("request", observe);
  }
}
