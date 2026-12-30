// From the repo root, after building shared packages: node apps/ops/tests/e2e/access.mjs
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import { checkStartup } from "./startup.mjs";

const { chromium, expect } = createRequire(new URL("../../../desktop/package.json", import.meta.url))("@playwright/test");
const root = fileURLToPath(new URL("../../", import.meta.url));
const { output } = await build({
  root,
  logLevel: "error",
  build: { write: false, rolldownOptions: { input: `${root}tests/e2e/access.html` } },
});
const origin = "http://ops.test/ops/";
const files = new Map(output.map(file => [origin + file.fileName, file]));
const browser = await chromium.launch({ executablePath: process.env.ATRIUM_RENDERER_BROWSER_BIN });
try {
  await checkStartup(browser, expect, root);
  // 720×800 at 200% zoom has a 360×400 CSS viewport and a 2× pixel ratio.
  for (const [width, height, deviceScaleFactor] of [[360, 400, 2], [1440, 900, 1]]) {
    const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor, serviceWorkers: "block" });
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    await page.route("**/*", route => {
      const file = files.get(route.request().url());
      if (!file) {
        errors.push(route.request().url());
        return route.abort();
      }
      const contentType = file.type === "chunk" ? "text/javascript" :
        file.fileName.endsWith(".css") ? "text/css" : "text/html";
      return route.fulfill({ contentType, body: file.type === "chunk" ? file.code : file.source });
    });
    await page.goto(origin + "tests/e2e/access.html");
    const tabs = page.getByRole("tab");
    const audit = page.getByRole("tab", { name: "Audit events" });
    const rail = page.getByRole("navigation");
    const auditButton = rail.getByRole("button", { name: "Audit" });
    const accessButton = rail.getByRole("button", { name: "Tokens & sessions" });
    await expect(tabs).toHaveCount(6);
    const rows = await tabs.evaluateAll(items => items.map(item => {
      const rect = item.getBoundingClientRect();
      const hit = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
      if (!item.contains(hit) || rect.left < 0 || rect.right > innerWidth || rect.bottom > innerHeight) {
        throw new Error(`Clipped tab: ${item.textContent} ${JSON.stringify(rect)}`);
      }
      return rect.top;
    }));
    assert.equal(new Set(rows).size > 1, width === 360);

    await tabs.first().focus();
    await page.keyboard.press("End");
    await expect(audit).toBeFocused();
    await expect(auditButton).toHaveAttribute("aria-current", "page");
    const panel = page.getByRole("tabpanel", { name: "Audit events" });
    const last = panel.getByText("fixture.event.47", { exact: true });
    await last.waitFor();
    assert.ok(await panel.evaluate(el => el.clientHeight > 0 && el.scrollHeight > el.clientHeight));
    await last.scrollIntoViewIfNeeded();
    await expect(last).toBeInViewport({ ratio: 0.9 });
    assert.ok(await panel.evaluate(el => el.scrollTop > 0));

    await page.keyboard.press("ArrowLeft");
    await expect(page.getByRole("tab", { name: "Sessions" })).toBeFocused();
    await expect(accessButton).toHaveAttribute("aria-current", "page");
    await expect(page.getByRole("tab", { name: "Sessions" })).toBeInViewport({ ratio: 1 });
    // Playwright's click auto-scroll can mask a rail clipped by the shell.
    await rail.hover();
    await page.mouse.wheel(0, height);
    await expect(auditButton).toBeInViewport({ ratio: 1 });
    await auditButton.click();
    await expect(page.locator("#ops-main")).toBeFocused();
    await expect(audit).toHaveAttribute("aria-selected", "true");
    await expect(last).toBeAttached();
    await accessButton.click();
    await expect(tabs.first()).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Tab");
    await expect(tabs.first()).toBeFocused();
    assert.deepEqual(errors, []);
    console.log(`Ops access ${width}×${height} @${deviceScaleFactor}x passed`);
    for (const locale of ["en", "cs"]) {
      await page.goto("about:blank");
      await page.goto(origin + `tests/e2e/access.html#workers-${locale}`);
      await checkWorkers(page, locale);
      await page.goto("about:blank");
      await page.goto(origin + `tests/e2e/access.html#workers-detail-${locale}`);
      const workers = page.getByTestId("ops-workers");
      const cs = locale === "cs";
      await workers.getByRole("button", { name: `${cs ? "Zobrazit workera" : "Inspect worker"}: wsl-worker-1` }).click();
      const detail = workers.getByTestId("worker-detail");
      const active = detail.getByRole("button", {
        name: `${cs ? "Prozkoumat úlohu aktualizace" : "Inspect update job"}: 0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a10`,
        exact: true,
      });
      await active.focus();
      await page.keyboard.press("Enter");
      await expect(page.getByTestId("update-job-detail-dialog").getByRole("checkbox")).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(active).toBeFocused();
      await checkAbandon(page, workers, cs, true);
      assert.deepEqual(errors, []);
      console.log(`Ops workers ${locale} ${width}×${height} @${deviceScaleFactor}x passed`);
    }
    await page.close();
  }
} finally {
  await browser.close();
}

async function checkWorkers(page, locale) {
  const cs = locale === "cs";
  const workers = page.getByTestId("ops-workers");
  const detail = workers.getByTestId("worker-detail");
  const name = `build-${"longname".repeat(12)}-02`;
  const inspect = workers.getByRole("button", { name: `${cs ? "Zobrazit workera" : "Inspect worker"}: ${name}` });
  const back = workers.getByRole("button", { name: cs ? "Zpět na seznam workerů" : "Back to worker list" });
  const filter = workers.getByLabel(cs ? "Filtrovat podle názvu nebo commitu" : "Filter by name or commit");
  const revokeName = cs ? "Zrušit workera" : "Revoke worker";
  const revoke = detail.getByRole("button", { name: revokeName });
  const update = detail.getByRole("button", { name: cs ? "Vyžádat aktualizaci" : "Request update" });
  const focused = async element => {
    await expect(element).toBeFocused();
    await expect(element).toBeInViewport({ ratio: 0.99, timeout: 1500 });
    assert.ok(await element.evaluate(el => {
      const rect = el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
    }), "Focused control is obscured");
  };
  await inspect.focus();
  await focused(inspect);
  await page.keyboard.press("Enter");
  await expect(detail).toContainText(name);
  await focused(back);
  await expect(detail).toContainText(cs ? "Při vypouštění může worker dokončit" : "Draining lets active work finish");
  await expect(detail).toContainText(cs ? "Zastaralý build neznamená" : "A stale build does not mean");
  await expect(detail).toContainText(cs ? "Commit buildu se liší" : "Build commit mismatch");
  await expect(detail).toContainText(cs ? "Hlášená hodnota: deadbeef" : "Reported: deadbeef");
  for (const element of [workers, detail, detail.locator("..")]) {
    const overflow = await element.evaluate(el => {
      if (el.scrollWidth <= el.clientWidth + 1) return null;
      const right = el.getBoundingClientRect().right;
      return [el.className, el.scrollWidth, el.clientWidth, ...Array.from(el.querySelectorAll("*"))
        .filter(child => child.getBoundingClientRect().right > right + 1)
        .slice(0, 5).map(child => [child.tagName, child.getAttribute("class"), getComputedStyle(child).overflowWrap])];
    });
    assert.equal(overflow, null, "Workers horizontal overflow");
  }
  await page.keyboard.press("Tab");
  await focused(update);
  await page.keyboard.press("Enter");
  const schedule = page.getByTestId("schedule-update-dialog");
  await expect(schedule.getByRole("checkbox", { name })).toBeChecked();
  await expect(schedule.getByRole("checkbox", { name: "wsl-worker-1" })).not.toBeChecked();
  assert.ok(await schedule.evaluate(el => el.scrollWidth <= el.clientWidth + 1), "Schedule horizontal overflow");
  await page.keyboard.press("Escape");
  await expect(schedule).toHaveCount(0);
  await focused(update);
  await page.keyboard.press("Tab");
  await focused(revoke);
  await page.keyboard.press("Enter");
  const dialog = page.getByTestId("reasoned-action-dialog");
  const target = dialog.locator('[data-slot="action-target"]');
  await expect(target).toContainText(name);
  await expect(dialog).toContainText(cs ? "Vazebné agentní tokeny" : "Bound agent tokens");
  await focused(dialog.locator("[data-action-cancel]"));
  await page.keyboard.press("Tab");
  await focused(dialog.locator("[data-action-confirm]"));
  await page.keyboard.press("Shift+Tab");
  await focused(dialog.locator("[data-action-cancel]"));
  await expect(dialog).toBeInViewport({ ratio: 0.99 });
  assert.ok(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth + 1), "Dialog horizontal overflow");
  await page.keyboard.press("Shift+Tab");
  await focused(dialog.locator("[data-action-note]"));
  await page.keyboard.press("Shift+Tab");
  await focused(dialog.locator("[data-action-reason]"));
  await target.scrollIntoViewIfNeeded();
  await expect(target).toBeInViewport({ ratio: 0.99 });
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await focused(revoke);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await focused(back);
  await page.keyboard.press("Enter");
  await focused(inspect);
  await page.keyboard.press("Tab");
  const rowAction = workers.locator("tr").filter({ hasText: name }).getByRole("button", { name: revokeName });
  await focused(rowAction);
  await page.keyboard.press("Enter");
  await expect(target).toContainText(name);
  await focused(dialog.locator("[data-action-cancel]"));
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await focused(rowAction);
  await filter.fill("wsl-worker-1");
  await expect(detail).toHaveCount(0);
  await expect(inspect).toHaveCount(0);
  await expect(workers.getByRole("button", { name: revokeName })).toHaveCount(1);
  await filter.clear();
  await expect(inspect).toHaveAttribute("aria-pressed", "false");
  assert.deepEqual(await page.evaluate(() => window.workerCalls.filter(call =>
    ["revokeWorker", "scheduleUpdate", "updateWorkerCapacity"].includes(call.method))), []);
  await checkAbandon(page, workers, cs);
}

async function checkAbandon(page, workers, cs, fromDetail = false) {
  const inspect = workers.getByRole("button", { name: cs ? /Prozkoumat úlohu aktualizace/ : /Inspect update job/ });
  await inspect.focus();
  await expect(inspect).toBeInViewport({ ratio: 0.99 });
  await page.keyboard.press("Enter");
  const update = page.getByTestId("update-job-detail-dialog");
  const abandon = update.getByRole("button", { name: cs ? "Označit jako selhané" : "Mark as failed" });
  await expect(abandon).toBeDisabled();
  const consent = update.getByRole("checkbox");
  await expect(update.getByRole("heading").first()).toBeInViewport({ ratio: 0.99 });
  await page.keyboard.press("Tab");
  await expect(consent).toBeFocused();
  await expect(consent).toBeInViewport({ ratio: 0.99 });
  await expect(consent.locator("..")).toBeInViewport({ ratio: 0.99 });
  await page.keyboard.press("Space");
  await page.keyboard.press("Tab");
  await expect(abandon).toBeFocused();
  await expect(abandon).toBeInViewport({ ratio: 0.99 });
  assert.ok(await update.evaluate(el => el.scrollWidth <= el.clientWidth), "Update dialog horizontal overflow");
  await page.keyboard.press("Enter");
  await expect(update).toContainText("operator_abandoned");
  await page.keyboard.press("Escape");
  if (fromDetail) {
    await expect(workers.getByTestId("worker-detail")).toBeVisible();
    await expect(inspect).toHaveCount(0);
    const back = workers.getByRole("button", { name: cs ? "Zpět na seznam workerů" : "Back to worker list" });
    await expect(back).toBeFocused();
    await expect(back).toBeInViewport({ ratio: 0.99 });
  } else {
    await expect(workers.locator("[data-job-id] [data-state=failed]")).toHaveCount(1);
    await expect(inspect).toBeFocused();
    await expect(inspect).toBeInViewport({ ratio: 0.99 });
  }
  assert.equal(await page.evaluate(() => window.workerCalls.filter(c => c.method === "abandonUpdate").length), 1);
}
