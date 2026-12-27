import { expect, test } from "@playwright/test";

test("Settings theme choices receive pointer hits above the modal and survive reload", async ({ page }) => {
  await page.goto("/tests/e2e/settings.html");
  const open = async () => {
    await page.getByRole("button", { name: "Account: Theme tester" }).click();
    await page.getByRole("menuitem", { name: "Settings" }).click();
    await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
  };
  await open();
  const trigger = page.getByRole("button", { name: /^Theme:/ });
  const menu = page.getByRole("menu");
  for (const [name, id] of [
    ["Atrium Light", "atrium-light"], ["Atrium Brand", "atrium-brand"],
    ["High Contrast", "atrium-high-contrast"], ["Atrium Dark", "atrium-dark"],
    ["System", "system"],
  ] as const) {
    await trigger.click();
    const item = menu.getByRole("menuitemradio", { name: new RegExp(name) });
    await expect(item).toBeVisible();
    await expect.poll(() => item.evaluate((element) => {
      const rect = element.getBoundingClientRect();
      const hit = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
      return element.contains(hit);
    })).toBe(true);
    await item.click();
    await expect(menu).toBeHidden();
    await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
    await expect.poll(() => page.evaluate(() => sessionStorage.getItem("atrium-test:theme"))).toBe(id);
    if (id !== "system") await expect(page.locator("html")).toHaveAttribute("data-atrium-theme", id);
  }
  await page.reload();
  await open();
  await expect(trigger).toHaveAccessibleName(/^Theme: System/);
  await trigger.press("Enter");
  await expect(menu).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(trigger).toBeFocused();
  await trigger.press("Enter");
  await page.keyboard.press("Home");
  await expect(menu.locator('[data-theme-option="system"]')).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(menu.locator('[data-theme-option="atrium-dark"]')).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(menu).toBeHidden();
  await expect(trigger).toHaveAccessibleName("Theme: Atrium Dark");
  await expect(page.locator("html")).toHaveAttribute("data-atrium-theme", "atrium-dark");
  await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
  await page.reload();
  await open();
  await expect(trigger).toHaveAccessibleName("Theme: Atrium Dark");
});
