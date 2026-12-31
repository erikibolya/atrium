import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { expect, test, type Locator, type Page } from "@playwright/test";

async function withStudioServer(
  page: Page, scenario: "1" | "capture" | "handoff" | "backlog" | "review" | "delivery" |
    "proof" | "video" | "confirm" | "stop" | "stop-uncertain",
  perform: (url: string) => Promise<void>,
) {
  const proof = ["proof", "video", "confirm", "stop", "stop-uncertain"].includes(scenario);
  const binary = proof ? process.env.ATRIUM_PROOF_TEST_BINARY : process.env.ATRIUM_STUDIO_TEST_BINARY;
  if (!binary) throw new Error("Studio fixture was not built");
  const filters = scenario === "video" ? ["studio_video_browser", "--include-ignored"] :
    [proof ? "studio_proof_browser" : "studio_worker_uploads"];
  const server = spawn(binary, [...filters, "--nocapture", "--test-threads=1"], {
    cwd: fileURLToPath(new URL("../../../../crates/atrium-server/", import.meta.url)),
    env: { ...process.env, ATRIUM_STUDIO_BROWSER: scenario },
    stdio: ["ignore", "pipe", "inherit"],
  });
  const closed = new Promise<number | null>((resolve, reject) => {
    server.once("close", resolve);
    server.once("error", reject);
  });
  const lines = createInterface({ input: server.stdout });
  let url: string | undefined;
  let proofPath: string | undefined;
  for await (const line of lines) {
    const ids = /^STUDIO_PROOF_IDS=([0-9a-f-]{36}),([0-9a-f-]{36})$/.exec(line);
    if (ids) proofPath = `/?project=${ids[1]}&proof=${ids[2]}`;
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
    if (proof && !proofPath) throw new Error("Missing proof task");
    await perform(proof ? `${url}${proofPath}` : url);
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
}

async function switchToCzech(page: Page) {
  const locale = await page.evaluate(async () => {
    const { csrf_token } = await (await fetch("/api/v1/auth/session")).json();
    const path = "/api/v1/me/preferences";
    const { revision, theme_id, density, layout, custom_themes } = await (await fetch(path)).json();
    const saved = await fetch(path, {
      method: "PUT", headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf_token },
      body: JSON.stringify({ expected_revision: revision, theme_id, density, layout, custom_themes, locale: "cs" }),
    });
    return (await saved.json()).locale;
  });
  expect(locale).toBe("cs");
  await page.reload();
}

test("Studio recovers a lost creation response, retries generation and reopens both preview rounds", async ({ page }) => {
  await withStudioServer(page, "1", async url => {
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
      expect(response.status(), response.ok() ? undefined : await response.text()).toBe(200);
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
  });
});

test("A member approves the displayed variant, reopens it and follows its held task into Hub", async ({ page }) => {
  await withStudioServer(page, "handoff", async url => {
    await page.goto(url);
    await page.locator("[data-studies-new]").click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Study title").fill("Member checkout");
    await dialog.getByLabel("Brief").fill("Compare the shipping summary and guided layouts.");
    await dialog.getByRole("button", { name: "Create study" }).click();
    const variants = page.locator("[data-variant-strip] [data-variant-id]");
    await expect(variants).toHaveCount(3);
    await variants.nth(1).click();
    const selected = await variants.nth(1).getAttribute("data-variant-id");
    expect(selected).toBeTruthy();
    const preview = page.frameLocator("iframe[data-preview-frame]").locator("h1");
    await expect(preview).toHaveText("Guided checkout");
    const decisions = page.locator('[data-tab="decision"]');
    await decisions.click();
    await page.locator("[data-decision-approve]").click();
    await expect(dialog).toContainText("Creates one linked implementation task");
    await dialog.getByRole("textbox").fill("Keep the guided layout");
    const [response] = await Promise.all([
      page.waitForResponse(r => r.request().method() === "POST" && r.url().endsWith(`/variants/${selected}/decisions`)),
      dialog.getByRole("button", { name: "Confirm decision" }).click(),
    ]);
    expect(response.status()).toBe(200);
    const { study, implementation_task_id: task } = await response.json();
    expect(study.selected_variant_id).toBe(selected);
    expect(task).toBeTruthy();
    const handoff = page.locator("[data-handoff-result]");
    const check = async () => {
      await expect(handoff.locator("[data-handoff-task-id]")).toHaveText(task);
      await expect(handoff.locator("[data-handoff-task-status]")).toHaveText("Implementation task status: Backlog");
      await expect(handoff).toContainText("Waiting for the designated approver");
      await expect(handoff).toHaveAttribute("data-handoff-pending-rebuild", "false");
      await expect(page.locator("[data-decision-approve]")).toHaveCount(0);
    };
    await check();
    await page.reload();
    await page.getByRole("button", { name: "Open study Member checkout" }).click();
    await expect(preview).toHaveText("Guided checkout");
    await decisions.click();
    await check();
    await page.locator('[data-tab="proof"]').click();
    const evidence = page.locator(`[data-task-proof="${task}"]`);
    await expect(evidence).toContainText("This task has no original capture yet.");
    await expect(evidence.getByRole("button", { name: "Open task" })).toBeVisible();
    expect(await evidence.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await decisions.click();
    await check();
    await handoff.getByRole("button", { name: "Open task" }).click();
    const detail = page.locator(`[data-task-id="${task}"]`);
    await expect(detail.locator("[data-task-status]")).toHaveAttribute("data-task-status", "backlog");
    await expect(detail.getByRole("button", { name: /Approve and queue|Queue task/ })).toHaveCount(0);
    await page.getByRole("button", { name: "Back to board" }).click();
    await page.getByRole("tab", { name: "Backlog: 1" }).click();
    await expect(page.locator(`[data-board-card="${task}"]`)).toBeVisible();
    await expect(page.getByRole("tab", { name: "Queued: 0" })).toBeVisible();
  });
});

async function comparisonBounds(dialog: Locator, part: "image" | "pane") {
  await expect(dialog.getByTestId(`original-${part}`)).toBeVisible();
  await expect(dialog.getByTestId(`proof-${part}`)).toBeVisible();
  // Two Playwright round trips can span different frames of the opening zoom.
  return dialog.evaluate(async (root, part) => {
    await Promise.all(root.getAnimations().map(animation => animation.finished));
    const bounds = (side: string) => {
      const element = root.querySelector(`[data-testid="${side}-${part}"]`)!;
      const { left, right, top, bottom, width } = element.getBoundingClientRect();
      return { left, right, top, bottom, width };
    };
    return [bounds("original"), bounds("proof")] as const;
  }, part);
}

test("Hub compares the original capture with a worker proof without changing review or merge", async ({ page }) => {
  await withStudioServer(page, "proof", async url => {
    const task = new URL(url).searchParams.get("proof")!;
    const calls: string[] = [];
    page.on("request", r => {
      const { pathname } = new URL(r.url());
      if (/\/visual-proof$|\/artifacts\/[^/]+\/preview|\/confirm$|\/review$|\/merge$/.test(pathname)) {
        calls.push(`${r.method()} ${pathname}`);
      }
    });
    await page.goto(url);
    const detail = page.locator(`[data-task-id="${task}"]`);
    const show = detail.getByRole("button", { name: "Show visual proof" });
    await expect(show).toBeVisible();
    expect(calls).toEqual([]);
    await show.click();
    const panel = detail.locator(`[data-task-proof="${task}"]`);
    await expect(panel.getByTestId("notes-panel")).toContainText("Move button to the left");
    await expect(panel.getByTestId("notes-panel")).toContainText("Button moved");
    await expect(panel.getByTestId("proof-status-panel")).toContainText("Proof never permits automatic merge.");
    await expect(panel.getByTestId("confirm-proof-button")).toHaveCount(0);
    await expect(panel.locator("a")).toHaveCount(0);
    for (const side of ["original", "proof"]) {
      const image = panel.getByTestId(`${side}-image`);
      await expect(image).toBeVisible();
      expect(await image.evaluate(async (element: HTMLImageElement) => {
        await element.decode();
        const canvas = document.createElement("canvas");
        canvas.width = element.naturalWidth;
        canvas.height = element.naturalHeight;
        const ctx = canvas.getContext("2d")!;
        ctx.drawImage(element, 0, 0);
        const pixel = (x: number) => ctx.getImageData(x, 70, 1, 1).data[0];
        return [element.src.startsWith("blob:"), canvas.width, canvas.height, pixel(40), pixel(130)];
      })).toEqual(side === "original" ? [true, 320, 200, 240, 48] : [true, 320, 200, 48, 240]);
      await expect(panel.getByTestId(`${side}-overlay`)).toBeVisible();
    }
    expect(calls[0]).toBe(`GET /api/v1/tasks/${task}/visual-proof`);
    expect(calls.filter(call => call.endsWith("/preview/descriptor"))).toHaveLength(2);
    expect(calls.filter(call => call.endsWith("/preview"))).toHaveLength(2);
    const expand = panel.getByRole("button", { name: "Expand comparison" });
    await expand.click();
    const dialog = page.getByRole("dialog");
    const [left, right] = await comparisonBounds(dialog, "image");
    expect(left.width).toBeGreaterThan(300);
    expect(right.width).toBeGreaterThan(300);
    expect(left.right).toBeLessThan(right.left);
    expect(Math.abs(left.top - right.top)).toBeLessThan(2);
    await dialog.getByRole("button", { name: "Slider" }).click();
    const slider = dialog.getByRole("slider", { name: "Overlay position" });
    await slider.press("ArrowRight");
    await expect(slider).toHaveValue("51");
    await expect(dialog.getByTestId("slider-proof-layer")).toHaveCSS("clip-path", "inset(0px 0px 0px 51%)");
    await dialog.getByRole("checkbox", { name: "Show annotations" }).uncheck();
    await expect(dialog.getByTestId("proof-overlay")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(expand).toBeFocused();
    expect(calls).toHaveLength(5);
    await switchToCzech(page);
    await detail.getByRole("button", { name: "Zobrazit vizuální důkazy" }).click();
    await expect(panel.getByTestId("proof-image")).toBeVisible();
    await page.setViewportSize({ width: 540, height: 680 });
    const history = panel.getByRole("combobox", { name: "Historie kol" });
    await history.selectOption({ index: 0 });
    const intakeRound = await history.inputValue();
    await expect(panel.getByTestId("proof-pane")).toContainText("Vybrané kolo");
    await expect(panel.getByTestId("notes-panel")).not.toContainText("Button moved");
    await panel.getByRole("button", { name: "Zvětšit porovnání" }).click();
    await expect(dialog.getByRole("combobox")).toHaveValue(intakeRound);
    const [small, below] = await comparisonBounds(dialog, "pane");
    expect(small.bottom).toBeLessThan(below.top);
    expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth &&
      [...el.querySelectorAll("[data-slot=visual-proof-compare], section")].every(child => child.scrollWidth <= child.clientWidth)))
      .toBe(true);
    await dialog.getByRole("button", { name: "Zavřít porovnání" }).click();
    await detail.getByRole("button", { name: "Skrýt vizuální důkazy" }).click();
    await expect(panel).toHaveCount(0);
    expect(calls).toHaveLength(10);
    expect(calls.every(call => call.startsWith("GET "))).toBe(true);
  });
});

test("Hub posts a reply and confirms only the latest displayed worker proof", async ({ page }) => {
  await withStudioServer(page, "confirm", async url => {
    const task = new URL(url).searchParams.get("proof")!;
    const mutations: string[] = [];
    page.on("request", r => {
      if (r.method() === "POST") mutations.push(new URL(r.url()).pathname);
    });
    await page.goto(url);
    const detail = page.locator(`[data-task-id="${task}"]`);
    const comments = detail.locator("[data-hub-comments]");
    const composer = comments.getByRole("textbox");
    await composer.fill("Review <b>position</b> before sign-off.");
    await comments.getByRole("button", { name: "Post comment" }).click();
    const rows = comments.locator("[data-comment-id]");
    await expect(rows).toHaveCount(1);
    await composer.fill("Keep my next draft separate");
    await rows.getByRole("button", { name: "Reply", exact: true }).press("Enter");
    await expect(composer).toBeFocused();
    await expect(composer).toHaveValue("");
    await composer.fill("Compared <em>both</em> images.");
    await comments.getByRole("button", { name: "Post reply" }).click();
    await expect(rows).toHaveCount(2);
    await expect(composer).toHaveValue("Keep my next draft separate");
    await composer.fill("");
    const parent = rows.filter({ hasText: "<b>position</b>" });
    const child = rows.filter({ hasText: "<em>both</em>" });
    await expect(comments.locator("b, em")).toHaveCount(0);
    await child.getByRole("button", { name: /^Reply to / }).press("Enter");
    await expect(parent).toBeFocused();
    const confirm = detail.getByRole("button", { name: "Confirm proof", exact: true });
    await expect(confirm).toHaveCount(0);
    const path = `/api/v1/tasks/${task}`;
    const [snapshot] = await Promise.all([
      page.waitForResponse(r => r.url().endsWith(`${path}/visual-proof`)),
      detail.getByRole("button", { name: "Show visual proof" }).click(),
    ]);
    const proof = await snapshot.json();
    const round = proof.latest_proof_round.id;
    await expect(detail.getByTestId("proof-image")).toBeVisible();
    await expect(confirm).toBeEnabled();
    const history = detail.getByRole("combobox", { name: "Round history" });
    await history.selectOption(proof.original_round.id);
    await expect(confirm).toHaveCount(0);
    await history.selectOption(round);
    await confirm.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Confirm the latest proof?" });
    await expect(dialog).toContainText(round);
    await expect(dialog).toContainText("appearance only");
    await dialog.getByLabel("Note (optional)").fill("Layout checked at 360 px.");
    const [ack, refresh] = await Promise.all([
      page.waitForResponse(r => r.url().endsWith(`${path}/confirm`)),
      page.waitForResponse(r => r.url().endsWith(`${path}/visual-proof`)),
      dialog.getByRole("button", { name: "Confirm proof" }).click(),
    ]);
    expect(ack.status()).toBe(200);
    expect(ack.request().postDataJSON()).toEqual({ round_id: round, note: "Layout checked at 360 px." });
    expect(await ack.json()).toMatchObject({ acknowledgement_only: true, confirmation: {
      round_id: round, task_id: task, acknowledgement_only: true,
    } });
    expect(await refresh.json()).toMatchObject({
      latest_proof_confirmed: true, needs_confirmation: false,
      automerge_permitted: false, proof_is_evidence_only: true, requires_explicit_review_decision: true,
      task: { status: proof.task.status, revision: proof.task.revision },
    });
    await expect(detail.getByText(`Visual proof confirmed for round ${round}. Review and merge are unchanged.`)).toBeVisible();
    await expect(confirm).toHaveCount(0);
    await switchToCzech(page);
    await expect(rows).toHaveCount(2);
    await child.getByRole("button", { name: /^Odpověď na komentář:/ }).press("Enter");
    await expect(parent).toBeFocused();
    await detail.getByRole("button", { name: "Zobrazit vizuální důkazy" }).click();
    await expect(detail.getByTestId("proof-image")).toBeVisible();
    await expect(detail.getByRole("button", { name: "Potvrdit důkaz" })).toHaveCount(0);
    expect(mutations).toEqual([`${path}/comments`, `${path}/comments`, `${path}/confirm`]);
  });
});

for (const mode of ["stop", "stop-uncertain"] as const) {
  test(`Hub STOP cancels one active worker command and preserves proof: ${mode}`, async ({ page }) => {
    await withStudioServer(page, mode, async url => {
      const task = new URL(url).searchParams.get("proof")!;
      const path = `/api/v1/tasks/${task}`;
      const requests: string[] = [];
      page.on("request", r => {
        if (r.method() === "POST") requests.push(new URL(r.url()).pathname);
      });
      const [initial] = await Promise.all([
        page.waitForResponse(r => r.url().endsWith(path)), page.goto(url),
      ]);
      const { revision } = await initial.json();
      const detail = page.locator(`[data-task-id="${task}"]`);
      const stop = detail.getByRole("button", { name: "STOP", exact: true });
      const uncertain = mode === "stop-uncertain";
      if (uncertain) {
        await switchToCzech(page);
        await page.setViewportSize({ width: 360, height: 480 });
      }
      await stop.press("Enter");
      const dialog = page.getByRole("dialog", { name: uncertain ? "Zastavit úkol?" : "Stop task?" });
      await expect(dialog).toHaveAttribute("data-tone", "destructive");
      await expect(dialog.getByRole("button", { name: uncertain ? "Zpět" : "Cancel" })).toBeFocused();
      await expect(dialog).toContainText(task);
      expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
      const submit = dialog.getByRole("button", { name: uncertain ? "Zastavit úkol" : "Stop task" });
      await expect(submit).toBeDisabled();
      await dialog.getByRole("textbox").fill("   ");
      await expect(submit).toBeDisabled();
      await page.keyboard.press("Escape");
      await expect(stop).toBeFocused();
      await stop.press("Enter");
      await expect(dialog.getByRole("textbox")).toHaveValue("");
      const reason = "Pause for a manual check.";
      await dialog.getByRole("textbox").fill(reason);
      let committed = false;
      await page.route(`**${path}/stop`, async route => {
        const request = route.request();
        expect(request.postDataJSON()).toEqual({ reason, expected_revision: revision });
        expect(await request.headerValue("if-match")).toBe(`W/"${revision}"`);
        const response = await route.fetch();
        expect(response.status()).toBe(200);
        expect(await response.json()).toMatchObject({
          task: { id: task, status: "cancelled", revision: revision + 1 },
          cancelled_command_count: 1, cancelled_run_count: 1, replayed: false,
        });
        committed = true;
        if (uncertain) await route.abort("connectionreset");
        else await route.fulfill({ response });
      });
      const [refetched] = await Promise.all([
        page.waitForResponse(r => committed && r.url().endsWith(path)),
        submit.click(),
      ]);
      expect(await refetched.json()).toMatchObject({ status: "cancelled", revision: revision + 1 });
      await expect(stop).toHaveCount(0);
      if (uncertain) {
        await expect(detail.getByRole("alert").first()).toBeVisible();
        await expect(detail.getByText("Úkol zrušen", { exact: true })).toHaveCount(0);
      } else {
        await expect(detail.getByText("Task cancelled", { exact: true })).toBeVisible();
      }
      await page.reload();
      await detail.getByRole("button", { name: uncertain ? "Zobrazit vizuální důkazy" : "Show visual proof" }).click();
      await expect(detail.getByTestId("proof-image")).toBeVisible();
      await expect(detail.getByTestId("notes-panel")).toContainText("Button moved");
      await expect(stop).toHaveCount(0);
      expect(requests).toEqual([`${path}/stop`]);
    });
  });
}

test("Hub seeks the two authenticated proof videos to different annotated frames", async ({ page }) => {
  await withStudioServer(page, "video", async url => {
    const task = new URL(url).searchParams.get("proof")!;
    const requests: string[] = [];
    page.on("request", r => {
      const { pathname } = new URL(r.url());
      if (/\/visual-proof$|\/artifacts\/[^/]+|\/confirm$|\/review$|\/merge$/.test(pathname)) {
        requests.push(`${r.method()} ${pathname}`);
      }
    });
    await page.goto(url);
    const detail = page.locator(`[data-task-id="${task}"]`);
    const panel = detail.locator(`[data-task-proof="${task}"]`);
    const open = detail.getByRole("button", { name: "Show visual proof" });
    await expect(open).toBeVisible();
    expect(requests).toEqual([]);
    const [comparison] = await Promise.all([
      page.waitForResponse(r => r.url().endsWith(`/tasks/${task}/visual-proof`)),
      open.click(),
    ]);
    const view = await comparison.json();
    const proofPath = `/api/v1/artifacts/${view.proof_artifacts[0].artifact_id}`;
    const intakePath = `/api/v1/artifacts/${view.original_artifacts[0].artifact_id}`;
    await expect(panel.getByTestId("notes-panel")).toContainText("Move the lime frame later");
    await expect(panel.getByTestId("notes-panel")).toContainText("Lime frame moved later");
    await expect(panel.getByRole("button", { name: "Slider" })).toBeDisabled();
    await expect(panel.getByTestId("confirm-proof-button")).toHaveCount(0);
    await expect(panel.locator("a")).toHaveCount(0);
    const blobs = new Set<string>();
    for (const [side, time] of [["original", 375], ["proof", 625]] as const) {
      const video = panel.getByTestId(`${side}-video`);
      await expect(video).toBeVisible();
      await expect.poll(() => video.evaluate((v: HTMLVideoElement) => [v.videoWidth, v.videoHeight, v.duration,
        v.controls, v.autoplay, v.paused, v.preload])).toEqual([320, 180, 1, true, false, true, "metadata"]);
      const src = await video.evaluate((v: HTMLVideoElement) => v.currentSrc);
      expect(src).toMatch(/^blob:/);
      blobs.add(src);
      const pin = panel.getByTestId(`${side}-overlay`).locator('[data-shape-type="pin"]');
      await expect(pin).toHaveCount(0);
      const seek = panel.getByRole("button", { name: new RegExp(`Go to time ${time} ms`) });
      await seek.press("Enter");
      await expect(seek).toBeFocused();
      await expect(pin).toBeVisible();
      // The lime pixels are a quarter second apart in the two recordings.
      // Reading decoded pixels catches an overlay that changes before the frame.
      await expect.poll(() => video.evaluate((v: HTMLVideoElement) => {
        if (v.readyState < 2 || v.seeking) return null;
        const ctx = document.createElement("canvas").getContext("2d")!;
        ctx.drawImage(v, 0, 0, 1, 1);
        const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
        return [v.paused, Math.round(v.currentTime * 1000), r! < 10 && g! > 245 && b! < 10];
      })).toEqual([true, time, true]);
      const frame = (await video.boundingBox())!;
      const mark = (await pin.boundingBox())!;
      expect(Math.abs(frame.width / frame.height - 16 / 9)).toBeLessThan(0.02);
      expect(Math.abs(frame.x + frame.width / 2 - mark.x - mark.width / 2)).toBeLessThan(2);
      expect(Math.abs(frame.y + frame.height / 2 - mark.y - mark.height / 2)).toBeLessThan(2);
      await video.evaluate((v: HTMLVideoElement) => { v.currentTime = 0; });
      await expect(pin).toHaveCount(0);
    }
    expect(blobs.size).toBe(2);
    expect(requests[0]).toBe(`GET /api/v1/tasks/${task}/visual-proof`);
    for (const path of [intakePath, proofPath]) {
      expect(requests.filter(req => req.includes(path))).toEqual([`GET ${path}/metadata`, `GET ${path}`]);
    }
    expect(requests).toHaveLength(5);
    // Corrupt only the delivered worker bytes. Refresh must drop the old URLs,
    // keep the intact intake and allow a fresh, authorized read on retry.
    await page.route(`**${proofPath}`, async route => {
      const response = await route.fetch();
      const body = await response.body();
      body[body.length - 1] = body[body.length - 1]! ^ 1;
      await route.fulfill({ response, body });
    }, { times: 1 });
    const refresh = panel.getByRole("button", { name: "Refresh evidence" });
    await refresh.click();
    await expect(panel.getByTestId("proof-pane")).toContainText("Preview unavailable");
    await expect(panel.getByTestId("proof-video")).toHaveCount(0);
    await expect(panel.getByTestId("original-video")).toBeVisible();
    for (const src of blobs) expect(await page.evaluate(async src =>
      fetch(src).then(() => true, () => false), src)).toBe(false);
    await refresh.click();
    await expect(panel.getByTestId("proof-video")).toBeVisible();
    await switchToCzech(page);
    await page.setViewportSize({ width: 540, height: 680 });
    await detail.getByRole("button", { name: "Zobrazit vizuální důkazy" }).click();
    await panel.getByRole("button", { name: "Zvětšit porovnání" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("button", { name: /Přejít na čas 625 ms/ }).press("Space");
    await expect(dialog.getByTestId("proof-overlay")).toBeVisible();
    await dialog.getByRole("combobox", { name: "Historie kol" }).selectOption({ index: 0 });
    await expect(dialog.getByTestId("proof-overlay")).toHaveCount(0);
    await expect(dialog.getByTestId("proof-video")).toHaveJSProperty("currentTime", 0);
    expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth &&
      [...el.querySelectorAll("video, section")].every(child => child.scrollWidth <= child.clientWidth))).toBe(true);
    await page.keyboard.press("Escape");
    await detail.getByRole("button", { name: "Skrýt vizuální důkazy" }).click();
    await expect(panel).toHaveCount(0);
    expect(requests).toHaveLength(20);
    expect(requests.every(req => req.startsWith("GET "))).toBe(true);
  });
});

test("Hub keeps saved tasks separate across locale changes, filtering and explicit queueing", async ({ page }) => {
  await withStudioServer(page, "backlog", async url => {
    const writes: string[] = [];
    page.on("request", r => {
      if (r.method() === "POST") writes.push(new URL(r.url()).pathname);
    });
    await page.goto(`${url}/?hub`);
    const save = async (label: string, message: string, action: string) => {
      await page.getByRole("button", { name: label }).click();
      await page.getByTestId("hub-new-task-message").fill(message);
      const saved = page.waitForResponse(r => r.request().method() === "POST" && r.url().endsWith("/tasks"));
      await page.getByRole("button", { name: action }).click();
      const response = await saved;
      expect(response.ok()).toBeTruthy();
      const task = await response.json();
      expect(task.status).toBe("backlog");
      await expect(page.locator(`[data-board-card="${task.id}"]`)).toBeVisible();
      return task;
    };
    const first = await save("New task", "Invoice export\nInclude VAT", "Save to backlog");
    await expect(page.getByRole("tab", { name: "Backlog: 1" })).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("tab", { name: "Queued: 0" })).toBeVisible();
    const project = `/api/v1/projects/${first.project_id}`;
    expect((await (await page.request.get(`${url}${project}/loop`)).json()).state).toBe("active");
    await switchToCzech(page);
    await page.getByRole("tab", { name: "Fronta: 0" }).click();
    await expect(page.getByText("Invoice export")).toHaveCount(0);
    const second = await save("Nový úkol", "Upravit rozcestník\nAž po konzultaci", "Uložit bez spuštění");
    const backlog = page.getByRole("tab", { name: "Backlog: 2" });
    await expect(backlog).toHaveAttribute("aria-selected", "true");
    const search = page.getByLabel("Hledat úkoly");
    await search.fill("Invoice");
    await expect(page.getByRole("tab", { name: "Backlog: 1" })).toBeVisible();
    await expect(page.getByText("Upravit rozcestník")).toHaveCount(0);
    await search.clear();
    await expect(backlog).toBeVisible();
    await page.getByRole("button", { name: /Invoice export/ }).click();
    const queued = page.waitForResponse(r => r.url().endsWith(`/tasks/${first.id}/queue`));
    await page.getByRole("button", { name: "Zařadit úkol" }).click();
    expect((await (await queued).json()).task.status).toBe("ready");
    await page.getByRole("button", { name: "Zpět na tabuli" }).click();
    await page.reload();
    await page.getByRole("tab", { name: "Fronta: 1" }).click();
    await expect(page.locator(`[data-board-card="${first.id}"]`)).toHaveAttribute("data-tab", "queued");
    await expect(page.locator(`[data-board-card="${second.id}"]`)).toHaveCount(0);
    await page.getByRole("tab", { name: "Backlog: 1" }).click();
    await expect(page.locator(`[data-board-card="${second.id}"]`)).toContainText("Upravit rozcestník");
    await expect(page.locator(`[data-board-card="${first.id}"]`)).toHaveCount(0);
    expect(writes).toEqual([`${project}/tasks`, `${project}/tasks`, `/api/v1/tasks/${first.id}/queue`]);
  });
});

test("Hub separates a stopped run from a failed retry and a pending review until explicit queueing", async ({ page }) => {
  await withStudioServer(page, "review", async url => {
    await page.goto(`${url}/?hub`);
    const dialog = page.getByRole("dialog");
    const tab = (name: string) => page.getByRole("tab", { name, exact: true });
    const card = (id: string) => page.locator(`[data-board-card="${id}"]`);
    const read = async (id: string) => (await page.request.get(`${url}/api/v1/tasks/${id}`)).json();
    const send = async (title: string) => {
      await page.getByRole("button", { name: "New task" }).click();
      await dialog.getByTestId("hub-new-task-message").fill(title);
      await dialog.getByRole("button", { name: "Advanced" }).click();
      await dialog.locator("#hub-new-task-role").selectOption("programmer");
      const [created] = await Promise.all([
        page.waitForResponse(r => r.request().method() === "POST" && r.url().endsWith("/intake")),
        dialog.getByRole("button", { name: "Create task" }).click(),
      ]);
      expect(created.status()).toBe(201);
      const { task } = await created.json();
      expect(task).toMatchObject({ title, role_key: "programmer", status: "ready" });
      await expect(dialog).toHaveCount(0);
      return task;
    };
    const stop = await send("Stop calculation");
    const retry = await send("Revise calculation");
    const pending = await send("Await decision");
    const tasks = [stop, retry, pending];
    await expect.poll(async () => Promise.all(tasks.map(async t => (await read(t.id)).status)),
      { timeout: 90_000 }).toEqual(["review", "review", "review"]);
    await page.reload();
    await tab("In progress: 3").click();
    await card(stop.id).getByRole("button").click();
    await expect(page.locator('[data-verify-result="passed"]')).toBeVisible();
    const stopRun = page.getByRole("button", { name: "Stop run" });
    await stopRun.click();
    await expect(dialog).toContainText("The task will be blocked until you queue it again.");
    await dialog.getByRole("button", { name: "Cancel" }).click();
    expect(await read(stop.id)).toMatchObject({ status: "review", attempts_used: 1 });
    await stopRun.click();
    await dialog.getByLabel("Stop reason").fill("Recheck the inputs");
    const [cancel] = await Promise.all([
      page.waitForResponse(r => r.request().method() === "POST" && /\/runs\/[^/]+\/cancel$/.test(r.url())),
      dialog.getByRole("button", { name: "Stop run" }).click(),
    ]);
    expect(cancel.status()).toBe(200);
    expect(await cancel.request().headerValue("if-match")).toMatch(/^W\/"\d+"$/);
    expect((await cancel.json()).run.status).toBe("cancelled");
    await expect(page.locator("[data-task-status]")).toHaveText("Blocked");
    await expect(page.locator("[data-task-attention-next-step]")).toHaveText("Next step: Check the last run before queuing the task again.");
    await expect(stopRun).toHaveCount(0);
    const blocked = await read(stop.id);
    expect(blocked).toMatchObject({ status: "blocked", needs_attention_reason: "run_stopped", attempts_used: 0 });
    // Keep the worker online. Pause claims through the public loop API so both
    // a review retry and an operator's later queue action stay observable.
    const loop = await page.evaluate(async project => {
      const path = `/api/v1/projects/${project}/loop`;
      const { csrf_token } = await (await fetch("/api/v1/auth/session")).json();
      const before = await (await fetch(path)).json();
      const response = await fetch(`${path}/pause`, {
        method: "POST", headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf_token },
        body: JSON.stringify({ expected_revision: before.revision }),
      });
      return [before.state, (await response.json()).state];
    }, stop.project_id);
    expect(loop).toEqual(["active", "paused"]);
    const back = page.getByRole("button", { name: "Back to board" });
    await back.click();
    await tab("In progress: 2").click();
    await card(retry.id).getByRole("button").click();
    await page.getByRole("button", { name: "Request changes" }).click();
    await dialog.getByLabel("Review feedback").fill("Handle negative values");
    const [decision] = await Promise.all([
      page.waitForResponse(r => r.request().method() === "POST" && r.url().endsWith("/review")),
      dialog.getByRole("button", { name: "Submit decision" }).click(),
    ]);
    expect(decision.status()).toBe(200);
    expect(await decision.request().headerValue("if-match")).toMatch(/^W\/"\d+"$/);
    expect(await decision.json()).toMatchObject({ task_status: "ready", run_status: "failed" });
    await expect(page.locator("[data-task-status]")).toHaveText("Ready");
    await back.click();
    await tab("Blocked: 1").click();
    await expect(card(stop.id)).toHaveAttribute("data-tab", "failed");
    await expect(card(stop.id)).toContainText("Run stopped by an operator");
    await expect(page.locator("[data-board-card]")).toHaveCount(1);
    const search = page.getByLabel("Search tasks");
    await search.fill("Revise");
    await expect(tab("Blocked: 0")).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("[data-board-card]")).toHaveCount(0);
    await tab("Queued: 1").click();
    await expect(card(retry.id)).toContainText("Ready");
    await search.clear();
    await tab("In progress: 1").click();
    await expect(card(pending.id)).toContainText("Review");
    await tab("Needs attention: 2").click();
    const attention = page.locator("[data-board-attention-list]");
    await expect(attention).toContainText(stop.title);
    await expect(attention).toContainText(pending.title);
    await expect(attention).not.toContainText(retry.title);
    await switchToCzech(page);
    await tab("Blokované: 1").click();
    await expect(card(stop.id)).toContainText("Běh byl ručně zastaven");
    await card(stop.id).getByRole("button").click();
    await expect(page.locator("[data-task-status]")).toHaveText("Blokováno");
    await expect(page.locator("[data-task-attention-next-step]")).toContainText("zkontrolujte poslední běh");
    const [queue] = await Promise.all([
      page.waitForResponse(r => r.request().method() === "POST" && r.url().endsWith(`/tasks/${stop.id}/queue`)),
      page.getByRole("button", { name: "Zařadit úkol" }).click(),
    ]);
    expect(queue.request().postDataJSON()).toEqual({ expected_revision: blocked.revision });
    expect((await queue.json()).task).toMatchObject({ status: "ready", attempts_used: 0 });
    await expect(page.locator("[data-task-status]")).toHaveText("Připraveno");
    await page.reload();
    await tab("Fronta: 2").click();
    await expect(card(stop.id)).toBeVisible();
    await expect(card(retry.id)).toBeVisible();
    await expect(tab("Blokované: 0")).toBeVisible();
    await expect(tab("Probíhá: 1")).toBeVisible();
  });
});

test("Hub recovers a committed beta request, confirms both destinations and reopens the delivered task", async ({ page }) => {
  await withStudioServer(page, "delivery", async url => {
    const writes: string[] = [];
    page.on("request", r => {
      if (r.method() === "POST") writes.push(new URL(r.url()).pathname);
    });
    await page.goto(`${url}/?hub`);
    const done = page.getByRole("tab", { name: "Done: 1", exact: true });
    await done.click();
    const card = page.locator("[data-board-card]").filter({ hasText: "Return the verified answer" });
    await expect(card.locator('[data-board-deployment="not_deployed"]')).toBeVisible();
    const task = await card.getAttribute("data-board-card");
    const saved = await (await page.request.get(`${url}/api/v1/tasks/${task}`)).json();
    const root = `/api/v1/projects/${saved.project_id}`;
    const tab = page.getByRole("tab", { name: "Environments" });
    await tab.click();
    const panel = page.getByRole("region", { name: "Environment Management" });
    const beta = panel.locator('[data-environment-kind="beta"]');
    const production = panel.locator('[data-environment-kind="production"]');
    await beta.getByRole("button", { name: "Choose candidate" }).click();
    const picker = panel.getByLabel("Beta environment");
    await expect(picker).toBeFocused();
    const lane = await picker.inputValue();
    expect(await beta.getAttribute("data-environment-id")).toBe(lane);
    await expect(production.locator("[data-production-no-stable-beta]")).toBeVisible();
    await panel.getByLabel("Candidate name").fill("Approved calculation");
    await panel.getByLabel(/Return the verified answer/).check();
    await panel.getByLabel("Test evidence summary").fill("Checked the function on dev");
    await panel.getByLabel("Candidate tests passed").check();
    const post = (path: string) => page.waitForResponse(r => r.request().method() === "POST" && r.url().endsWith(path));
    const frozen = post("/environment-candidates");
    await panel.getByRole("button", { name: "Freeze candidate" }).click();
    const receipt = await frozen;
    expect(receipt.status()).toBe(200);
    expect(receipt.request().postDataJSON()).toMatchObject({
      environment_id: lane, expected_revision: 1, task_ids: [task], expected_task_revisions: [saved.revision],
    });
    const candidate = await receipt.json();
    expect(candidate.manifest.verified).toBe(true);
    const head = candidate.manifest.head_commit;
    const promotion = `${root}/environments/${lane}/candidates/${candidate.id}/promote`;
    let betaId: string | undefined;
    await page.route(`**${promotion}`, async route => {
      const response = await route.fetch();
      expect(response.status()).toBe(200);
      const row = await response.json();
      expect(row).toMatchObject({ status: "building", commit_sha: head, candidate_id: candidate.id });
      betaId = row.id;
      await route.abort("connectionreset");
    }, { times: 1 });
    await panel.getByRole("button", { name: "Promote to beta" }).click();
    const error = panel.locator("[data-environments-action-error]");
    await expect(error).toBeVisible();
    expect(betaId).toBeTruthy();
    await expect(beta.locator("[data-environment-current-deployment]")).toHaveCount(0);
    // Leaving the tab and receiving a fresh GET must not repeat or dismiss the uncertain write.
    await page.getByRole("tab", { name: "Board", exact: true }).click();
    await tab.click();
    await expect(error).toBeVisible();
    await expect(panel.locator("[data-candidate-promote]")).toBeDisabled();
    await panel.getByRole("button", { name: "Refresh status" }).first().click();
    await expect(error).toHaveCount(0);
    const confirm = async (id: string) => {
      const row = panel.locator(`[data-deployment-id="${id}"]`);
      await expect(row).toHaveAttribute("data-deployment-status", "building");
      const refreshed = post(`/deployments/${id}/refresh`);
      await row.getByRole("button", { name: "Refresh status" }).click();
      const response = await refreshed;
      expect(response.status()).toBe(200);
      expect(await response.json()).toMatchObject({ id, status: "succeeded", confirmed_commit_sha: head });
      await expect(row).toHaveAttribute("data-deployment-status", "succeeded");
      await expect(panel.locator(`[data-environment-current-deployment="${id}"]`)).toContainText(head.slice(0, 12));
      await expect(error).toHaveCount(0);
    };
    await confirm(betaId!);
    await production.getByRole("button", { name: "Deploy to production" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.locator("[data-production-confirm-target]")).toHaveAttribute("data-production-confirm-target", betaId!);
    await expect(dialog).toContainText(head);
    const submit = dialog.getByRole("button", { name: "Approve and deploy" });
    await expect(submit).toBeDisabled();
    await dialog.getByLabel("Approval reason (required)").fill("Verified the frozen beta");
    await dialog.getByLabel("I confirm this explicit production deployment").check();
    const approved = post("/production-deployments");
    await submit.click();
    const reply = await approved;
    expect(reply.status()).toBe(200);
    expect(reply.request().postDataJSON()).toMatchObject({
      beta_deployment_id: betaId, expected_revision: 1, confirmed: true, reason: "Verified the frozen beta",
    });
    const release = await reply.json();
    expect(release).toMatchObject({ source_ref: `beta:${betaId}`, candidate_id: candidate.id, commit_sha: head });
    await expect(panel.locator("[data-environments-notice]")).toHaveText("Production deployment requested");
    await confirm(release.id);
    await page.reload();
    await done.click();
    await expect(card.locator('[data-board-deployment="deployed"]')).toBeVisible();
    await expect(card.locator("[data-board-deployment-environments]")).toContainText("Test beta, Test production");
    await card.getByRole("button").click();
    await expect(page.locator('[data-task-deployments][data-task-deployed="true"]')).toBeVisible();
    await expect(page.locator('[data-task-deployment-deployed="true"]')).toHaveCount(2);
    expect(writes).toEqual([
      `${root}/environment-candidates`, promotion, `${root}/environments/${lane}/deployments/${betaId}/refresh`,
      `${root}/environments/${release.environment_id}/production-deployments`,
      `${root}/environments/${release.environment_id}/deployments/${release.id}/refresh`,
    ]);
  });
});

test("Capture reopens a submitted screenshot, recovers one held task and opens the generated study", async ({ page }) => {
  await withStudioServer(page, "capture", async url => {
    await page.goto(`${url}/?capture`);
    const png = await page.evaluate(() => {
      const canvas = document.createElement("canvas");
      canvas.width = 700;
      canvas.height = 400;
      canvas.getContext("2d")!.fillRect(0, 0, canvas.width, canvas.height);
      return canvas.toDataURL().split(",")[1]!;
    });
    await page.getByTestId("capture-import-input").setInputFiles({
      name: "Layout.png", mimeType: "image/png", buffer: Buffer.from(png, "base64"),
    });
    const surface = page.getByTestId("capture-surface");
    await page.locator('[data-tool="pin"]').click();
    await surface.click({ position: { x: 180, y: 120 } });
    const note = page.getByLabel("Note for Pin 1");
    await note.fill("Align the heading with the order list");
    await page.getByLabel("Summary", { exact: true }).fill("Checkout layout");
    const posts = new Map<string, number>();
    page.on("request", request => {
      if (request.method() !== "POST") return;
      const path = new URL(request.url()).pathname;
      posts.set(path, (posts.get(path) ?? 0) + 1);
    });
    const restore = async () => {
      await page.getByRole("button", { name: "New capture" }).click();
      await expect(surface).toHaveCount(0);
      await page.getByRole("button", { name: /^Restore:/ }).click();
      await expect(note).toHaveValue("Align the heading with the order list");
      await expect(page.getByTestId("capture-status-badge")).toHaveText("Uploaded");
    };
    const dropResponse = (pattern: string) => page.route(pattern, async route => {
      const response = await route.fetch();
      expect(response.status()).toBe(200);
      await route.abort("connectionreset");
    }, { times: 1 });
    const replay = async (path: string, button: string) => {
      const pending = page.waitForResponse(r => r.request().method() === "POST" && r.url().endsWith(path));
      await page.getByTestId(button).click();
      const response = await pending;
      expect(response.status()).toBe(200);
      expect(await response.headerValue("x-atrium-idempotent-replay")).toBe("true");
      return response.json();
    };
    await dropResponse("**/captures/*/task");
    const upload = page.waitForResponse(r => r.url().endsWith("/captures") && r.request().method() === "POST");
    await page.getByTestId("capture-create-task").click();
    const receipt = await upload;
    expect(receipt.status()).toBe(200);
    const { capture, round } = await receipt.json();
    expect(capture.source).toBe("desktop");
    expect(capture.round_id).toBe(round.id);
    await expect(page.getByTestId("capture-action-error")).toBeVisible();
    await restore();
    const task = await replay(`/captures/${capture.id}/task`, "capture-create-task");
    expect(task.task.status).toBe("backlog");
    expect(task.link.round_id).not.toBe(round.id);
    await expect(page.getByTestId("capture-action-result")).toContainText(task.task.id);
    await expect(page.getByTestId("capture-notice")).toHaveText("Task saved. Awaiting approval.");

    await dropResponse("**/design/studies");
    const studyPost = page.waitForRequest(r => r.method() === "POST" && r.url().endsWith("/design/studies"));
    await page.getByTestId("capture-create-study").click();
    const body = (await studyPost).postDataJSON();
    expect(body.source_capture).toEqual({ capture_id: capture.id, round_id: round.id });
    expect(body.brief).not.toContain("Align the heading");
    expect(JSON.stringify(body)).not.toContain(png.slice(0, 32));
    await expect(page.getByTestId("capture-action-error")).toContainText("retry creating the design study");
    const project = `/api/v1/projects/${capture.project_id}`;
    await expect.poll(async () => {
      const list = await (await page.request.get(`${url}${project}/design/studies`)).json();
      return list.items.map((study: { state: string }) => study.state);
    }).toEqual(["variants_ready"]);
    await restore();
    const study = await replay("/design/studies", "capture-create-study");
    const result = page.getByTestId("capture-design-study-result");
    await expect(result).toHaveAttribute("data-study-id", study.id);
    await expect(result).toContainText("Variants ready");
    await expect(result).not.toContainText("Generating variants");
    await page.getByTestId("capture-open-design-study").click();
    await expect(page.locator('[data-study-detail="loaded"]')).toBeVisible();
    await expect(page.locator("[data-variant-strip] [data-variant-id]")).toHaveCount(3);
    await expect(page.frameLocator("iframe[data-preview-frame]").locator("h1")).toHaveText("Compact order");
    expect(Object.fromEntries(posts)).toEqual({
      [`${project}/captures`]: 1,
      [`/api/v1/captures/${capture.id}/task`]: 2,
      [`${project}/design/studies`]: 2,
    });
  });
});
