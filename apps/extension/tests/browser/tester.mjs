import assert from "node:assert/strict";
import { mediaDigest, screenshot } from "./capture.mjs";
import { choose } from "./receipts.mjs";

export async function verifyTester(browser, { serverUrl, testerToken, projectId }, accountId, task) {
  const { page, context, panel } = browser;
  assert.ok(await panel.evaluate(() => document.getElementById("receipt-card").hidden &&
    document.getElementById("project-role").textContent.includes("tester") &&
    !document.getElementById("receipt-comments-list").textContent));
  assert.match(await panel.text("#destination-access"), /project role/);
  const requests = [];
  const observe = r => {
    if (r.url().startsWith(`${serverUrl}/api/v1/`) && r.method() === "POST") requests.push(new URL(r.url()).pathname);
  };
  context.on("request", observe);
  try {
    await page.locator("h1").evaluate(el => { el.textContent = "Tester verification"; });
    const shot = await screenshot(browser, "Tester project intake");
    assert.ok(await panel.evaluate(() => ["task-select", "task-search-button", "create-task-checkbox"]
      .every(id => document.getElementById(id).disabled) && !document.getElementById("submit-capture").disabled));
    const projectPath = `/api/v1/projects/${projectId}/captures`;
    const [submitted] = await Promise.all([
      context.waitForEvent("response", r => r.url() === `${serverUrl}${projectPath}` && r.request().method() === "POST"),
      panel.click("#submit-capture"),
    ]);
    assert.equal(submitted.status(), 200);
    const { capture, round } = await submitted.json();
    assert.equal(capture.created_by.id, accountId);
    assert.equal(capture.media.sha256, `sha256:${shot.sha256}`);
    assert.equal(capture.task_id, null);
    assert.equal(round.task_id, null);
    await panel.waitFor(id => document.getElementById("receipt-card").dataset.captureId === id &&
      !document.getElementById("connect-button").disabled, capture.id);
    assert.equal(await mediaDigest(panel, "atrium-screenshot-media", "png", shot.sha256), null);
    assert.equal(await panel.text("#receipt-count"), "Successful uploads in this project: 1");
    assert.ok(await panel.evaluate(() => ["receipt-create-task", "receipt-task-select", "receipt-attach-task"]
      .every(id => document.getElementById(id).disabled) && !document.getElementById("chat-open").checkVisibility() &&
      document.getElementById("receipt-comments-target").value === "round" &&
      document.getElementById("receipt-comments-target").options.length === 1));
    await choose(panel, "#language-select", "next", "cs");
    assert.match(await panel.text("#destination-access"), /role v projektu/);
    assert.ok(await panel.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await panel.fill("#receipt-comments-body", "Tester round feedback");
    const commentPath = `/api/v1/rounds/${round.id}/comments`;
    const [comment] = await Promise.all([
      context.waitForEvent("response", r => r.url() === `${serverUrl}${commentPath}` && r.request().method() === "POST"),
      panel.click("#receipt-comments-send"),
    ]);
    assert.equal(comment.status(), 200);
    assert.equal((await comment.json()).author_account_id, accountId);
    await panel.waitFor(() => document.getElementById("receipt-comments-status").textContent === "Komentář byl odeslán.");
    await choose(panel, "#language-select", "previous", "en");
    assert.deepEqual(requests, [projectPath, commentPath]);
    // Exercise server authorization independently of the disabled controls.
    for (const [action, payload] of [["task", { title: "Not permitted" }], ["attach", { task_id: task.id }]]) {
      const response = await fetch(`${serverUrl}/api/v1/captures/${capture.id}/${action}`, {
        method: "POST", redirect: "error", body: JSON.stringify(payload),
        headers: { authorization: `Bearer ${testerToken}`, "content-type": "application/json",
          "idempotency-key": `extension-task:${capture.id}` },
      });
      assert.equal(response.status, 403);
      assert.equal((await response.json()).error.code, "forbidden");
    }
    console.log("Tester: isolated profile, project capture, Czech comment, disabled task actions and two server denials verified.");
  } finally {
    context.off("request", observe);
  }
}
