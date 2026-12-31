import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { createMemoryDraftStorage } from "../../src/modules/capture/storage";
import type { CaptureVideoResult, DraftWrite, HotkeyStatus } from "../../src/modules/capture/types";

function silentClip(path: string): CaptureVideoResult {
  execFileSync("ffmpeg", [
    "-nostdin", "-loglevel", "error", "-y",
    "-f", "lavfi", "-i", "color=red:s=320x180:r=8:d=1",
    "-f", "lavfi", "-i", "color=blue:s=320x180:r=8:d=1",
    "-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0[v]", "-map", "[v]", "-an",
    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-profile:v", "baseline",
    "-level:v", "3.0", "-g", "8", "-movflags", "+faststart", path,
  ]);
  const bytes = readFileSync(path);
  return {
    mime: "video/mp4", width: 320, height: 180, fps: 8, duration_ms: 2000, frame_count: 16,
    size_bytes: bytes.length, media_data_url: `data:video/mp4;base64,${bytes.toString("base64")}`,
  };
}

test("Windows picker → silent MP4 → saved timestamp and decoded frame after reload", async ({ page, browser }, info) => {
  const clip = silentClip(info.outputPath("synthetic.mp4"));
  // Keep the command boundary and revision checks across a real page reload.
  const store = createMemoryDraftStorage();
  const recordingId = "0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e30";
  const starts: unknown[] = [];
  const stops: unknown[] = [];
  const unexpected: string[] = [];
  let grant!: () => void;
  const picker = new Promise<void>(resolve => { grant = resolve; });
  await page.exposeFunction("syntheticInvoke", async (command: string, args: Record<string, unknown>) => {
    switch (command) {
      case "capture_draft_list": return store.list();
      case "capture_draft_load": return store.load(args.draftId as string);
      case "capture_draft_save": return store.save(args.draft as DraftWrite, args.expectedRevision as string | null);
      case "capture_hotkey_status":
        return { supported: true, accelerator: null, backend: "windows", error: null } satisfies HotkeyStatus;
      case "capture_video_start":
        expect(args.capturePageId).toBe("0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e32");
        starts.push(args.request);
        await picker;
        return { recording: true, recording_id: recordingId, max_duration_ms: 120000, remaining_ms: 116900 };
      case "capture_video_finished": return false;
      case "capture_video_stop":
        stops.push(args);
        return clip;
      default:
        unexpected.push(command);
        throw new Error(command);
    }
  });
  await page.goto("/tests/recording-mp4/index.html");
  await expect(page.getByTestId("capture-sources-empty")).toBeVisible();
  const shortcut = page.getByRole("button", { name: /Ctrl\+Shift\+4/ });
  await expect(shortcut).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByText(/Windows system dialog/)).toContainText("H.264 (MP4) without audio");
  const consent = page.getByRole("checkbox", { name: /for this recording only/ });
  const start = page.getByTestId("capture-video-start");
  await expect(consent).not.toBeChecked();
  await expect(start).toBeDisabled();
  await consent.check();
  expect(starts).toEqual([]);
  await start.click();
  await expect(start).toHaveText("Waiting for Windows…");
  await expect(consent).not.toBeChecked();
  await expect(consent).toBeDisabled();
  await expect(page.getByTestId("capture-recording-indicator")).toHaveCount(0);
  await expect.poll(() => starts).toEqual([{
    consent: true, source_id: "windows:picker", max_duration_ms: 120000, width: null, height: null, fps: null,
  }]);
  grant();
  await expect(page.getByTestId("capture-recording-status")).toContainText("Windows recording");
  await expect(page.getByTestId("capture-recording-status")).toContainText(/01:5[0-7] remaining/);
  await page.getByRole("button", { name: "Stop recording" }).click();
  await expect.poll(() => stops).toEqual([{ recordingId }]);

  const video = page.getByTestId("capture-video-preview");
  const support = await page.evaluate(() => document.createElement("video").canPlayType('video/mp4; codecs="avc1.42C01E"'));
  const diagnostic = `Browser ${browser.version()}, H.264 MP4 canPlayType=${JSON.stringify(support)}`;
  console.log(diagnostic);
  const frame = () => video.evaluate((v: HTMLVideoElement) => {
    if (v.error) return `MediaError ${v.error.code}: ${v.error.message}`;
    if (v.seeking || v.readyState < 2) return "waiting";
    const ctx = document.createElement("canvas").getContext("2d")!;
    ctx.drawImage(v, 0, 0);
    const [r = 0, g = 0, b = 0] = ctx.getImageData(10, 10, 1, 1).data;
    if (r > 210 && g < 40 && b < 40) return "red";
    if (b > 210 && g < 40 && r < 40) return "blue";
    return [r, g, b];
  });
  await expect(video, diagnostic).toHaveAttribute("src", /^blob:/);
  await expect(video).toHaveJSProperty("muted", true);
  await expect.poll(frame, diagnostic).toBe("red");
  const slider = page.getByRole("slider", { name: "Video position" });
  await slider.fill("1250");
  await expect.poll(frame, diagnostic).toBe("blue");
  const surface = page.getByTestId("capture-surface");
  await page.locator('[data-tool="pin"]').click();
  await surface.click();
  const pin = surface.locator('[data-annotation-type="pin"]');
  await expect(pin).toBeVisible();
  const note = page.getByLabel("Note for Pin 1");
  await note.fill("Blue section");
  await page.getByTestId("capture-save-draft").click();
  await expect(page.getByText("Draft saved locally.")).toBeVisible();
  expect(store.snapshot()).toMatchObject([{
    capture_source_id: "windows:picker", capture_source_name: "Windows recording", capture_mode: "screen",
    kind: "video", upload_state: "local", media_data_url: clip.media_data_url,
    media: { mime: clip.mime, size_bytes: clip.size_bytes, duration_ms: clip.duration_ms },
  }]);
  await page.reload();
  await expect(shortcut).toHaveAttribute("aria-pressed", "false");
  await expect(consent).not.toBeChecked();
  await expect(start).toBeDisabled();
  await page.getByRole("button", { name: "Restore: Windows recording" }).click();
  await expect.poll(frame, diagnostic).toBe("red");
  await expect(pin).toHaveCount(0);
  await expect(note).toHaveValue("Blue section");
  await page.getByRole("button", { name: /Pin 1.*00:01\.250/ }).click();
  await expect.poll(frame, diagnostic).toBe("blue");
  await expect(slider).toHaveAttribute("aria-valuetext", "00:01.250");
  await expect(pin).toBeVisible();
  await expect(surface.getByTestId("capture-selection-box")).toBeVisible();
  expect(starts).toHaveLength(1);
  expect(unexpected).toEqual([]);
});
