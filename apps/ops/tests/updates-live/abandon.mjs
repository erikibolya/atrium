// Launched by p3_09_ops_browser.rs against its disposable Axum instance.
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const { chromium, expect } = createRequire(new URL("../../../desktop/package.json", import.meta.url))("@playwright/test");
const [, , port, worker, job, entry] = process.argv;
assert.ok(entry === "table" || entry === "worker");
assert.match(port, /^\d+$/);
const origin = `http://127.0.0.1:${port}`;
const login = "/api/v1/auth/login";
const list = "/api/v1/ops/updates";
const detail = `${list}/${job}`;
const abandon = `${detail}/abandon`;
const workerPath = `/api/v1/ops/workers/${worker}`;
function checkHistory({ items }, status) {
  if (entry === "worker") {
    assert.equal(items.length, 50);
    assert.ok(items.every(item => item.job_id !== job && item.worker_id !== worker && item.status === "restarted"));
  } else {
    assert.equal(items.length, 1);
    assert.equal(items[0].job_id, job);
    assert.equal(items[0].status, status);
  }
}
const browser = await chromium.launch({ channel: "chromium" });
try {
  const page = await browser.newPage({ baseURL: origin, serviceWorkers: "block", locale: "en-US" });
  page.setDefaultTimeout(10_000);
  const read = (path, method = "GET") => page.waitForResponse(response =>
    new URL(response.url()).pathname === path && response.request().method() === method
  ).then(response => {
    assert.equal(response.status(), 200, path);
    return response.json();
  });
  let posts = 0;
  let committed = false;
  let unexpected = 0;
  let installed;
  await page.route("**/*", async route => {
    const request = route.request();
    const url = new URL(request.url());
    if (url.origin === origin) {
      if (request.method() === "GET" || (request.method() === "POST" && url.pathname === login)) {
        return route.continue();
      }
      if (request.method() === "POST" && url.pathname === abandon && ++posts === 1) {
        // Check only the public confirmation fields; never log auth headers or cookies.
        const body = request.postDataJSON();
        assert.deepEqual(Object.keys(body).sort(), ["attempt", "expected_status", "sha256", "worker_id", "worker_stopped"]);
        assert.equal(body.worker_id, worker);
        assert.equal(body.expected_status, "installed");
        assert.equal(body.attempt, 1);
        assert.equal(body.sha256, installed.sha256);
        assert.equal(body.worker_stopped, true);
        const response = await route.fetch({ maxRetries: 0, maxRedirects: 0 }).catch(() => null);
        assert.equal(response?.status(), 200);
        const receipt = await response.json();
        assert.equal(receipt.job_id, job);
        assert.equal(receipt.status, "failed");
        assert.equal(receipt.last_error_code, "operator_abandoned");
        committed = true;
        return route.abort("connectionreset");
      }
    }
    unexpected++;
    return route.abort();
  });

  await page.goto("/ops/");
  await page.getByLabel("Email").fill(process.env.OPS_FIXTURE_EMAIL);
  await page.getByLabel("Password", { exact: true }).fill(process.env.OPS_FIXTURE_PASSWORD);
  await Promise.all([
    read(login, "POST"), read("/api/v1/ops/overview"),
    page.getByRole("button", { name: "Sign in", exact: true }).click(),
  ]);
  const [history] = await Promise.all([
    read(list),
    page.getByRole("navigation").getByRole("button", { name: "Workers & services" }).click(),
  ]);
  checkHistory(history, "installed");
  const updates = page.getByTestId("worker-updates");
  const selected = page.getByTestId("worker-detail");
  const inspect = container => container.getByRole("button", { name: `Inspect update job: ${job}`, exact: true });
  if (entry === "worker") {
    await expect(updates.locator("tr[data-job-id]")).toHaveCount(50);
    await expect(inspect(updates)).toHaveCount(0);
    const [active] = await Promise.all([
      read(workerPath),
      page.getByRole("button", { name: "Inspect worker: P309 Test Worker", exact: true }).click(),
    ]);
    await expect(selected.getByText(worker, { exact: true })).toBeVisible();
    assert.equal(active.active_update_job_id, job);
    assert.equal(active.update_recovery_available, true);
  } else {
    await expect(updates.getByText("Installed", { exact: true })).toBeVisible();
  }
  const [initial, offline] = await Promise.all([
    read(detail), read(workerPath),
    inspect(entry === "worker" ? selected : updates).click(),
  ]);
  installed = initial;
  assert.equal(installed.status, "installed");
  assert.equal(installed.worker_id, worker);
  assert.equal(offline.worker_id, worker);
  assert.equal(offline.status, "offline");
  const dialog = page.getByRole("dialog");
  const confirm = dialog.getByRole("checkbox", { name: /local receipts.*stopped.*failed/i });
  const submit = dialog.getByRole("button", { name: "Mark as failed" });
  await expect(dialog.getByText(/binary.*pending/i)).toBeVisible();
  await expect(submit).toBeDisabled();
  await confirm.check();
  assert.equal(posts, 0);
  await submit.click();
  await expect(dialog.getByRole("alert")).toContainText("The result could not be confirmed");
  assert.ok(committed);
  await expect(confirm).toHaveCount(0);
  await expect(submit).toHaveCount(0);
  const [failed, refreshed, recovered] = await Promise.all([
    read(detail), read(list),
    entry === "worker" ? read(workerPath) : undefined,
    dialog.getByRole("button", { name: "Reload job" }).click(),
  ]);
  assert.equal(failed.job_id, job);
  assert.equal(failed.status, "failed");
  checkHistory(refreshed, "failed");
  await expect(dialog.getByText("operator_abandoned")).toBeVisible();
  await expect(confirm).toHaveCount(0);
  await expect(submit).toHaveCount(0);
  if (entry === "worker") {
    assert.equal(recovered.worker_id, worker);
    assert.equal(recovered.active_update_job_id, undefined);
    assert.equal(recovered.update_recovery_available, false);
    await dialog.getByRole("button", { name: "Close", exact: true }).click();
    await expect(dialog).toHaveCount(0);
    await expect(selected.getByText(worker, { exact: true })).toBeVisible();
    await expect(inspect(selected)).toHaveCount(0);
    await expect(updates.locator("tr[data-job-id]")).toHaveCount(50);
    await expect(inspect(updates)).toHaveCount(0);
  } else {
    await expect(updates.getByText("Failed", { exact: true })).toBeVisible();
  }
  assert.equal(posts, 1);
  assert.equal(unexpected, 0);
} finally {
  await browser.close();
}
