import { expect, test, type Page } from "@playwright/test";

async function preview(page: Page) {
  const capture = page.locator('[data-link-kind="capture"]');
  await capture.getByRole("button", { name: /^Show preview:/ }).click();
  const image = capture.getByRole("img", { name: /^Preview:/ });
  await expect(image).toBeVisible();
  await image.scrollIntoViewIfNeeded();
  await expect(image).toBeInViewport();
  await expect(image).toHaveAttribute("src", /^blob:/);
  const pixels = await image.evaluate(async (img: HTMLImageElement) => {
    await img.decode();
    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(img, 0, 0);
    return [img.naturalWidth, img.naturalHeight, ...ctx.getImageData(79, 45, 2, 1).data];
  });
  expect(pixels).toEqual([160, 90, 79, 45, 32, 255, 80, 45, 32, 255]);
}

test("review the saved capture, revise and approve without activating knowledge", async ({ page }) => {
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const proposed = page.locator('[data-knowledge-status="proposed"]');
  const head = page.locator("[data-brief-revision]");
  const changes = page.locator('[data-review-action="changes_requested"]');
  const approval = page.locator('[data-review-action="approved"]');
  async function review(name: string, revision: number, status: string, feedback?: string) {
    if (feedback) await page.getByLabel(/Feedback \(required/).fill(feedback);
    await button(name).click();
    const dialog = page.getByRole("dialog", { name });
    const title = revision < 4 ? "Checkout" : "Checkout totals";
    await expect(dialog).toHaveAccessibleDescription(new RegExp(`${title} · revision ${revision}\\b`));
    if (feedback) await expect(dialog).toContainText(feedback);
    const response = page.waitForResponse(r => r.url().includes("/review/") && r.request().method() === "POST");
    await dialog.getByRole("button", { name }).click();
    const result = await response;
    expect(result.request().postDataJSON().expected_revision).toBe(revision);
    expect(result.status()).toBe(200);
    await expect(head).toHaveAttribute("data-brief-revision", String(revision + 1));
    await expect(page.locator("[data-brief-status]")).toHaveAttribute("data-brief-status", status);
  }

  await page.goto(`/?project=${process.env.BRIEF_PROJECT}`);
  await page.getByLabel("Brief title").fill("Checkout");
  await button("Create brief").click();
  for (const [kind, id] of [
    ["knowledge_document", process.env.BRIEF_KNOWLEDGE!],
    ["capture", process.env.BRIEF_CAPTURE!],
  ] as const) {
    await page.getByLabel("Link target kind").selectOption(kind);
    await page.getByLabel("Target id").fill(id);
    await button("Add link").click();
    await expect(page.locator(`[data-link-kind="${kind}"][data-broken="false"]`)).toBeVisible();
  }
  await expect(proposed).toHaveText("Proposed");
  await review("Submit for review", 1, "in_review");
  await preview(page);
  await review("Request changes", 2, "changes_requested", "Specify totals");
  await expect(changes).toContainText("Specify totals");
  await page.getByLabel("Title", { exact: true }).fill("Checkout totals");
  await button("Save").click();
  await expect(head).toHaveAttribute("data-brief-revision", "4");
  await review("Submit for review", 4, "in_review");
  await review("Approve brief", 5, "approved", "Totals checked");
  await expect(approval).toContainText("Totals checked");

  await page.reload();
  await button("Open brief: Checkout totals").click();
  await expect(head).toHaveAttribute("data-brief-revision", "6");
  await expect(page.locator("[data-brief-status]")).toHaveAttribute("data-brief-status", "approved");
  await expect(changes).toContainText("Specify totals");
  await expect(approval).toContainText("Totals checked");
  await expect(proposed).toHaveText("Proposed");
  await preview(page);
});
