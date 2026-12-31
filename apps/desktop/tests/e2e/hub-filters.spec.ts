import { expect, test, type Locator } from "@playwright/test";

// Minimum window size in tauri.conf.json, including the shell and project navigation.
test.use({ viewport: { width: 1024, height: 640 } });

async function checkLayout(board: Locator, controls: Locator[]) {
  const bounds = await board.boundingBox();
  const tabs = await board.getByRole("tablist").boundingBox();
  const boxes = [];
  for (const control of controls) {
    await expect(control).toBeInViewport({ ratio: 0.99 });
    const box = (await control.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(bounds!.x);
    expect(box.x + box.width).toBeLessThanOrEqual(bounds!.x + bounds!.width);
    expect(box.y).toBeGreaterThanOrEqual(tabs!.y + tabs!.height);
    for (const other of boxes) {
      const overlapX = Math.min(box.x + box.width, other.x + other.width) - Math.max(box.x, other.x);
      const overlapY = Math.min(box.y + box.height, other.y + other.height) - Math.max(box.y, other.y);
      expect(Math.min(overlapX, overlapY), `${control} overlaps another control`).toBeLessThanOrEqual(0);
    }
    boxes.push(box);
    // A pasted over-limit query scrolls inside its single-line field by design.
    if (!await control.evaluate(el => el.matches('input[aria-invalid="true"]'))) {
      expect.soft(await control.evaluate(el => el.scrollWidth - el.clientWidth),
        `${control} clips its content`).toBeLessThanOrEqual(1);
    }
  }
  expect(await board.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
}

for (const locale of ["en", "cs"]) {
  test(`Hub filters at minimum desktop size: ${locale}, high contrast`, async ({ page }) => {
    const cs = locale === "cs";
    await page.goto(`/tests/e2e/workspaces.html?locale=${locale}&theme=atrium-high-contrast&recovery=evidence`);
    await expect(page.locator("html")).toHaveAttribute("data-atrium-theme", "atrium-high-contrast");
    const board = page.locator('[data-hub-view="board"]');
    const blocked = board.getByRole("tab", { name: cs ? "Blokované: 1" : "Blocked: 1" });
    const search = board.getByRole("textbox", { name: cs ? "Hledat úkoly" : "Search tasks" });
    const priority = board.getByRole("textbox", { name: cs ? "Priorita" : "Priority" });
    const label = board.locator('label[for="hub-board-priority"]');
    const create = board.getByRole("button", { name: cs ? "Nový úkol" : "New task", exact: true });
    const clear = (count: number) => board.getByRole("button", {
      name: (cs ? "Vymazat filtry" : "Clear filters") + (count ? ` (${count})` : ""), exact: true,
    });
    await blocked.click();
    await page.keyboard.press("/");
    await expect(search).toBeFocused();
    await expect(search).not.toHaveCSS("box-shadow", "none");
    await expect(search).toHaveValue("");
    await search.fill("Klávesnice");
    await page.keyboard.press("Tab");
    await expect(board.getByRole("button", { name: cs ? "Vymazat hledání" : "Clear search" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(priority).toBeFocused();
    await priority.fill("2");
    await checkLayout(board, [search, label, priority, clear(2), create]);
    const filterY = (await search.boundingBox())!.y;
    expect.soft((await create.boundingBox())!.y).toBeCloseTo(filterY, 0);
    expect.soft((await priority.boundingBox())!.y).toBeCloseTo(filterY, 0);

    // BoardLocation is retained for the return trip, including the selected tab.
    const task = board.getByRole("button", { name: /^Klávesnice v pokladně/ });
    await task.click();
    await page.getByRole("button", { name: cs ? "Zpět na tabuli" : "Back to board" }).click();
    await expect(blocked).toHaveAttribute("aria-selected", "true");
    await expect(search).toHaveValue("Klávesnice");
    await expect(priority).toHaveValue("2");
    await expect(clear(2)).toBeVisible();
    await priority.focus();
    await page.keyboard.press("Tab");
    await expect(clear(2)).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(search).toBeFocused();
    await expect(search).toHaveValue("");
    await expect(priority).toHaveValue("");
    await task.click();
    await page.getByRole("button", { name: cs ? "Zpět na tabuli" : "Back to board" }).click();
    await expect(search).toHaveValue("");
    await expect(priority).toHaveValue("");
    await expect(blocked).toHaveAttribute("aria-selected", "true");

    // Stress longer translated labels and the widest valid signed priority.
    await page.locator("html").evaluate(el => { el.style.fontSize = "125%"; });
    await page.addStyleTag({ content: `
      [data-hub-view="board"] :is(button, input, label, p) {
        letter-spacing: 0.12em; word-spacing: 0.16em;
      }
    ` });
    await search.fill("Klávesnice");
    await priority.fill("-2147483648");
    await checkLayout(board, [search, label, priority, clear(2), create]);
    const room = await priority.evaluate((input: HTMLInputElement) => {
      const style = getComputedStyle(input);
      const context = document.createElement("canvas").getContext("2d")!;
      context.font = style.font;
      context.letterSpacing = style.letterSpacing;
      return input.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)
        - context.measureText(input.value).width;
    });
    expect.soft(room, "The sign and all ten digits must be readable").toBeGreaterThanOrEqual(-1);
    await page.keyboard.press("Escape");
    await expect(priority).toBeFocused();
    await expect(priority).toHaveValue("");
    await expect(search).toHaveValue("Klávesnice");
    await priority.fill("2147483648");
    await expect(priority).toHaveAccessibleDescription(cs ? /Filtr priority se nepoužil/ : /Priority ignored/);
    await expect(clear(1)).toBeVisible();
    await search.fill("📋".repeat(201));
    await expect(search).toHaveAccessibleDescription(cs ? /Hledání se nepoužilo.*200/ : /Search ignored.*200/);
    await checkLayout(board, [search, label, priority, clear(0), create,
      board.locator("#hub-board-search-error"), board.locator("#hub-board-priority-error")]);
    await page.keyboard.press("Escape");
    await expect(search).toBeFocused();
    await expect(search).toHaveValue("");
    await expect(priority).toHaveValue("2147483648");
    await clear(0).click();
    await expect(search).toBeFocused();
    await expect(priority).toHaveValue("");
    await expect(board.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(blocked).toHaveAttribute("aria-selected", "true");
  });
}
