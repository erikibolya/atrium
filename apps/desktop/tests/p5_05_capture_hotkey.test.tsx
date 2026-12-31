import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { translateCapture } from "../src/modules/capture/catalog";
import {
  CaptureModule, CaptureSetup, CaptureI18nProvider, createTauriCaptureProvider,
  type CaptureSetupProps,
} from "../src/modules/capture";
import { createFakeApi, createFakeProvider, createFakeStorage, makeRuntime, PNG_DATA_URL } from "./p5_05_fakes";

const key = "Ctrl+Shift+4";
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const click = async (name: string | RegExp) => {
  await act(async () => { fireEvent.click(button(name)); });
};

async function setup(locale: "cs" | "en" = "en") {
  const fake = createFakeProvider();
  const caps = { ...await fake.capabilities(), platform: "windows", backend: "windows-gdi" };
  const sources = await fake.listSources();
  sources.push({ ...sources[0]!, id: "screen-2", title: "Display 2", primary: false });
  const state = {
    accelerator: null as string | null, supported: true, backend: "windows", error: null as string | null,
    failRelease: false,
  };
  const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case "capture_capabilities": return caps;
      case "capture_list_sources": return sources;
      case "capture_thumbnail": return fake.captureThumbnail(args!.request as { source_id: string });
      case "capture_hotkey_register":
      case "capture_hotkey_unregister":
        if (command === "capture_hotkey_unregister" && state.failRelease) {
          state.accelerator = null;
          state.error = "hotkey_release_pending";
          throw { code: "hotkey_unavailable", message: "private details" };
        }
        if (command === "capture_hotkey_unregister" && state.error === "hotkey_release_pending") {
          state.error = null;
        }
        if (state.error) throw { code: state.error, message: "private details" };
        state.accelerator = command.endsWith("_register") ? key : null;
        return { ...state };
      case "capture_hotkey_status": return { ...state };
      default: throw new Error(command);
    }
  });
  const provider = createTauriCaptureProvider(invoke);
  await act(async () => {
    render(<CaptureModule {...{ locale, provider }} runtime={makeRuntime()} api={createFakeApi()}
      storage={createFakeStorage()} autoFlush={false} />);
  });
  const commands = () => invoke.mock.calls.map(([command]) => command);
  const noCapture = () => expect(commands().filter(c => /^capture_(snapshot|video)/.test(c))).toEqual([]);
  return { invoke, state, commands, noCapture, fake };
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  Reflect.deleteProperty(document, "hidden");
});

it("reads native session state on open and focus, only changes the fixed shortcut on click", async () => {
  vi.stubGlobal("innerHeight", 320);
  const { invoke, state, commands, noCapture } = await setup();
  expect(commands().filter(c => c.startsWith("capture_hotkey"))).toEqual(["capture_hotkey_status"]);
  expect(screen.getByTestId("capture-setup")).toHaveClass("overflow-auto", "min-h-0");
  expect(button(/Ctrl\+Shift\+4/)).toHaveAccessibleDescription(/this session/i);
  expect(button(/Ctrl\+Shift\+4/)).toHaveAttribute("aria-pressed", "false");
  await click(/Ctrl\+Shift\+4/);
  expect(invoke).toHaveBeenCalledWith("capture_hotkey_register", { accelerator: key });
  expect(state.accelerator).toBe(key);
  expect(button(/Ctrl\+Shift\+4/)).toHaveAttribute("aria-pressed", "true");
  state.error = "hotkey_unavailable";
  await click(/Ctrl\+Shift\+4/);
  expect(commands().slice(-2)).toEqual(["capture_hotkey_unregister", "capture_hotkey_status"]);
  expect(button(/Ctrl\+Shift\+4/)).toHaveAttribute("aria-pressed", "true");
  state.error = null;
  await click(/Ctrl\+Shift\+4/);
  expect(state.accelerator).toBeNull();
  expect(commands().slice(-2)).toEqual(["capture_hotkey_unregister", "capture_hotkey_status"]);
  state.accelerator = "Ctrl+Alt+K";
  await click(/Ctrl\+Shift\+4/);
  expect(state.accelerator).toBe("Ctrl+Alt+K");
  expect(screen.getByText(/Ctrl\+Alt\+K/)).toBeVisible();
  state.accelerator = key;
  await act(async () => { fireEvent.focus(window); });
  expect(button(/Ctrl\+Shift\+4/)).toHaveAttribute("aria-pressed", "true");
  expect(commands()).not.toContain("capture_thumbnail");
  noCapture();
});

it.each(["en", "cs"] as const)("retries only release after a failed unregister (%s)", async locale => {
  const { state, commands, noCapture } = await setup(locale);
  const retry = translateCapture(locale, "capture.hotkey.retryRelease");
  const pending = translateCapture(locale, "capture.hotkey.releasePending");
  await click(/Ctrl\+Shift\+4/);
  state.failRelease = true;
  await click(/Ctrl\+Shift\+4/);
  await act(async () => { fireEvent.focus(window); });
  expect(screen.getByRole("alert")).toHaveTextContent(pending);
  expect(screen.queryByRole("button", { name: /Ctrl\+Shift\+4/ })).toBeNull();
  expect(document.body).not.toHaveTextContent("private details");
  await click(retry);
  expect(button(retry)).toBeEnabled();
  state.failRelease = false;
  await click(retry);
  expect(button(/Ctrl\+Shift\+4/)).toHaveAttribute("aria-pressed", "false");
  expect(screen.queryByRole("alert")).toBeNull();
  expect(commands().filter(c => /hotkey_(un)?register$/.test(c))).toEqual([
    "capture_hotkey_register", ...Array(3).fill("capture_hotkey_unregister"),
  ]);
  noCapture();
});

it("never toggles a stale pending release into an opt-in or vice versa", async () => {
  const { state, commands, noCapture } = await setup();
  state.error = "hotkey_release_pending";
  await click(/Ctrl\+Shift\+4/);
  state.error = null;
  await click(translateCapture("en", "capture.hotkey.retryRelease"));
  expect(button(/Ctrl\+Shift\+4/)).toHaveAttribute("aria-pressed", "false");
  expect(commands().filter(c => /hotkey_(un)?register$/.test(c))).toEqual([]);
  noCapture();
});

it("drops unconfirmed state and allows a read-only retry after IPC failure", async () => {
  const { invoke, state, commands, noCapture } = await setup();
  invoke.mockRejectedValueOnce(new Error("private details"));
  await act(async () => { fireEvent.focus(window); });
  expect(screen.queryByRole("button", { name: /Ctrl\+Shift\+4/ })).toBeNull();
  expect(button("Capture screen")).toBeEnabled();
  state.accelerator = key;
  await click("Check shortcut again");
  expect(button(/Ctrl\+Shift\+4/)).toHaveAttribute("aria-pressed", "true");
  expect(button(/Ctrl\+Shift\+4/)).toHaveTextContent("On");
  expect(commands().filter(c => c.startsWith("capture_hotkey"))).toEqual(Array(3).fill("capture_hotkey_status"));
  noCapture();
});

it("keeps capture available after a conflict or unsupported status in Czech", async () => {
  const { state, commands, noCapture } = await setup("cs");
  state.error = "hotkey_conflict";
  await click(/Ctrl\+Shift\+4/);
  expect(commands().slice(-2)).toEqual(["capture_hotkey_register", "capture_hotkey_status"]);
  expect(screen.getByRole("alert")).toHaveTextContent(/obsazená/);
  expect(document.body).not.toHaveTextContent("private details");
  state.supported = false;
  await act(async () => { fireEvent.focus(window); });
  expect(screen.getByText("Globální zkratka není dostupná.")).toBeVisible();
  expect(button("Zachytit obrazovku")).toBeEnabled();
  expect(button("Spustit živý náhled")).toBeEnabled();
  noCapture();
});

it("reads only the selected source on opt-in, clears both previews and keeps Region usable", async () => {
  vi.useFakeTimers();
  const { fake, noCapture } = await setup();
  const start = "Start live preview";
  const empty = () => {
    expect(screen.queryByTestId("capture-source-thumbnail-image")).toBeNull();
    expect(screen.queryByTestId("capture-region-preview")).toBeNull();
  };
  expect(fake.calls.captureThumbnail).toEqual([]);
  empty();
  await click("Region");
  const picker = screen.getByTestId("capture-region-picker");
  expect(picker.style.maxWidth).toContain("48dvh");
  vi.spyOn(picker, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 320, 180));
  fireEvent.pointerDown(picker, { clientX: 0, clientY: 0, button: 0, pointerId: 1 });
  fireEvent.pointerUp(picker, { clientX: 160, clientY: 90, pointerId: 1 });
  expect(screen.getByTestId("capture-region-summary")).toHaveTextContent("50% × 50%");
  expect(fake.calls.captureThumbnail).toEqual([]);
  await click(start);
  expect(fake.calls.captureThumbnail).toEqual([{ source_id: "screen-1" }]);
  expect(screen.getByTestId("capture-region-preview")).toBeVisible();
  await click("Stop live preview");
  empty();
  await click(start);
  await click(/Display 2/);
  empty();
  await click(start);
  for (const hidden of [true, false]) {
    Object.defineProperty(document, "hidden", { configurable: true, value: hidden });
    fireEvent(document, new Event("visibilitychange"));
    empty();
  }
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(fake.calls.captureThumbnail.map(c => c.source_id)).toEqual(["screen-1", "screen-1", "screen-2"]);
  expect(button(start)).toBeEnabled();
  noCapture();
});

it("discards late preview results across recording and never automatically resumes", async () => {
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  const provider = createFakeProvider({ videoAvailable: false, thumbnail: async () => {
    await pending;
    return { image_data_url: PNG_DATA_URL };
  } });
  const props: CaptureSetupProps = {
    provider, capabilities: { ...await provider.capabilities(), backend: "windows-gdi", platform: "windows" },
    sources: await provider.listSources(), mode: "screen", selectedSourceId: "screen-1",
    capabilitiesLoading: false, capabilitiesError: null, sourcesLoading: false, sourcesError: null,
    captureBusy: false, captureError: null, region: null, regionError: false, recording: null,
    videoBusy: false, videoError: null, videoConsent: false,
    onModeChange: vi.fn(), onSelectSource: vi.fn(), onRetrySources: vi.fn(), onCapture: vi.fn(),
    onRegionChange: vi.fn(), onRegionInvalid: vi.fn(), onVideoConsentChange: vi.fn(),
    onStartVideo: vi.fn(), onStopVideo: vi.fn(), onCancelVideo: vi.fn(),
  };
  const panel = (recording: CaptureSetupProps["recording"]) =>
    <CaptureI18nProvider locale="en"><CaptureSetup {...props} recording={recording} /></CaptureI18nProvider>;
  const view = render(panel(null));
  await click("Start live preview");
  view.rerender(panel({ startedAt: 0, elapsedMs: 200, durationMs: 1000, sourceName: "Screen" }));
  expect(button("Stop recording")).toBeEnabled();
  view.rerender(panel(null));
  await act(async () => { release(); });
  expect(provider.calls.captureThumbnail).toHaveLength(1);
  expect(screen.queryByTestId("capture-source-thumbnail-image")).toBeNull();
  expect(button("Start live preview")).toBeEnabled();
});
