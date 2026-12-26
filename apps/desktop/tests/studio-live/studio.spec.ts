import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";

test("Studio recovers a lost creation response, retries generation and reopens both preview rounds", async ({ page }) => {
  const binary = process.env.ATRIUM_STUDIO_TEST_BINARY;
  if (!binary) throw new Error("Studio fixture was not built");
  const server = spawn(binary, ["studio_worker_uploads", "--nocapture", "--test-threads=1"], {
    cwd: fileURLToPath(new URL("../../../../crates/atrium-server/", import.meta.url)),
    env: { ...process.env, ATRIUM_STUDIO_BROWSER: "1" },
    stdio: ["ignore", "pipe", "inherit"],
  });
  const closed = new Promise<number | null>((resolve, reject) => {
    server.once("close", resolve);
    server.once("error", reject);
  });
  const lines = createInterface({ input: server.stdout });
  let url: string | undefined;
  for await (const line of lines) {
    url = /^STUDIO_TEST_URL=(http:\/\/127\.0\.0\.87:\d+)$/.exec(line)?.[1];
    if (url) break;
  }
  if (!url) throw new Error(`Studio fixture unavailable (exit ${await closed}); check TEST_DATABASE_URL`);
  const errors: string[] = [];
  page.on("response", (response) => {
    if (response.status() < 400 || !response.url().startsWith(`${url}/api/`)) return;
    errors.push(`${response.request().method()} ${new URL(response.url()).pathname}: ${response.status()}`);
  });
  let completed = false;
  try {
    // Drop the reply *after* the real server commits. Both submissions must reach
    // the same study; the Rust fixture also counts worker calls, rounds and variants.
    let committed: { key: string | null; id: string; project: string } | undefined;
    await page.route("**/design/studies", async (route) => {
      if (committed || route.request().method() !== "POST") return route.continue();
      const response = await route.fetch();
      expect(response.status()).toBe(200);
      const study = await response.json();
      committed = {
        key: await route.request().headerValue("idempotency-key"),
        id: study.id,
        project: study.project_id,
      };
      await route.abort("connectionreset");
    });
    await page.goto(url);
    await page.locator("[data-studies-new]").click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Study title").fill("Checkout preview");
    await dialog.getByLabel("Brief").fill("Compare a compact checkout with guided shipping.");
    const create = dialog.getByRole("button", { name: "Create study" });
    await create.click();
    await expect(dialog.getByRole("alert")).toContainText("Check your connection");
    expect(committed?.key).toBeTruthy();
    expect(committed?.id).toBeTruthy();
    await page.keyboard.press("Escape");
    await expect(page.getByText("Unsent draft")).toBeVisible();
    await page.locator("[data-studies-new]").click();
    await expect(dialog.getByLabel("Study title")).toHaveValue("Checkout preview");
    await expect(dialog.getByLabel("Brief")).toHaveValue("Compare a compact checkout with guided shipping.");
    const secondResponse = page.waitForResponse(response =>
      response.request().method() === "POST" && response.url().endsWith("/design/studies"));
    await create.click();
    const replay = await secondResponse;
    expect(replay.status()).toBe(200);
    expect(await replay.request().headerValue("idempotency-key")).toBe(committed?.key);
    expect(await replay.headerValue("x-atrium-idempotent-replay")).toBe("true");
    expect((await replay.json()).id).toBe(committed?.id);
    await expect(page.locator('[data-studio-module][data-update-pending="true"]')).toHaveCount(0);
    await expect(page.locator("[data-generation-failure]")).toContainText("generation_invalid");
    await expect.soft(page.locator('[data-studio-notice="studio.studies.created"]')).toHaveCount(0, { timeout: 1000 });
    await page.getByRole("button", { name: "Back to studies" }).click();
    const filter = page.getByLabel("Filter by status");
    const open = page.getByRole("button", { name: "Open study Checkout preview" });
    await page.getByLabel("Search studies").fill("checkout");
    await filter.selectOption("failed");
    await expect(filter.locator("option:checked")).toHaveText("Generation failed");
    await expect(open).toHaveAttribute("data-study-state", "generation_failed");
    await open.click();
    await page.getByRole("button", { name: "Retry generation" }).click();
    const variants = page.locator("[data-variant-strip] [data-variant-id]");
    await expect(variants).toHaveCount(3);
    await expect.soft(page.locator('button[data-media-mode="preview"]')).toHaveText("HTML preview", { timeout: 1000 });
    const preview = page.frameLocator("iframe[data-preview-frame]");
    const check = async (round: number, title: string, fontSize: number) => {
      await expect(page.locator("iframe[data-preview-frame]")).toHaveAttribute("sandbox", "");
      await expect(preview.locator("body")).toContainText(`CHECKOUT / ${round}`);
      await expect(preview.locator("h1")).toHaveText(title);
      await expect(preview.locator("h1")).toHaveCSS("font-size", `${fontSize}px`);
      await expect(preview.locator("script")).toHaveCount(0);
    };
    const first = await variants.first().getAttribute("data-variant-id");
    await check(1, "Compact order", 31);
    await variants.nth(1).click();
    await check(1, "Guided checkout", 36);
    await variants.nth(2).click();
    await check(1, "Order summary", 41);
    // Reproduce a stopped project on the real server. Only a manager's explicit
    // confirmation may allow this next round to start.
    const loop = `/api/v1/projects/${committed!.project}/loop`;
    const stopped = await page.evaluate(async path => {
      const { csrf_token } = await (await fetch("/api/v1/auth/session")).json();
      const { revision } = await (await fetch(path)).json();
      const response = await fetch(`${path}/stop`, {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf_token },
        body: JSON.stringify({ expected_revision: revision }),
      });
      return (await response.json()).state;
    }, loop);
    expect(stopped).toBe("stopped");
    await page.getByRole("button", { name: "Generate again" }).click();
    const run = page.getByRole("button", { name: "Run this preview only" });
    await run.click();
    await expect(dialog).toContainText("Checkout preview");
    await expect(dialog).toContainText("15 minutes");
    await dialog.getByRole("button", { name: "Cancel" }).click();
    const readLoop = async () => (await page.request.get(`${url}${loop}`)).json();
    expect((await readLoop()).state).toBe("stopped");
    await run.click();
    const resumed = page.waitForResponse(response => response.url().endsWith("/loop/resume"));
    await dialog.getByRole("button", { name: "Run preview" }).click();
    const result = await resumed;
    expect(result.status()).toBe(200);
    const approved = await result.json();
    expect(approved.only_generation_job_id).toBeTruthy();
    expect(approved.only_task_id).toBeUndefined();
    expect(approved.state).toBe("active");
    await check(2, "Compact order", 31);
    await expect.poll(async () => (await readLoop()).state).toBe("paused");
    expect((await readLoop()).only_generation_job_id).toBe(approved.only_generation_job_id);
    await expect.soft(page.locator('[data-studio-notice="studio.generation.requested"]')).toHaveCount(0, { timeout: 1000 });
    await expect.soft(page.locator("[data-generation-variants-ready]")).toHaveText("3 generated variants ready", { timeout: 1000 });
    const second = await variants.first().getAttribute("data-variant-id");
    expect(second).not.toEqual(first);
    await page.reload();
    await filter.selectOption("failed");
    await expect(page.getByText("No matching design studies.")).toBeVisible();
    await expect(open).toHaveCount(0);
    await filter.selectOption("awaiting_decision");
    await expect(open).toHaveAttribute("data-study-state", "variants_ready");
    await open.click();
    await check(2, "Compact order", 31);
    expect(await variants.first().getAttribute("data-variant-id")).toEqual(second);
    await page.getByRole("combobox", { name: "Round" }).selectOption({ index: 0 });
    await check(1, "Compact order", 31);
    expect(await variants.first().getAttribute("data-variant-id")).toEqual(first);
    await page.getByRole("button", { name: "Compare grid" }).click();
    await expect(page.locator('[data-preview-state="loaded"] iframe')).toHaveCount(3);

    // The test project has no implementation tasks. Even with an empty queue
    // the restriction must stay visible and require a new, interactive decision.
    await page.setViewportSize({ width: 680, height: 640 });
    await page.goto(`${url}/?hub`);
    const hold = page.locator('[data-ready-wait-cause="preview_paused"]');
    await hold.locator("summary").click();
    const resumeQueue = hold.getByRole("button", { name: "Resume project queue…" });
    await resumeQueue.click();
    const minutes = dialog.getByRole("spinbutton");
    const confirm = dialog.getByRole("button", { name: "Resume all eligible work" });
    await expect(confirm).toBeDisabled();
    await minutes.fill("5");
    await expect(confirm).toBeEnabled();
    expect(await dialog.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
    await page.keyboard.press("Escape");
    await expect(resumeQueue).toBeFocused();
    const held = await readLoop();
    expect(held.state).toBe("paused");
    expect(held.only_generation_job_id).toBe(approved.only_generation_job_id);
    await resumeQueue.click();
    await expect(minutes).toHaveValue("");
    await minutes.fill("5");
    let posts = 0;
    let deadline: string | undefined;
    await page.route("**/loop/resume", async route => {
      posts++;
      const request = route.request().postDataJSON();
      deadline = request.deadline_at;
      expect(request).toEqual({ expected_revision: held.revision, resume_all_tasks: true, deadline_at: deadline });
      const response = await route.fetch();
      expect(response.status()).toBe(200);
      await route.abort("connectionreset");
    });
    await confirm.click();
    await expect(hold).toHaveCount(0);
    await expect(dialog).toHaveCount(0);
    await page.reload();
    await expect(page.getByRole("region", { name: "Board" })).toBeVisible();
    await expect(hold).toHaveCount(0);
    expect(posts).toBe(1);
    const restored = await readLoop();
    expect(restored).toMatchObject({ state: "active", revision: held.revision + 1, deadline_at: deadline });
    expect(restored.only_generation_job_id).toBeUndefined();
    expect(restored.only_task_id).toBeUndefined();
    completed = true;
  } finally {
    const response = await page.request.post(`${url}/finish`, { headers: { "X-Studio-Fixture": "1" } });
    const exit = await closed;
    if (!completed) console.error("Studio fixture exit", exit, "HTTP failures:", errors.slice(-12));
    else {
      expect(response.status()).toBe(204);
      expect(exit).toBe(0);
    }
  }
});
