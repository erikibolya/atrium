import { expect, test, type Locator, type Page } from "@playwright/test";

async function mountStage(page: Page, locale = "en", second = false, live = false) {
  await page.route("**/api/v1/design/variants/*/preview", route => route.fulfill({
    contentType: "text/html",
    headers: { "Content-Security-Policy": "default-src 'none'; base-uri 'none'; form-action 'none'" },
    body: "<!doctype html><h1>Checkout</h1>",
  }));
  await page.goto(`/tests/e2e/studio.html?locale=${locale}${second ? "&second" : ""}${live ? "&live" : ""}`);
  const field = page.getByRole("spinbutton", { name: locale === "cs" ? "Vlastní šířka" : "Custom width" });
  await expect(field).toHaveValue("1440");
  return field;
}

test("Czech live preview has one viewport, then retires into the strict saved frame on resume", async ({ page }) => {
  const origin = "https://preview.example.test";
  await page.route(`${origin}/**`, route => route.fulfill({
    contentType: "text/html",
    body: `<!doctype html><h1>Live</h1><script>
      function measure() { document.querySelector("h1").textContent = "preview " + innerWidth; }
      addEventListener("resize", measure);
      requestAnimationFrame(measure);
    </script>`,
  }));
  await page.clock.install({ time: new Date("2027-01-02T10:00:00Z") });
  await page.setViewportSize({ width: 800, height: 675 });
  await mountStage(page, "cs", false, true);
  await page.locator('[data-viewport-preset="phone"][role="radio"]').click();
  await page.getByRole("button", { name: "Spustit živý náhled" }).click();
  const frame = page.locator("[data-live-preview-iframe]");
  await expect(frame).toHaveAttribute("referrerpolicy", "no-referrer");
  await expect(frame).toHaveAttribute("sandbox", "allow-scripts allow-same-origin");
  await expect(frame.contentFrame().getByRole("heading")).toHaveText("preview 390");
  await expect(frame).toBeInViewport({ ratio: 0.99 });
  await page.locator("[data-fullscreen-trigger]").click();
  await expect(frame).toHaveCount(1);
  await expect(page.getByRole("dialog").locator("[data-live-preview-iframe]")).toHaveCount(1);
  await expect(frame.contentFrame().getByRole("heading")).toHaveText("preview 390");
  await page.clock.setSystemTime(new Date("2027-01-02T11:00:10Z"));
  await page.evaluate(() => window.dispatchEvent(new Event("pageshow")));
  await expect(frame).toHaveCount(0);
  await expect(page.getByText("Platnost vypršela", { exact: true })).toBeVisible();
  const saved = page.locator("[data-preview-frame]");
  await expect(saved).toHaveAttribute("sandbox", "");
  await expect(saved).toHaveCSS("width", "390px");
  await expect(saved.contentFrame().getByRole("heading")).toHaveText("Checkout");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Spustit živý náhled" })).toBeEnabled();
  await expect(frame).toHaveCount(0);
});

test("Fit scales the full sandbox to the available space and preserves the layout width", async ({ page }) => {
  await page.setViewportSize({ width: 720, height: 660 });
  await mountStage(page);
  const frame = page.locator("[data-preview-frame]");
  await expect(frame).toHaveAttribute("sandbox", "");
  const zoom = page.getByRole("combobox", { name: "Zoom" });
  await expect(zoom).toHaveValue("fit");
  const viewport = page.locator("[data-preview-viewport]");
  await expect(viewport).toBeInViewport({ ratio: 0.99 });
  await expect(frame.contentFrame().getByRole("heading")).toHaveText("Checkout");
  await expect(frame).toHaveCSS("width", "1440px");
  const initial = await viewport.boundingBox();
  expect(initial!.width).toBeGreaterThan(400);
  expect(initial!.height / initial!.width).toBeCloseTo(900 / 1440, 3);
  await page.setViewportSize({ width: 1160, height: 830 });
  await expect.poll(async () => (await viewport.boundingBox())!.width).toBeGreaterThan(initial!.width + 100);
  await expect(viewport).toBeInViewport({ ratio: 0.99 });
  await zoom.selectOption("100");
  await expect.poll(async () => (await viewport.boundingBox())!.width).toBe(1440);
  const scroll = page.locator("[data-preview-scroll]");
  const left = await scroll.boundingBox();
  expect((await viewport.boundingBox())!.x).toBeGreaterThanOrEqual(left!.x);
  await scroll.evaluate(el => el.scrollTo(el.scrollWidth, el.scrollHeight));
  await expect(page.getByRole("separator")).toBeInViewport();
  await zoom.selectOption("75");
  await expect.poll(async () => (await viewport.boundingBox())!.width).toBe(1080);
  await expect(frame).toHaveCSS("width", "1440px");
  await zoom.selectOption("50");
  await expect.poll(async () => (await viewport.boundingBox())!.width).toBe(720);
  await expect(viewport).toBeInViewport({ ratio: 0.99 });
  expect(await scroll.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await zoom.selectOption("fit");
  await expect(frame).toHaveCSS("width", "1440px");
  await expect(page.getByRole("separator")).toHaveAttribute("aria-valuenow", "1440");
});

test("resizing over a sandbox at 50% uses logical pixels and releases the pointer", async ({ page }) => {
  const width = await mountStage(page);
  await page.getByRole("combobox", { name: "Zoom" }).selectOption("50");
  const handle = page.getByRole("separator");
  const box = (await handle.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + 20;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 100, y, { steps: 4 });
  await page.mouse.up();
  await expect(width).toHaveValue("1240");
  await expect(page.locator("iframe")).toHaveCSS("pointer-events", "auto");
  await page.mouse.move(x + 70, y);
  await expect(width).toHaveValue("1240");
});

test("fullscreen has its own labels and keyboard focus follows the selected preset after exit", async ({ page }) => {
  await mountStage(page, "en", true);
  await page.locator("[data-fullscreen-trigger]").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("combobox")).toHaveCount(2);
  expect(await dialog.locator("label[for]").evaluateAll(labels =>
    labels.every(label => (label as HTMLLabelElement).control?.closest('[role="dialog"]')))).toBe(true);
  await dialog.getByRole("radio", { name: "Desktop" }).press("ArrowRight");
  await expect(dialog.getByRole("radio", { name: "Tablet" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await page.getByRole("radio", { name: "Tablet" }).press("ArrowRight");
  await expect(page.getByRole("radio", { name: "Phone" })).toBeFocused();
  const options = page.getByRole("listbox").getByRole("option");
  await options.first().press("ArrowDown");
  await expect(options.last()).toBeFocused();
});

test("comparison fits each design's own viewport and respects a shared phone preset", async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 700 });
  await mountStage(page, "en", true);
  await page.getByRole("button", { name: "Compare grid" }).click();
  const frames = page.locator("[data-compare-grid] iframe");
  await expect(frames).toHaveCount(2);
  for (const [i, width] of [1440, 768].entries()) {
    await expect(frames.nth(i)).toHaveCSS("width", `${width}px`);
    await expect(frames.nth(i)).toBeInViewport({ ratio: 0.99 });
  }
  await page.getByRole("radio", { name: "Phone" }).click();
  for (const frame of await frames.all()) {
    await expect(frame).toHaveCSS("width", "390px");
    await expect(frame).toHaveCSS("height", "844px");
    await expect(frame).toBeInViewport({ ratio: 0.99 });
  }
  await page.getByRole("spinbutton").fill("960");
  for (const frame of await frames.all()) {
    await expect(frame).toHaveCSS("width", "960px");
    await expect(frame).toHaveCSS("height", "844px");
    await expect(frame).toBeInViewport({ ratio: 0.99 });
  }
});

async function checkWidth(stage: Locator, width: number) {
  await expect(stage.getByRole("spinbutton")).toHaveValue(String(width));
  await expect(stage.getByRole("separator")).toHaveAttribute("aria-valuenow", String(width));
  await expect(stage.getByText(`${width} × 900 px`, { exact: true })).toBeVisible();
  await expect(stage.locator("[data-preview-viewport]")).toHaveCSS("width", `${width}px`);
}

test("custom width commits on Enter or Tab, restores empty edits and follows the resize handle", async ({ page }) => {
  const input = await mountStage(page);
  const stage = page.locator("[data-variant-stage-root]");
  await input.press("Control+a");
  await page.keyboard.type("10");
  await expect(input).toHaveValue("10");
  await expect(stage.getByRole("separator")).toHaveAttribute("aria-valuenow", "1440");
  await page.keyboard.type("24");
  await checkWidth(stage, 1024);
  await input.fill("");
  await input.press("Enter");
  await checkWidth(stage, 1024);
  await input.fill("99");
  await input.press("Enter");
  await expect(input).toBeFocused();
  await checkWidth(stage, 240);
  await input.fill("9999");
  await input.press("Tab");
  await expect(stage.getByRole("listbox").getByRole("option")).toBeFocused();
  await checkWidth(stage, 7680);
  const handle = stage.getByRole("separator");
  await handle.press("Shift+ArrowLeft");
  await checkWidth(stage, 7580);
  await handle.press("Home");
  await checkWidth(stage, 240);
  await stage.getByRole("radio", { name: "Variant" }).press("Space");
  await checkWidth(stage, 1440);
});

test("a refreshed variant replaces an unfinished width without moving focus", async ({ page }) => {
  const input = await mountStage(page);
  await input.fill("12");
  await page.evaluate(() => window.dispatchEvent(new Event("refresh-variant")));
  await expect(page.getByRole("separator")).toHaveAttribute("aria-valuenow", "820");
  await expect(input).toHaveValue("820");
  await expect(input).toBeFocused();
  await input.press("Tab");
  await checkWidth(page.locator("[data-variant-stage-root]"), 820);
});

test("Escape cancels a draft before dismissing fullscreen", async ({ page }) => {
  const input = await mountStage(page);
  await input.fill("19");
  await input.press("Escape");
  await expect(input).toHaveValue("1440");
  await expect(input).toBeFocused();
  const trigger = page.locator("[data-fullscreen-trigger]");
  await trigger.click();
  const dialog = page.getByRole("dialog");
  const fullscreen = dialog.getByRole("spinbutton");
  await fullscreen.fill("");
  await fullscreen.press("Escape");
  await expect(fullscreen).toBeFocused();
  await checkWidth(dialog, 1440);
  await fullscreen.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(trigger).toBeFocused();
});

for (const zoom of [1.25, 1.5]) {
  test(`Czech width toolbar fits a narrow stage at ${zoom * 100}% text size`, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    const input = await mountStage(page, "cs");
    const toolbar = page.getByRole("toolbar", { name: "Velikost zobrazení" });
    const fontSize = await input.evaluate(el => parseFloat(getComputedStyle(el).fontSize));
    await page.evaluate(scale => {
      const root = document.documentElement;
      for (const size of ["xs", "sm", "base"]) {
        const key = `--atrium-text-${size}`;
        root.style.setProperty(key, `calc(${getComputedStyle(root).getPropertyValue(key)} * ${scale})`);
      }
    }, zoom);
    await input.fill("7680");
    await input.press("End");
    await checkWidth(page.locator("[data-variant-stage-root]"), 7680);
    expect(await input.evaluate(el => parseFloat(getComputedStyle(el).fontSize))).toBeCloseTo(fontSize * zoom);
    for (const control of [input, ...await toolbar.getByRole("radio").all(), toolbar]) {
      await expect(control).toBeInViewport({ ratio: 0.99 });
      expect(await control.evaluate(el => el.scrollWidth - el.clientWidth), String(control)).toBeLessThanOrEqual(1);
    }
  });
}
