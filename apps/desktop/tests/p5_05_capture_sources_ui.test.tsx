import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { CaptureModule, type CaptureProvider } from "../src/modules/capture";
import {
  apiError, createFakeApi, createFakeProvider, createFakeStorage, makeRuntime, PNG_DATA_URL,
} from "./p5_05_fakes";

const button = (name: string) => screen.getByRole("button", { name });
const display = {
  id: "monitor:1", title: "Display 1", kind: "screen" as const, primary: true,
  bounds: { x: 0, y: 0, width: 1536, height: 864 }, scale_factor: 1.25,
};
const portal = {
  ...display, id: "portal:screen", title: "Shared screen", primary: false,
  bounds: { x: 0, y: 0, width: 1, height: 1 }, scale_factor: 1,
};
const share = { mode: "screen", source_id: portal.id };

function setup(platform: "windows" | "linux") {
  const windows = platform === "windows";
  const sources = [windows ? display : portal];
  const options: NonNullable<Parameters<typeof createFakeProvider>[0]> = { sources };
  const fake = createFakeProvider(options);
  const provider: CaptureProvider = {
    ...fake,
    async capabilities() {
      const caps = await fake.capabilities();
      return {
        ...caps, platform, backend: windows ? "windows-gdi" : "xdg-desktop-portal",
        video: windows ? { ...caps.video, source_picker: "windows" as const } : caps.video,
      };
    },
  };
  const storage = createFakeStorage();
  render(<CaptureModule provider={provider} storage={storage} api={createFakeApi()}
    runtime={makeRuntime()} autoFlush={false} locale="en" />);
  return { user: userEvent.setup(), calls: fake.calls, storage, options, sources, provider };
}

function restorePage() {
  for (const event of ["pagehide", "pageshow"]) {
    fireEvent(window, new PageTransitionEvent(event, { persisted: true }));
  }
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("refreshes Windows monitor metadata after invalid_source and requires a new region", async () => {
  const { user, calls, storage, sources, options } = setup("windows");
  await user.click(await screen.findByRole("button", { name: "Region" }));
  const left = screen.getByLabelText("Left (px)");
  expect(left).toHaveAccessibleDescription(/1920 × 1080/);
  await user.click(left);
  await user.keyboard("480{Tab}270{Tab}960{Tab}540");
  sources[0] = {
    ...display, id: "monitor:2", bounds: { x: -1280, y: 0, width: 1280, height: 720 },
    scale_factor: 2,
  };
  options.snapshotError = apiError(0, "invalid_source");
  await user.click(button("Capture region"));
  await screen.findByTestId("capture-capture-error");
  const failed = { mode: "region", source_id: display.id, region: { x: .25, y: .25, width: .5, height: .5 } };
  expect(calls.captureSnapshot).toEqual([failed]);
  expect(storage.snapshot()).toEqual([]);
  delete options.snapshotError;
  options.snapshot = { width: 1280, height: 720 };
  const before = calls.listSources;
  await user.click(button("Refresh sources"));
  await waitFor(() => expect(screen.getByLabelText("Left (px)")).toHaveAccessibleDescription(/2560 × 1440/));
  expect(calls.listSources).toBe(before + 1);
  for (const label of ["Left", "Top", "Width", "Height"]) {
    expect(screen.getByLabelText(`${label} (px)`)).toHaveValue("");
  }
  expect(screen.queryByTestId("capture-region-selection")).toBeNull();
  expect(button("Capture region")).toBeDisabled();
  expect(calls.captureSnapshot).toEqual([failed]);
  await user.click(screen.getByLabelText("Left (px)"));
  await user.keyboard("320{Tab}180{Tab}1280{Tab}720");
  await user.click(button("Capture region"));
  await screen.findByTestId("capture-editor");
  expect(calls.captureSnapshot).toEqual([failed, {
    mode: "region", source_id: "monitor:2", region: { x: .125, y: .125, width: .5, height: .5 },
  }]);
  expect(calls.captureThumbnail).toEqual([]);
  await user.click(screen.getByTestId("capture-save-draft"));
  await screen.findByText("Draft saved locally.");
  expect(storage.snapshot()).toMatchObject([{ capture_source_id: "monitor:2", capture_mode: "region" }]);
});

it("stops Windows preview on refresh even when the new enumeration reuses the ID", async () => {
  const { user, calls, sources } = setup("windows");
  await user.click(await screen.findByRole("button", { name: "Region" }));
  await user.click(button("Start live preview"));
  await screen.findByTestId("capture-region-preview");
  sources[0] = { ...display, scale_factor: 1.5 };
  await user.click(button("Refresh sources"));
  await waitFor(() => expect(screen.getByLabelText("Left (px)")).toHaveAccessibleDescription(/2304 × 1296/));
  expect(button("Start live preview")).toBeEnabled();
  expect(screen.queryByTestId("capture-region-preview")).toBeNull();
  expect(calls.captureThumbnail).toEqual([{ source_id: display.id }]);
  expect(calls.captureSnapshot).toEqual([]);
});

it.each(["windows", "linux"] as const)("expires unused %s video consent on page restore", async platform => {
  const { user, calls, storage } = setup(platform);
  const name = platform === "windows" ? /for this recording only/i : /without audio/i;
  await user.click(await screen.findByRole("checkbox", { name }));
  expect(screen.getByTestId("capture-video-start")).toBeEnabled();
  restorePage();
  expect(screen.getByRole("checkbox", { name })).not.toBeChecked();
  expect(screen.getByTestId("capture-video-start")).toBeDisabled();
  expect(calls.startVideo).toEqual([]);
  expect(calls.captureSnapshot).toEqual([]);
  expect(screen.queryByTestId("capture-editor")).toBeNull();
  expect(storage.snapshot()).toEqual([]);
});

it("discards the frozen Linux frame on page restore without requesting another share", async () => {
  const { user, calls, storage } = setup("linux");
  await user.click(await screen.findByRole("button", { name: "Region" }));
  await user.click(button("Choose screen…"));
  expect(await screen.findByTestId("capture-region-preview")).toHaveAttribute("src", PNG_DATA_URL);
  restorePage();
  expect(screen.queryByTestId("capture-region-preview")).toBeNull();
  expect(screen.queryByTestId("capture-region-picker")).toBeNull();
  expect(button("Choose screen…")).toBeEnabled();
  expect(calls.captureSnapshot).toEqual([share]);
  expect(calls.startVideo).toEqual([]);
  expect(screen.queryByTestId("capture-editor")).toBeNull();
  expect(storage.snapshot()).toEqual([]);
});

it("ignores a portal frame that arrives after pagehide and allows an explicit retry", async () => {
  const { user, provider, storage, calls } = setup("linux");
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  const capture = provider.captureSnapshot;
  vi.spyOn(provider, "captureSnapshot").mockImplementationOnce(async request => {
    const frame = await capture(request);
    await pending;
    return frame;
  });
  await user.click(await screen.findByRole("button", { name: "Region" }));
  await user.click(button("Choose screen…"));
  expect(calls.captureSnapshot).toEqual([share]);
  restorePage();
  await act(async () => release());
  expect(screen.queryByTestId("capture-region-preview")).toBeNull();
  expect(screen.queryByTestId("capture-editor")).toBeNull();
  expect(storage.snapshot()).toEqual([]);
  expect(calls.captureSnapshot).toEqual([share]);
  await user.click(button("Choose screen…"));
  await screen.findByTestId("capture-region-preview");
  expect(calls.captureSnapshot).toEqual([share, share]);
});

it("crops a frozen Linux frame by keyboard alone and saves the selected pixels", async () => {
  const { user, calls, storage } = setup("linux");
  async function tabTo(target: HTMLElement) {
    for (let i = 0; i < 30 && document.activeElement !== target; i++) await user.tab();
    expect(target).toHaveFocus();
  }
  await tabTo(await screen.findByRole("button", { name: "Region" }));
  await user.keyboard("{Enter}");
  await tabTo(button("Choose screen…"));
  await user.keyboard("{Enter}");
  await screen.findByTestId("capture-region-preview");
  const left = screen.getByLabelText("Left (px)");
  expect(left).toHaveAccessibleDescription(/1280 × 720/);
  await tabTo(left);
  await user.keyboard("160{Tab}180{Tab}640{Tab}270");
  expect(screen.getByTestId("capture-region-selection")).toHaveStyle({
    left: "12.5%", top: "25%", width: "50%", height: "37.5%",
  });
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
  await tabTo(button("Capture region"));
  await user.keyboard("{Enter}");
  await screen.findByTestId("capture-editor");
  expect(drawImage).toHaveBeenCalledWith(expect.anything(), 160, 180, 640, 270, 0, 0, 640, 270);
  await tabTo(screen.getByTestId("capture-save-draft"));
  await user.keyboard("{Enter}");
  await screen.findByText("Draft saved locally.");
  expect(storage.snapshot()).toMatchObject([{
    capture_mode: "region", media_data_url: crop, media: { width: 640, height: 270 },
  }]);
  expect(calls.captureSnapshot).toEqual([share]);
  expect(calls.captureThumbnail).toEqual([]);
});
