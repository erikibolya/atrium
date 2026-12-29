import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CaptureModule, createVideoDraft, defaultAnnotationStyle, type DesktopCaptureDraft,
} from "../src/modules/capture";
import {
  DRAFT_ID, DRAFT_ID_2, FIXED_NOW, PROJECT_ID, TINY_WEBM_BYTES, TINY_WEBM_DATA_URL,
  createFakeApi, createFakeProvider, createFakeStorage, makeDraft, makeRuntime, mockRect,
} from "./p5_05_fakes";

function recording(): DesktopCaptureDraft {
  return createVideoDraft({
    mime: "video/webm", width: 1280, height: 720, duration_ms: 1500, fps: 30, frame_count: 45,
    size_bytes: TINY_WEBM_BYTES.length, media_data_url: TINY_WEBM_DATA_URL,
  }, { mode: "window", source_id: "one", source_name: "Recording" },
  { now: FIXED_NOW, draftId: DRAFT_ID, projectId: PROJECT_ID });
}

function open(drafts = [recording()], locale: "en" | "cs" = "en") {
  const api = createFakeApi();
  const storage = createFakeStorage(drafts);
  const props = { api, storage, locale, provider: createFakeProvider({ videoAvailable: false }),
    runtime: makeRuntime(), initialDraftId: DRAFT_ID };
  return { ...render(<CaptureModule {...props} />), props, storage, api };
}

async function loadFrame() {
  const video = await screen.findByTestId<HTMLVideoElement>("capture-video-preview");
  Object.defineProperties(video, {
    duration: { value: 1.5 }, videoWidth: { value: 1280 }, videoHeight: { value: 720, configurable: true },
    readyState: { value: 4 },
  });
  fireEvent.loadedMetadata(video);
  fireEvent.loadedData(video);
  const surface = screen.getByTestId("capture-surface");
  mockRect(surface, { left: 0, top: 0, width: 800, height: 450 });
  return { video, surface };
}

const create = vi.fn((blob: Blob) => `blob:test-${blob.type}`);
const revoke = vi.fn();
beforeEach(() => {
  vi.stubGlobal("URL", class extends URL {
    static override createObjectURL = create;
    static override revokeObjectURL = revoke;
  });
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

describe("Capture video playback and timed annotations", () => {
  it.each(["screen", "window"] as const)("loads the %s portal clip on demand and keeps it seekable", async mode => {
    const draft = recording();
    draft.capture_mode = mode;
    draft.capture_source_id = `portal:${mode}`;
    const { storage, api } = open([draft]);
    const { video } = await loadFrame();
    expect(video).toHaveAttribute("preload", "metadata");
    expect(video).toHaveAttribute("src", "blob:test-video/webm");
    fireEvent.change(screen.getByRole("slider"), { target: { value: "1120" } });
    expect(video.currentTime).toBe(1.12);
    expect(storage.snapshot()).toEqual([draft]);
    expect(api.calls.upload).toEqual([]);
  });

  it("saves the actual paused frame, hides it at other times and seeks back from the note after reopening", async () => {
    const user = userEvent.setup();
    const first = open();
    const { video, surface } = await loadFrame();
    expect(screen.queryByTestId("capture-frozen-image")).toBeNull();
    expect(video).toHaveAttribute("src", "blob:test-video/webm");
    expect(create.mock.calls[0]![0].size).toBe(TINY_WEBM_BYTES.length);
    expect(video.autoplay).toBe(false);
    expect(video.muted).toBe(true);
    const slider = screen.getByRole("slider", { name: "Video position" });
    expect(slider).toHaveAttribute("max", "1500");
    fireEvent.change(slider, { target: { value: "500" } });
    expect(video.currentTime).toBe(0.5);
    // The browser has advanced beyond its last timeupdate when the user draws.
    const pause = vi.spyOn(video, "pause").mockImplementation(() => fireEvent.pause(video));
    Object.defineProperty(video, "paused", { configurable: true, value: false });
    fireEvent.play(video);
    video.currentTime = 0.9236;
    await user.click(screen.getByRole("button", { name: /^Pin \(/ }));
    fireEvent.pointerDown(surface, { clientX: 200, clientY: 225, button: 0, pointerId: 1 });
    expect(pause).toHaveBeenCalled();
    Object.defineProperty(video, "paused", { value: true });
    expect(surface.querySelector('[data-annotation-type="pin"]')).toBeVisible();
    expect(screen.getByTestId("capture-selection-box")).toBeVisible();
    expect(slider).toHaveAttribute("aria-valuetext", "00:00.924");
    await user.type(screen.getByLabelText("Note for Pin 1"), "Open the cart");
    expect(screen.getByRole("button", { name: /Pin 1.*00:00\.924/ })).toBeVisible();
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(create).toHaveBeenCalledTimes(1);
    expect(first.storage.snapshot()[0]?.annotations).toMatchObject([
      { type: "pin", x: 0.25, y: 0.5, note: "Open the cart", time: { at_ms: 924 } },
    ]);
    first.unmount();
    expect(revoke).toHaveBeenCalledWith("blob:test-video/webm");
    render(<CaptureModule {...first.props} />);
    const reopened = await loadFrame();
    expect(reopened.surface.querySelector("[data-annotation-id]")).toBeNull();
    expect(screen.getByLabelText("Note for Pin 1")).toHaveValue("Open the cart");
    await user.click(screen.getByRole("button", { name: /Pin 1.*00:00\.924/ }));
    expect(reopened.video.currentTime).toBe(0.924);
    expect(reopened.surface.querySelector("[data-selected]")).toBeVisible();
    reopened.video.currentTime = 1.074;
    fireEvent.timeUpdate(reopened.video);
    expect(reopened.surface.querySelector("[data-annotation-id]")).toBeVisible();
    reopened.video.currentTime = 1.075;
    fireEvent.timeUpdate(reopened.video);
    expect(reopened.surface.querySelector("[data-annotation-id]")).toBeNull();
    expect(screen.queryByTestId("capture-selection-box")).toBeNull();
    fireEvent.pointerDown(reopened.surface, { clientX: 200, clientY: 225, button: 0, pointerId: 2 });
    expect(screen.getByTestId("capture-selection-label")).toHaveTextContent("Nothing selected");
    fireEvent.keyDown(window, { key: "Delete" });
    expect(screen.getByLabelText("Note for Pin 1")).toHaveValue("Open the cart");
    await user.click(screen.getByTestId("capture-create-task"));
    await screen.findByTestId("capture-action-result");
    expect(first.api.calls.upload[0]?.metadata.annotations).toEqual(first.storage.snapshot()[0]?.annotations);
    await user.click(screen.getByRole("button", { name: /Pin 1.*00:00\.924/ }));
    fireEvent.change(screen.getByRole("slider"), { target: { value: "0" } });
    expect(screen.getByTestId("capture-action-result")).toBeVisible();
    expect(first.api.calls.createTask).toHaveLength(1);
  });

  it.each(["rectangle", "ellipse", "arrow", "freehand"])("stamps %s at pointer down and preserves the preview's timestamp", async tool => {
    const { storage } = open();
    const { video, surface } = await loadFrame();
    fireEvent.click(document.querySelector(`[data-tool="${tool}"]`)!);
    video.currentTime = 1.2325;
    fireEvent.pointerDown(surface, { clientX: 100, clientY: 100, button: 0, pointerId: 1 });
    fireEvent.pointerMove(surface, { clientX: 200, clientY: 200, pointerId: 1 });
    expect(surface.querySelector("[data-preview]")).toBeVisible();
    video.currentTime = 1.245;
    fireEvent.pointerUp(surface, { clientX: 210, clientY: 210, pointerId: 1 });
    expect(surface.querySelector(`[data-annotation-type="${tool}"]`)).toBeVisible();
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()[0]?.annotations).toMatchObject([{ type: tool, time: { at_ms: 1233 } }]);
  });

  it("cancels a stroke on seek and refuses to mark an undecoded frame", async () => {
    const { storage } = open();
    const { video, surface } = await loadFrame();
    fireEvent.click(document.querySelector('[data-tool="rectangle"]')!);
    const start = () => fireEvent.pointerDown(surface, { clientX: 100, clientY: 100, button: 0, pointerId: 1 });
    const finish = () => fireEvent.pointerUp(surface, { clientX: 300, clientY: 300, pointerId: 1 });
    start();
    fireEvent.pointerMove(surface, { clientX: 200, clientY: 200, pointerId: 1 });
    expect(surface.querySelector("[data-preview]")).toBeVisible();
    fireEvent.change(screen.getByRole("slider"), { target: { value: "980" } });
    expect(surface.querySelector("[data-preview]")).toBeNull();
    finish();
    Object.defineProperty(video, "seeking", { configurable: true, value: true });
    fireEvent.seeking(video);
    start();
    finish();
    expect(screen.getByTestId("capture-notes-empty")).toBeVisible();
    Object.defineProperty(video, "seeking", { value: false });
    fireEvent.seeked(video);
    start();
    finish();
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()[0]?.annotations).toMatchObject([{ type: "rectangle", time: { at_ms: 980 } }]);
  });

  it("keeps a paused seek usable if an earlier play promise rejects late", async () => {
    open();
    const { video } = await loadFrame();
    let reject!: (error: Error) => void;
    vi.spyOn(video, "play").mockImplementation(() => new Promise((_, no) => { reject = no; }));
    fireEvent.click(screen.getByRole("button", { name: "Play video" }));
    fireEvent.change(screen.getByRole("slider"), { target: { value: "720" } });
    await act(async () => reject(new DOMException("Previous play failed.", "NotAllowedError")));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("slider")).toHaveAttribute("aria-valuetext", "00:00.720");
    expect(screen.getByTestId("capture-create-task")).toBeEnabled();
    vi.spyOn(video, "play").mockRejectedValueOnce(new DOMException("Codec", "NotSupportedError"));
    fireEvent.click(screen.getByRole("button", { name: "Play video" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Video could not be played");
    expect(screen.getByTestId("capture-create-task")).toBeDisabled();
  });

  it("pauses on hide and ignores a late play event until the user plays again", async () => {
    open();
    const { video } = await loadFrame();
    const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    let paused = false;
    Object.defineProperty(video, "paused", { get: () => paused });
    const pause = vi.spyOn(video, "pause").mockImplementation(() => {
      paused = true;
      fireEvent.pause(video);
    });
    try {
      fireEvent(document, new Event("visibilitychange"));
      expect(pause).toHaveBeenCalledOnce();
      paused = false;
      fireEvent.play(video);
      expect(pause).toHaveBeenCalledTimes(2);
      hidden.mockReturnValue(false);
      fireEvent(document, new Event("visibilitychange"));
      expect(screen.getByRole("button", { name: "Play video" })).toBeEnabled();
      expect(video.paused).toBe(true);
    } finally {
      hidden.mockRestore();
    }
  });

  it("stops showing and submitting a previously decoded clip if its dimensions change", async () => {
    const { api, storage } = open();
    const { video } = await loadFrame();
    expect(screen.getByTestId("capture-create-task")).toBeEnabled();
    Object.defineProperty(video, "videoHeight", { value: 900 });
    fireEvent(video, new Event("resize"));
    expect(screen.getByTestId("capture-create-task")).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent("Video could not be played");
    expect(storage.snapshot()).toEqual([recording()]);
    expect(api.calls.upload).toEqual([]);
  });

  it.each([{ videoWidth: 720 }, { duration: 23 }, { duration: Number.POSITIVE_INFINITY }])(
    "keeps the original and prevents submission on mismatched video metadata: %j", async override => {
      const { storage, api } = open();
      const video = await screen.findByTestId<HTMLVideoElement>("capture-video-preview");
      expect(screen.getByTestId("capture-create-task")).toBeDisabled();
      const decoded = { duration: 1.5, videoWidth: 1280, videoHeight: 720, readyState: 4, ...override };
      for (const [key, value] of Object.entries(decoded)) Object.defineProperty(video, key, { value });
      fireEvent.loadedMetadata(video);
      fireEvent.loadedData(video);
      expect(await screen.findByRole("alert")).toHaveTextContent("Video could not be played");
      expect(screen.getByTestId("capture-create-task")).toBeDisabled();
      expect(screen.getByTestId("capture-save-draft")).toBeEnabled();
      expect(storage.snapshot()[0]).toEqual(recording());
      expect(api.calls.upload).toEqual([]);
    },
  );

  it("keeps a range visible through its end and only selects marks on the current frame", async () => {
    const draft = recording();
    draft.annotations.push({
      id: DRAFT_ID_2, style: defaultAnnotationStyle("blue"), type: "pin", number: 1,
      x: 0.25, y: 0.5, time: { start_ms: 250, end_ms: 750 }, note: "Keep it open",
    });
    open([draft]);
    const { video, surface } = await loadFrame();
    const range = screen.getByRole("button", { name: /Pin 1.*00:00\.250.*00:00\.750/ });
    expect(surface.querySelector("[data-annotation-id]")).toBeNull();
    fireEvent.click(range);
    expect(video.currentTime).toBe(0.25);
    expect(surface.querySelector("[data-selected]")).toBeVisible();
    video.currentTime = 0.75;
    fireEvent.timeUpdate(video);
    expect(surface.querySelector("[data-annotation-id]")).toBeVisible();
    video.currentTime = 0.751;
    fireEvent.timeUpdate(video);
    expect(surface.querySelector("[data-annotation-id]")).toBeNull();
    expect(screen.getByRole("button", { name: "Delete annotation" })).toBeDisabled();
    fireEvent.click(document.querySelector('[data-tool="pin"]')!);
    fireEvent.pointerDown(surface, { clientX: 200, clientY: 225, button: 0, pointerId: 1 });
    expect(surface.querySelector('[data-annotation-type="pin"]')).toHaveTextContent("2");
    fireEvent.click(range);
    expect(surface.querySelector('[data-annotation-type="pin"]')).toHaveTextContent("1");
    expect(surface.querySelectorAll('[data-annotation-type="pin"]')).toHaveLength(1);
  });

  it("reports an undecodable video in Czech, leaves the notes intact and releases the URL when changing drafts", async () => {
    const draft = { ...recording(), summary: "Původní poznámky" };
    const { storage, api } = open([draft, makeDraft({ draft_id: DRAFT_ID_2 })], "cs");
    const video = await screen.findByTestId("capture-video-preview");
    fireEvent.error(video);
    expect(await screen.findByRole("alert")).toHaveTextContent("Video se nepodařilo přehrát");
    expect(screen.getByLabelText("Shrnutí")).toHaveValue(draft.summary);
    fireEvent.click(document.querySelector('[data-tool="pin"]')!);
    fireEvent.pointerDown(screen.getByTestId("capture-surface"), { clientX: 5, clientY: 5, button: 0 });
    expect(screen.getByTestId("capture-notes-empty")).toBeVisible();
    expect(storage.snapshot()[0]).toEqual(draft);
    fireEvent.click(screen.getByRole("button", { name: /Obnovit: Display 1/ }));
    await screen.findByTestId("capture-frozen-image");
    await waitFor(() => expect(revoke).toHaveBeenCalledWith("blob:test-video/webm"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("slider")).toBeNull();
    expect(api.calls.upload).toEqual([]);
  });

  it("explains muted playback and excludes the source URL when sending feedback to Design", async () => {
    const draft = { ...recording(), url: "https://private.example.test/checkout", summary: "Check the header" };
    draft.annotations.push({
      id: DRAFT_ID_2, style: defaultAnnotationStyle(), type: "pin", number: 1,
      x: 0.8, y: 0.1, time: { at_ms: 500 }, note: "Keep the navigation above the tabs",
    });
    const createDesignStudy = vi.fn().mockResolvedValue({
      project_id: PROJECT_ID, study_id: DRAFT_ID_2, title: "Check the header",
      state: "generating", generation_started: true, revision: 1, deep_link: "",
    });
    const { props, rerender } = open([draft]);
    rerender(<CaptureModule {...props} createDesignStudy={createDesignStudy} />);
    await loadFrame();
    expect(screen.getByTestId("capture-inspector")).toHaveTextContent("original audio");
    fireEvent.click(screen.getByTestId("capture-create-study"));
    await screen.findByTestId("capture-design-study-result");
    const request = createDesignStudy.mock.calls[0]![0];
    expect(request.brief).toContain("Check the header");
    expect(request.brief).toContain("Keep the navigation above the tabs");
    expect(request.brief).toContain("00:00.500");
    expect(request.brief).not.toContain("private.example.test");
    expect(request.brief).not.toContain(TINY_WEBM_DATA_URL);
    expect(request.brief).not.toContain(DRAFT_ID_2);
  });
});
