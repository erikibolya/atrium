import * as React from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import {
  CAPTURE_THUMBNAIL_REFRESH_MS,
  CaptureI18nProvider,
  CaptureModule,
  CaptureSetup,
  type CaptureCapabilities,
  type CaptureDisplaySource,
  type CaptureSetupProps,
} from "../src/modules/capture/index";
import {
  FIXED_NOW,
  PNG_DATA_URL,
  apiError,
  createFakeApi,
  createFakeProvider,
  createFakeStorage,
  makeRuntime,
} from "./p5_05_fakes";

const SOURCES: CaptureDisplaySource[] = [
  {
    id: "screen-1",
    kind: "screen",
    title: "Display 1",
    bounds: { x: 0, y: 0, width: 1920, height: 1080 },
    scale_factor: 1.5,
    primary: true,
    preview_data_url: PNG_DATA_URL,
  },
  {
    id: "screen-2",
    kind: "screen",
    title: "Display 2",
    bounds: { x: 1920, y: 0, width: 1280, height: 720 },
    scale_factor: 1,
    primary: false,
    preview_data_url: null,
  },
  {
    id: "window-7",
    kind: "window",
    title: "Checkout — Browser",
    bounds: { x: 10, y: 20, width: 900, height: 700 },
    scale_factor: 1,
    primary: false,
    preview_data_url: null,
  },
  {
    id: "window-8",
    kind: "window",
    title: "Editor — Code",
    bounds: { x: 30, y: 40, width: 800, height: 600 },
    scale_factor: 1,
    primary: false,
    preview_data_url: null,
  },
];

function pngUrl(label: string): string {
  return `data:image/png;base64,${Buffer.from(label).toString("base64")}`;
}

function renderCapture(provider = createFakeProvider({ sources: SOURCES })) {
  const api = createFakeApi();
  const storage = createFakeStorage();
  return render(
    <CaptureModule
      provider={provider}
      api={api}
      storage={storage}
      runtime={makeRuntime()}
      now={() => FIXED_NOW}
      autoFlush={false}
    />,
  );
}

async function settle(rounds = 8) {
  for (let index = 0; index < rounds; index += 1) {
    await act(async () => {
      await Promise.resolve();
    });
  }
}

async function advancePoll(ms = CAPTURE_THUMBNAIL_REFRESH_MS) {
  await act(async () => {
    vi.advanceTimersByTime(ms);
  });
  await settle();
}

function sourceButton(id: string): HTMLButtonElement {
  const button = document.querySelector<HTMLButtonElement>(`button[data-source-id="${id}"]`);
  expect(button).not.toBeNull();
  return button as HTMLButtonElement;
}

function thumbnailImage(id: string): HTMLImageElement {
  const image = sourceButton(id).querySelector<HTMLImageElement>(
    '[data-testid="capture-source-thumbnail-image"]',
  );
  expect(image).not.toBeNull();
  return image as HTMLImageElement;
}

describe("P5-05 Capture live source thumbnail previews", () => {
  afterEach(() => {
    vi.useRealTimers();
    Reflect.deleteProperty(document, "hidden");
  });

  it("renders live scaled screen and window card thumbnails, preserving selection, Primary badge and accessibility", async () => {
    vi.useFakeTimers();
    const provider = createFakeProvider({
      sources: SOURCES,
      thumbnail: (request, _callIndex, sourceCallIndex) => ({
        image_data_url: pngUrl(`${request.source_id}-v${sourceCallIndex}`),
      }),
    });
    renderCapture(provider);
    await settle();

    const screen1 = sourceButton("screen-1");
    const screen2 = sourceButton("screen-2");
    expect(screen1).toHaveAttribute("type", "button");
    expect(screen1).toHaveAttribute("aria-pressed", "true");
    expect(screen1).toHaveClass("border-brand", "bg-selected", "focus-visible:ring-focus-ring");
    expect(within(screen1).getByText("Primary")).toBeInTheDocument();
    expect(within(screen2).queryByText("Primary")).not.toBeInTheDocument();
    expect(screen2).toHaveAttribute("aria-pressed", "false");

    const wrapper1 = within(screen1).getByTestId("capture-source-thumbnail");
    expect(wrapper1).toHaveAttribute("data-source-id", "screen-1");
    expect(wrapper1).toHaveAttribute("data-thumbnail-state", "live");
    expect(wrapper1).toHaveClass("aspect-video", "w-full", "overflow-hidden");
    const image1 = thumbnailImage("screen-1");
    expect(image1).toHaveClass("h-full", "w-full", "object-contain");
    expect(image1).toHaveAttribute("alt", "Live preview of Display 1");
    expect(image1).toHaveAttribute("src", pngUrl("screen-1-v1"));
    expect(thumbnailImage("screen-2")).toHaveAttribute("src", pngUrl("screen-2-v1"));
    expect(screen1).toHaveTextContent("1920×1080 @1.5");

    // Polling refreshes both cards without a reload.
    await advancePoll();
    expect(thumbnailImage("screen-1")).toHaveAttribute("src", pngUrl("screen-1-v2"));
    expect(thumbnailImage("screen-2")).toHaveAttribute("src", pngUrl("screen-2-v2"));

    // Selecting another source keeps keyboard/aria semantics and the Primary badge.
    fireEvent.click(screen2);
    await settle(2);
    expect(sourceButton("screen-2")).toHaveAttribute("aria-pressed", "true");
    expect(sourceButton("screen-1")).toHaveAttribute("aria-pressed", "false");
    expect(within(sourceButton("screen-1")).getByText("Primary")).toBeInTheDocument();

    // Window mode renders thumbnails of the specific window/application and stops screen polling.
    const screenCallsBeforeModeSwitch = provider.calls.captureThumbnail.filter((call) =>
      call.source_id.startsWith("screen-"),
    ).length;
    fireEvent.click(screen.getByRole("button", { name: "Window" }));
    await settle();
    const screenCallsAfterModeSwitch = provider.calls.captureThumbnail.filter((call) =>
      call.source_id.startsWith("screen-"),
    ).length;
    expect(screenCallsAfterModeSwitch).toBe(screenCallsBeforeModeSwitch);

    const window7 = sourceButton("window-7");
    const window8 = sourceButton("window-8");
    expect(window7).toHaveAttribute("aria-pressed", "true");
    expect(window7).toHaveTextContent("Checkout — Browser");
    expect(window8).toHaveTextContent("Editor — Code");
    expect(window7).toHaveClass("focus-visible:ring-focus-ring");
    expect(thumbnailImage("window-7")).toHaveAttribute("alt", "Live preview of Checkout — Browser");
    expect(thumbnailImage("window-7")).toHaveAttribute("src", pngUrl("window-7-v1"));
    expect(thumbnailImage("window-8")).toHaveAttribute("src", pngUrl("window-8-v1"));
    expect(
      provider.calls.captureThumbnail.some((call) => call.source_id === "window-7"),
    ).toBe(true);
    expect(
      provider.calls.captureThumbnail.some((call) => call.source_id === "window-8"),
    ).toBe(true);

    await advancePoll();
    expect(thumbnailImage("window-7")).toHaveAttribute("src", pngUrl("window-7-v2"));
    expect(thumbnailImage("window-8")).toHaveAttribute("src", pngUrl("window-8-v2"));
    expect(
      provider.calls.captureThumbnail.filter((call) => call.source_id.startsWith("screen-")),
    ).toHaveLength(screenCallsAfterModeSwitch);
    // Capture flow remains wired: selection survives and the capture button is enabled.
    expect(screen.getByTestId("capture-capture-button")).toBeEnabled();
  });

  it("uses and continuously updates the selected source thumbnail in Region mode", async () => {
    vi.useFakeTimers();
    const provider = createFakeProvider({
      sources: SOURCES,
      thumbnail: (request, _callIndex, sourceCallIndex) => ({
        image_data_url: pngUrl(`${request.source_id}-v${sourceCallIndex}`),
      }),
    });
    renderCapture(provider);
    await settle();
    fireEvent.click(screen.getByRole("button", { name: "Region" }));
    await settle();

    const pickerPreview = () => screen.getByTestId("capture-region-preview") as HTMLImageElement;
    expect(sourceButton("screen-1")).toHaveAttribute("aria-pressed", "true");
    expect(within(sourceButton("screen-1")).getByTestId("capture-source-thumbnail-image")).toBeInTheDocument();
    expect(within(sourceButton("screen-2")).getByTestId("capture-source-thumbnail-image")).toBeInTheDocument();
    expect(pickerPreview()).toHaveAttribute("src", thumbnailImage("screen-1").getAttribute("src"));
    expect(screen.getByText("Drag on the preview to mark the region to capture.")).toBeInTheDocument();

    const beforeRefresh = pickerPreview().getAttribute("src");
    await advancePoll();
    const afterRefresh = pickerPreview().getAttribute("src");
    expect(afterRefresh).not.toBe(beforeRefresh);
    expect(afterRefresh).toBe(thumbnailImage("screen-1").getAttribute("src"));

    // Selecting another screen switches the picker to its current live thumbnail.
    fireEvent.click(sourceButton("screen-2"));
    await settle(2);
    expect(sourceButton("screen-2")).toHaveAttribute("aria-pressed", "true");
    expect(sourceButton("screen-1")).toHaveAttribute("aria-pressed", "false");
    const expectedScreen2Src = () => {
      const calls = provider.calls.captureThumbnail.filter(
        (call) => call.source_id === "screen-2",
      ).length;
      return pngUrl(`screen-2-v${calls}`);
    };
    const selectedScreen2Src = expectedScreen2Src();
    expect(thumbnailImage("screen-2")).toHaveAttribute("src", selectedScreen2Src);
    expect(pickerPreview()).toHaveAttribute("src", selectedScreen2Src);

    await advancePoll();
    const refreshedScreen2Src = expectedScreen2Src();
    expect(refreshedScreen2Src).not.toBe(selectedScreen2Src);
    expect(thumbnailImage("screen-2")).toHaveAttribute("src", refreshedScreen2Src);
    expect(pickerPreview()).toHaveAttribute("src", refreshedScreen2Src);
  });

  it("falls back safely when live thumbnails fail or return invalid payloads", async () => {
    vi.useFakeTimers();
    const provider = createFakeProvider({
      sources: SOURCES,
      thumbnailError: apiError(0, "capture_backend_unavailable", { status: null, retryable: false }),
    });
    const view = renderCapture(provider);
    await settle();

    const screen1 = sourceButton("screen-1");
    const screen2 = sourceButton("screen-2");
    expect(screen1).toHaveAttribute("aria-pressed", "true");
    expect(within(screen1).getByText("Primary")).toBeInTheDocument();
    // Existing static preview fallback stays available when the live endpoint fails.
    expect(within(screen1).getByTestId("capture-source-thumbnail")).toHaveAttribute(
      "data-thumbnail-state",
      "static",
    );
    expect(thumbnailImage("screen-1")).toHaveAttribute("src", PNG_DATA_URL);
    // A source without any preview renders a safe localized fallback and remains clickable.
    expect(within(screen2).getByTestId("capture-source-thumbnail")).toHaveAttribute(
      "data-thumbnail-state",
      "fallback",
    );
    expect(within(screen2).getByTestId("capture-source-thumbnail-fallback")).toHaveTextContent(
      "Preview unavailable",
    );
    fireEvent.click(screen2);
    await settle(2);
    expect(sourceButton("screen-2")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("capture-capture-button")).toBeEnabled();
    view.unmount();

    // Invalid/mismatched payloads are rejected instead of crashing or rendering arbitrary URLs.
    const malformed = createFakeProvider({
      sources: SOURCES,
      thumbnail: { source_id: "someone-else", image_data_url: "javascript:alert(1)" },
    });
    renderCapture(malformed);
    await settle();
    const fallbackCard = sourceButton("screen-2");
    expect(within(fallbackCard).getByTestId("capture-source-thumbnail")).toHaveAttribute(
      "data-thumbnail-state",
      "fallback",
    );
    expect(within(fallbackCard).getByTestId("capture-source-thumbnail-fallback")).toHaveTextContent(
      "Preview unavailable",
    );
    expect(document.querySelector('img[src^="javascript:"]')).toBeNull();
  });

  it("stops polling when hidden, resumes when visible and cleans up on unmount", async () => {
    vi.useFakeTimers();
    const provider = createFakeProvider({
      sources: SOURCES,
      thumbnail: (request, _callIndex, sourceCallIndex) => ({
        image_data_url: pngUrl(`${request.source_id}-v${sourceCallIndex}`),
      }),
    });
    const view = renderCapture(provider);
    await settle();
    expect(provider.calls.captureThumbnail.length).toBeGreaterThan(0);

    Object.defineProperty(document, "hidden", { configurable: true, value: true });
    await act(async () => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await settle(2);
    const hiddenCalls = provider.calls.captureThumbnail.length;
    await advancePoll(CAPTURE_THUMBNAIL_REFRESH_MS * 3);
    expect(provider.calls.captureThumbnail.length).toBe(hiddenCalls);

    Object.defineProperty(document, "hidden", { configurable: true, value: false });
    await act(async () => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await settle();
    expect(provider.calls.captureThumbnail.length).toBeGreaterThan(hiddenCalls);
    const resumedCalls = provider.calls.captureThumbnail.length;
    await advancePoll();
    expect(provider.calls.captureThumbnail.length).toBeGreaterThan(resumedCalls);

    view.unmount();
    const unmountedCalls = provider.calls.captureThumbnail.length;
    await act(async () => {
      vi.advanceTimersByTime(CAPTURE_THUMBNAIL_REFRESH_MS * 3);
    });
    await settle(2);
    expect(provider.calls.captureThumbnail.length).toBe(unmountedCalls);
  });

  it("restarts polling for the refreshed source list and stops removed sources", async () => {
    vi.useFakeTimers();
    const provider = createFakeProvider({
      sources: SOURCES,
      thumbnail: (request, _callIndex, sourceCallIndex) => ({
        image_data_url: pngUrl(`${request.source_id}-v${sourceCallIndex}`),
      }),
    });
    const capabilities: CaptureCapabilities = {
      screenshots: true,
      regions: true,
      windows: true,
      video: {
        available: false,
        max_duration_ms: 120000,
        max_width: 1920,
        max_height: 1080,
        max_fps: 30,
        max_bytes: 500 * 1024 * 1024,
      },
      backend: "fake",
      platform: "test",
      unavailable_reason: null,
    };
    const setupProps: CaptureSetupProps = {
      provider,
      capabilities,
      capabilitiesLoading: false,
      capabilitiesError: null,
      sources: SOURCES,
      sourcesLoading: false,
      sourcesError: null,
      mode: "screen",
      onModeChange: () => {},
      selectedSourceId: "screen-1",
      onSelectSource: () => {},
      onRetrySources: () => {},
      captureBusy: false,
      captureError: null,
      onCapture: () => {},
      region: null,
      onRegionChange: () => {},
      regionError: false,
      onRegionInvalid: () => {},
      videoConsent: false,
      onVideoConsentChange: () => {},
      recording: null,
      videoBusy: false,
      videoError: null,
      onStartVideo: () => {},
      onStopVideo: () => {},
      onCancelVideo: () => {},
    };
    const renderSetup = (sources: CaptureDisplaySource[]) => (
      <CaptureI18nProvider locale="en">
        <CaptureSetup {...setupProps} sources={sources} />
      </CaptureI18nProvider>
    );
    const callCount = (sourceId: string) =>
      provider.calls.captureThumbnail.filter((call) => call.source_id === sourceId).length;

    const view = render(renderSetup(SOURCES));
    await settle();
    expect(callCount("screen-1")).toBeGreaterThan(0);
    expect(callCount("screen-2")).toBeGreaterThan(0);
    await advancePoll();
    const screen1Calls = callCount("screen-1");
    const screen2Calls = callCount("screen-2");

    const screen1 = SOURCES[0]!;
    const screen3: CaptureDisplaySource = {
      id: "screen-3",
      kind: "screen",
      title: "Display 3",
      bounds: { x: 3200, y: 0, width: 1280, height: 720 },
      scale_factor: 1,
      primary: false,
      preview_data_url: null,
    };
    view.rerender(renderSetup([screen1, screen3]));
    await settle();

    // Removed source stops polling immediately; the added source starts polling.
    expect(callCount("screen-2")).toBe(screen2Calls);
    expect(callCount("screen-1")).toBeGreaterThan(screen1Calls);
    expect(callCount("screen-3")).toBeGreaterThan(0);

    const refreshedScreen1Calls = callCount("screen-1");
    const refreshedScreen3Calls = callCount("screen-3");
    await advancePoll();
    expect(callCount("screen-2")).toBe(screen2Calls);
    expect(callCount("screen-1")).toBe(refreshedScreen1Calls + 1);
    expect(callCount("screen-3")).toBe(refreshedScreen3Calls + 1);
  });
});
