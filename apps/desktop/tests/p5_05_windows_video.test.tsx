import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CaptureModule, createTauriCaptureProvider, type CaptureProvider } from "../src/modules/capture";
import { apiError, createFakeApi, createFakeProvider, createFakeStorage, makeRuntime } from "./p5_05_fakes";

const mp4 = `data:video/mp4;base64,${btoa("fixture MP4")}`;
const request = { consent: true, source_id: "windows:picker", max_duration_ms: 120000 };

function setup(locale: "en" | "cs" = "en", options: Parameters<typeof createFakeProvider>[0] = {}) {
  const fake = createFakeProvider({ ...options, videoResult: { mime: "video/mp4", media_data_url: mp4 } });
  const provider: CaptureProvider = {
    ...fake,
    async capabilities() {
      const caps = await fake.capabilities();
      return {
        ...caps, platform: "windows", backend: "windows-gdi",
        video: caps.video.available ? { ...caps.video, source_picker: "windows" as const } : caps.video,
      };
    },
  };
  const props = { locale, provider, api: createFakeApi(), storage: createFakeStorage(), runtime: makeRuntime() };
  const view = render(<CaptureModule {...props} />);
  return { ...view, props, calls: fake.calls, user: userEvent.setup() };
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("Windows system video picker", () => {
  it.each([
    ["en", "Recording… 00:03", "01:57 remaining"],
    ["cs", "Nahrávání… 00:03", "Zbývá 01:57"],
  ] as const)("shows the native sharing time after a slow first frame (%s)", async (locale, elapsed, left) => {
    const { user, props } = setup(locale);
    const commands: string[] = [];
    const bridge = createTauriCaptureProvider(async command => {
      commands.push(command);
      if (command === "capture_video_start") return {
        recording: true, recording_id: "0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e30",
        max_duration_ms: 120000, remaining_ms: 116900,
      };
      return { recording: false, recording_id: null };
    });
    Object.assign(props.provider, { startVideo: bridge.startVideo, cancelVideo: bridge.cancelVideo });
    await user.click(await screen.findByRole("checkbox"));
    await user.click(screen.getByTestId("capture-video-start"));
    const status = await screen.findByTestId("capture-recording-status");
    expect(status).toHaveTextContent(elapsed);
    expect(status).toHaveTextContent(left);
    await user.click(screen.getByRole("button", { name: locale === "en" ? "Cancel recording" : "Zrušit nahrávání" }));
    expect(commands).toEqual(["capture_video_start", "capture_video_cancel"]);
    expect(props.storage.snapshot()).toEqual([]);
  });

  it.each([
    ["en", "Window", "Windows recording", "Stop recording", "Play video", "Pause video"],
    ["cs", "Okno", "Záznam z Windows", "Zastavit nahrávání", "Přehrát video", "Pozastavit video"],
  ] as const)("keeps GDI metadata out of the request, recording and restored MP4 (%s)", async (
    locale, mode, title, stop, play, pause,
  ) => {
    vi.stubGlobal("URL", class extends URL {
      static override createObjectURL(blob: Blob) { return `blob:test-${blob.type}`; }
      static override revokeObjectURL() {}
    });
    const { user, calls, props, unmount } = setup(locale);
    await user.click(await screen.findByRole("button", { name: mode }));
    const selected = await screen.findByRole("button", { name: /Checkout/ });
    await waitFor(() => expect(selected).toHaveAttribute("aria-pressed", "true"));
    const start = screen.getByTestId("capture-video-start");
    expect(start).toBeDisabled();
    await user.click(screen.getByRole("checkbox"));
    expect(calls.startVideo).toEqual([]);
    await user.click(start);
    expect(calls.startVideo).toEqual([request]);
    expect(await screen.findByTestId("capture-recording-status")).toHaveTextContent(title);
    expect(document.body).not.toHaveTextContent("Checkout");
    await user.click(screen.getByRole("button", { name: stop }));
    expect(calls.stopVideo).toBe(1);
    await screen.findByTestId("capture-video-preview");
    await user.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(props.storage.snapshot()).toHaveLength(1));
    const draft = props.storage.snapshot()[0]!;
    expect(draft).toMatchObject({
      page_title: title, capture_source_name: title, capture_source_id: request.source_id,
      capture_mode: "screen", upload_state: "local", kind: "video",
      media: { mime: "video/mp4", duration_ms: 1500 }, media_data_url: mp4,
    });
    expect(JSON.stringify(draft)).not.toMatch(/Checkout|window-7/);
    unmount();
    render(<CaptureModule {...props} initialDraftId={draft.draft_id} />);
    const video = await screen.findByTestId<HTMLVideoElement>("capture-video-preview");
    await waitFor(() => expect(video).toHaveAttribute("src", "blob:test-video/mp4"));
    expect(video.muted).toBe(true);
    Object.defineProperties(video, {
      duration: { value: 1.5 }, videoWidth: { value: 1280 }, videoHeight: { value: 720 }, readyState: { value: 4 },
    });
    fireEvent.loadedMetadata(video);
    fireEvent.loadedData(video);
    let paused = true;
    Object.defineProperty(video, "paused", { get: () => paused });
    vi.spyOn(video, "play").mockImplementation(async () => {
      paused = false;
      fireEvent.play(video);
    });
    vi.spyOn(video, "pause").mockImplementation(() => {
      paused = true;
      fireEvent.pause(video);
    });
    await user.click(screen.getByRole("button", { name: play }));
    await user.click(await screen.findByRole("button", { name: pause }));
    expect(await screen.findByRole("button", { name: play })).toBeEnabled();
    expect(props.api.calls.upload).toEqual([]);
  });

  it("allows explicit consent with no sources and keeps video independent of region mode", async () => {
    const { user, calls, props } = setup("en", { sources: [] });
    await screen.findByTestId("capture-sources-empty");
    const consent = screen.getByRole("checkbox");
    expect(consent).toBeEnabled();
    expect(consent).not.toBeChecked();
    expect(screen.getByText(/Windows system dialog/)).toHaveTextContent(/window or screen.*H\.264.*MP4.*without audio/);
    await user.click(consent);
    await user.click(screen.getByRole("button", { name: "Region" }));
    await user.click(screen.getByTestId("capture-video-start"));
    expect(calls.startVideo).toEqual([request]);
    await user.click(await screen.findByRole("button", { name: "Cancel recording" }));
    expect(calls.cancelVideo).toBe(1);
    expect(screen.getByTestId("capture-video-start")).toBeDisabled();
    expect(props.storage.snapshot()).toEqual([]);
  });

  it("does not enumerate when only video is supported", async () => {
    const { calls } = setup("cs", { screenshots: false });
    await screen.findByTestId("capture-video-start");
    expect(calls.listSources).toBe(0);
    expect(screen.getByText(/systémovém dialogu Windows/)).toHaveTextContent(/okno nebo obrazovku.*H\.264.*MP4.*bez zvuku/);
    expect(screen.getByRole("checkbox", { name: /jednorázově/i })).toBeEnabled();
  });

  it("can start while screenshot enumeration is pending", async () => {
    const { props, user, calls } = setup();
    vi.spyOn(props.provider, "listSources").mockImplementation(() => new Promise(() => {}));
    await screen.findByTestId("capture-video-start");
    expect(screen.getByText("Loading capture sources…")).toBeVisible();
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByTestId("capture-video-start"));
    expect(calls.startVideo).toEqual([request]);
    await screen.findByTestId("capture-recording-indicator");
  });

  it("locks controls during the picker and recovers after the selected window closes", async () => {
    const { user, props } = setup("cs");
    let grant!: (session: Awaited<ReturnType<CaptureProvider["startVideo"]>>) => void;
    vi.spyOn(props.provider, "startVideo").mockImplementationOnce(() => new Promise(resolve => { grant = resolve; }));
    vi.spyOn(props.provider, "stopVideo").mockRejectedValueOnce({
      code: "invalid_source", recording_ended: true, message: "private-native-title",
    });
    const start = await screen.findByTestId("capture-video-start");
    const consent = screen.getByRole("checkbox");
    await user.click(consent);
    await user.click(start);
    expect(start).toHaveTextContent("Čeká se na Windows");
    expect(start).toBeDisabled();
    expect(consent).toBeDisabled();
    expect(consent).not.toBeChecked();
    expect(screen.queryByTestId("capture-recording-indicator")).toBeNull();
    grant({ recordingId: "session", remainingMs: 120000 });
    await user.click(await screen.findByRole("button", { name: "Zastavit nahrávání" }));
    expect(await screen.findByTestId("capture-video-error")).toHaveTextContent("Vyberte jiné okno nebo obrazovku.");
    expect(document.body).not.toHaveTextContent("private-native-title");
    expect(screen.getByTestId("capture-video-start")).toBeDisabled();
    expect(screen.getByRole("checkbox")).toBeEnabled();
    expect(props.storage.snapshot()).toEqual([]);
  });

  it.each([
    ["capture_cancelled", /cancelled/i], ["capture_timeout", /timed out/i],
    ["invalid_source", /choose another window or screen/i], ["capture_failed", /recording failed/i],
    ["video_capture_unavailable", /recording is unavailable/i], ["video_limit_exceeded", /exceed/i],
    ["capture_busy", /another capture/i],
  ] as const)("requires fresh consent after %s even if GDI failed", async (code, message) => {
    const { user, props } = setup("en", { sourcesError: apiError(0, "capture_failed") });
    const startVideo = vi.spyOn(props.provider, "startVideo").mockRejectedValueOnce(
      apiError(0, code, { message: "private-native-title" }),
    );
    await screen.findByText("Capture sources could not be loaded.");
    const consent = screen.getByRole("checkbox");
    const start = screen.getByTestId("capture-video-start");
    await user.click(consent);
    await user.click(start);
    expect(startVideo).toHaveBeenCalledWith(request);
    expect(await screen.findByTestId("capture-video-error")).toHaveTextContent(message);
    expect(document.body).not.toHaveTextContent("private-native-title");
    expect(consent).not.toBeChecked();
    expect(start).toBeDisabled();
    await user.click(consent);
    await user.click(start);
    await screen.findByTestId("capture-recording-indicator");
    expect(startVideo.mock.calls).toEqual([[request], [request]]);
    expect(props.storage.snapshot()).toEqual([]);
  });

  it("does not infer video support from windows-gdi", async () => {
    setup("en", { videoAvailable: false });
    await screen.findByTestId("capture-video-unavailable");
    expect(screen.queryByTestId("capture-video-start")).toBeNull();
    expect(screen.queryByText(/H\.264/)).toBeNull();
  });
});
