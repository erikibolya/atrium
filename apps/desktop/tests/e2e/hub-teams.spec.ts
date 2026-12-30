import { expect, test, type Locator, type Page } from "@playwright/test";
import { makeMetrics, makeTask, makeTeam, TEAM_ID, TASK_ID } from "../p6_03_fakes";
import { RUNTIME_PROJECT_ID as project, RUNTIME_PROJECT_ID_2 as billing } from "../p6_05_runtime_fakes";

const qa = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f02";
const finance = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f03";
const longName = "Kontrola přístupnosti pokladny a ověření plateb na mobilních zařízeních";
const boardView = '[data-hub-view="board"]';
const metricsView = '[data-hub-view="metrics"]';
const filter = 'select[data-hub-team-filter="true"]';
const narrow = { width: 1024, height: 640 };
test.use({ viewport: narrow });

async function openHub(page: Page, locale: "en" | "cs", pat = false) {
  const state = {
    revoked: false, otherAccount: false, hold: false, calls: [] as URL[],
    writes: [] as unknown[], teamReads: 0, denyTeams: false,
    release: () => {}, delivered: false, badRequests: [] as string[],
  };
  const gate = new Promise<void>(resolve => { state.release = resolve; });
  const checkout = makeTask({ project_id: project, title: "Verify keyboard checkout", status: "ready" });
  const tasks = [
    checkout,
    { ...checkout, id: TASK_ID.slice(0, -1) + "5", title: "Check second receipt" },
    { ...checkout, id: TASK_ID.slice(0, -1) + "6", team_id: qa, title: "Mobile QA" },
    { ...checkout, id: TASK_ID.slice(0, -1) + "7", team_id: finance, project_id: billing, title: "Invoice review" },
  ];
  await page.exposeFunction("writeTeamFixture", (path: string, body: {
    message?: string; title?: string; team_id?: string; attachments?: { filename: string }[];
  }) => {
    state.writes.push({ path, body });
    const backlog = path.endsWith("/tasks");
    const task = makeTask({ id: TASK_ID.slice(0, -1) + "9", team_id: body.team_id, project_id: project,
      title: body.title ?? body.message, status: backlog ? "backlog" : "ready", role_key: "orchestrator" });
    tasks.push(task);
    const artifacts = body.attachments?.map(file => ({ id: "attachment", project_id: project,
      task_id: task.id, filename: file.filename, kind: "intake_attachment" })) ?? [];
    return { status: backlog ? 200 : 201, body: JSON.stringify(backlog ? task : { task, artifacts }), content_type: "application/json" };
  });
  await page.exposeFunction("readTeamFixture", async (path: string) => {
    const url = new URL(path, "http://fixture.invalid");
    const [, , , kind, id, resource] = url.pathname.split("/");
    const team = url.searchParams.get("team_id");
    const cursor = url.searchParams.get("cursor");
    const reply = (data: unknown, status = 200) => ({ status, body: JSON.stringify(data), content_type: "application/json" });
    const list = (items: unknown[]) => reply({ items, has_more: false, project_id: id });
    const denied = () => reply({ error: { code: "not_found", message: "Not found." } }, 404);
    if (kind === "tasks" && id === checkout.id) {
      if (!resource) return reply(checkout);
      if (resource === "feedback") return reply({
        task_id: id, project_id: project, task_revision: 4, task_status: "ready",
        decisions: { items: [], has_more: false },
      });
      return list([]);
    }
    if (kind !== "projects" || !id) return null;
    const visible = id === billing ? [finance] : state.otherAccount || state.revoked ? [qa] : [TEAM_ID, qa];
    if (resource === "teams") {
      state.teamReads++;
      if (state.denyTeams) return denied();
      const options = visible.map(value => makeTeam({
        project_id: id, id: value, name: value === finance ? "Invoicing" : value === qa ? longName : "Checkout team",
        is_default: value !== qa,
      }));
      if (options.length === 2 && !cursor) return reply({ items: options.slice(0, 1), has_more: true, next_cursor: "directory" });
      return list(cursor === "directory" ? options.slice(1) : options);
    }
    if (resource === "supervisor") return reply({ project_id: id, state: "healthy" });
    if (resource === "budgets") return reply({ project_id: id, decision: "allow", waits: [] });
    if (["agents", "tasks", "runs", "roles", "artifacts", "model-availability"].includes(resource ?? "")) return list([]);
    if (resource !== "board" && resource !== "metrics") return null;
    state.calls.push(url);
    if ((team && !visible.includes(team)) || (cursor && (team !== TEAM_ID || cursor !== "checkout:2"))) {
      state.badRequests.push(path);
      return denied();
    }
    if (resource === "metrics") {
      if (!team && pat) return denied();
      const metrics = makeMetrics({ project_id: id });
      metrics.runs.total_runs = team === TEAM_ID ? 417 : team === qa ? 218 : 635;
      return reply(metrics);
    }
    const rows = tasks.filter(task => task.project_id === id && visible.includes(task.team_id!) &&
      (!team || task.team_id === team));
    const backlog = rows.filter(task => task.status === "backlog").length;
    const tab = url.searchParams.get("tab");
    const matching = rows.filter(task => (task.status === "backlog") === (tab === "backlog"));
    const more = team === TEAM_ID && !cursor && matching.length > 1;
    const items = (more ? matching.slice(0, 1) : cursor ? matching.slice(1) : matching).map(task => ({
      ...task, tab: task.status === "backlog" ? "backlog" : "queued", needs_attention: false, is_goal: false, children: [], child_count: 0,
    }));
    if (cursor && state.hold) {
      await gate;
      state.delivered = true;
    }
    return reply({
      project_id: id, revision: 1, as_of_seq: 0,
      counts: { backlog, queued: rows.length - backlog, failed: 0, in_progress: 0, done: 0, cancelled: 0, total: rows.length },
      total_count: matching.length, items, has_more: more, next_cursor: more ? "checkout:2" : undefined,
    });
  });
  await page.goto(`/tests/e2e/hub-teams.html?locale=${locale}${pat ? "&pat" : ""}`);
  const board = page.locator(boardView);
  await expect(board.getByText(checkout.title, { exact: true })).toBeVisible();
  await expect(board.locator(`${filter} option`)).toHaveCount(3);
  return state;
}

for (const locale of ["en", "cs"] as const) {
  test(`fixed destination when saving an Aria goal to backlog (${locale})`, async ({ page }) => {
    const state = await openHub(page, locale);
    const cs = locale === "cs";
    await page.locator(filter).selectOption(qa);
    await page.getByRole("button", { name: cs ? "Nový úkol" : "New task" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.locator("[data-task-target]")).toContainText(longName);
    await dialog.getByLabel(cs ? "Zpráva" : "Message", { exact: true }).fill("Check backlog");
    await dialog.getByRole("button", { name: cs ? "Uložit bez spuštění" : "Save to backlog" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByText("Check backlog", { exact: true })).toBeVisible();
    expect(state.writes).toEqual([{ path: `/api/v1/projects/${project}/tasks`, body: {
      title: "Check backlog", description: "Check backlog", kind: "implementation", team_id: qa, role_key: "orchestrator",
    } }]);
  });

  test(`fixed destination with a long name and a local attachment preview (${locale})`, async ({ page }) => {
    const state = await openHub(page, locale);
    const cs = locale === "cs";
    await page.locator(filter).selectOption(qa);
    await page.getByRole("button", { name: cs ? "Nový úkol" : "New task" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.locator("[data-task-target]")).toHaveText(`${cs ? "Cílový tým" : "Target team"}: ${longName}`);
    await dialog.getByLabel(cs ? "Zpráva" : "Message", { exact: true }).fill("Checkout request");
    const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC";
    await dialog.locator("input[type=file]").setInputFiles({
      name: "checkout.png", mimeType: "image/png", buffer: Buffer.from(png, "base64"),
    });
    const preview = dialog.getByRole("img", { name: cs ? "Náhled souboru checkout.png" : "Preview of checkout.png" });
    await expect(preview).toBeVisible();
    await expect.poll(() => preview.evaluate(el => (el as HTMLImageElement).naturalWidth)).toBe(1);
    expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await dialog.getByRole("button", { name: cs ? "Poslat Arii" : "Send to Aria" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByText("Checkout request", { exact: true })).toBeVisible();
    expect(state.writes).toEqual([{ path: `/api/v1/projects/${project}/intake`, body: {
      message: "Checkout request", team_id: qa, attachments: [{ filename: "checkout.png", data_base64: png }],
    } }]);
  });
}

async function geometry(view: Locator, controls: Locator[]) {
  const bounds = (await view.boundingBox())!;
  const boxes = [];
  for (const el of controls) {
    await expect(el).toBeInViewport({ ratio: 0.99 });
    const box = (await el.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(bounds.x - 1);
    expect(box.x + box.width).toBeLessThanOrEqual(bounds.x + bounds.width + 1);
    expect(box.height).toBeGreaterThanOrEqual(20);
    for (const prior of boxes) {
      const x = Math.min(prior.x + prior.width, box.x + box.width) - Math.max(prior.x, box.x);
      const y = Math.min(prior.y + prior.height, box.y + box.height) - Math.max(prior.y, box.y);
      expect(Math.min(x, y), `${el} overlaps a neighbouring control`).toBeLessThanOrEqual(0);
    }
    boxes.push(box);
  }
  expect(await view.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  expect(await view.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(1);
}

for (const locale of ["en", "cs"] as const) {
  test(`PAT reloads teams by keyboard after denial and revocation (${locale})`, async ({ page }) => {
    const state = await openHub(page, locale, true);
    const cs = locale === "cs";
    await page.setViewportSize({ width: 720, height: 640 });
    const select = page.locator(filter);
    const reload = page.getByRole("button", { name: cs ? "Načíst týmy znovu" : "Reload teams" });
    const board = page.locator(boardView);
    await select.selectOption(TEAM_ID);
    await expect(board.locator("[data-board-card]")).toHaveCount(1);
    await geometry(board, [reload, select, board.locator("#hub-board-priority")]);
    const start = state.calls.length;
    const before = state.teamReads;
    state.denyTeams = true;
    await select.press("Shift+Tab");
    await expect(reload).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(select).toHaveAccessibleDescription(cs ? /nepodařilo načíst/ : /Could not load/);
    await expect(board.locator("[data-board-card]")).toHaveCount(0);
    state.denyTeams = false;
    state.revoked = true;
    await reload.press("Enter");
    await expect(select).toHaveAccessibleDescription(cs ? /není dostupný/ : /is unavailable/);
    await page.getByRole("tab", { name: cs ? "Metriky" : "Metrics", exact: true }).click();
    await expect(select).toHaveValue("unavailable");
    await geometry(page.locator(metricsView), [reload, select, page.locator("#hub-metrics-from")]);
    expect(state.calls).toHaveLength(start);
    expect(state.teamReads).toBe(before + 2);
    state.revoked = false;
    await reload.press("Enter");
    await expect(select).toHaveValue(TEAM_ID);
    await expect(page.locator(metricsView).locator("[data-metric-card]").filter({ hasText: "417" })).toBeVisible();
    expect(state.calls.slice(start).map(url => url.searchParams.get("team_id"))).toEqual([TEAM_ID]);
    expect(state.teamReads).toBe(before + 4);
    expect(state.badRequests).toEqual([]);
  });

  test(`Hub teams: keyboard, geometry, detail, paging and metrics (${locale})`, async ({ page }) => {
    const state = await openHub(page, locale);
    const cs = locale === "cs";
    const board = page.locator(boardView);
    const select = board.getByRole("combobox", { name: cs ? "Filtr týmu" : "Team filter" });
    const search = board.getByRole("textbox", { name: cs ? "Hledat úkoly" : "Search tasks" });
    const priority = board.locator("#hub-board-priority");
    const clear = board.getByRole("button", { name: cs ? "Vymazat filtry (1)" : "Clear filters (1)" });
    const create = board.getByRole("button", { name: cs ? "Nový úkol" : "New task", exact: true });
    await expect(select.locator("option:checked")).toHaveText(cs ? "Všechny dostupné týmy" : "All accessible teams");
    await page.keyboard.press("/");
    await expect(search).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(select).toBeFocused();
    await expect(select).not.toHaveCSS("box-shadow", "none");
    await page.keyboard.press("End");
    await expect(select).toHaveValue(qa);
    await expect(board.locator("[data-board-card]")).toHaveCount(1);
    await expect(select).toBeFocused();
    await expect(select.locator("option:checked")).toHaveText(longName);
    for (const size of [narrow, { width: 720, height: 640 }]) {
      await page.setViewportSize(size);
      await geometry(board, [select, search, priority, clear, create]);
      // Preserve the existing minimum-size Hub toolbar contract when the
      // directory adds another control, including translated button labels.
      if (size === narrow) {
        const row = (await search.boundingBox())!.y;
        expect.soft((await priority.boundingBox())!.y, "Priority must stay beside search").toBeCloseTo(row, 0);
        expect.soft((await create.boundingBox())!.y, "New task must stay beside search").toBeCloseTo(row, 0);
      }
    }
    await select.press("ArrowUp");
    await expect(select).toHaveValue(TEAM_ID);
    const more = board.getByRole("button", { name: cs ? "Načíst další" : "Load more" });
    await more.press("Enter");
    await expect(board.getByText("Check second receipt")).toBeVisible();
    await expect(board.locator("[data-board-shown]")).toHaveAttribute("data-board-shown", "2");
    await expect(more).toHaveCount(0);
    await board.getByRole("button", { name: /^Verify keyboard checkout/ }).press("Enter");
    await page.getByRole("button", { name: cs ? "Zpět na tabuli" : "Back to board" }).press("Enter");
    await expect(select).toHaveValue(TEAM_ID);
    await expect(more).toBeVisible();
    await expect(board.getByText("Check second receipt")).toHaveCount(0);
    await board.getByRole("button", { name: /^Verify keyboard checkout/ }).press("Enter");
    await expect(page.getByRole("button", { name: cs ? "Zpět na tabuli" : "Back to board" })).toBeVisible();
    await page.getByRole("tab", { name: cs ? "Metriky" : "Metrics", exact: true }).press("Enter");
    const metrics = page.locator(metricsView);
    await expect(metrics.locator(filter)).toHaveValue(TEAM_ID);
    const total = metrics.locator(`[data-metric-card="${cs ? "Celkem běhů" : "Total runs"}"]`);
    await expect(total).toContainText("417");
    for (const size of [{ width: 720, height: 640 }, narrow]) {
      await page.setViewportSize(size);
      await geometry(metrics, [metrics.locator(filter), metrics.locator("#hub-metrics-from"),
        metrics.locator("#hub-metrics-to"), metrics.locator("#hub-metrics-bucket"),
        metrics.locator("#hub-metrics-role"), metrics.locator("[data-metrics-apply]")]);
    }
    await page.getByRole("tab", { name: cs ? "Tabule" : "Board", exact: true }).press("Enter");
    await expect(select).toHaveValue(TEAM_ID);
    await expect(more).toBeVisible();
    await clear.press("Enter");
    await expect(search).toBeFocused();
    await expect(select).toHaveValue("");
    await expect(board.locator("[data-board-card]")).toHaveCount(3);
    expect(state.badRequests).toEqual([]);
  });
}

test("Hub teams: late cursor, project switch and native account change", async ({ page }) => {
  const state = await openHub(page, "en");
  const board = page.locator(boardView);
  const select = board.locator(filter);
  state.hold = true;
  await select.selectOption(TEAM_ID);
  await board.getByRole("button", { name: "Load more" }).click();
  await expect.poll(() => state.calls.some(url => url.searchParams.has("cursor"))).toBe(true);
  await select.selectOption(qa);
  await expect(board.getByText("Mobile QA")).toBeVisible();
  state.release();
  await expect.poll(() => state.delivered).toBe(true);
  for (const tab of ["attention", "approvals"]) {
    await board.locator(`[data-board-tab="${tab}"]`).click();
    await expect(board.locator(`[data-hub-project-queue="${tab}"]`)).toContainText("Project-wide");
    await expect(select).toHaveCount(0);
  }
  await board.locator('[data-board-tab="queued"]').click();
  await expect(select).toHaveValue(qa);
  await expect(board.getByText("Check second receipt")).toHaveCount(0);
  const switcher = page.locator('[data-slot="project-switcher-trigger"]');
  await switcher.click();
  await page.getByRole("menuitemradio", { name: "Billing Portal" }).click();
  await expect(switcher).toBeFocused();
  await expect(board.getByText("Invoice review")).toBeVisible();
  await expect(select).toHaveValue("");
  await expect(select.locator("option")).toHaveCount(2);
  await select.selectOption(finance);
  await expect(select).toHaveValue(finance);
  // The unfiltered Billing board also shows Invoice review.
  await expect.poll(() => state.calls.some(url =>
    url.pathname === `/api/v1/projects/${billing}/board` && url.searchParams.get("team_id") === finance,
  )).toBe(true);
  await expect(board.getByText("Invoice review")).toBeVisible();
  await switcher.click();
  await page.getByRole("menuitemradio", { name: "Checkout Revamp" }).click();
  await expect(select).toHaveValue("");
  await select.selectOption(TEAM_ID);
  await expect(board.getByRole("button", { name: "Load more" })).toBeVisible();
  state.otherAccount = true;
  await page.evaluate(() => window.dispatchEvent(new Event("fixture-account-change")));
  await expect(board.getByText("Mobile QA")).toBeVisible();
  await expect(select).toHaveValue("");
  await expect(select.locator("option")).toHaveCount(2);
  await expect(page.getByText("Checkout team", { exact: true })).toHaveCount(0);
  await expect(board.getByText("Verify keyboard checkout")).toHaveCount(0);
  expect(state.badRequests).toEqual([]);
});

test("Hub teams: owner PAT recovers from unscoped 404 and loses a grant without widening", async ({ page }) => {
  const state = await openHub(page, "cs", true);
  await page.getByRole("tab", { name: "Metriky", exact: true }).click();
  const metrics = page.locator(metricsView);
  const select = metrics.locator(filter);
  await expect(metrics.locator("[data-hub-team-hint]")).toHaveText("Vyberte dostupný tým pro zobrazení metrik.");
  await select.selectOption(TEAM_ID);
  await expect(metrics.locator('[data-metric-card="Celkem běhů"]')).toContainText("417");
  const reads = () => state.calls.filter(url => url.pathname.endsWith("/metrics")).length;
  const before = reads();
  state.revoked = true;
  await page.getByRole("button", { name: "Obnovit soupisku" }).click();
  await expect(select).toHaveAccessibleDescription(/Vybraný tým není dostupný/);
  await expect(metrics.locator("[data-metric-card]")).toHaveCount(0);
  await expect(select.locator(`option[value="${TEAM_ID}"]`)).toHaveCount(0);
  expect(reads()).toBe(before);
  await select.selectOption(qa);
  await expect(metrics.locator('[data-metric-card="Celkem běhů"]')).toContainText("218");
  await page.getByRole("tab", { name: "Tabule", exact: true }).click();
  await expect(page.locator(`${boardView} ${filter}`)).toHaveValue(qa);
  await expect(page.locator(boardView).getByText("Mobile QA")).toBeVisible();
  expect(state.badRequests).toEqual([]);
});
