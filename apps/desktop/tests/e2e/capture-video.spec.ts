import { expect, test } from "@playwright/test";
import { createVideoDraft } from "../../src/modules/capture/draft";
import { buildOfflineBundle, serializeOfflineBundle } from "../../src/modules/capture/offline";

// Silent, synthetic 64×36 WebM. PyAV/libvpx, yuv420p, 4 fps, GOP 4, bitexact
// muxer. Four uniform frames of intensity 24 followed by four of 224.
const webm = "GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQJChYECGFOAZwEAAAAAAAJYEU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHGTbuMU6uEElTDZ1OsggEJTbuMU6uEHFO7a1OsggIw7AEAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmoCrXsYMPQkBNgIRMYXZmV0GETGF2ZkSJiECfQAAAAAAAFlSua76uAQAAAAAAADXXgQFzxYgAAAAAAAAAAZyBACK1nIN1bmSIgQCGhVZfVlA4g4EBI+ODhA7msoDghrCBQLqBJBJUw2e1c3OyY8CLY8WIAAAAAAAAAAFnyKFFo4hEVVJBVElPTkSHkzAwOjAwOjAyLjAwMDAwMDAwMAAfQ7Z1QOfngQCjqIEAAICwAgCdASpAACQAAEcIhYWIhYSIAgIABo5PzMeb8VgA/v9pkACjloEA+gDRAQAFEKwAGAAYWC/0AAiMAACjloEB9ADRAQAFEKwAGAAYWC/0AAiMAACjloEC7gDRAQAFEKwAGAAYWC/0AAiMAACjqIED6ICwAgCdASpAACQAAEcIhYWIhYSIAgIABo5iE2eZjy8A/v8D6ACjloEE4gDRAQAFEKwAGAAYWC/0AAiMAACjloEF3ADRAQAFEKwAGAAYWC/0AAiMAACjloEG1gDRAQAFEKwAGAAYWC/0AAiMAAAcU7tro7uPs4EAt4r3gQHxggFD8IEDu5CzggPot4r3gQHxggFD8IF1";

test("an offline video reopens at a saved note with the right frame and overlay", async ({ page }) => {
  const clip = createVideoDraft({
    mime: "video/webm", width: 64, height: 36, duration_ms: 2000, fps: 4, frame_count: 8,
    media_data_url: `data:video/webm;base64,${webm}`, size_bytes: 648,
  }, { mode: "window", source_id: null, source_name: "Test clip" }, {
    now: new Date("2026-12-16T10:00:00.000Z"), projectId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
  });
  expect(clip.media.size_bytes).toBe(648);
  const bundle = serializeOfflineBundle(buildOfflineBundle([clip]));
  await page.setViewportSize({ width: 1366, height: 800 });
  const mediaRequests: string[] = [];
  page.on("request", req => {
    if (req.resourceType() === "media" && !req.url().startsWith("blob:")) mediaRequests.push(req.url());
  });
  await page.route("**/tests/e2e/workspaces.html", async route => {
    const response = await route.fetch();
    await route.fulfill({ response, headers: { ...response.headers(), "content-security-policy": "media-src blob:" } });
  });
  await page.goto("/tests/e2e/workspaces.html");
  const rail = page.getByRole("navigation", { name: "Workspace modules" });
  const capture = rail.getByRole("button", { name: "Capture", exact: true });
  await capture.click();
  await page.getByRole("button", { name: "Import offline bundle" }).click();
  await page.getByLabel("Bundle JSON").fill(bundle);
  await page.getByRole("button", { name: "Import bundle" }).click();
  const restore = page.getByRole("button", { name: "Restore: Test clip" });
  await restore.click();
  const video = page.getByTestId("capture-video-preview");
  const intensity = () => video.evaluate((v: HTMLVideoElement) => {
    if (v.seeking || v.readyState < 2) return -1;
    const ctx = document.createElement("canvas").getContext("2d")!;
    ctx.drawImage(v, 0, 0);
    return ctx.getImageData(5, 5, 1, 1).data[0]!;
  });
  await expect(video).toBeVisible();
  await expect(video).toHaveJSProperty("muted", true);
  await expect(video).toHaveJSProperty("disableRemotePlayback", true);
  await expect(video).toHaveJSProperty("disablePictureInPicture", true);
  await expect(video).toHaveAttribute("src", /^blob:/);
  await expect.poll(intensity).toBeCloseTo(24, -1);
  const play = page.getByRole("button", { name: "Play video" });
  await play.click();
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeGreaterThan(0);
  await page.getByRole("button", { name: "Pause video" }).click();
  const slider = page.getByRole("slider", { name: "Video position" });
  await slider.fill("1250");
  await expect.poll(intensity).toBeGreaterThan(210);
  const surface = page.getByTestId("capture-surface");
  await page.locator('[data-tool="pin"]').click();
  await surface.click();
  const pin = surface.locator('[data-annotation-type="pin"]');
  await expect(pin).toBeVisible();
  const note = page.getByLabel("Note for Pin 1");
  await note.fill("The frame should be bright");
  await page.getByTestId("capture-save-draft").click();
  await expect(page.getByText("Draft saved locally.")).toBeVisible();
  await rail.getByRole("button", { name: "Brief", exact: true }).click();
  await capture.click();
  await restore.click();
  await expect.poll(intensity).toBeCloseTo(24, -1);
  await expect(pin).toHaveCount(0);
  await expect(note).toHaveValue("The frame should be bright");
  await page.getByRole("button", { name: /Pin 1.*00:01\.250/ }).click();
  await expect.poll(intensity).toBeGreaterThan(210);
  await expect(slider).toHaveAttribute("aria-valuetext", "00:01.250");
  await expect(pin).toBeVisible();
  await expect(surface.getByTestId("capture-selection-box")).toBeVisible();
  await page.setViewportSize({ width: 680, height: 720 });
  await slider.press("Home");
  await expect.poll(intensity).toBeCloseTo(24, -1);
  await expect(pin).toHaveCount(0);
  await expect(play).toBeEnabled();
  expect(await page.getByTestId("capture-editor").evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await page.setViewportSize({ width: 680, height: 540 });
  await page.locator("html").evaluate(el => { el.style.fontSize = "125%"; });
  const marker = page.getByRole("button", { name: /Pin 1.*00:01\.250/ });
  await marker.evaluate(el => el.scrollIntoView({ block: "start" }));
  await marker.click();
  await expect.poll(intensity).toBeGreaterThan(210);
  await expect(pin).toBeInViewport({ ratio: 1 });
  await expect(video).toBeInViewport({ ratio: 0.95 });
  await expect(slider).toBeInViewport({ ratio: 1 });
  await expect(page.getByTestId("capture-inspector")).toContainText("original audio");
  expect(await page.getByTestId("capture-editor").evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  expect(mediaRequests).toEqual([]);
});
