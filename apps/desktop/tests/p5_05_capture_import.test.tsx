import * as React from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import {
  CaptureModule,
  MAX_IMAGE_BYTES,
  importScreenshotFile,
  type CaptureRuntimeContext,
} from "../src/modules/capture/index";
import {
  FIXED_NOW,
  PNG_DATA_URL,
  PROJECT_ID,
  createFakeApi,
  createFakeProvider,
  createFakeStorage,
  makeRuntime,
  mockRect,
} from "./p5_05_fakes";

function pngBytes(width: number, height: number): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(33);
  bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a], 0);
  bytes.set([0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52], 8);
  const view = new DataView(bytes.buffer);
  view.setUint32(16, width, false);
  view.setUint32(20, height, false);
  bytes[24] = 8;
  bytes[25] = 6;
  return bytes;
}

function pngFile(name: string, width: number, height: number): File {
  return new File([pngBytes(width, height).buffer], name, { type: "image/png" });
}

function renderCapture(
  overrides: {
    provider?: ReturnType<typeof createFakeProvider>;
    storage?: ReturnType<typeof createFakeStorage>;
    runtime?: CaptureRuntimeContext;
    locale?: "en" | "cs";
    onDirtyChange?: (dirty: boolean) => void;
  } = {},
) {
  const provider = overrides.provider ?? createFakeProvider();
  const storage = overrides.storage ?? createFakeStorage();
  const runtime = overrides.runtime ?? makeRuntime();
  const utils = render(
    <CaptureModule
      provider={provider}
      api={createFakeApi()}
      storage={storage}
      runtime={runtime}
      locale={overrides.locale}
      onDirtyChange={overrides.onDirtyChange}
      now={() => FIXED_NOW}
      autoFlush={false}
    />,
  );
  return { ...utils, provider, storage };
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("Capture manual screenshot import", () => {
  it("protects the first imported image even when a paste arrives on the first editor frame", async () => {
    const storage = createFakeStorage();
    const event = new Event("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(event, "clipboardData", { value: { files: [pngFile("replacement.png", 400, 300)] } });
    let pasted = false;
    render(
      <React.Profiler id="editor" onRender={() => {
        if (pasted || !document.querySelector('[data-testid="capture-editor"]')) return;
        pasted = true;
        document.body.dispatchEvent(event);
      }}>
        <CaptureModule provider={createFakeProvider()} storage={storage} api={createFakeApi()}
          runtime={makeRuntime()} now={() => FIXED_NOW} autoFlush={false} />
      </React.Profiler>,
    );
    fireEvent.change(await screen.findByLabelText("Screenshot file"), {
      target: { files: [pngFile("first.png", 800, 600)] },
    });
    expect(await screen.findByTestId("capture-editor")).toHaveTextContent("800×600");
    expect(pasted).toBe(true);
    expect(event.defaultPrevented).toBe(true);
    const dialog = await screen.findByRole("dialog", { name: "Discard unsaved changes?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.getByTestId("capture-editor")).toHaveTextContent("800×600");
    expect(storage.snapshot()).toEqual([]);
  });

  it("ignores an image paste while the video provider owns the source", async () => {
    const { provider, storage } = renderCapture();
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    fireEvent.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    expect(screen.getByTestId("capture-video-start")).toBeEnabled();
    fireEvent.click(screen.getByTestId("capture-video-start"));
    await screen.findByTestId("capture-recording-indicator");
    const pasted = pngFile("hidden.png", 640, 480);
    expect(fireEvent.paste(document.body, { clipboardData: { items: [], files: [pasted] } })).toBe(true);
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Cancel recording" }));
    await waitFor(() => expect(provider.calls.cancelVideo).toBe(1));
    expect(await screen.findByTestId("capture-import-button")).toBeEnabled();
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    expect(storage.snapshot()).toEqual([]);
    fireEvent.paste(document.body, { clipboardData: { items: [], files: [pasted] } });
    expect(await screen.findByTestId("capture-editor")).toHaveTextContent("640×480");
  });

  it("keeps an unsaved image when replacement is cancelled before the first annotation", async () => {
    const { storage } = renderCapture();
    fireEvent.change(await screen.findByLabelText("Screenshot file"), {
      target: { files: [pngFile("untouched.png", 800, 600)] },
    });
    await screen.findByTestId("capture-editor");
    fireEvent.paste(document.body, { clipboardData: { items: [], files: [pngFile("next.png", 400, 300)] } });
    const dialog = await screen.findByRole("dialog", { name: "Discard unsaved changes?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.getByTestId("capture-editor")).toHaveTextContent("800×600");
    expect(storage.snapshot()).toEqual([]);
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()).toMatchObject([{ page_title: "untouched.png" }]);
  });

  it("imports a PNG through the file picker even with no native capture backend, then annotates and persists it", async () => {
    const provider = createFakeProvider({
      screenshots: false,
      regions: false,
      windows: false,
      videoAvailable: false,
    });
    const storage = createFakeStorage();
    renderCapture({ provider, storage });

    expect(await screen.findByTestId("capture-unavailable")).toBeInTheDocument();
    const panel = screen.getByTestId("capture-import-panel");
    expect(
      within(panel).getByRole("heading", { name: "Add an existing screenshot" }),
    ).toBeInTheDocument();
    expect(within(panel).getByText(/Ctrl\+V/)).toBeInTheDocument();

    const input = within(panel).getByLabelText("Screenshot file") as HTMLInputElement;
    expect(input).toHaveAttribute("type", "file");
    expect(input).toHaveAttribute("accept", "image/png,image/jpeg,image/webp");
    const button = within(panel).getByTestId("capture-import-button");
    expect(button).toBeEnabled();
    expect(button).toHaveTextContent("Choose screenshot…");
    const clickSpy = vi.spyOn(input, "click").mockImplementation(() => undefined);
    fireEvent.click(button);
    expect(clickSpy).toHaveBeenCalledTimes(1);

    const bytes = pngBytes(800, 600);
    const expectedDataUrl = `data:image/png;base64,${Buffer.from(bytes).toString("base64")}`;
    fireEvent.change(input, {
      target: {
        files: [new File([bytes.buffer], "older-screenshot.png", { type: "image/png" })],
      },
    });

    const editor = await screen.findByTestId("capture-editor");
    expect(screen.getByTestId("capture-notice")).toHaveTextContent(
      "Screenshot imported for annotation.",
    );
    expect(editor).toHaveTextContent("800×600");
    expect(screen.getByTestId("capture-frozen-image")).toHaveAttribute("src", expectedDataUrl);
    expect(provider.calls.captureSnapshot).toHaveLength(0);

    // The imported screenshot is a normal annotatable draft.
    const surface = screen.getByTestId("capture-surface");
    mockRect(surface, { left: 0, top: 0, width: 800, height: 600 });
    fireEvent.click(screen.getByRole("button", { name: /^Rectangle/ }));
    fireEvent.pointerDown(surface, { clientX: 80, clientY: 60, button: 0, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 240, clientY: 180, pointerId: 1 });
    fireEvent.change(screen.getByLabelText("Summary"), {
      target: { value: "Earlier screenshot issue" },
    });
    fireEvent.click(screen.getByTestId("capture-save-draft"));

    await waitFor(() => expect(storage.snapshot()).toHaveLength(1));
    const draft = storage.snapshot()[0]!;
    expect(draft.kind).toBe("screenshot");
    expect(draft.page_title).toBe("older-screenshot.png");
    expect(draft.capture_source_name).toBe("older-screenshot.png");
    expect(draft.capture_source_id).toBe("import");
    expect(draft.media).toMatchObject({
      mime: "image/png",
      width: 800,
      height: 600,
      size_bytes: bytes.length,
    });
    expect(draft.annotations).toHaveLength(1);
    expect(draft.summary).toBe("Earlier screenshot issue");
    expect(draft.project_id).toBe(PROJECT_ID);
    expect(draft.media_data_url).toBe(expectedDataUrl);
  });

  it("imports a screenshot pasted with Ctrl+V and ignores text-only pastes", async () => {
    const provider = createFakeProvider();
    const storage = createFakeStorage();
    renderCapture({ provider, storage });
    await screen.findByRole("button", { name: /Display 1/ });

    fireEvent.paste(document.body, {
      clipboardData: {
        items: [],
        files: [],
        types: ["text/plain"],
        getData: () => "plain text",
      },
    });
    expect(screen.queryByTestId("capture-editor")).not.toBeInTheDocument();

    const pasted = pngFile("image.png", 1024, 768);
    fireEvent.paste(document.body, {
      clipboardData: {
        items: [{ kind: "file", type: "image/png", getAsFile: () => pasted }],
        files: [pasted],
        types: ["image/png"],
      },
    });

    const editor = await screen.findByTestId("capture-editor");
    expect(editor).toHaveTextContent("1024×768");
    expect(screen.getByTestId("capture-notice")).toHaveTextContent(
      "Screenshot imported for annotation.",
    );
    expect(provider.calls.captureSnapshot).toHaveLength(0);

    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(storage.snapshot()).toHaveLength(1));
    const draft = storage.snapshot()[0]!;
    expect(draft.page_title).toBe("Pasted screenshot");
    expect(draft.capture_source_name).toBe("Pasted screenshot");
    expect(draft.media.width).toBe(1024);
    expect(draft.media.height).toBe(768);
    expect(draft.capture_source_id).toBe("import");
  });

  it.each(["paste", "New capture"] as const)("protects unsaved annotations before %s", async (path) => {
    const onDirtyChange = vi.fn();
    const { storage } = renderCapture({ onDirtyChange });
    fireEvent.change(await screen.findByLabelText("Screenshot file"), {
      target: { files: [pngFile("original.png", 800, 600)] },
    });
    const surface = await screen.findByTestId("capture-surface");
    mockRect(surface, { left: 0, top: 0, width: 800, height: 600 });
    fireEvent.click(screen.getByRole("button", { name: /^Rectangle/ }));
    fireEvent.pointerDown(surface, { clientX: 80, clientY: 60, button: 0, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 240, clientY: 180, pointerId: 1 });
    fireEvent.change(screen.getByLabelText("Note for Rectangle"), { target: { value: "Keep me" } });

    const replacement = pngFile("next.png", 320, 200);
    const replace = async () => {
      if (path === "paste") {
        fireEvent.paste(document.body, { clipboardData: { items: [], files: [replacement] } });
      } else {
        fireEvent.click(screen.getByRole("button", { name: "New capture" }));
      }
      return screen.findByRole("dialog", { name: "Discard unsaved changes?" });
    };
    fireEvent.click(within(await replace()).getByRole("button", { name: "Cancel" }));
    expect(screen.getByTestId("capture-editor")).toHaveTextContent("800×600");
    expect(screen.getByLabelText("Note for Rectangle")).toHaveValue("Keep me");
    expect(storage.snapshot()).toHaveLength(0);
    expect(onDirtyChange.mock.calls).toEqual([[false], [true]]);
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(onDirtyChange).toHaveBeenLastCalledWith(false));
    expect(storage.snapshot()[0]?.annotations[0]?.note).toBe("Keep me");

    fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "Unsaved" } });
    fireEvent.click(within(await replace()).getByRole("button", { name: "Discard changes" }));
    if (path === "New capture") {
      fireEvent.change(await screen.findByLabelText("Screenshot file"), {
        target: { files: [replacement] },
      });
    }
    expect(await screen.findByTestId("capture-editor")).toHaveTextContent("320×200");
    expect(screen.getByLabelText("Summary")).toHaveValue("");
    expect(screen.getByTestId("capture-notes-empty")).toBeInTheDocument();
    // The replacement is a new image and is itself unsaved. A direct paste
    // switches images without ever releasing the navigation guard.
    expect(onDirtyChange.mock.calls).toEqual(path === "New capture"
      ? [[false], [true], [false], [true], [false], [true]]
      : [[false], [true], [false], [true]]);
    expect(storage.snapshot()).toMatchObject([{ page_title: "original.png", summary: "" }]);
  });

  it("clears the shell guard on undo and protects edits when restoring a saved draft", async () => {
    const onDirtyChange = vi.fn();
    const { storage } = renderCapture({ onDirtyChange });
    fireEvent.change(await screen.findByLabelText("Screenshot file"), {
      target: { files: [pngFile("original.png", 800, 600)] },
    });
    const surface = await screen.findByTestId("capture-surface");
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByRole("button", { name: /Restore: original.png/ });
    mockRect(surface, { left: 0, top: 0, width: 800, height: 600 });
    fireEvent.click(screen.getByRole("button", { name: /^Rectangle/ }));
    fireEvent.pointerDown(surface, { clientX: 80, clientY: 60, button: 0, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 240, clientY: 180, pointerId: 1 });
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    expect(screen.getByTestId("capture-notes-empty")).toBeInTheDocument();
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);
    fireEvent.keyDown(document.body, { key: "y", ctrlKey: true });
    fireEvent.click(screen.getByRole("button", { name: /Restore: original.png/ }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.keyDown(dialog, { key: "z", ctrlKey: true });
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    fireEvent.click(within(dialog).getByRole("button", { name: "Discard changes" }));
    expect(await screen.findByTestId("capture-notes-empty")).toBeInTheDocument();
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);
    expect(storage.snapshot()[0]?.annotations).toEqual([]);
  });

  it("shows a localized error for unsupported files and recovers on the next valid import", async () => {
    renderCapture();
    const input = await screen.findByLabelText("Screenshot file");
    fireEvent.change(input, {
      target: { files: [new File(["plain text"], "notes.txt", { type: "text/plain" })] },
    });
    expect(await screen.findByTestId("capture-import-error")).toHaveTextContent(
      "Choose a PNG, JPEG or WebP image.",
    );
    expect(screen.queryByTestId("capture-editor")).not.toBeInTheDocument();

    fireEvent.change(input, {
      target: { files: [pngFile("later.png", 320, 200)] },
    });
    await screen.findByTestId("capture-editor");
    expect(screen.queryByTestId("capture-import-error")).not.toBeInTheDocument();
  });

  it("localizes the manual import controls into Czech", async () => {
    renderCapture({ locale: "cs" });
    expect(
      await screen.findByRole("heading", { name: "Přidat existující snímek" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Vybrat snímek…" })).toBeInTheDocument();
    expect(screen.getByTestId("capture-import-panel")).toHaveTextContent("Ctrl+V");
  });
});

describe("screenshot import validation and JPEG/WebP normalization", () => {
  it("normalizes a JPEG to PNG through canvas and rejects bad inputs", async () => {
    let imageWidth = 640;
    let imageHeight = 480;
    class FakeImage {
      naturalWidth = 0;
      naturalHeight = 0;
      width = 0;
      height = 0;
      onload: (() => void) | null = null;
      onerror: (() => void) | null = null;
      set src(_value: string) {
        this.naturalWidth = imageWidth;
        this.naturalHeight = imageHeight;
        this.width = imageWidth;
        this.height = imageHeight;
        queueMicrotask(() => this.onload?.());
      }
    }
    vi.stubGlobal("Image", FakeImage);
    const drawImage = vi.fn();
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      drawImage,
    } as unknown as CanvasRenderingContext2D);
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue(PNG_DATA_URL);

    const jpeg = new File([new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10])], "photo.jpg", {
      type: "image/jpeg",
    });
    const snapshot = await importScreenshotFile(jpeg, {
      now: FIXED_NOW,
      filename: "photo.jpg",
    });
    expect(snapshot).toMatchObject({
      mode: "screen",
      source_id: "import",
      source_name: "photo.jpg",
      mime: "image/png",
      width: 640,
      height: 480,
      logical_width: 640,
      logical_height: 480,
      scale_factor: 1,
      size_bytes: 8,
      image_data_url: PNG_DATA_URL,
      captured_at: FIXED_NOW.toISOString(),
    });
    expect(drawImage).toHaveBeenCalledTimes(1);

    imageWidth = 0;
    imageHeight = 0;
    await expect(importScreenshotFile(jpeg, { now: FIXED_NOW })).rejects.toMatchObject({
      name: "ScreenshotImportError",
      code: "invalid_dimensions",
    });

    const textFile = new File([new Uint8Array([1, 2, 3])], "notes.txt", {
      type: "text/plain",
    });
    await expect(importScreenshotFile(textFile, { now: FIXED_NOW })).rejects.toMatchObject({
      code: "unsupported_type",
    });

    const oversized = {
      size: MAX_IMAGE_BYTES + 1,
      name: "huge.png",
      arrayBuffer: async () => new ArrayBuffer(0),
    } as unknown as File;
    await expect(importScreenshotFile(oversized, { now: FIXED_NOW })).rejects.toMatchObject({
      code: "too_large",
    });
  });

  it("rejects corrupt PNG headers without opening an editor", async () => {
    renderCapture();
    const input = await screen.findByLabelText("Screenshot file");
    const corrupt = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])], "corrupt.png", {
      type: "image/png",
    });
    fireEvent.change(input, { target: { files: [corrupt] } });
    expect(await screen.findByTestId("capture-import-error")).toHaveTextContent(
      "The image could not be read.",
    );
    expect(screen.queryByTestId("capture-editor")).not.toBeInTheDocument();
  });
});
