import assert from "node:assert/strict";
import { assertScrubbed, mediaDigest, screenshot } from "./capture.mjs";
import { choose } from "./receipts.mjs";

export async function uploadToExistingTask(browser, { serverUrl, projectId }, previous, { id: task, title }, intake) {
  const { panel, context } = browser;
  assert.match(task, /^[0-9a-f-]{36}$/);
  assert.equal(previous[2].task_id, task);
  assert.equal(previous[2].capture_id, intake.capture_id);
  assert.notEqual(previous[2].round_id, intake.id);
  const shot = await screenshot(browser, "Recheck the payment button");
  await panel.waitFor(({ task, title }) => {
    const select = document.getElementById("task-select");
    return !select.disabled && select.value === "" && select.options.length === 2 &&
      select.options[1].value === task && select.options[1].textContent === title;
  }, { task, title });
  for (const target of [task, null, task]) {
    await choose(panel, "#task-select", target ? "next" : "previous", target ?? "");
    await panel.waitFor(async ({ id, target, projectId }) => {
      const store = (await chrome.storage.local.get("atrium.drafts.v1"))["atrium.drafts.v1"];
      const draft = store.drafts.find(row => row.draft_id === id);
      return draft?.project_id === projectId && draft.task_id === target;
    }, { id: shot.id, target, projectId });
  }
  await panel.reload();
  await panel.waitFor(task => document.getElementById("task-select").value === task &&
    !document.getElementById("submit-capture").disabled, task);
  assert.ok(await panel.evaluate(() => !document.getElementById("create-task-checkbox").checked));
  const url = `${serverUrl}/api/v1/projects/${projectId}/captures`;
  const [response] = await Promise.all([
    context.waitForEvent("response", r => r.url() === url && r.request().method() === "POST"),
    panel.click("#submit-capture"),
  ]);
  assert.equal(response.status(), 200);
  const { capture, round } = await response.json();
  assert.equal(capture.task_id, task);
  assert.equal(round.task_id, task);
  assert.equal(round.capture_id, capture.id);
  assert.equal(round.round_number, 2);
  assert.equal(round.previous_round_id, intake.id);
  assert.equal(capture.media.sha256, `sha256:${shot.sha256}`);
  assert.ok(!previous.some(row => row.capture_id === capture.id || row.round_id === round.id));
  await panel.waitFor(id => document.getElementById("receipt-card").dataset.captureId === id &&
    !document.getElementById("connect-button").disabled, capture.id);
  await panel.reload();
  await panel.waitFor(title => document.getElementById("receipt-line").textContent.includes(`Task: ${title}`), title);
  assert.equal(await panel.text("#receipt-count"), "Successful uploads in this project: 4");
  assert.equal(await mediaDigest(panel, "atrium-screenshot-media", "png", shot.sha256), null);
  const stored = await panel.evaluate(async () => {
    const items = await chrome.storage.local.get(["atrium.receipts.v1", "atrium.queue.v1", "atrium.drafts.v1"]);
    return {
      receipts: items["atrium.receipts.v1"].receipts,
      queued: items["atrium.queue.v1"].items.length,
      drafts: items["atrium.drafts.v1"].drafts.length,
    };
  });
  assertScrubbed(JSON.stringify(stored));
  const { receipts: [latest, ...history], queued, drafts } = stored;
  assert.deepEqual([queued, drafts], [0, 0]);
  assert.deepEqual(history, previous);
  assert.deepEqual([latest.kind, latest.draft_id, latest.project_id, latest.task_id, latest.capture_id, latest.round_id],
    ["screenshot", shot.id, projectId, task, capture.id, round.id]);
  const line = await panel.text("#receipt-line");
  assert.ok(line.endsWith(`Task: ${title} · Capture: ${capture.id} · Round: ${round.id}`));
  for (const index of [1, 2, 3]) {
    await choose(panel, "#receipt-history", "next", String(index));
    const text = await panel.text("#receipt-line");
    assert.ok(text.endsWith(index === 3 ? `Task: ${title}` : "No linked task recorded"));
    assert.ok(await panel.evaluate(() => document.getElementById("receipt-read-only").checkVisibility() &&
      !document.getElementById("receipt-actions").checkVisibility()));
  }
  console.log("Existing task: changed destination, reloaded, uploaded a second PNG and verified four receipts.");
}
