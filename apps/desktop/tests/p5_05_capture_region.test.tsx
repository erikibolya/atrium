import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { CaptureModule } from "../src/modules/capture";
import { createFakeApi, createFakeProvider, createFakeStorage, makeRuntime, mockRect, PNG_DATA_URL } from "./p5_05_fakes";

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const display = {
  id: "a", title: "Portrait", kind: "screen" as const, primary: true,
  bounds: { x: -720, y: 120, width: 720, height: 1280 }, scale_factor: 1.5,
  preview_data_url: PNG_DATA_URL,
};

async function setup(locale: "cs" | "en" = "en", source = display, pending?: Promise<void>) {
  const provider = createFakeProvider({
    sources: [source, { ...display, id: "b", title: "Other", primary: false }],
    thumbnail: async () => { await pending; return { image_data_url: PNG_DATA_URL }; },
  });
  const caps = await provider.capabilities();
  provider.capabilities = async () => ({ ...caps, backend: "windows-gdi", platform: "windows" });
  const storage = createFakeStorage();
  await act(async () => {
    render(<CaptureModule locale={locale} provider={provider} storage={storage}
      api={createFakeApi()} runtime={makeRuntime()} autoFlush={false} />);
  });
  return { user: userEvent.setup(), calls: provider.calls, storage };
}

it("selects physical pixels and confirms by keyboard alone without reading a preview", async () => {
  const { user, calls, storage } = await setup();
  button("Region").focus();
  await user.keyboard("{Enter}");
  const left = screen.getByLabelText("Left (px)");
  expect(left).toHaveAccessibleDescription(/1080 × 1920/);
  for (let i = 0; i < 8 && document.activeElement !== left; i++) await user.tab();
  expect(left).toHaveFocus();
  await user.keyboard("270{Tab}480{Tab}540{Tab}960");
  expect(screen.getByTestId("capture-region-picker").style.aspectRatio).toMatch(/^0\.5625( \/ 1)?$/);
  expect(screen.getByTestId("capture-region-selection")).toHaveStyle({
    left: "25%", top: "25%", width: "50%", height: "50%",
  });
  expect(screen.getByTestId("capture-region-summary")).toHaveTextContent("540 × 960 px");
  expect(document.querySelector("img")).toBeNull();
  expect(calls.captureSnapshot).toEqual([]);
  await user.tab();
  await user.tab();
  expect(button("Capture region")).toHaveFocus();
  await user.keyboard("{Enter}");
  await screen.findByTestId("capture-editor");
  expect(calls.captureThumbnail).toEqual([]);
  expect(calls.captureSnapshot).toEqual([{ mode: "region", source_id: "a",
    region: { x: .25, y: .25, width: .5, height: .5 } }]);
  await user.click(screen.getByTestId("capture-save-draft"));
  await screen.findByText("Draft saved locally.");
  expect(storage.snapshot()[0]).toMatchObject({ capture_mode: "region", capture_source_id: "a" });
});

it("clears incomplete edits and sends the last physical pixel without expanding it", async () => {
  const { user, calls } = await setup();
  await user.click(button("Region"));
  const left = screen.getByLabelText("Left (px)");
  await user.type(left, "1080");
  expect(left).toHaveAttribute("aria-invalid", "true");
  await user.click(button("Clear region"));
  expect(left).toHaveValue("");
  left.focus();
  await user.keyboard("1079{Tab}1919{Tab}1{Tab}1");
  await user.click(button("Capture region"));
  expect(calls.captureSnapshot).toEqual([{ mode: "region", source_id: "a",
    region: { x: 1079 / 1080, y: 1919 / 1920, width: 1 / 1080, height: 1 / 1920 } }]);
  expect(calls.captureThumbnail).toEqual([]);
});

it("allows Czech keyboard correction of a drag and clears stale or out-of-range selections", async () => {
  const { user, calls } = await setup("cs");
  await user.click(button("Oblast"));
  const picker = screen.getByTestId("capture-region-picker");
  mockRect(picker, { left: 10, top: 20, width: 270, height: 480 });
  fireEvent.pointerDown(picker, { button: 0, pointerId: 1, clientX: 280, clientY: 500 });
  fireEvent.pointerUp(picker, { pointerId: 1, clientX: 145, clientY: 260 });
  const width = screen.getByLabelText("Šířka (px)");
  expect(width).toHaveValue("540");
  expect(screen.getByLabelText("Shora (px)")).toHaveValue("960");
  for (const value of ["", "0", "-1", "1.5", "1e2", "541", "99999999999999999999"]) {
    fireEvent.change(width, { target: { value } });
    expect(width).toHaveAttribute("aria-invalid", "true");
    expect(width).toHaveAccessibleDescription(/1.*540/);
    expect(button("Zachytit oblast")).toBeDisabled();
    expect(screen.queryByTestId("capture-region-selection")).toBeNull();
  }
  await user.clear(width);
  await user.keyboard("1");
  expect(button("Zachytit oblast")).toBeEnabled();
  await user.click(button(/Other/));
  expect(screen.getByLabelText("Šířka (px)")).toHaveValue("");
  expect(button("Zachytit oblast")).toBeDisabled();
  expect(calls.captureSnapshot).toEqual([]);
  expect(calls.captureThumbnail).toEqual([]);
});

it("blocks region capture on invalid source geometry", async () => {
  const { user } = await setup("en", { ...display, scale_factor: 0 });
  await user.click(button("Region"));
  expect(button("Capture region")).toBeDisabled();
  expect(screen.queryByTestId("capture-region-picker")).toBeNull();
  expect(screen.getByRole("alert")).toHaveTextContent(/display size/i);
});

it("discards a drag if the picker loses its measurable area before release", async () => {
  const { user } = await setup();
  await user.click(button("Region"));
  const picker = screen.getByTestId("capture-region-picker");
  mockRect(picker, { left: 0, top: 0, width: 270, height: 480 });
  fireEvent.pointerDown(picker, { button: 0, pointerId: 1, clientX: 135, clientY: 240 });
  mockRect(picker, { left: 0, top: 0, width: 0, height: 0 });
  fireEvent.pointerUp(picker, { pointerId: 1, clientX: 270, clientY: 480 });
  expect(screen.queryByTestId("capture-region-selection")).toBeNull();
  expect(button("Capture region")).toBeDisabled();
});

it("drops previews across screen/region, source changes and pagehide, including late replies", async () => {
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  const { user, calls } = await setup("en", display, pending);
  const start = () => user.click(button("Start live preview"));
  await start();
  await user.click(button("Region"));
  await act(async () => release());
  expect(calls.captureThumbnail).toHaveLength(1);
  expect(document.querySelector("img")).toBeNull();
  await start();
  expect(await screen.findByTestId("capture-region-preview")).toHaveAttribute("src", PNG_DATA_URL);
  await user.click(button("Screen"));
  expect(document.querySelector("img")).toBeNull();
  await start();
  await user.click(button(/Other/));
  expect(document.querySelector("img")).toBeNull();
  await start();
  fireEvent(window, new Event("pagehide"));
  fireEvent(window, new Event("pageshow"));
  expect(document.querySelector("img")).toBeNull();
  expect(button("Start live preview")).toBeEnabled();
  expect(calls.captureThumbnail.map(call => call.source_id)).toEqual(["a", "a", "a", "b"]);
});
