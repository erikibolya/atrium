import { expect, test, type Locator } from "@playwright/test";

async function box(locator: Locator) {
  await expect(locator).toBeVisible();
  return (await locator.boundingBox())!;
}

test("the shell labels modules on wide screens and respects the user's choice across restarts", async ({ page }) => {
  const resize = (width: number) => page.setViewportSize({ width, height: 720 });
  await resize(1366);
  await page.goto("/tests/e2e/workspaces.html?locale=cs");
  const rail = page.getByRole("navigation", { name: "Moduly pracovního prostoru" });
  const choice = () => page.evaluate(() => localStorage.getItem("atrium.activity-rail.expanded"));
  const labels = rail.locator("[data-slot=activity-rail-label]");
  const toggle = rail.locator("[data-slot=activity-rail-toggle]");
  await expect(rail).toHaveAttribute("data-expanded", "true");
  await expect(rail.getByText("Nabídka účtu")).toBeVisible();
  for (const name of ["Hub", "Design", "Brief", "Capture"]) {
    const module = rail.getByRole("button", { name, exact: true });
    const label = module.locator("[data-slot=activity-rail-label]");
    await expect(label).toHaveText(name);
    await expect(label).toBeInViewport({ ratio: 1 });
    expect(await label.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
    await module.click();
    await expect(module).toHaveAttribute("aria-current", "page");
    await expect(page.locator(`[data-workspace-header="${name.toLowerCase()}"]`)).toBeVisible();
  }
  await resize(800);
  await expect(labels).toHaveCount(0);
  await expect(rail.getByText("Nabídka účtu")).not.toBeVisible();
  await expect(page.getByTestId("capture-import-button")).toBeInViewport();
  await resize(1920);
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(await choice()).toBeNull();
  await toggle.focus();
  await page.keyboard.press("Enter");
  expect(await choice()).toBe("false");
  await page.reload();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await resize(680);
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(await choice()).toBe("true");
  await page.reload();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await rail.getByRole("button", { name: "Capture", exact: true }).click();
  await expect(page.getByTestId("capture-import-button")).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(680);
});

test("the roster starts at the top and every board summary precedes its empty state", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1032 });
  await page.goto("/tests/e2e/workspaces.html");
  const hub = page.locator("[data-hub-module]");
  const roster = hub.getByRole("complementary", { name: "Team roster" });
  await expect(roster.getByText("Vera")).toBeVisible();
  const teams = await box(roster);
  await expect(roster.getByRole("button", { name: "Hire" })).toHaveCount(0);
  await expect(roster.getByRole("button", { name: "New agent" })).toBeVisible();
  await expect(roster.getByRole("heading", { name: "Team roster" })).toBeVisible();
  const sections = await box(hub.getByRole("tablist", { name: "Hub sections" }));
  const board = hub.getByRole("region", { name: "Board" });
  const states = await box(board.locator("[role=tablist]"));
  await expect(hub.locator("[data-hub-budget-status]")).toHaveCount(0);
  expect.soft(teams.y).toBeCloseTo((await box(hub)).y, 0);
  expect.soft(sections.x).toBeGreaterThanOrEqual(teams.x + teams.width);
  expect.soft(sections.y + sections.height).toBeLessThanOrEqual(states.y);
  expect.soft((await box(hub.locator("[data-hub-project-name]"))).width).toBeLessThanOrEqual(1);
  for (const tab of ["backlog", "queued", "in_progress", "failed", "done", "approvals", "attention"]) {
    const button = board.locator(`[data-board-tab="${tab}"]`);
    await button.click();
    await expect(button).toHaveAttribute("aria-selected", "true");
    const empty = await box(board.locator('[data-hub-state="empty"]'));
    const summary = await box(board.locator(`[data-board-summary="${tab}"]`));
    expect(summary.y + summary.height).toBeLessThanOrEqual(empty.y);
    expect(empty.x).toBeGreaterThanOrEqual(teams.x + teams.width);
  }
});

test("the roster keeps team counts and agent model details available without repeating them on every row", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 768 });
  await page.goto("/tests/e2e/workspaces.html?locale=cs");
  const roster = page.getByRole("complementary", { name: "Soupiska týmu" });
  const designer = roster.locator('[data-roster-agent="agent-1"]');
  await expect(designer.getByText("Designér", { exact: true })).toBeVisible();
  await expect(roster.getByRole("button", { name: "Development" })).toHaveAccessibleDescription(/5.*5.*0.*5.*0/);
  const model = designer.getByText("Model nenastaven", { exact: true });
  await expect(model).not.toBeVisible();
  const summary = designer.locator("summary");
  await summary.focus();
  await page.keyboard.press("Enter");
  await expect(model).toBeVisible();
  await summary.click();
  await expect(model).not.toBeVisible();
  await expect(roster.getByText("Quinn", { exact: true })).toBeInViewport();
});

test("a narrow roster traps focus, dismisses with Escape and remains accessible when resized", async ({ page }) => {
  await page.setViewportSize({ width: 680, height: 720 });
  await page.goto("/tests/e2e/workspaces.html");
  const toggle = page.getByRole("button", { name: "Open roster" });
  await toggle.click();
  const drawer = page.getByRole("dialog", { name: "Team roster" });
  await expect(drawer.getByText("Vera")).toBeVisible();
  for (let i = 0; i < 16; i++) {
    await page.keyboard.press("Tab");
    await expect(drawer.locator(":focus")).toHaveCount(1);
  }
  await page.keyboard.press("Escape");
  await expect(toggle).toBeFocused();
  await toggle.click();
  await page.setViewportSize({ width: 1440, height: 720 });
  await expect(drawer).not.toBeVisible();
  await expect(page.getByRole("complementary", { name: "Team roster" }).getByText("Vera")).toBeVisible();
  await page.getByRole("button", { name: "New task", exact: true }).click({ trial: true });
});

test("the roster distinguishes one escalated run, the inherited next model and another agent's pause", async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 900 });
  await page.goto("/tests/e2e/workspaces.html?activity");
  const roster = page.getByRole("complementary", { name: "Team roster" });
  const agent = roster.locator('[data-roster-agent="agent-0"]');
  const live = agent.locator('[data-agent-current-model-source="escalation"]');
  await expect(live).toBeVisible();
  await expect(live).toContainText("local/strong");
  const next = agent.locator('[data-agent-model-source="global_default"]');
  await expect(next).toBeVisible();
  await expect(next).toContainText("local/regular");
  await expect(agent.locator("[data-agent-model-paused]")).toHaveCount(0);
  const qa = roster.locator('[data-roster-agent="agent-4"]');
  await expect(qa.locator("[data-agent-model-paused]")).toBeVisible();
  await expect(roster.locator('[data-model-warning-role="qa"]')).toContainText("Build host");
  await agent.locator("summary").click();
  await expect(next).not.toBeVisible();
  await expect(agent.locator("[data-agent-current-run]")).toBeVisible();
  expect(await roster.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
});

test("a waiting task links to its cancelled prerequisite and keeps the board usable at 125%", async ({ page }) => {
  await page.setViewportSize({ width: 680, height: 640 });
  await page.goto("/tests/e2e/workspaces.html?locale=cs&waiting&theme=atrium-high-contrast");
  await page.locator("html").evaluate(el => { el.style.fontSize = "125%"; });
  const hub = page.locator("[data-hub-module]");
  const status = hub.locator('[data-hub-ready-wait="waiting"]');
  const summary = status.locator("summary");
  await expect(summary).toHaveText("Čeká se na předchozí úkoly1 úkolNejdelší čekání: 9 minPodrobnosti");
  await expect(status).toHaveAttribute("role", "status");
  const card = hub.getByRole("button", { name: /^Klávesnice v pokladně/ });
  await expect(card).toContainText("Čeká na 1 úkol");
  await expect(card).toBeInViewport({ ratio: 0.9 });
  const compact = await box(status);
  expect(compact.height).toBeLessThan(85);
  await summary.focus();
  await page.keyboard.press("Enter");
  await expect(status.getByText(/V detailu úkolu otevřete/)).toBeVisible();
  expect((await box(status)).height).toBeGreaterThan(compact.height);
  expect(await status.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await summary.click();
  await card.click();
  const list = hub.getByRole("list", { name: "Závislosti" });
  await expect(list).toContainText("Zrušeno");
  await expect(list).toContainText("tuto závislost odeberte nebo nahraďte");
  const dependency = list.getByRole("button", { name: "Připravit data pro pokladnu" });
  await dependency.focus();
  await page.keyboard.press("Enter");
  await expect(hub.getByRole("heading", { name: "Připravit data pro pokladnu" })).toBeVisible();
  await expect(hub.locator("[data-task-status]")).toHaveAttribute("data-task-status", "cancelled");
  await hub.getByRole("button", { name: "Zpět na tabuli" }).click();
  await expect(card).toContainText("Čeká na 1 úkol");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(680);
});

for (const mode of ["scope", "evidence"]) {
  test(`Czech task recovery: ${mode}, narrow window, reopen saved result`, async ({ page }) => {
    await page.setViewportSize({ width: 680, height: 640 });
    await page.goto(`/tests/e2e/workspaces.html?locale=cs&recovery=${mode}`);
    const board = page.locator("[data-hub-module]");
    await board.getByRole("tab", { name: "Blokované: 1" }).click();
    const card = board.getByRole("button", { name: /^Klávesnice v pokladně/ });
    await card.click();
    const detail = board.locator('[data-hub-view="task"]');
    await expect(detail.getByText("Technické údaje")).toBeVisible();
    await expect(detail.getByText("Revize", { exact: true })).not.toBeVisible();
    await expect(detail.locator("[data-task-attention-next-step]")).toBeInViewport();
    const split = mode === "scope";
    await detail.getByRole("button", { name: split ? "Rozdělit úkol" : "Doplnit podklady" }).click();
    const dialog = page.getByRole("dialog");
    const submit = dialog.getByRole("button", { name: split ? "Rozdělit úkol" : "Odblokovat úkol" });
    await expect(submit).toBeDisabled();
    if (split) {
      await dialog.getByRole("checkbox", { name: /Opravit pořadí/ }).check();
      await expect(dialog.getByLabel("Názvy podúkolů")).toBeDisabled();
    } else {
      await dialog.getByLabel("Podklady pro hodnotitele").fill("Záznam je v docs/check.md");
    }
    expect(await dialog.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
    await submit.click();
    await expect(dialog).toHaveCount(0);
    await expect(detail.getByText(split ? "Vytvořen 1 podúkol" : /Připraveno\..*ID příkazu/)).toBeVisible();
    await detail.getByRole("button", { name: "Zpět na tabuli" }).click();
    await expect(board.getByRole("tab", { name: `Blokované: ${split ? 1 : 0}` })).toHaveAttribute("aria-selected", "true");
    if (!split) await board.locator('[data-board-tab="queued"]').click();
    await card.click();
    if (split) {
      const children = detail.getByRole("list", { name: "Podúkoly" });
      await expect(children.getByRole("listitem")).toHaveCount(1);
      await children.getByRole("button", { name: /Opravit pořadí/ }).click();
      await expect(detail.locator("[data-task-status]")).toHaveAttribute("data-task-status", "backlog");
      await detail.getByRole("button", { name: "Klávesnice v pokladně" }).click();
      await expect(detail.locator("[data-task-status]")).toHaveAttribute("data-task-status", "blocked");
      await expect(children.getByRole("listitem")).toHaveCount(1);
    } else {
      await expect(detail.locator("[data-task-status]")).toHaveAttribute("data-task-status", "ready");
      await expect(detail.getByText("Záznam je v docs/check.md")).toBeVisible();
      await expect(detail.locator("[data-task-attention-reason]")).toHaveCount(0);
    }
    expect(await detail.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  });
}

test("a manager can fix the Designer model and request a new generation in the original study", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 710 });
  await page.goto("/tests/e2e/workspaces.html?generation");
  const rail = page.getByRole("navigation", { name: "Workspace modules" });
  await rail.getByRole("button", { name: "Design", exact: true }).click();
  await page.getByRole("button", { name: "Open study Simplify checkout" }).click();
  const panel = page.locator("[data-generation-panel]");
  await expect(panel).toHaveAttribute("data-generation-state", "failed");
  await panel.getByRole("button", { name: "Configure Designer" }).click();
  const settings = page.getByRole("dialog", { name: "Project settings" });
  await expect(settings.getByRole("tab", { name: "Roles & Agents" })).toHaveAttribute("aria-selected", "true");
  await expect(settings.locator("#hub-roles-filter-key")).toHaveValue("designer");
  const role = settings.locator('[data-role-key="designer"]');
  await role.getByRole("button", { name: "Edit" }).click();
  const edit = page.getByRole("dialog", { name: "Edit role" });
  await expect(edit.locator("#hub-role-model")).toHaveAccessibleDescription(/provider\/model/);
  await edit.locator("#hub-role-model").fill("local/vision");
  await edit.getByRole("button", { name: "Save role" }).click();
  await expect(settings.getByText("Role saved", { exact: true })).toBeVisible();
  await expect(role).toHaveAttribute("data-role-effective-model", "local/vision");
  await page.keyboard.press("Escape");
  await expect(settings).not.toBeVisible();
  await expect(panel).toHaveAttribute("data-generation-state", "failed");
  await panel.getByRole("button", { name: "Generate again" }).click();
  await expect(panel).toHaveAttribute("data-generation-state", "queued");
  await rail.getByRole("button", { name: "Brief", exact: true }).click();
  await rail.getByRole("button", { name: "Design", exact: true }).click();
  const study = page.getByRole("button", { name: "Open study Simplify checkout" });
  await expect(study).toHaveCount(1);
  await expect(page.getByText("Retain the order summary.")).toBeVisible();
  await study.click();
  await expect(panel).toHaveAttribute("data-generation-state", "queued");
  await panel.getByRole("button", { name: "Run this preview only" }).click();
  const approval = page.getByRole("dialog", { name: "Run this preview only?" });
  await expect(approval).toContainText("15 minutes");
  await expect(approval).toContainText("Simplify checkout");
  await approval.getByRole("button", { name: "Run preview" }).click();
  await expect(approval).not.toBeVisible();
  await expect(panel).toContainText("Only this preview can start");
  await rail.getByRole("button", { name: "Brief", exact: true }).click();
  await rail.getByRole("button", { name: "Design", exact: true }).click();
  await study.click();
  await expect(panel).toContainText("Only this preview can start");
  await expect(panel.getByRole("button", { name: "Run this preview only" })).toHaveCount(0);
});

test("a member sees how to get help without a privileged Designer settings action", async ({ page }) => {
  await page.goto("/tests/e2e/workspaces.html?generation&member");
  await page.getByRole("navigation", { name: "Workspace modules" }).getByRole("button", { name: "Design", exact: true }).click();
  await page.getByRole("button", { name: "Open study Simplify checkout" }).click();
  const panel = page.locator("[data-generation-panel]");
  await expect(panel).toContainText("Ask a project manager");
  await expect(panel.getByRole("button", { name: "Configure Designer" })).toHaveCount(0);
});

test("a manager using a PAT can see the pause but cannot authorize a preview or a protected recovery", async ({ page }) => {
  await page.goto("/tests/e2e/workspaces.html?pat&queued&recovery=evidence&locale=cs");
  const board = page.locator("[data-hub-module]");
  await board.getByRole("tab", { name: "Blokované: 1" }).click();
  await board.getByRole("button", { name: /^Klávesnice v pokladně/ }).click();
  await expect(board.locator("[data-task-attention-reason]")).toBeVisible();
  await expect(board.getByRole("button", { name: "Doplnit podklady" })).toHaveCount(0);
  await page.goto("/tests/e2e/workspaces.html?pat&queued");
  await page.getByRole("navigation", { name: "Workspace modules" }).getByRole("button", { name: "Design", exact: true }).click();
  await page.getByRole("button", { name: "Open study Simplify checkout" }).click();
  const panel = page.locator("[data-generation-panel]");
  await expect(panel).toContainText("The project loop is paused");
  await expect(panel.getByRole("button", { name: "Run this preview only" })).toHaveCount(0);
});

test("board filters and the create action stay together at laptop widths", async ({ page }) => {
  await page.goto("/tests/e2e/workspaces.html?locale=cs&recovery=evidence");
  const board = page.locator('[data-hub-view="board"]');
  const search = board.getByRole("textbox").first();
  const priority = board.locator("#hub-board-priority");
  const create = board.getByRole("button", { name: "Nový úkol", exact: true });
  await board.getByRole("tab", { name: "Blokované: 1" }).click();
  for (const width of [1366, 1024, 960, 680, 1920]) {
    await page.setViewportSize({ width, height: 720 });
    const filter = await box(search);
    const action = await box(create);
    expect.soft((await box(priority)).y, `Priority at ${width}`).toBeCloseTo(filter.y, 0);
    expect.soft(action.y, `Primary action at ${width}`).toBeCloseTo(filter.y, 0);
    expect.soft(action.x + action.width).toBeLessThanOrEqual(width);
    const states = await box(board.getByRole("tablist"));
    expect.soft(states.y + states.height, `Task states at ${width}`).toBeLessThanOrEqual(filter.y);
    expect.soft(await board.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  }
  await search.fill("Klávesnice");
  await priority.fill("2");
  const task = board.getByRole("button", { name: /^Klávesnice v pokladně/ });
  await task.click();
  await page.getByRole("button", { name: "Zpět na tabuli" }).click();
  await expect(search).toHaveValue("Klávesnice");
  await expect(priority).toHaveValue("2");
  await expect(task).toBeInViewport();
});

test("Capture puts the working import action first when screen capture is unavailable", async ({ page }) => {
  await page.setViewportSize({ width: 680, height: 540 });
  await page.goto("/tests/e2e/workspaces.html?locale=cs&theme=atrium-high-contrast");
  await page.locator("html").evaluate(el => { el.style.fontSize = "125%"; });
  await page.locator("[data-slot=activity-rail]").getByRole("button", { name: "Capture", exact: true }).click();
  const setup = page.getByTestId("capture-setup");
  const notice = await box(setup.getByTestId("capture-unavailable"));
  const choose = setup.getByTestId("capture-import-button");
  const action = await box(choose);
  expect.soft(action.y + action.height).toBeLessThanOrEqual(notice.y);
  await expect.soft(choose).toBeInViewport({ ratio: 1, timeout: 1000 });
  await expect(choose).toBeEnabled();
  await expect(setup.getByTestId("capture-import-panel")).toContainText("Ctrl+V");
  await expect.soft(setup.locator("[data-mode]:visible")).toHaveCount(0, { timeout: 1000 });
  await expect.soft(setup.getByTestId("capture-capture-button")).not.toBeVisible({ timeout: 1000 });
  await expect.soft(setup.getByText(/Vyberte zdroj/)).not.toBeVisible({ timeout: 1000 });
  expect(await setup.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await setup.getByTestId("capture-import-input").setInputFiles({
    name: "test.txt", mimeType: "text/plain", buffer: Buffer.from("Not an image"),
  });
  await expect(setup.getByRole("alert")).toContainText("PNG, JPEG");
  await expect(choose).toBeEnabled();
});

test("a region on a portrait display saves the pixels under the pointer", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/tests/e2e/workspaces.html?portrait");
  const rail = page.locator("[data-slot=activity-rail]");
  const capture = rail.getByRole("button", { name: "Capture", exact: true });
  await capture.click();
  await page.getByRole("button", { name: "Region", exact: true }).click();
  const preview = page.getByTestId("capture-region-preview");
  await expect(preview).toBeVisible();
  await preview.scrollIntoViewIfNeeded();
  const image = await box(preview);
  const width = Math.min(image.width, image.height * 2 / 3);
  const height = width * 3 / 2;
  const left = image.x + (image.width - width) / 2;
  const top = image.y + (image.height - height) / 2;
  // Select the left quarter, well inside the opaque half of the source.
  await page.mouse.move(left + width / 8, top + height / 4);
  await page.mouse.down();
  await page.mouse.move(left + width * 3 / 8, top + height * 3 / 4);
  await page.mouse.up();
  const selection = await box(page.getByTestId("capture-region-selection"));
  expect(Math.abs(selection.width - width / 4)).toBeLessThan(2);
  await page.getByRole("button", { name: "Capture region", exact: true }).click();
  const frozen = page.getByTestId("capture-frozen-image");
  const frame = async () => frozen.evaluate(async (img: HTMLImageElement) => {
    await img.decode();
    const canvas = document.createElement("canvas");
    const width = canvas.width = img.naturalWidth;
    const height = canvas.height = img.naturalHeight;
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(img, 0, 0);
    const pixels = ctx.getImageData(0, 0, width, height).data;
    return { width, height, opaque: pixels.every((value, i) => i % 4 !== 3 || value === 255) };
  });
  const crop = await frame();
  expect.soft(Math.abs(crop.width - 40)).toBeLessThanOrEqual(1);
  expect.soft(Math.abs(crop.height - 120)).toBeLessThanOrEqual(1);
  expect.soft(crop.opaque).toBe(true);
  const stage = await box(page.getByTestId("capture-stage"));
  const surface = await box(page.getByTestId("capture-surface"));
  expect.soft(surface.y).toBeGreaterThanOrEqual(stage.y);
  expect.soft(surface.y + surface.height).toBeLessThanOrEqual(stage.y + stage.height);
  await page.getByTestId("capture-save-draft").click();
  await expect(page.getByText("Draft saved locally.")).toBeVisible();
  await rail.getByRole("button", { name: "Brief", exact: true }).click();
  await capture.click();
  await page.getByRole("button", { name: /^Restore: Portrait display/ }).click();
  expect(await frame()).toEqual(crop);
  await expect(frozen).toBeInViewport({ ratio: 0.99 });
});

test("a narrow Capture editor keeps room for the image and reopens the saved pin after switching modes", async ({ page }) => {
  await page.setViewportSize({ width: 680, height: 800 });
  await page.goto("/tests/e2e/workspaces.html");
  const rail = page.getByRole("navigation", { name: "Workspace modules" });
  const capture = rail.getByRole("button", { name: "Capture", exact: true });
  await capture.click();
  const encoded = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 700;
    canvas.height = 400;
    canvas.getContext("2d")!.fillRect(0, 0, canvas.width, canvas.height);
    return canvas.toDataURL().split(",")[1]!;
  });
  await page.getByTestId("capture-import-input").setInputFiles({
    name: "Example.png", mimeType: "image/png", buffer: Buffer.from(encoded, "base64"),
  });
  const surface = page.getByTestId("capture-surface");
  expect((await box(surface)).width).toBeGreaterThan(360);
  // Wide system fonts wrap the shortcut hint even at the default text size.
  // Reproduce that layout on hosts with narrower fonts as well.
  await page.addStyleTag({ content: `
    [data-testid="capture-keyboard-hint"] { letter-spacing: 0.12em; word-spacing: 0.16em; }
  ` });
  const hint = page.getByTestId("capture-keyboard-hint");
  const lines = await hint.evaluate(el => el.clientHeight / parseFloat(getComputedStyle(el).lineHeight));
  expect(lines).toBeGreaterThan(1.5);
  const image = await box(surface);
  expect(image.width).toBeGreaterThan(360);
  expect(image.width / image.height).toBeCloseTo(700 / 400, 2);
  await expect(surface).toBeInViewport({ ratio: 0.99 });
  await page.locator('[data-tool="pin"]').click();
  await surface.click({ position: { x: 180, y: 120 } });
  const mark = surface.locator('[data-annotation-id][data-annotation-type="pin"]').first();
  await expect(mark).toBeVisible();
  const id = await mark.getAttribute("data-annotation-id");
  const note = page.getByLabel("Note for Pin 1");
  await note.fill("Align the title");
  await page.getByLabel("Summary", { exact: true }).fill("Checkout layout");
  await page.getByTestId("capture-save-draft").click();
  await expect(page.getByText("Draft saved locally.")).toBeVisible();
  await rail.getByRole("button", { name: "Brief", exact: true }).click();
  await expect(page.locator("[data-workspace-header=brief]")).toBeVisible();
  await capture.click();
  await page.getByRole("button", { name: /^Restore:/ }).click();
  await expect(note).toHaveValue("Align the title");
  await expect(mark).toHaveAttribute("data-annotation-id", id!);
  expect((await box(surface)).width).toBeGreaterThan(360);
  await expect(mark).toBeInViewport();
  await expect(page.getByLabel("Summary", { exact: true })).toHaveValue("Checkout layout");
  await expect(page.locator("#capture-project")).toHaveValue("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(680);

  await page.setViewportSize({ width: 800, height: 640 });
  const editor = page.getByTestId("capture-editor");
  const before = await box(editor);
  await page.locator('[data-tool="pin"]').click();
  await surface.click({ position: { x: 80, y: 80 } });
  await page.getByLabel("Note for Pin 2").fill("Check the icon");
  expect((await box(editor)).height).toBeCloseTo(before.height, 0);
  const notes = page.getByTestId("capture-inspector").locator('[data-slot="panel-body"]');
  const preview = await box(surface);
  await notes.hover();
  await page.mouse.wheel(0, 100);
  await expect.poll(() => notes.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
  expect(await box(surface)).toEqual(preview);
  await page.getByLabel("Summary", { exact: true }).evaluate(el => { el.style.height = "9rem"; });
  expect((await box(editor)).height).toBeGreaterThan(before.height);
  expect((await box(surface)).width).toBeGreaterThan(360);
  await expect(mark).toBeInViewport();
});

test("switching projects keeps a Design draft safe and isolates the next project's contents", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 768 });
  await page.goto("/tests/e2e/workspaces.html");
  const rail = page.getByRole("navigation", { name: "Workspace modules" });
  const select = page.getByRole("button", { name: /Switch project .*Checkout Revamp/ });
  await rail.getByRole("button", { name: "Design", exact: true }).click();
  const create = page.getByRole("button", { name: "New study", exact: true });
  await create.click();
  const title = page.getByLabel("Study title");
  await title.fill("Checkout layout");
  await page.keyboard.press("Escape");
  await select.click();
  await page.getByRole("menuitemradio", { name: "Billing Portal" }).click();
  await page.getByRole("button", { name: "Keep editing" }).click();
  await expect(select).toBeVisible();
  await create.click();
  await expect(title).toHaveValue("Checkout layout");
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  await rail.getByRole("button", { name: "Brief", exact: true }).click();
  await expect(page.getByText("Checkout brief", { exact: true })).toBeVisible();
  await select.click();
  await page.getByRole("menuitemradio", { name: "Billing Portal" }).click();
  await expect(page.getByRole("button", { name: /Switch project .*Billing Portal/ })).toBeVisible();
  await expect(page.getByText("Checkout brief", { exact: true })).toHaveCount(0);
  await expect(page.getByText("No briefs yet.", { exact: false })).toBeVisible();
  await expect(page.getByRole("button", { name: "Create brief" })).toBeVisible();
  await rail.getByRole("button", { name: "Design", exact: true }).click();
  await create.click();
  await expect(title).toHaveValue("");
});

for (const theme of ["atrium-light", "atrium-high-contrast"]) {
  test(`Czech labels, filters and actions stay readable at larger text sizes (${theme})`, async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 768 });
    await page.goto(`/tests/e2e/workspaces.html?locale=cs&theme=${theme}`);
    await expect(page.locator("html")).toHaveAttribute("data-atrium-theme", theme);
    await page.locator("html").evaluate(el => { el.style.fontSize = "125%"; });
    const priority = page.locator("#hub-board-priority");
    const fits = await priority.evaluate((el: HTMLInputElement) => {
      const style = getComputedStyle(el);
      const ctx = document.createElement("canvas").getContext("2d")!;
      ctx.font = `${style.fontSize} ${style.fontFamily}`;
      return ctx.measureText(el.placeholder).width + parseFloat(style.paddingLeft) +
        parseFloat(style.paddingRight) <= el.clientWidth;
    });
    expect.soft(fits).toBe(true);
    const rail = page.locator("[data-slot=activity-rail]");
    await page.locator("[data-board-tab=failed]").click();
    await expect(page.getByRole("heading", { name: "Blokované" })).toBeVisible();
    for (const [module, action] of [
      ["Hub", "Nový úkol"], ["Design", "Nová studie"], ["Brief", "Jak používat Brief"],
      ["Capture", "Připojit rozšíření"],
    ] as const) {
      await rail.getByRole("button", { name: module, exact: true }).click();
      const button = page.getByRole("button", { name: action, exact: true });
      await expect(button).toBeInViewport({ ratio: 0.97 });
      await button.click({ trial: true });
      await expect(page.getByRole("button", { name: /^Přepnout projekt/ })).toHaveCount(1);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(1024);
    }
    await expect(page.getByTestId("capture-drafts-panel")).not.toContainText("Offline:");
  });
}

for (const width of [1440, 960, 680]) {
  test(`module navigation, project and header geometry stay stable at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/tests/e2e/workspaces.html?theme=atrium-dark");
    await page.locator("[data-hub-module]").waitFor({ state: "visible" });
    const rail = page.getByRole("navigation", { name: "Workspace modules" });
    const project = page.getByRole("button", { name: "Switch project (current: Checkout Revamp)" });
    const initial = await box(project);
    const start = await box(rail);
    for (const name of ["Hub", "Design", "Brief", "Capture", "Hub"]) {
      const button = rail.getByRole("button", { name, exact: true });
      await button.click();
      await expect(button).toHaveAttribute("aria-current", "page");
      const header = page.locator(`[data-workspace-header="${name.toLowerCase()}"]`);
      const rect = await box(header);
      expect(rect.y).toBeCloseTo(start.y, 0);
      expect(rect.height).toBeLessThanOrEqual(52);
      expect(rect.x + rect.width).toBeLessThanOrEqual(width + 1);
      expect(await box(project)).toEqual(initial);
      await expect(page.locator("#studio-project-switcher")).toHaveCount(0);
      if (name === "Design") {
        await expect(page.getByText("No design studies yet.")).toBeVisible();
        await expect(page.getByRole("button", { name: "New study" })).toHaveCount(1);
        await expect(header.locator("[data-connection=online]")).toHaveCount(0);
      }
      if (name === "Brief") {
        await expect(page.getByRole("heading", { name: "Project contents" })).toBeVisible();
        await expect(page.locator("[data-brief-workspace-view=list]")).not.toContainText("Project: Checkout Revamp");
      }
      if (name === "Capture") {
        await expect(page.getByTestId("capture-inspector")).not.toBeVisible();
        await expect(page.getByTestId("capture-status-connection")).not.toBeVisible();
        const setup = await box(page.getByTestId("capture-module").locator("main"));
        expect(setup.width).toBeGreaterThanOrEqual(380);
        await expect(header.getByRole("button", { name: "Connect extension" })).toBeVisible();
      }
      expect(await header.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
    }
  });
}
