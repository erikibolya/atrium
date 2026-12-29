import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CaptureModule, type CaptureProvider } from "../src/modules/capture";
import {
  apiError, createFakeApi, createFakeProvider, createFakeStorage, makeRuntime, mockRect, PNG_DATA_URL,
} from "./p5_05_fakes";

function setup(options: { screen?: boolean; video?: boolean; available?: boolean } = {}) {
  const { screen: monitor = true, video = true, available = true } = options;
  const sources = (["screen", "window"] as const).filter(kind => monitor || kind === "window").map(kind => ({
    id: `portal:${kind}`, title: `Shared ${kind}`, primary: false, kind,
    bounds: { x: 0, y: 0, width: 1, height: 1 }, scale_factor: 1,
  }));
  const fake = createFakeProvider({
    sources, windows: available, regions: monitor && available, screenshots: available, videoAvailable: available && video,
  });
  const provider: CaptureProvider = {
    ...fake,
    capabilities: async () => ({ ...await fake.capabilities(), platform: "linux", backend: "xdg-desktop-portal" }),
  };
  const storage = createFakeStorage();
  const api = createFakeApi();
  const props = { provider, storage, api, runtime: makeRuntime() };
  const view = render(<CaptureModule {...props} />);
  return { ...view, ...props, calls: fake.calls, user: userEvent.setup() };
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("Linux desktop portal", () => {
  it("only requests the selected source on click, never polls thumbnails, saves a local window draft", async () => {
    const { user, calls, storage, api } = setup();
    await screen.findByText(/system dialog/i);
    expect(screen.queryByTestId("capture-source-thumbnail")).toBeNull();
    expect(screen.queryByText(/1×1 @/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Window" }));
    expect(calls.captureSnapshot).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Capture window" }));
    await screen.findByTestId("capture-editor");
    expect(calls.captureSnapshot).toEqual([{ mode: "window", source_id: "portal:window" }]);
    expect(calls.captureThumbnail).toEqual([]);
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()[0]).toMatchObject({
      capture_mode: "window", capture_source_id: "portal:window", upload_state: "local",
    });
    expect(api.calls.upload).toEqual([]);
  });

  it("crops the same frozen pixels, discards the original and never asks for a second share", async () => {
    const { user, calls, storage, api } = setup();
    await user.click(await screen.findByRole("button", { name: "Region" }));
    expect(screen.queryByTestId("capture-region-picker")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Choose screen…" }));
    const picker = await screen.findByTestId("capture-region-picker");
    expect(screen.getByTestId("capture-region-preview")).toHaveAttribute("src", PNG_DATA_URL);
    const [numerator, denominator = 1] = picker.style.aspectRatio.split("/").map(Number);
    expect(numerator! / denominator).toBeCloseTo(1280 / 720, 5);
    expect(storage.snapshot()).toEqual([]);
    mockRect(picker, { left: 10, top: 20, width: 640, height: 360 });
    fireEvent.pointerDown(picker, { clientX: 170, clientY: 110, button: 0, pointerId: 1 });
    fireEvent.pointerUp(picker, { clientX: 490, clientY: 290, pointerId: 1 });
    expect(screen.getByTestId("capture-region-selection")).toHaveStyle({ left: "25%", top: "25%", width: "50%", height: "50%" });
    const drawImage = vi.fn();
    vi.stubGlobal("Image", class {
      naturalWidth = 1280;
      naturalHeight = 720;
      onload?: () => void;
      set src(url: string) { expect(url).toBe(PNG_DATA_URL); this.onload?.(); }
    });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage } as unknown as CanvasRenderingContext2D);
    const crop = `data:image/png;base64,${btoa(atob(PNG_DATA_URL.split(",")[1]!) + "cropped")}`;
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue(crop);
    await user.click(screen.getByRole("button", { name: "Capture region" }));
    await screen.findByTestId("capture-editor");
    expect(drawImage).toHaveBeenCalledWith(expect.anything(), 320, 180, 640, 360, 0, 0, 640, 360);
    expect(calls.captureSnapshot).toEqual([{ mode: "screen", source_id: "portal:screen" }]);
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()).toHaveLength(1);
    expect(storage.snapshot()[0]).toMatchObject({
      capture_mode: "region", media_data_url: crop, media: { width: 640, height: 360 },
    });
    expect(api.calls.upload).toEqual([]);
  });

  it("drops the full frame on Escape and a change of mode; cancellation is safe and retryable", async () => {
    const { provider, user, calls, storage } = setup();
    vi.spyOn(provider, "captureSnapshot").mockRejectedValueOnce(apiError(0, "capture_cancelled", { message: "private-source" }));
    await user.click(await screen.findByRole("button", { name: "Region" }));
    const choose = () => user.click(screen.getByRole("button", { name: "Choose screen…" }));
    await choose();
    expect(await screen.findByTestId("capture-capture-error")).toHaveTextContent("Screen sharing was cancelled.");
    expect(document.body.innerText ?? document.body.textContent).not.toContain("private-source");
    await choose();
    await screen.findByTestId("capture-region-preview");
    await user.keyboard("{Escape}");
    expect(screen.queryByTestId("capture-region-preview")).toBeNull();
    await choose();
    await screen.findByTestId("capture-region-preview");
    for (const name of ["Screen", "Region"]) await user.click(screen.getByRole("button", { name }));
    expect(screen.queryByTestId("capture-region-preview")).toBeNull();
    expect(calls.captureThumbnail).toEqual([]);
    expect(storage.snapshot()).toEqual([]);
  });

  it("requires consent, collects a native stop once and persists only the clip", async () => {
    const { user, provider, calls, storage, api } = setup();
    const ended = vi.fn().mockResolvedValue(true);
    Object.assign(provider, { videoFinished: ended });
    const start = await screen.findByTestId("capture-video-start");
    expect(start).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: /without audio/i }));
    await user.click(start);
    await screen.findByTestId("capture-recording-indicator");
    await screen.findByTestId("capture-editor", {}, { timeout: 3000 });
    expect(ended).toHaveBeenCalledTimes(1);
    expect(calls.stopVideo).toBe(1);
    expect(calls.startVideo).toEqual([{ source_id: "portal:screen", consent: true, max_duration_ms: 120000 }]);
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()[0]).toMatchObject({
      kind: "video", capture_mode: "screen", media: { mime: "video/webm", duration_ms: 1500 },
    });
    expect(JSON.stringify(storage.snapshot())).not.toContain(ended.mock.calls[0]![0]);
    expect(api.calls.upload).toEqual([]);
  });

  it("keeps window capture available when monitors and video codecs are unavailable", async () => {
    const { user, calls } = setup({ screen: false, video: false });
    await screen.findByText(/gst-plugins-good/);
    expect(screen.queryByTestId("capture-video-start")).toBeNull();
    expect(screen.queryByRole("button", { name: "Screen" })).toBeNull();
    const button = await screen.findByRole("button", { name: "Capture window" });
    await waitFor(() => expect(button).toBeEnabled());
    await user.click(button);
    await screen.findByTestId("capture-editor");
    expect(calls.captureSnapshot[0]?.source_id).toBe("portal:window");
  });

  it("keeps imports and retry available when the portal is missing", async () => {
    const { user, calls } = setup({ available: false });
    expect(await screen.findByTestId("capture-unavailable")).toHaveTextContent("PipeWire");
    expect(screen.getByTestId("capture-import-button")).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Retry sources" }));
    await waitFor(() => expect(calls.capabilities).toBe(2));
    expect(calls.captureSnapshot).toEqual([]);
    expect(calls.captureThumbnail).toEqual([]);
  });
});
