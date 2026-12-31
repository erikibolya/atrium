import { expect, test, type APIResponse, type Locator, type Page, type Request } from "@playwright/test";

async function switchToCzech(page: Page) {
  const session = await page.request.get("/api/v1/auth/session");
  const path = "/api/v1/me/preferences";
  const { revision, theme_id, density, layout, custom_themes } = await (await page.request.get(path)).json();
  const saved = await page.request.put(path, {
    headers: { "X-CSRF-Token": (await session.json()).csrf_token },
    data: { expected_revision: revision, theme_id, density, layout, custom_themes, locale: "cs" },
  });
  expect(saved.ok()).toBeTruthy();
  await page.reload();
}

async function expectReachable(button: Locator) {
  await expect(button).toBeEnabled();
  await button.scrollIntoViewIfNeeded();
  await expect(button).toBeInViewport({ ratio: 1 });
}

test("New task checks a committed backlog task and an intake still in transit", async ({ page }) => {
  const { HUB_TEST_URL, HUB_PROJECT, HUB_TEAM } = process.env;
  expect(HUB_TEST_URL).toMatch(/^http:\/\/127\.0\.0\.87:\d+$/);
  const project = `/api/v1/projects/${HUB_PROJECT}`;
  const posts: string[] = [];
  const teamReads: string[] = [];
  page.on("request", request => {
    const url = new URL(request.url());
    if (request.method() === "POST") posts.push(url.pathname);
    if (url.pathname === `${project}/board` && url.searchParams.get("team_id") === HUB_TEAM) {
      teamReads.push(url.searchParams.get("tab") ?? "");
    }
  });
  await page.goto(`${HUB_TEST_URL}/?hub`);
  const expected: string[] = [];
  for (const operation of ["tasks", "intake"] as const) {
    const intake = operation === "intake";
    if (intake) await switchToCzech(page);
    const path = `${project}/${operation}`;
    const title = intake ? "Kontrola faktury" : "Invoice export";
    const board = page.locator('[data-hub-view="board"]');
    await board.locator("[data-hub-team-filter]").selectOption({ label: "Remote" });
    await expect(board.locator("[data-board-tab=backlog]")).toBeVisible();
    await board.getByRole("button", { name: intake ? "Nový úkol" : "New task", exact: true }).click();
    const dialog = page.locator("[data-task-intake-dialog]");
    await expect(dialog.locator("[data-task-target]")).toContainText("Remote");
    const message = dialog.getByTestId("hub-new-task-message");
    await message.fill(title);
    if (intake) {
      await dialog.getByTestId("hub-new-task-attachments-input").setInputFiles({
        name: "brief.txt", mimeType: "text/plain", buffer: Buffer.from("brief"),
      });
      await expect(dialog.getByTestId("hub-new-task-attachment")).toContainText("brief.txt");
    }
    const send = dialog.getByTestId("hub-new-task-send");
    const submit = intake ? send : dialog.getByRole("button", { name: "Save to backlog" });
    let original!: Request;
    let committed: APIResponse | undefined;
    await page.route(`${HUB_TEST_URL}${path}`, async route => {
      original = route.request();
      // Backlog has committed. Hold intake upstream of Axum until the first check returns.
      if (!intake) committed = await route.fetch({ maxRedirects: 0 });
      await route.abort("connectionreset");
    }, { times: 1 });
    await expectReachable(submit);
    await submit.click();
    await expect(dialog.getByRole("alert")).toContainText(intake ? "Úkol už může existovat" : "The task may already exist");
    await expect(message).toBeDisabled();
    await expect(submit).toBeDisabled();
    await expect(send).toBeDisabled();
    expect(original.method()).toBe("POST");
    expect(original.headers()["idempotency-key"]).toBeTruthy();
    expect(original.postDataJSON()).toMatchObject({
      team_id: HUB_TEAM,
      ...(intake ? { message: title, attachments: [{ filename: "brief.txt", data_base64: "YnJpZWY=" }] } : { title }),
    });
    expected.push(path);
    expect(posts).toEqual(expected);

    const check = dialog.getByRole("button", { name: intake ? "Ověřit odeslání" : "Check submission" });
    async function checkSubmission(status: number) {
      await expectReachable(check);
      const [response] = await Promise.all([
        page.waitForResponse(`${HUB_TEST_URL}${path}/replay`, { timeout: 10_000 }),
        check.click(),
      ]);
      expected.push(`${path}/replay`);
      expect(posts).toEqual(expected);
      expect(response.request().headers()["idempotency-key"]).toBe(original.headers()["idempotency-key"]);
      expect(response.request().postData()).toBe(original.postData());
      expect(response.status()).toBe(status);
      return response;
    }
    if (intake) {
      await checkSubmission(404);
      await expect(dialog.getByRole("alert")).toBeVisible();
      await expect(send).toBeDisabled();
      await expect(message).toBeDisabled();
      await expect(dialog.getByTestId("hub-new-task-attachment")).toContainText("brief.txt");
      // Forward the captured browser request once, with its original headers and bytes.
      committed = await page.request.fetch(original, { maxRedirects: 0 });
    }
    if (!committed) throw new Error("Missing original submission");
    expect(committed.status()).toBe(intake ? 201 : 200);
    expect(committed.headers()["x-atrium-idempotent-replay"]).toBeUndefined();
    const result = await committed.json();
    const task = intake ? result.task : result;
    teamReads.length = 0;
    const receipt = await checkSubmission(committed.status());
    expect(receipt.headers()["x-atrium-idempotent-replay"]).toBe("true");
    expect(await receipt.json()).toEqual(result);
    await expect(dialog).toHaveCount(0);
    const card = board.locator(`[data-board-card="${task.id}"]`);
    await expect(card).toContainText(title);
    const tab = intake ? "queued" : "backlog";
    await expect(card).toHaveAttribute("data-tab", tab);
    expect(teamReads).toContain(tab);
    // Reopen from the server with a fresh query cache and the same team filter.
    await page.reload();
    await board.locator("[data-hub-team-filter]").selectOption({ label: "Remote" });
    await board.locator(`[data-board-tab="${tab}"]`).click();
    await expect(card).toContainText(title);
    expect(posts).toEqual(expected);
  }
});
