import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { PIN_RADIUS_FRACTION } from "@atrium/annotations";
import {
  CaptureModule,
  annotationColorHex,
  buildOfflineBundle,
  serializeOfflineBundle,
  redactDesktopDraft,
  captureDesignStudyDeepLink,
  type CaptureCreateDesignStudyRequest,
  type CaptureProvider,
  type CaptureRuntimeContext,
  type DesktopCaptureDraft,
} from "../src/modules/capture/index";
import {
  CAPTURE_ID,
  DRAFT_ID,
  DRAFT_ID_2,
  FIXED_NOW,
  PNG_DATA_URL,
  PROJECT_ID,
  ROUND_ID,
  TASK_ID,
  apiError,
  createFakeApi,
  createFakeProvider,
  createFakeStorage,
  defaultReceipt,
  makeDraft,
  makeRuntime,
  mockRect,
} from "./p5_05_fakes";

function renderModule(
  overrides: Partial<React.ComponentProps<typeof CaptureModule>> = {},
) {
  const provider = (overrides.provider as ReturnType<typeof createFakeProvider> | undefined) ?? createFakeProvider();
  const api = (overrides.api as ReturnType<typeof createFakeApi> | undefined) ?? createFakeApi();
  const storage = overrides.storage ?? createFakeStorage();
  const runtime = overrides.runtime ?? makeRuntime();
  const utils = render(
    <CaptureModule
      provider={provider}
      api={api}
      storage={storage}
      runtime={runtime}
      now={() => FIXED_NOW}
      {...overrides}
    />,
  );
  return { ...utils, provider, api, storage, runtime };
}

async function captureScreen(provider = createFakeProvider()) {
  const api = createFakeApi();
  const storage = createFakeStorage();
  const runtime = makeRuntime();
  const utils = renderModule({ provider, api, storage, runtime });
  const sourceButton = await screen.findByRole("button", { name: /Display 1/ });
  await waitFor(() => expect(sourceButton).toHaveAttribute("aria-pressed", "true"));
  await userEvent.setup().click(screen.getByTestId("capture-capture-button"));
  await screen.findByTestId("capture-editor");
  return { ...utils, provider, api, storage, runtime };
}

function selectTool(name: RegExp) {
  const button = screen.getByRole("button", { name });
  fireEvent.click(button);
  return button;
}

describe("Capture local recovery", () => {
  it("recovers annotations and summary only for the original account, profile and project; saves explicitly", async () => {
    const storage = createFakeStorage();
    const api = createFakeApi();
    const props = { accountId: "alice", storage, api, provider: createFakeProvider(), runtime: makeRuntime() };
    const view = renderModule(props);
    const source = await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() => expect(source).toHaveAttribute("aria-pressed", "true"));
    fireEvent.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    selectTool(/^Rectangle/);
    const surface = screen.getByTestId("capture-surface");
    mockRect(surface, { left: 0, top: 0, width: 1280, height: 720 });
    fireEvent.pointerDown(surface, { clientX: 128, clientY: 72, button: 0, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 384, clientY: 288, pointerId: 1 });
    fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "private token=summarysecret" } });
    view.rerender(<CaptureModule {...props} accountId={null} runtime={makeRuntime({ authStatus: "signed_out" })} />);
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    await waitFor(() => expect(storage.snapshot()).toHaveLength(1));
    expect(storage.snapshot()[0]).toMatchObject({ upload_state: "local", summary: "private token=[REDACTED]" });
    expect(storage.snapshot()[0]!.idempotency_key).not.toContain("alice");
    await screen.findByTestId("capture-drafts-empty");
    view.unmount();
    for (const change of [
      { accountId: "bob" },
      { runtime: makeRuntime({ profileId: "other" }) },
      { runtime: makeRuntime({ serverUrl: "https://other.example.test" }) },
      { runtime: makeRuntime({ activeProjectId: TASK_ID, projects: [{ id: TASK_ID, name: "Other", slug: "other" }] }) },
    ]) {
      const other = renderModule({ ...props, ...change });
      await screen.findByTestId("capture-drafts-empty");
      expect(screen.queryByText("Restore edits")).toBeNull();
      other.unmount();
    }
    const onDirtyChange = vi.fn();
    renderModule({ ...props, onDirtyChange });
    fireEvent.click(await screen.findByRole("button", { name: "Restore edits" }));
    expect(screen.getByLabelText("Summary")).toHaveValue("private token=[REDACTED]");
    expect(document.querySelectorAll("[data-note-annotation]")).toHaveLength(1);
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    await waitFor(() => expect(storage.snapshot()).toHaveLength(1));
    expect(storage.snapshot()[0]!.idempotency_key).not.toContain("recovery");
    expect(api.calls.upload).toEqual([]);
  });

  it("keeps the original draft and discards only the automatic copy after reopening", async () => {
    const storage = createFakeStorage([makeDraft({ summary: "original" })]);
    const props = { storage, accountId: "alice", initialDraftId: DRAFT_ID };
    const first = renderModule(props);
    fireEvent.change(await screen.findByLabelText("Summary"), { target: { value: "pending" } });
    await waitFor(() => expect(storage.snapshot()).toHaveLength(2));
    first.unmount();
    const next = renderModule(props);
    fireEvent.click(await screen.findByRole("button", { name: "Discard edits" }));
    await waitFor(() => expect(storage.snapshot()).toHaveLength(1));
    expect(storage.snapshot()[0]!.summary).toBe("original");
    next.unmount();
    renderModule(props);
    expect(await screen.findByLabelText("Summary")).toHaveValue("original");
    expect(screen.queryByText("Restore edits")).toBeNull();
  });

  it("flushes destination changes on page hide and keeps dirty protection after failed storage", async () => {
    const storage = createFakeStorage([makeDraft()]);
    const onDirtyChange = vi.fn();
    const props = { accountId: "alice", storage, initialDraftId: DRAFT_ID, onDirtyChange };
    const view = renderModule(props);
    await screen.findByLabelText("Summary");
    fireEvent.change(document.getElementById("capture-project")!, { target: { value: "" } });
    fireEvent(window, new Event("pagehide"));
    await waitFor(() => expect(storage.snapshot()[1]?.project_id).toBeNull());
    vi.spyOn(storage, "save").mockRejectedValueOnce(new Error("disk full"));
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(screen.getAllByRole("alert").length).toBeGreaterThan(0));
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    view.unmount();
    renderModule(props);
    fireEvent.click(await screen.findByRole("button", { name: "Restore edits" }));
    expect(document.getElementById("capture-project")).toHaveValue("");
    fireEvent.click(screen.getByRole("button", { name: "New capture" }));
    fireEvent.click(await screen.findByRole("button", { name: "Discard changes" }));
    await waitFor(() => expect(storage.snapshot()).toHaveLength(1));
  });

  it("isolates follow-up edits to an uploaded capture until the user saves", async () => {
    const original = makeDraft({ upload_state: "uploaded", receipt: defaultReceipt() });
    const storage = createFakeStorage([original]);
    const props = { accountId: "alice", storage, initialDraftId: DRAFT_ID };
    const first = renderModule(props);
    fireEvent.change(await screen.findByLabelText("Summary"), { target: { value: "private follow-up" } });
    await waitFor(() => expect(storage.snapshot()).toHaveLength(2));
    first.unmount();
    const other = renderModule({ ...props, accountId: "bob" });
    await screen.findByLabelText("Summary");
    expect(document.querySelectorAll("[data-draft-id]")).toHaveLength(1);
    other.unmount();
    renderModule(props);
    fireEvent.click(await screen.findByRole("button", { name: "Restore edits" }));
    expect(screen.getByLabelText("Summary")).toHaveValue("private follow-up");
    expect(storage.snapshot()[0]).toEqual(original);
  });
});

describe("P5-05 Capture window setup, status and provider states", () => {
  it("renders unavailable capture/video fail-closed state, empty drafts, connection/auth status and slot", async () => {
    const provider = createFakeProvider({
      screenshots: false,
      regions: false,
      windows: false,
      videoAvailable: false,
    });
    const runtime = makeRuntime({ connection: "offline", authStatus: "signed_out", profileName: "Work" });
    renderModule({
      provider,
      runtime,
      connectionSlot: <span data-testid="pairing-slot">Pairing owned by P6-05</span>,
    });

    expect(screen.getByRole("heading", { name: "Atrium Capture" })).toBeInTheDocument();
    expect(await screen.findByTestId("capture-unavailable")).toHaveTextContent(
      "Screen capture is unavailable on this build.",
    );
    expect(screen.getByTestId("capture-video-unavailable")).toHaveTextContent(
      "Video recording is unavailable in this build.",
    );
    expect(screen.queryByTestId("capture-capture-button")).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Capture mode" })).not.toBeInTheDocument();
    expect(screen.getByTestId("capture-import-button")).toBeEnabled();
    expect(provider.calls.captureSnapshot).toHaveLength(0);
    expect(screen.getByTestId("capture-offline-banner")).toHaveTextContent(
      "You are offline. Captures stay in local drafts and upload after reconnecting.",
    );
    expect(screen.getByTestId("capture-auth-banner")).toHaveTextContent(
      "Sign in to upload captures. Drafts and offline export still work.",
    );
    expect(screen.getByTestId("capture-drafts-empty")).toHaveTextContent(
      "No local drafts. Import a screenshot to get started.",
    );
    expect(screen.getByTestId("pairing-slot")).toHaveTextContent("Pairing owned by P6-05");
    expect(screen.getByTestId("capture-status-connection")).toHaveTextContent("Offline");
    expect(screen.getByTestId("capture-status-auth")).toHaveTextContent("Sign in required");
    expect(screen.getByTestId("capture-drafts-panel")).toHaveClass("border-subtle");
    expect(screen.queryByTestId("capture-inspector")).toBeNull();
    expect(provider.calls.capabilities).toBe(1);
    expect(provider.calls.listSources).toBe(0);

    fireEvent.click(screen.getByRole("button", { name: "Export offline bundle" }));
    expect(await screen.findByTestId("capture-notice")).toHaveTextContent("No drafts to export.");
  });

  it("shows loading, source error + retry and empty source states", async () => {
    let rejectFirst = true;
    let resolveCaps!: (value: Awaited<ReturnType<CaptureProvider["capabilities"]>>) => void;
    const capsPromise = new Promise<Awaited<ReturnType<CaptureProvider["capabilities"]>>>(
      (resolve) => {
        resolveCaps = resolve;
      },
    );
    const base = createFakeProvider();
    const provider: CaptureProvider = {
      capabilities: async () => capsPromise,
      listSources: async () => {
        if (rejectFirst) {
          rejectFirst = false;
          throw apiError(503, "network_error", { status: 503, retryable: true });
        }
        return [];
      },
      captureSnapshot: base.captureSnapshot,
      captureThumbnail: base.captureThumbnail,
      startVideo: base.startVideo,
      stopVideo: base.stopVideo,
      cancelVideo: base.cancelVideo,
    };
    renderModule({ provider });
    expect(screen.getByText("Loading capture sources…")).toBeInTheDocument();
    await act(async () => {
      resolveCaps({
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
      });
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Capture sources could not be loaded.",
    );
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: /Retry sources/ }));
    expect(await screen.findByTestId("capture-sources-empty")).toHaveTextContent(
      "No capture sources available.",
    );
    await user.click(screen.getByTestId("capture-capture-button"));
    expect(await screen.findByTestId("capture-capture-error")).toHaveTextContent(
      "Select a source first.",
    );
    // Online/authenticated status renders without offline banners.
    expect(screen.queryByTestId("capture-offline-banner")).not.toBeInTheDocument();
    expect(screen.queryByTestId("capture-auth-banner")).not.toBeInTheDocument();
    expect(screen.getByTestId("capture-status-connection")).toHaveTextContent("Online");
    expect(screen.getByTestId("capture-status-auth")).toHaveTextContent("Signed in");
  });

  it("maps capability errors and snapshot errors to localized alerts", async () => {
    const capsErrorProvider = createFakeProvider({
      capabilitiesError: apiError(503, "internal_error", { status: 503 }),
    });
    const view = renderModule({ provider: capsErrorProvider });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The server failed to process the capture. Try again later.",
    );
    view.unmount();

    const snapshotErrorProvider = createFakeProvider({
      snapshotError: apiError(0, "capture_backend_unavailable", { status: null, retryable: false }),
    });
    renderModule({ provider: snapshotErrorProvider });
    const sourceButton = await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() => expect(sourceButton).toHaveAttribute("aria-pressed", "true"));
    fireEvent.click(screen.getByTestId("capture-capture-button"));
    expect(await screen.findByTestId("capture-capture-error")).toHaveTextContent(
      "Screen capture is unavailable on this build.",
    );
    expect(snapshotErrorProvider.calls.captureSnapshot).toHaveLength(1);
  });
});

describe("P5-05 Capture flows: screen, window, region and video seam", () => {
  it("only offers available modes and still captures when the provider supports screens alone", async () => {
    const provider = createFakeProvider({ regions: false, windows: false, videoAvailable: false });
    renderModule({ provider });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    expect(screen.queryByRole("button", { name: "Region" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Window" })).not.toBeInTheDocument();
    expect(screen.getByTestId("capture-import-button")).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Capture screen" }));
    expect(await screen.findByTestId("capture-frozen-image")).toHaveAttribute("src", PNG_DATA_URL);
    expect(provider.calls.captureSnapshot).toEqual([{ mode: "screen", source_id: "screen-1" }]);
  });

  it.each([{ mode: "screen" as const }, { source_id: "other-window" }, { source_id: null }])(
    "rejects a snapshot that does not match the requested window: %j", async snapshot => {
      const { provider, storage } = renderModule({ provider: createFakeProvider({ snapshot }) });
      const user = userEvent.setup();
      await user.click(await screen.findByRole("button", { name: "Window" }));
      await screen.findByRole("button", { name: /Checkout — Browser/, pressed: true });
      await user.click(screen.getByRole("button", { name: "Capture window" }));
      expect(provider.calls.captureSnapshot).toEqual([{ mode: "window", source_id: "window-7" }]);
      expect(screen.queryByTestId("capture-editor")).toBeNull();
      expect(await screen.findByRole("alert")).toHaveTextContent("Select the source again");
      expect(await storage.list()).toEqual([]);
    },
  );

  it("clears the old preview and disables capture while a different provider is loading", async () => {
    const first = createFakeProvider();
    const props = { api: createFakeApi(), runtime: makeRuntime(), storage: createFakeStorage() };
    const view = renderModule({ ...props, provider: first });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    await user.click(screen.getByRole("button", { name: "Region" }));
    expect(await screen.findByTestId("capture-region-preview")).toHaveAttribute("src", PNG_DATA_URL);
    const next = createFakeProvider({
      regions: false, windows: false, sources: [
        { id: "screen-1", kind: "screen", title: "Work display", primary: true,
          scale_factor: 1, bounds: { x: 0, y: 0, width: 1200, height: 900 } },
      ], thumbnailError: apiError(0, "capture_failed"),
    });
    let resume!: () => void;
    const ready = new Promise<void>(resolve => { resume = resolve; });
    const capabilities = next.capabilities;
    next.capabilities = async () => { await ready; return capabilities(); };
    view.rerender(<CaptureModule {...props} provider={next} />);
    expect(screen.getByTestId("capture-capture-button")).toBeDisabled();
    expect(screen.queryByTestId("capture-region-preview")).toBeNull();
    await act(async () => resume());
    const source = await screen.findByRole("button", { name: /Work display/, pressed: true });
    expect(within(source).queryByRole("img")).toBeNull();
    expect(screen.queryByRole("button", { name: "Region" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Capture screen" }));
    expect(await screen.findByTestId("capture-frozen-image")).toHaveAttribute("src", PNG_DATA_URL);
    expect(next.calls.captureSnapshot).toEqual([{ mode: "screen", source_id: "screen-1" }]);
    expect(first.calls.captureSnapshot).toEqual([]);
  });

  it("ignores an old provider's screenshot after the source list changes", async () => {
    const first = createFakeProvider();
    const props = { api: createFakeApi(), runtime: makeRuntime(), storage: createFakeStorage() };
    const view = renderModule({ ...props, provider: first });
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    let release!: () => void;
    const pending = new Promise<void>(resolve => { release = resolve; });
    const capture = first.captureSnapshot;
    first.captureSnapshot = async request => { await pending; return capture(request); };
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Capture screen" }));
    const next = createFakeProvider();
    view.rerender(<CaptureModule {...props} provider={next} />);
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    await act(async () => release());
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    expect(await props.storage.list()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Capture screen" }));
    expect(await screen.findByTestId("capture-frozen-image")).toHaveAttribute("src", PNG_DATA_URL);
    expect(next.calls.captureSnapshot).toHaveLength(1);
  });

  it("captures a screen and window with the injectable provider", async () => {
    const provider = createFakeProvider();
    const { api } = renderModule({ provider });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    expect(screen.getByRole("button", { name: "Screen" })).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    expect(provider.calls.captureSnapshot[0]).toEqual({ mode: "screen", source_id: "screen-1" });
    const frozen = screen.getByTestId("capture-frozen-image");
    expect(frozen).toHaveAttribute("src", PNG_DATA_URL);
    expect(frozen).toHaveClass("pointer-events-none");
    expect(screen.getByTestId("capture-editor")).toHaveTextContent("Annotate capture");
    expect(screen.getByTestId("capture-editor")).toHaveClass("bg-canvas");

    // New capture -> window mode -> select window source -> capture.
    await user.click(screen.getByRole("button", { name: "New capture" }));
    await user.click(await screen.findByRole("button", { name: "Discard changes" }));
    await screen.findByTestId("capture-setup");
    await user.click(screen.getByRole("button", { name: "Window" }));
    const windowSource = await screen.findByRole("button", { name: /Checkout — Browser/ });
    expect(windowSource).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "Capture window" }));
    await screen.findByTestId("capture-editor");
    expect(provider.calls.captureSnapshot[1]).toEqual({ mode: "window", source_id: "window-7" });
    expect(frozen).toBeDefined();
    expect(api.calls.upload).toHaveLength(0);
  });

  it("supports region selection with normalized pointer geometry and validation", async () => {
    const provider = createFakeProvider();
    renderModule({ provider });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await user.click(screen.getByRole("button", { name: "Region" }));
    const picker = await screen.findByTestId("capture-region-picker");
    expect(screen.getByTestId("capture-region-preview")).toHaveAttribute("src", PNG_DATA_URL);

    // Capture without a region -> inline validation error, no provider call.
    await user.click(screen.getByRole("button", { name: "Capture region" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Drag a non-empty region first.");
    expect(provider.calls.captureSnapshot).toHaveLength(0);

    mockRect(picker, { left: 100, top: 50, width: 400, height: 200 });
    fireEvent.pointerDown(picker, { clientX: 200, clientY: 100, button: 0, pointerId: 1 });
    fireEvent.pointerMove(picker, { clientX: 400, clientY: 200, pointerId: 1 });
    fireEvent.pointerUp(picker, { clientX: 400, clientY: 200, pointerId: 1 });
    expect(await screen.findByTestId("capture-region-summary")).toHaveTextContent(
      "Region 50% × 50%",
    );
    const selection = screen.getByTestId("capture-region-selection");
    expect(selection).toHaveAttribute("data-region", "0.2500,0.2500,0.5000,0.5000");
    expect(selection).toHaveStyle({ left: "25%", top: "25%", width: "50%", height: "50%" });
    expect(selection).toHaveClass("border-brand");

    // Clear resets; re-select with a drag; capture forwards normalized region.
    fireEvent.pointerDown(picker, { clientX: 200, clientY: 100, button: 0, pointerId: 2 });
    fireEvent.pointerUp(picker, { clientX: 400, clientY: 200, pointerId: 2 });
    await user.click(screen.getByRole("button", { name: "Capture region" }));
    await screen.findByTestId("capture-editor");
    expect(provider.calls.captureSnapshot[0]).toEqual({
      mode: "region",
      source_id: "screen-1",
      region: { x: 0.25, y: 0.25, width: 0.5, height: 0.5 },
    });
  });

  it("requires explicit video consent, enforces caps display and supports stop/cancel seam", async () => {
    const provider = createFakeProvider();
    renderModule({ provider });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    expect(screen.getByText(/Up to 02:00, 1920×1080 at 30 fps, 500 MiB\./)).toBeInTheDocument();
    const start = screen.getByTestId("capture-video-start");
    expect(start).toBeDisabled();
    await user.click(start);
    expect(provider.calls.startVideo).toHaveLength(0);

    await user.click(screen.getByRole("checkbox", { name: "I confirm I want to record the selected source." }));
    expect(start).toBeEnabled();
    await user.click(start);
    await waitFor(() => expect(provider.calls.startVideo).toHaveLength(1));
    expect(provider.calls.startVideo[0]).toEqual({
      source_id: "screen-1",
      consent: true,
      max_duration_ms: 120000,
    });
    const indicator = await screen.findByTestId("capture-recording-indicator");
    expect(indicator).toHaveClass("bg-danger");
    expect(indicator).toHaveAttribute("aria-label", "Recording indicator");
    expect(screen.getByTestId("capture-recording-status")).toHaveTextContent("Recording… 00:00");

    await user.click(screen.getByRole("button", { name: "Cancel recording" }));
    await waitFor(() => expect(provider.calls.cancelVideo).toBe(1));
    expect(screen.queryByTestId("capture-recording-status")).not.toBeInTheDocument();

    expect(screen.getByTestId("capture-video-start")).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: "I confirm I want to record the selected source." }));
    await user.click(screen.getByTestId("capture-video-start"));
    await waitFor(() => expect(provider.calls.startVideo).toHaveLength(2));
    await user.click(screen.getByRole("button", { name: "Stop recording" }));
    await screen.findByTestId("capture-editor");
    expect(provider.calls.stopVideo).toBe(1);
    expect(screen.getByTestId("capture-notice")).toHaveTextContent("Recording finished.");
    expect(screen.getByTestId("capture-editor")).toHaveTextContent("video/webm");
  });

  it("discards a drag in progress when changing the region source", async () => {
    const provider = createFakeProvider({ sources: ["first", "second"].map((id, i) => ({
      id, title: `Display ${i + 1}`, kind: "screen" as const, primary: i === 0,
      scale_factor: 1, bounds: { x: 0, y: 0, width: 800, height: 600 },
    })) });
    renderModule({ provider });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    await user.click(screen.getByRole("button", { name: "Region" }));
    const picker = await screen.findByTestId("capture-region-picker");
    mockRect(picker, { left: 0, top: 0, width: 400, height: 300 });
    fireEvent.pointerDown(picker, { clientX: 50, clientY: 40, button: 0, pointerId: 1 });
    fireEvent.pointerMove(picker, { clientX: 150, clientY: 140, pointerId: 1 });
    expect(screen.getByTestId("capture-region-selection")).toBeVisible();
    await user.click(screen.getByRole("button", { name: /Display 2/ }));
    fireEvent.pointerUp(picker, { clientX: 150, clientY: 140, pointerId: 1 });
    expect(screen.queryByTestId("capture-region-selection")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Capture region" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Drag a non-empty region first.");
    expect(provider.calls.captureSnapshot).toEqual([]);
  });

  it("never captures a previous region after a cancelled or empty replacement", async () => {
    const { provider } = renderModule();
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    await user.click(screen.getByRole("button", { name: "Region" }));
    const picker = await screen.findByTestId("capture-region-picker");
    mockRect(picker, { left: 0, top: 0, width: 400, height: 300 });
    const start = { clientX: 50, clientY: 40, button: 0, pointerId: 1 };
    for (const end of [fireEvent.pointerCancel, fireEvent.pointerUp]) {
      fireEvent.pointerDown(picker, start);
      fireEvent.pointerUp(picker, { clientX: 150, clientY: 140, pointerId: 1 });
      expect(screen.getByTestId("capture-region-selection")).toBeVisible();
      fireEvent.pointerDown(picker, start);
      end(picker, start);
      expect(screen.queryByTestId("capture-region-selection")).toBeNull();
      await user.click(screen.getByRole("button", { name: "Capture region" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("Drag a non-empty region first.");
      expect(provider.calls.captureSnapshot).toEqual([]);
    }
  });

  it("binds video consent to the selected source and never records a whole display from region mode", async () => {
    const { provider } = renderModule();
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    const consent = () => screen.getByRole("checkbox", { name: /record the selected source/ });
    await user.click(consent());
    await user.click(screen.getByRole("button", { name: "Window" }));
    await screen.findByRole("button", { name: /Checkout — Browser/ });
    expect(consent()).not.toBeChecked();
    expect(screen.getByTestId("capture-video-start")).toBeDisabled();
    await user.click(consent());
    await user.click(screen.getByRole("button", { name: "Region" }));
    await screen.findByTestId("capture-region-picker");
    expect(screen.queryByTestId("capture-video-start")).toBeNull();
    expect(provider.calls.startVideo).toEqual([]);
  });

  it("keeps the original source and recording controls until stop, then saves that source", async () => {
    const storage = createFakeStorage([makeDraft()]);
    const { provider } = renderModule({ storage });
    const user = userEvent.setup();
    await within(screen.getByTestId("capture-setup")).findByRole("button", { name: /Display 1/ });
    expect(await screen.findByRole("button", { name: /Restore:/ })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Window" }));
    await screen.findByRole("button", { name: /Checkout — Browser/ });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    const status = await screen.findByTestId("capture-recording-status");
    expect(status).toHaveTextContent("Checkout — Browser");
    for (const name of [/Delete draft:/, "Export offline bundle", "Import offline bundle"]) {
      expect(screen.getByRole("button", { name })).toBeDisabled();
    }
    for (const button of [
      screen.queryByRole("button", { name: "Screen" }),
      screen.queryByRole("button", { name: /Restore:/ }),
      screen.queryByTestId("capture-import-button"),
      screen.queryByTestId("capture-capture-button"),
    ]) {
      if (button) expect(button).toBeDisabled();
    }
    expect(screen.getByTestId("capture-module")).toHaveAttribute("data-update-pending", "true");
    await user.click(screen.getByRole("button", { name: "Stop recording" }));
    expect(await screen.findByTestId("capture-editor")).toHaveTextContent("video/webm");
    expect(screen.getByRole("button", { name: "Import offline bundle" })).toBeEnabled();
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot().find(draft => draft.kind === "video")).toMatchObject({
      capture_mode: "window", capture_source_id: "window-7", capture_source_name: "Checkout — Browser",
      project_id: PROJECT_ID, upload_state: "local",
    });
    expect(provider.calls.captureSnapshot).toEqual([]);
    expect(provider.calls.stopVideo).toBe(1);
    expect(provider.calls.cancelVideo).toBe(0);
  });

  it("does not cancel another window's recording when start is rejected", async () => {
    const provider = createFakeProvider({ videoError: apiError(0, "video_already_recording", { status: null }) });
    const { unmount } = renderModule({ provider });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    expect(await screen.findByTestId("capture-video-error")).toHaveTextContent(
      "A recording is already in progress. Stop it in the window where you started it.",
    );
    expect(screen.getByTestId("capture-import-button")).toBeEnabled();
    unmount();
    expect(provider.calls.cancelVideo).toBe(0);
    expect(provider.calls.stopVideo).toBe(0);
  });

  it.each(["active", "starting"] as const)("cancels the owned %s recording when Capture is unmounted", async phase => {
    let release!: () => void;
    const started = new Promise<void>(resolve => { release = resolve; });
    const provider = createFakeProvider();
    const start = provider.startVideo;
    provider.startVideo = async request => { const id = await start(request); await started; return id; };
    const { unmount } = renderModule({ provider });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    expect(provider.calls.startVideo).toHaveLength(1);
    if (phase === "active") {
      await act(async () => release());
      await screen.findByTestId("capture-recording-indicator");
    }
    unmount();
    if (phase === "starting") {
      expect(provider.calls.cancelVideo).toBe(0);
      await act(async () => release());
    }
    await waitFor(() => expect(provider.calls.cancelVideo).toBe(1));
    expect(provider.calls.stopVideo).toBe(0);
  });

  it("never turns an unconfirmed cancel into a saved clip when an earlier poll resolves", async () => {
    const { provider, storage } = renderModule();
    const user = userEvent.setup();
    let respond!: (ended: boolean) => void;
    const videoFinished = vi.fn(() => new Promise<boolean>(resolve => { respond = resolve; }));
    Object.assign(provider, { videoFinished });
    vi.spyOn(provider, "cancelVideo").mockRejectedValueOnce(new Error("lost reply"));
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    await waitFor(() => expect(videoFinished).toHaveBeenCalledTimes(1), { timeout: 3000 });
    await user.click(screen.getByRole("button", { name: "Cancel recording" }));
    await screen.findByTestId("capture-video-error");
    await act(async () => respond(true));
    expect(provider.calls.stopVideo).toBe(0);
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Cancel recording" }));
    expect(screen.queryByTestId("capture-recording-indicator")).toBeNull();
    expect(await storage.list()).toEqual([]);
  });

  it("releases an abandoned session on pagehide and requires new consent on return", async () => {
    const { provider, storage } = renderModule();
    const cancel = vi.spyOn(provider, "cancelVideo");
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    await screen.findByTestId("capture-recording-indicator");
    fireEvent(window, new PageTransitionEvent("pagehide", { persisted: true }));
    fireEvent(window, new PageTransitionEvent("pageshow", { persisted: true }));
    expect(cancel).toHaveBeenCalledWith(expect.any(String), { abandon: true });
    expect(screen.queryByTestId("capture-recording-indicator")).toBeNull();
    expect(screen.getByTestId("capture-video-start")).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: /record the selected source/ })).not.toBeChecked();
    expect(provider.calls.stopVideo).toBe(0);
    expect(await storage.list()).toEqual([]);
  });

  it("does not hide recording controls after an unconfirmed cancel or stop", async () => {
    const { provider } = renderModule();
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    vi.spyOn(provider, "cancelVideo").mockRejectedValueOnce(new Error("lost reply"));
    vi.spyOn(provider, "stopVideo").mockRejectedValueOnce(new Error("lost reply"));
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    for (const label of ["Cancel recording", "Stop recording"]) {
      await user.click(screen.getByRole("button", { name: label }));
      expect(await screen.findByTestId("capture-video-error")).toBeVisible();
      expect(screen.getByTestId("capture-recording-indicator")).toBeVisible();
    }
    await user.click(screen.getByRole("button", { name: "Cancel recording" }));
    expect(screen.queryByTestId("capture-recording-status")).toBeNull();
    expect(screen.queryByTestId("capture-video-error")).toBeNull();
    expect(screen.getByTestId("capture-import-button")).toBeEnabled();
  });

  it("releases controls only for a confirmed stop when video validation fails", async () => {
    const { provider, storage } = renderModule();
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    const error = { code: "invalid_capture", message: "Invalid video" };
    vi.spyOn(provider, "stopVideo").mockRejectedValueOnce(error)
      .mockRejectedValueOnce({ ...error, recording_ended: true });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    await user.click(await screen.findByRole("button", { name: "Stop recording" }));
    expect(screen.getByTestId("capture-video-error")).toHaveTextContent("Could not confirm");
    await user.click(screen.getByRole("button", { name: "Stop recording" }));
    expect(screen.queryByTestId("capture-recording-indicator")).toBeNull();
    expect(screen.getByTestId("capture-video-error")).toHaveTextContent("Recording stopped");
    expect(screen.getByTestId("capture-import-button")).toBeEnabled();
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    expect(await storage.list()).toEqual([]);
  });

  it("releases the owned recorder when a pending stop fails after unmount", async () => {
    const { provider, unmount } = renderModule();
    const user = userEvent.setup();
    let fail!: (reason: unknown) => void;
    vi.spyOn(provider, "stopVideo").mockImplementation(() => new Promise((_, reject) => { fail = reject; }));
    await screen.findByRole("button", { name: /Display 1/, pressed: true });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    await user.click(await screen.findByRole("button", { name: "Stop recording" }));
    unmount();
    expect(provider.calls.cancelVideo).toBe(0);
    await act(async () => fail(new Error("lost reply")));
    expect(provider.calls.cancelVideo).toBe(1);
  });
});

describe("P5-05 annotation editor UI, geometry, notes, keyboard and CS localization", () => {
  it("draws normalized shapes with pointer events and renders schema geometry/SVG tokens", async () => {
    await captureScreen();
    const surface = screen.getByTestId("capture-surface");
    mockRect(surface, { left: 0, top: 0, width: 1280, height: 720 });

    const rectButton = selectTool(/^Rectangle/);
    expect(rectButton).toHaveAttribute("aria-pressed", "true");
    expect(rectButton).toHaveClass("border-brand", "bg-selected");
    fireEvent.pointerDown(surface, { clientX: 128, clientY: 72, button: 0, pointerId: 1 });
    fireEvent.pointerMove(surface, { clientX: 384, clientY: 288, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 384, clientY: 288, pointerId: 1 });

    const annotation = surface.querySelector('[data-annotation-type="rectangle"]');
    expect(annotation).not.toBeNull();
    expect(annotation).toHaveAttribute("data-selected", "true");
    expect(Number(annotation?.getAttribute("x"))).toBeCloseTo(128);
    expect(Number(annotation?.getAttribute("y"))).toBeCloseTo(72);
    expect(Number(annotation?.getAttribute("width"))).toBeCloseTo(256);
    expect(Number(annotation?.getAttribute("height"))).toBeCloseTo(216);
    expect(annotation).toHaveAttribute("stroke", annotationColorHex("red"));
    expect(annotation).toHaveClass("pointer-events-none");
    expect(screen.getByTestId("capture-selection-box")).toHaveAttribute("stroke", "var(--atrium-focus-ring)");
    expect(screen.getByTestId("capture-selection-label")).toHaveTextContent("Selected: Rectangle");

    // Keyboard shortcuts switch tools: E ellipse, A arrow, F freehand, P pin.
    expect(screen.getByRole("button", { name: /^Ellipse/ }).closest('[role="toolbar"]'))
      .toHaveClass("overflow-y-auto", "min-h-0");
    fireEvent.keyDown(window, { key: "e" });
    expect(screen.getByRole("button", { name: /^Ellipse/ })).toHaveAttribute("aria-pressed", "true");
    fireEvent.pointerDown(surface, { clientX: 640, clientY: 360, button: 0, pointerId: 2 });
    fireEvent.pointerUp(surface, { clientX: 768, clientY: 432, pointerId: 2 });
    const ellipse = surface.querySelector('[data-annotation-type="ellipse"]');
    expect(ellipse).not.toBeNull();
    expect(Number(ellipse?.getAttribute("cx"))).toBeCloseTo(704);
    expect(Number(ellipse?.getAttribute("cy"))).toBeCloseTo(396);
    expect(Number(ellipse?.getAttribute("rx"))).toBeCloseTo(64);
    expect(Number(ellipse?.getAttribute("ry"))).toBeCloseTo(36);

    fireEvent.keyDown(window, { key: "a" });
    fireEvent.pointerDown(surface, { clientX: 64, clientY: 72, button: 0, pointerId: 3 });
    fireEvent.pointerUp(surface, { clientX: 192, clientY: 144, pointerId: 3 });
    const arrowGroup = surface.querySelector('[data-annotation-type="arrow"]');
    expect(arrowGroup).not.toBeNull();
    expect(arrowGroup?.querySelector("line")).not.toBeNull();
    expect(arrowGroup?.querySelector("polygon")).not.toBeNull();

    fireEvent.keyDown(window, { key: "f" });
    fireEvent.pointerDown(surface, { clientX: 100, clientY: 100, button: 0, pointerId: 4 });
    fireEvent.pointerMove(surface, { clientX: 160, clientY: 140, pointerId: 4 });
    fireEvent.pointerMove(surface, { clientX: 220, clientY: 180, pointerId: 4 });
    fireEvent.pointerUp(surface, { clientX: 220, clientY: 180, pointerId: 4 });
    const freehand = surface.querySelector('[data-annotation-type="freehand"]');
    expect(freehand).not.toBeNull();
    expect(freehand?.getAttribute("points")?.split(" ").length).toBeGreaterThanOrEqual(2);

    fireEvent.keyDown(window, { key: "p" });
    fireEvent.pointerDown(surface, { clientX: 640, clientY: 360, button: 0, pointerId: 5 });
    const pinGroup = surface.querySelector('[data-annotation-type="pin"]');
    expect(pinGroup).not.toBeNull();
    const circle = pinGroup?.querySelector("circle");
    expect(Number(circle?.getAttribute("cx"))).toBeCloseTo(640);
    expect(Number(circle?.getAttribute("cy"))).toBeCloseTo(360);
    expect(Number(circle?.getAttribute("r"))).toBeCloseTo(PIN_RADIUS_FRACTION * 720);
    expect(pinGroup?.querySelector("text")).toHaveTextContent("1");
    expect(pinGroup?.querySelector("text")).toHaveAttribute("fill", "var(--atrium-on-brand)");
    expect(screen.getByTestId("capture-inspector")).toHaveTextContent("Pin 1");

    // Palette color switches style for new shapes (token classes, no raw hex).
    const blueButton = screen.getByRole("button", { name: "Blue" });
    expect(blueButton).toHaveClass("bg-annotation-blue");
    fireEvent.click(blueButton);
    fireEvent.pointerDown(surface, { clientX: 32, clientY: 36, button: 0, pointerId: 6 });
    const pins = surface.querySelectorAll('[data-annotation-type="pin"]');
    expect(pins).toHaveLength(2);
    const secondPinCircle = pins[1]?.querySelector("circle");
    expect(secondPinCircle).toHaveAttribute("fill", annotationColorHex("blue"));
    expect(pins[1]?.querySelector("text")).toHaveTextContent("2");
    expect(screen.getByTestId("capture-keyboard-hint")).toHaveTextContent("Shortcuts:");
  });

  it("supports notes plain text, selection/delete, undo/redo, zoom/pan and keyboard shortcuts", async () => {
    const user = userEvent.setup();
    await captureScreen();
    const surface = screen.getByTestId("capture-surface");
    mockRect(surface, { left: 0, top: 0, width: 1000, height: 500 });
    expect(screen.getByTestId("capture-notes-empty")).toHaveTextContent(
      "Annotations appear here with plain-text notes.",
    );

    selectTool(/^Rectangle/);
    expect(screen.getByTestId("capture-active-tool")).toHaveTextContent("Rectangle");
    expect(screen.getByTestId("capture-active-tool")).toHaveClass("text-xs");
    fireEvent.pointerDown(surface, { clientX: 100, clientY: 100, button: 0, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 300, clientY: 200, pointerId: 1 });
    const note = screen.getByLabelText("Note for Rectangle");
    expect(note).toHaveAttribute("maxlength", "4000");
    const payload = "Fix <img src=x onerror=alert(1)> & report";
    fireEvent.change(note, { target: { value: payload } });
    expect(note).toHaveValue(payload);
    expect(screen.getByTestId("capture-inspector").querySelector("img")).toBeNull();
    expect(document.querySelector("script")).toBeNull();

    // Add a pin via toolbar, delete via keyboard after selecting its note row.
    fireEvent.click(screen.getByRole("button", { name: /^Pin/ }));
    fireEvent.pointerDown(surface, { clientX: 500, clientY: 250, button: 0, pointerId: 2 });
    expect(screen.getByTestId("capture-selection-label")).toHaveTextContent("Selected: Pin 1");
    fireEvent.keyDown(window, { key: "Delete" });
    expect(screen.queryByText("Pin 1")).not.toBeInTheDocument();
    expect(surface.querySelectorAll('[data-annotation-type="pin"]')).toHaveLength(0);
    expect(screen.getByLabelText("Note for Rectangle")).toBeInTheDocument();

    // Undo restores the pin, redo removes it; buttons reflect disabled state.
    const undoButton = screen.getByRole("button", { name: "Undo" });
    const redoButton = screen.getByRole("button", { name: "Redo" });
    expect(redoButton).toBeDisabled();
    await user.click(undoButton);
    expect(surface.querySelectorAll('[data-annotation-type="pin"]')).toHaveLength(1);
    expect(redoButton).toBeEnabled();
    fireEvent.keyDown(window, { key: "y", ctrlKey: true });
    expect(surface.querySelectorAll('[data-annotation-type="pin"]')).toHaveLength(0);
    fireEvent.keyDown(window, { key: "z", ctrlKey: true });
    expect(surface.querySelectorAll('[data-annotation-type="pin"]')).toHaveLength(1);

    // Zoom controls update transform/geometry label; fit resets; pan works at zoom > 1.
    const zoomLabel = screen.getByTestId("capture-zoom-label");
    expect(zoomLabel).toHaveTextContent("Zoom 100%");
    await user.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(zoomLabel).toHaveTextContent("Zoom 125%");
    const transform = screen.getByTestId("capture-canvas-transform");
    expect(transform).toHaveAttribute("data-zoom", "1.25");
    expect(transform.style.transform).toContain("scale(1.25)");
    fireEvent.keyDown(window, { key: "-" });
    expect(zoomLabel).toHaveTextContent("Zoom 100%");
    fireEvent.keyDown(window, { key: "+" });
    expect(zoomLabel).toHaveTextContent("Zoom 125%");
    fireEvent.click(screen.getByRole("button", { name: /^Select/ }));
    fireEvent.pointerDown(surface, { clientX: 400, clientY: 300, button: 0, pointerId: 9 });
    fireEvent.pointerMove(surface, { clientX: 440, clientY: 330, pointerId: 9 });
    fireEvent.pointerUp(surface, { clientX: 440, clientY: 330, pointerId: 9 });
    expect(transform).toHaveAttribute("data-pan-x", "40");
    expect(transform).toHaveAttribute("data-pan-y", "30");
    fireEvent.keyDown(window, { key: "0" });
    expect(zoomLabel).toHaveTextContent("Zoom 100%");
    expect(transform).toHaveAttribute("data-pan-x", "0");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.getByTestId("capture-selection-label")).toHaveTextContent("Nothing selected");

    // Summary is plain text and persists on save.
    const summary = screen.getByLabelText("Summary");
    fireEvent.change(summary, { target: { value: "Checkout button overlaps footer" } });
    expect(summary).toHaveValue("Checkout button overlaps footer");
  });

  it("renders Czech catalog strings and keeps focus-visible classes on controls", async () => {
    renderModule({ locale: "cs" });
    expect(await screen.findByRole("heading", { name: "Nový snímek" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Obrazovka" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Zachytit obrazovku" })).toHaveClass(
      "focus-visible:ring-focus-ring",
    );
    expect(screen.getByText("Koncepty a fronta")).toBeInTheDocument();
    expect(screen.getByTestId("capture-drafts-empty")).toHaveTextContent(
      "Žádné lokální koncepty.",
    );
    expect(screen.getByTestId("capture-status-connection")).toHaveTextContent("Online");
    expect(screen.getByTestId("capture-status-auth")).toHaveTextContent("Přihlášeno");
    const sourceButton = await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() => expect(sourceButton).toHaveAttribute("aria-pressed", "true"));
    fireEvent.click(screen.getByRole("button", { name: "Zachytit obrazovku" }));
    await screen.findByTestId("capture-editor");
    expect(screen.getByText("Okomentovat snímek")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Obdélník/ })).toBeInTheDocument();
    expect(screen.getByLabelText("Shrnutí")).toBeInTheDocument();
    expect(screen.getByTestId("capture-keyboard-hint")).toHaveTextContent("Zkratky:");
  });
});

describe("P5-05 drafts, upload queue and one-step create actions", () => {
  it("restores the latest saved version after another window changes the draft", async () => {
    const storage = createFakeStorage([makeDraft({ summary: "First" })]);
    const { api } = renderModule({ storage });
    const restore = await screen.findByRole("button", { name: /Restore:/ });
    const newer = makeDraft({ summary: "Second" });
    storage.seed([newer]);
    await userEvent.setup().click(restore);
    await waitFor(() => expect(screen.getByLabelText("Summary")).toHaveValue("Second"));
    expect(storage.snapshot()).toEqual([newer]);
    expect(api.calls.upload).toEqual([]);
  });

  it("keeps the editor when restoring another window's deleted draft", async () => {
    const original = makeDraft({ summary: "Keep me" });
    const storage = createFakeStorage([original, makeDraft({ draft_id: DRAFT_ID_2, page_title: "Removed" })]);
    const { api } = renderModule({ storage, initialDraftId: DRAFT_ID });
    const summary = await screen.findByLabelText("Summary");
    fireEvent.change(summary, { target: { value: "Latest edit" } });
    const remove = (await storage.load(DRAFT_ID_2))!;
    await storage.delete(DRAFT_ID_2, remove.revision);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Restore: Removed" }));
    await user.click(await screen.findByRole("button", { name: "Discard changes" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Restore: Removed" })).toBeNull());
    expect(screen.getByLabelText("Summary")).toHaveValue("Latest edit");
    expect(screen.getByRole("alert")).toHaveTextContent("This draft was deleted in another window.");
    expect(storage.snapshot()).toEqual([original]);
    expect(api.calls.upload).toEqual([]);
  });

  it("does not submit to the earlier destination if the project changes during reservation", async () => {
    const storage = createFakeStorage([makeDraft({ summary: "Original version" })]);
    const { api } = renderModule({ storage, initialDraftId: DRAFT_ID });
    const user = userEvent.setup();
    await screen.findByLabelText("Summary");
    let finish!: () => void;
    const ready = new Promise<void>(resolve => { finish = resolve; });
    const save = storage.save.bind(storage);
    const writes = vi.spyOn(storage, "save").mockImplementationOnce(save)
      .mockImplementationOnce(async (...args) => {
        await ready;
        return save(...args);
      });
    await user.click(screen.getByTestId("capture-create-task"));
    await waitFor(() => expect(writes).toHaveBeenCalledTimes(2));
    await user.selectOptions(document.getElementById("capture-project")!, "");
    await act(async () => finish());
    expect(api.calls.upload).toEqual([]);
    expect(api.calls.createTask).toEqual([]);
    expect(storage.snapshot()[0]?.upload_state).toBe("local");
    expect(document.getElementById("capture-project")).toHaveValue("");
    await user.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(storage.snapshot()[0]).toMatchObject({ project_id: null, upload_state: "local" }));
    expect(api.calls.upload).toEqual([]);
  });

  it.each(["text", "project"])("withdraws a send when %s changes before the queued render", async field => {
    const storage = createFakeStorage([makeDraft({ summary: "Original version" })]);
    const { api } = renderModule({ storage, initialDraftId: DRAFT_ID });
    const summary = await screen.findByLabelText("Summary");
    const project = document.getElementById("capture-project")!;
    const save = storage.save.bind(storage);
    let rendered: string | null = null;
    let edited!: () => void;
    const changed = new Promise<void>(resolve => { edited = resolve; });
    vi.spyOn(storage, "save").mockImplementation(async (draft, revision) => {
      if (draft.upload_state === "uploading") {
        rendered = screen.getByTestId("capture-status-badge").textContent;
        if (field === "text") fireEvent.change(summary, { target: { value: "Just edited" } });
        else fireEvent.change(project, { target: { value: "" } });
        edited();
      }
      return save(draft, revision);
    });
    await act(async () => {
      fireEvent.click(screen.getByTestId("capture-create-task"));
      await changed;
    });
    expect(rendered).toBe("Local draft");
    expect(api.calls.upload).toEqual([]);
    expect(api.calls.createTask).toEqual([]);
    expect(storage.snapshot()[0]?.upload_state).toBe("local");
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()[0]).toMatchObject(field === "text"
      ? { summary: "Just edited" } : { project_id: null });
  });

  it("keeps edits made after confirming a slow delete as a new unsaved capture", async () => {
    const original = makeDraft({ summary: "First" });
    const storage = createFakeStorage([original]);
    const onDirtyChange = vi.fn();
    const { api } = renderModule({ storage, initialDraftId: DRAFT_ID, onDirtyChange });
    const user = userEvent.setup();
    const summary = await screen.findByLabelText("Summary");
    let release!: () => void;
    const delay = new Promise<void>(resolve => { release = resolve; });
    const remove = storage.delete.bind(storage);
    const deleting = vi.spyOn(storage, "delete").mockImplementationOnce(async (...args) => {
      await delay;
      return remove(...args);
    });
    await user.click(screen.getByRole("button", { name: /Delete draft:/ }));
    await user.click(await screen.findByRole("button", { name: "Delete draft" }));
    expect(deleting).toHaveBeenCalledTimes(1);
    fireEvent.change(summary, { target: { value: "Newer notes" } });
    await act(async () => release());
    expect(storage.snapshot()).toEqual([]);
    expect(screen.getByLabelText("Summary")).toHaveValue("Newer notes");
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()).toMatchObject([{ summary: "Newer notes", upload_state: "local", receipt: null }]);
    expect(storage.snapshot()[0]?.draft_id).not.toBe(original.draft_id);
    expect(storage.snapshot()[0]?.idempotency_key).not.toBe(original.idempotency_key);
    expect(api.calls.upload).toEqual([]);
  });

  it("warns about partial imports and keeps the remaining local copy accessible", async () => {
    const storage = createFakeStorage();
    const { api } = renderModule({ storage });
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Import offline bundle" }));
    const bundle = serializeOfflineBundle(buildOfflineBundle([
      makeDraft({ summary: "First" }), makeDraft({ draft_id: DRAFT_ID_2, summary: "Second" }),
    ]));
    fireEvent.change(await screen.findByLabelText("Bundle JSON"), { target: { value: bundle } });
    const save = storage.save.bind(storage);
    vi.spyOn(storage, "save").mockImplementationOnce(save).mockRejectedValueOnce(new Error("disk full"));
    vi.spyOn(storage, "delete").mockRejectedValueOnce(new Error("locked"));
    await user.click(screen.getByRole("button", { name: "Import bundle" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByRole("alert")).toHaveTextContent(/some copies may remain/i);
    expect(dialog.getByLabelText("Bundle JSON")).toHaveValue(bundle);
    expect(storage.snapshot()).toMatchObject([{ summary: "First", upload_state: "local", receipt: null }]);
    await user.click(dialog.getByRole("button", { name: "Close" }));
    await user.click(screen.getByRole("button", { name: /Restore:/ }));
    expect(await screen.findByLabelText("Summary")).toHaveValue("First");
    expect(api.calls.upload).toEqual([]);
  });

  it("preserves both windows' edits when saving a stale draft as a copy", async () => {
    const storage = createFakeStorage([makeDraft({ summary: "First" })]);
    const { api } = renderModule({ storage, accountId: "alice", initialDraftId: DRAFT_ID });
    const user = userEvent.setup();
    const summary = await screen.findByLabelText("Summary");
    const remote = makeDraft({ summary: "Saved in other window" });
    storage.seed([remote]);
    fireEvent.change(summary, { target: { value: "In this editor" } });
    await user.click(screen.getByTestId("capture-save-draft"));
    const copy = await screen.findByRole("button", { name: "Save a copy" });
    expect(screen.getByLabelText("Summary")).toHaveValue("In this editor");
    expect(storage.snapshot()[0]).toEqual(remote);
    await user.click(copy);
    await waitFor(() => expect(screen.getByTestId("capture-header-drafts")).toHaveTextContent("2"));
    expect(screen.getByTestId("capture-notice")).toHaveTextContent("Editing created a new local draft.");
    expect(screen.queryByText(/changed in another window/)).toBeNull();
    await waitFor(() => expect(storage.snapshot()).toHaveLength(2));
    const saved = storage.snapshot().find(item => item.draft_id !== DRAFT_ID)!;
    expect(saved).toMatchObject({ summary: "In this editor", upload_state: "local", receipt: null });
    expect(saved.idempotency_key).not.toBe(remote.idempotency_key);
    const original = document.querySelector(`[data-draft-id="${DRAFT_ID}"]`)!;
    await user.click(within(original as HTMLElement).getByRole("button", { name: /Restore/ }));
    expect(screen.getByLabelText("Summary")).toHaveValue("Saved in other window");
    expect(api.calls.upload).toEqual([]);
  });

  it("retries saving a receipt locally, then lets the user create one task", async () => {
    const storage = createFakeStorage([makeDraft()]);
    const { api } = renderModule({ storage, initialDraftId: DRAFT_ID });
    const user = userEvent.setup();
    await screen.findByLabelText("Summary");
    const save = storage.save.bind(storage);
    vi.spyOn(storage, "save").mockImplementationOnce(save).mockImplementationOnce(save)
      .mockRejectedValueOnce(new Error("disk full"));
    await user.click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-error")).toHaveTextContent("Local draft storage failed.");
    expect(storage.snapshot()[0]?.upload_state).toBe("uploading");
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.createTask).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Retry storage" }));
    await waitFor(() => expect(storage.snapshot()[0]?.receipt).toEqual(defaultReceipt()));
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.createTask).toEqual([]);
    await user.click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-result")).toHaveTextContent(TASK_ID);
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.createTask).toHaveLength(1);
  });

  it("uses the same task request after losing the response and reopening the uploaded draft", async () => {
    const storage = createFakeStorage([makeDraft({ summary: "Check the header" })]);
    const api = createFakeApi();
    const real = api.createTaskFromCapture;
    vi.spyOn(api, "createTaskFromCapture").mockImplementationOnce(async input => {
      await real(input);
      throw apiError(0, "network_error", { status: null, retryable: true });
    });
    const user = userEvent.setup();
    const props = { api, storage, initialDraftId: DRAFT_ID, accountId: "alice" };
    const first = renderModule(props);
    await user.click(await screen.findByTestId("capture-create-task"));
    await screen.findByTestId("capture-action-error");
    expect(storage.snapshot()[0]?.receipt).toEqual(defaultReceipt());
    first.unmount();
    renderModule(props);
    await user.click(await screen.findByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-result")).toHaveTextContent(TASK_ID);
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.createTask).toHaveLength(2);
    expect(api.calls.createTask[1]).toEqual(api.calls.createTask[0]);
  });

  it("keeps a failed delete in the list and the dirty editor open until deletion succeeds", async () => {
    const saved = makeDraft({ summary: "Stored notes" });
    const storage = createFakeStorage([saved]);
    const onDirtyChange = vi.fn();
    renderModule({ storage, initialDraftId: DRAFT_ID, onDirtyChange });
    const user = userEvent.setup();
    const summary = await screen.findByLabelText("Summary");
    fireEvent.change(summary, { target: { value: "Notes in progress" } });
    vi.spyOn(storage, "delete").mockRejectedValueOnce(new Error("locked"));
    const remove = async () => {
      await user.click(screen.getByRole("button", { name: /Delete draft:/ }));
      await user.click(await screen.findByRole("button", { name: "Delete draft" }));
    };
    await remove();
    expect(await screen.findByText("Local draft storage failed.")).toBeVisible();
    expect(screen.getByLabelText("Summary")).toHaveValue("Notes in progress");
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    expect(storage.snapshot()).toEqual([saved]);
    await remove();
    await waitFor(() => expect(screen.queryByTestId("capture-editor")).toBeNull());
    expect(screen.getByTestId("capture-drafts-empty")).toBeVisible();
    expect(storage.snapshot()).toEqual([]);
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);
  });

  it("does not submit a task when the upload marker cannot be saved and offers a local retry", async () => {
    const saved = makeDraft({ summary: "Stored notes" });
    const storage = createFakeStorage([saved]);
    const { api } = renderModule({ storage, initialDraftId: DRAFT_ID });
    const user = userEvent.setup();
    await screen.findByLabelText("Summary");
    const save = storage.save.bind(storage);
    vi.spyOn(storage, "save").mockImplementationOnce(save).mockRejectedValueOnce(new Error("locked"));
    await user.click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-error")).toHaveTextContent("Local draft storage failed.");
    expect(storage.snapshot()[0]?.upload_state).toBe("queued");
    expect(api.calls.upload).toEqual([]);
    expect(api.calls.createTask).toEqual([]);
    expect(screen.getByLabelText("Summary")).toHaveValue("Stored notes");
    await user.click(screen.getByRole("button", { name: "Retry storage" }));
    await waitFor(() => expect(storage.snapshot()[0]?.upload_state).toBe("uploaded"));
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.createTask).toEqual([]);
    await user.click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-result")).toHaveTextContent(TASK_ID);
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.createTask).toHaveLength(1);
  });

  it("keeps the in-progress text and original receipt separate while a send is pending", async () => {
    let finish!: () => void;
    const sent = new Promise<void>(resolve => { finish = resolve; });
    const api = createFakeApi({ async upload() { await sent; return { receipt: defaultReceipt() }; } });
    const storage = createFakeStorage([makeDraft({ summary: "Original version" })]);
    renderModule({ storage, api, accountId: "alice", initialDraftId: DRAFT_ID });
    const user = userEvent.setup();
    const summary = await screen.findByLabelText("Summary");
    await user.click(screen.getByTestId("capture-create-task"));
    await waitFor(() => expect(api.calls.upload).toHaveLength(1));
    fireEvent.change(summary, { target: { value: "Separate notes" } });
    await user.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(screen.getByTestId("capture-status-badge")).toHaveTextContent("Local"));
    await act(async () => finish());
    await waitFor(() => expect(storage.snapshot().find(item => item.draft_id === DRAFT_ID)?.receipt).toEqual(defaultReceipt()));
    expect(api.calls.createTask).toEqual([]);
    expect(screen.getByLabelText("Summary")).toHaveValue("Separate notes");
    expect(screen.getByTestId("capture-status-badge")).toHaveTextContent("Local");
    expect(storage.snapshot().find(item => item.draft_id !== DRAFT_ID)).toMatchObject({
      summary: "Separate notes", receipt: null, upload_state: "local",
    });
  });

  it("editing while enqueue is pending prevents a later automatic submission", async () => {
    const storage = createFakeStorage([makeDraft({ summary: "Original version" })]);
    const { api } = renderModule({ storage, accountId: "alice", initialDraftId: DRAFT_ID });
    const user = userEvent.setup();
    const summary = await screen.findByLabelText("Summary");
    let finish!: () => void;
    const ready = new Promise<void>(resolve => { finish = resolve; });
    const save = storage.save.bind(storage);
    const pending = vi.spyOn(storage, "save").mockImplementationOnce(async (...args) => {
      await ready;
      return save(...args);
    });
    await user.click(screen.getByTestId("capture-create-task"));
    await waitFor(() => expect(pending).toHaveBeenCalledTimes(1));
    fireEvent.change(summary, { target: { value: "Keep this private" } });
    await act(async () => finish());
    expect(api.calls.upload).toEqual([]);
    expect(api.calls.createTask).toEqual([]);
    expect(storage.snapshot()[0]?.upload_state).toBe("local");
    expect(screen.getByLabelText("Summary")).toHaveValue("Keep this private");
    await user.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(storage.snapshot()[0]).toMatchObject({ summary: "Keep this private", upload_state: "local" }));
    expect(api.calls.upload).toEqual([]);
  });

  it("keeps a valid bundle available on a storage failure and never overwrites an earlier capture", async () => {
    const original = makeDraft({ summary: "Original", upload_state: "uploaded", receipt: defaultReceipt() });
    const storage = createFakeStorage([original]);
    const { api } = renderModule({ storage, initialDraftId: DRAFT_ID });
    await screen.findByLabelText("Summary");
    const user = userEvent.setup();
    const bundle = serializeOfflineBundle(buildOfflineBundle([makeDraft({ summary: "Other version" })]));
    await user.click(screen.getByRole("button", { name: "Import offline bundle" }));
    fireEvent.change(await screen.findByLabelText("Bundle JSON"), { target: { value: bundle } });
    vi.spyOn(storage, "save").mockRejectedValueOnce(new Error("disk full"));
    await user.click(screen.getByRole("button", { name: "Import bundle" }));
    expect(within(await screen.findByRole("dialog")).getByRole("alert")).toHaveTextContent("Local draft storage failed.");
    expect(screen.getByLabelText("Bundle JSON")).toHaveValue(bundle);
    expect(storage.snapshot()).toEqual([original]);
    await user.click(screen.getByRole("button", { name: "Import bundle" }));
    expect(await screen.findByTestId("capture-notice")).toHaveTextContent("Imported 1 draft(s).");
    expect(screen.getByLabelText("Summary")).toHaveValue("Original");
    expect(storage.snapshot()).toContainEqual(original);
    const other = storage.snapshot().find(item => item.draft_id !== DRAFT_ID)!;
    expect(other).toMatchObject({ summary: "Other version", upload_state: "local", receipt: null });
    expect(other.idempotency_key).not.toBe(original.idempotency_key);
    expect(api.calls.upload).toEqual([]);
  });

  it("reports a held capture instead of a successful dispatch", async () => {
    const api = createFakeApi({ createTask: async input => ({
      capture_id: input.capture_id, task_id: TASK_ID, task_title: input.request.title,
      round_id: null, link_kind: "created_task", held: true,
    }) });
    renderModule({ provider: createFakeProvider(), api, storage: createFakeStorage(), runtime: makeRuntime() });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    await user.click(screen.getByTestId("capture-create-task"));
    await screen.findByTestId("capture-action-result");
    expect(screen.getByTestId("capture-notice")).toHaveTextContent("Task saved. Awaiting approval.");
  });

  it("saves a draft locally and Create task uploads, queues an orchestrator task and opens it", async () => {
    const provider = createFakeProvider();
    const api = createFakeApi();
    const storage = createFakeStorage();
    const onOpenTask = vi.fn();
    const runtime = makeRuntime();
    renderModule({ provider, api, storage, runtime, onOpenTask });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    selectTool(/^Rectangle/);
    const surface = screen.getByTestId("capture-surface");
    mockRect(surface, { left: 0, top: 0, width: 1280, height: 720 });
    fireEvent.pointerDown(surface, { clientX: 128, clientY: 72, button: 0, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 384, clientY: 288, pointerId: 1 });
    fireEvent.change(screen.getByLabelText("Summary"), {
      target: { value: "Footer overlap token=summarysecret" },
    });

    // Only Save draft, Create task and Create design study are offered (no separate submit/receipt).
    expect(screen.getByTestId("capture-save-draft")).toBeInTheDocument();
    expect(screen.getByTestId("capture-create-task")).toBeInTheDocument();
    expect(screen.getByTestId("capture-create-study")).toBeInTheDocument();
    expect(screen.queryByTestId("capture-submit")).not.toBeInTheDocument();
    expect(screen.queryByTestId("capture-receipt")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Open Hub" })).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Task ID")).not.toBeInTheDocument();

    await user.click(screen.getByTestId("capture-save-draft"));
    expect(await screen.findByTestId("capture-notice")).toHaveTextContent(
      "Draft saved locally.",
    );
    const saved = storage.snapshot();
    expect(saved).toHaveLength(1);
    expect(saved[0]!.summary).toContain("[REDACTED]");
    expect(saved[0]!.upload_state).toBe("local");
    expect(saved[0]!.annotations).toHaveLength(1);
    expect(saved[0]!.project_id).toBe(PROJECT_ID);
    const savedDraft = saved[0]!;
    await waitFor(() =>
      expect(screen.getByTestId("capture-drafts-panel")).toHaveTextContent("Local draft"),
    );

    // Create task uploads the capture and queues an Aria orchestrator goal in one action.
    await user.click(screen.getByTestId("capture-create-task"));
    const result = await screen.findByTestId("capture-action-result");
    expect(screen.getByTestId("capture-notice")).toHaveTextContent(
      "Task created and queued.",
    );
    expect(result).toHaveTextContent(TASK_ID);
    expect(api.calls.upload).toHaveLength(1);
    const upload = api.calls.upload[0]!;
    expect(upload.idempotency_key).toBe(savedDraft.idempotency_key);
    expect(upload.project_id).toBe(PROJECT_ID);
    expect(upload.metadata.source).toBe("desktop");
    expect(upload.metadata.summary).toContain("[REDACTED]");
    expect(upload.metadata.annotations).toHaveLength(1);
    expect(upload.media.base64).not.toBe("");
    expect(api.calls.createTask).toHaveLength(1);
    expect(api.calls.createTask[0]).toMatchObject({
      capture_id: CAPTURE_ID,
      request: {
        title: "Footer overlap token=[REDACTED]",
        kind: "implementation",
        role_key: "orchestrator",
        queue: true,
      },
    });
    expect(api.calls.createTask[0]!.idempotency_key).toMatch(/^desktop-task:/);
    expect(screen.getByTestId("capture-status-badge")).toHaveTextContent("Uploaded");
    expect(storage.snapshot()[0]!.upload_state).toBe("uploaded");
    expect(storage.snapshot()[0]!.receipt?.capture_id).toBe(CAPTURE_ID);

    await user.click(screen.getByTestId("capture-open-task"));
    expect(onOpenTask).toHaveBeenCalledWith({ projectId: PROJECT_ID, taskId: TASK_ID });

    // Editing an uploaded draft forks a new local draft and preserves the original receipt.
    fireEvent.change(screen.getByLabelText("Summary"), {
      target: { value: "Follow-up edit" },
    });
    await waitFor(() =>
      expect(screen.getByTestId("capture-notice")).toHaveTextContent(
        "Editing created a new local draft.",
      ),
    );
    expect(screen.queryByTestId("capture-action-result")).not.toBeInTheDocument();
    expect(storage.snapshot()).toHaveLength(2);
    const fork = storage.snapshot().find((draft) => draft.draft_id !== savedDraft.draft_id)!;
    expect(fork.upload_state).toBe("local");
    expect(fork.receipt).toBeNull();
    expect(fork.summary).toBe("Follow-up edit");
    const original = storage.snapshot().find((draft) => draft.draft_id === savedDraft.draft_id)!;
    expect(original.upload_state).toBe("uploaded");
    expect(original.receipt?.capture_id).toBe(CAPTURE_ID);
  });

  it("Create design study uploads and creates a design study with an auto-derived title", async () => {
    const provider = createFakeProvider();
    const api = createFakeApi();
    const storage = createFakeStorage();
    const studyId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01";
    const onOpenDesignStudy = vi.fn();
    const createDesignStudy = vi.fn(async (request: CaptureCreateDesignStudyRequest) => ({
      project_id: request.project_id,
      study_id: studyId,
      title: request.title,
      state: "generating",
      status: "brief_ready",
      revision: 1,
      generation_started: true,
      deep_link: captureDesignStudyDeepLink(request.project_id, studyId),
    }));
    renderModule({ provider, api, storage, runtime: makeRuntime(), createDesignStudy, onOpenDesignStudy });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    fireEvent.change(screen.getByLabelText("Summary"), {
      target: { value: "Redesign checkout footer" },
    });
    const surface = screen.getByTestId("capture-surface");
    mockRect(surface, { left: 0, top: 0, width: 1000, height: 500 });
    selectTool(/^Rectangle/);
    fireEvent.pointerDown(surface, { clientX: 100, clientY: 100, button: 0, pointerId: 1 });
    fireEvent.pointerUp(surface, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.change(screen.getByLabelText("Note for Rectangle"), {
      target: { value: "Align footer labels" },
    });
    expect(screen.getByTestId("capture-create-study")).toHaveAccessibleDescription(/description and notes/);

    await user.click(screen.getByTestId("capture-create-study"));
    expect(await screen.findByTestId("capture-design-study-result")).toHaveTextContent(studyId);
    expect(api.calls.upload).toHaveLength(1);
    expect(api.calls.upload[0]?.metadata.annotations).toMatchObject([{ note: "Align footer labels" }]);
    expect(createDesignStudy.mock.calls[0]?.[0].brief).not.toContain("Align footer labels");
    expect(api.calls.createTask).toHaveLength(0);
    expect(createDesignStudy).toHaveBeenCalledWith(expect.objectContaining({
      project_id: PROJECT_ID,
      capture_id: CAPTURE_ID,
      round_id: ROUND_ID,
      title: "Redesign checkout footer",
      brief: expect.stringContaining("Redesign checkout footer"),
      idempotency_key: expect.stringMatching(/^desktop-design_study:/),
    }));
    await user.click(screen.getByTestId("capture-open-design-study"));
    expect(onOpenDesignStudy).toHaveBeenCalledWith({ projectId: PROJECT_ID, studyId });
  });

  it("shows typed upload errors, retry/cancel queue controls and restores/deletes drafts with confirmation", async () => {
    const provider = createFakeProvider();
    let attempts = 0;
    const api = createFakeApi({
      async upload() {
        attempts += 1;
        if (attempts === 1) {
          throw apiError(413, "payload_too_large", { retryable: false });
        }
        return { receipt: defaultReceipt() };
      },
    });
    const preloaded = [
      makeDraft({
        draft_id: DRAFT_ID,
        page_title: "First draft",
        summary: "First summary",
        upload_state: "local",
      }),
      makeDraft({
        draft_id: DRAFT_ID_2,
        page_title: "Second draft",
        summary: "Second summary",
        upload_state: "local",
      }),
    ];
    const storage = createFakeStorage(preloaded);
    const runtime = makeRuntime();
    renderModule({ provider, api, storage, runtime });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() => expect(screen.getByTestId("capture-drafts-panel")).toHaveTextContent("First draft"));

    // Restore the second draft and check its summary loads into the editor.
    const secondItem = screen
      .getByTestId("capture-drafts-panel")
      .querySelector(`[data-draft-id="${DRAFT_ID_2}"]`) as HTMLElement;
    await user.click(within(secondItem).getByRole("button", { name: /Restore: Second draft/ }));
    await screen.findByTestId("capture-editor");
    expect(screen.getByLabelText("Summary")).toHaveValue("Second summary");
    expect(within(secondItem).getByText("Second draft")).toBeInTheDocument();

    // Delete requires explicit confirmation with typed consequences.
    await user.click(within(secondItem).getByRole("button", { name: /Delete draft: Second draft/ }));
    expect(await screen.findByRole("heading", { name: "Delete this draft?" })).toBeInTheDocument();
    expect(screen.getByText("Local media and annotations are removed.")).toBeInTheDocument();
    expect(screen.getByText("Any queued upload for this draft is cancelled.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Delete draft" }));
    await waitFor(() => expect(storage.snapshot().map((d) => d.draft_id)).toEqual([DRAFT_ID]));
    expect(await screen.findByTestId("capture-setup")).toBeInTheDocument();

    // Create task -> upload 413 typed error -> failed draft -> retry upload -> create succeeds.
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    await user.click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-error")).toHaveTextContent(
      "The capture exceeds the server size limit.",
    );
    await waitFor(() =>
      expect(screen.getByTestId("capture-status-badge")).toHaveTextContent("Upload failed"),
    );
    expect(screen.getByTestId("capture-status-error")).toHaveTextContent(
      "The capture exceeds the server size limit.",
    );
    expect(api.calls.createTask).toHaveLength(0);
    const failedItem = screen
      .getByTestId("capture-drafts-panel")
      .querySelector('[data-upload-state="failed"]') as HTMLElement;
    expect(failedItem).not.toBeNull();
    expect(within(failedItem).getByTestId("capture-draft-error")).toHaveTextContent(
      "The capture exceeds the server size limit.",
    );
    await user.click(within(failedItem).getByRole("button", { name: /Retry upload:/ }));
    await waitFor(() =>
      expect(screen.getByTestId("capture-status-badge")).toHaveTextContent("Uploaded"),
    );
    expect(api.calls.upload).toHaveLength(2);
    expect(screen.getByTestId("capture-header-queue")).toHaveTextContent("0 queued · 0 failed");
    await user.click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-result")).toHaveTextContent(TASK_ID);
    expect(api.calls.createTask).toHaveLength(1);
    expect(api.calls.upload).toHaveLength(2);
  });

  it("shows authentication-waiting queue state, retry/cancel controls and project requirement", async () => {
    const provider = createFakeProvider();
    const api = createFakeApi();
    const runtime = makeRuntime({ authStatus: "signed_out", connection: "online" });
    const queued = makeDraft({
      draft_id: DRAFT_ID,
      upload_state: "queued",
      page_title: "Queued capture",
    });
    const storage = createFakeStorage([queued]);
    const first = renderModule({
      provider,
      api,
      storage,
      runtime,
      autoFlush: false,
    });
    await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() =>
      expect(screen.getByTestId("capture-drafts-panel")).toHaveTextContent("Queued capture"),
    );
    expect(screen.getByTestId("capture-drafts-panel")).toHaveTextContent("Waiting for sign-in");
    expect(screen.getByTestId("capture-auth-banner")).toHaveTextContent(
      "Sign in to upload captures.",
    );
    expect(screen.getByTestId("capture-header-queue")).toHaveTextContent("1 queued · 0 failed");
    const item = screen
      .getByTestId("capture-drafts-panel")
      .querySelector(`[data-draft-id="${DRAFT_ID}"]`) as HTMLElement;
    await userEvent.setup().click(within(item).getByRole("button", { name: /Cancel queued upload/ }));
    await waitFor(() => expect(storage.snapshot()[0]!.upload_state).toBe("local"));
    expect(api.calls.upload).toHaveLength(0);
    first.unmount();

    // Project missing: Create task shows a localized error without uploading.
    const emptyProjects = renderModule({
      provider: createFakeProvider(),
      runtime: makeRuntime({ projects: [], activeProjectId: null }),
      storage: createFakeStorage(),
    });
    const emptySource = await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() => expect(emptySource).toHaveAttribute("aria-pressed", "true"));
    await userEvent.setup().click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    await userEvent.setup().click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-error")).toHaveTextContent(
      "Select a project before uploading.",
    );
    expect(emptyProjects.api.calls.upload).toHaveLength(0);
    expect(emptyProjects.api.calls.createTask).toHaveLength(0);
    emptyProjects.unmount();

    // Offline: Create task explains the server is unreachable without queuing work.
    const offline = renderModule({
      provider: createFakeProvider(),
      runtime: makeRuntime({ connection: "offline", authStatus: "authenticated" }),
      storage: createFakeStorage(),
    });
    const offlineSource = await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() => expect(offlineSource).toHaveAttribute("aria-pressed", "true"));
    await userEvent.setup().click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    await userEvent.setup().click(screen.getByTestId("capture-create-task"));
    expect(await screen.findByTestId("capture-action-error")).toHaveTextContent(
      "The server is unreachable. The draft is saved locally.",
    );
    expect(offline.api.calls.upload).toHaveLength(0);
    expect(offline.api.calls.createTask).toHaveLength(0);
    expect(await offline.storage.list()).toMatchObject([{ upload_state: "local", project_id: PROJECT_ID }]);
  });

  it("shows a visible warning instead of producing an incomplete offline export", async () => {
    const drafts = Array.from({ length: 51 }, (_, n) =>
      makeDraft({ draft_id: `${DRAFT_ID.slice(0, -3)}${String(n).padStart(3, "0")}` }));
    const storage = createFakeStorage(drafts);
    const downloadBundle = vi.fn();
    renderModule({ storage, downloadBundle });
    await screen.findByText("51 drafts");
    fireEvent.click(screen.getByRole("button", { name: "Export offline bundle" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("alert")).toHaveTextContent(/too large/i);
    expect(downloadBundle).not.toHaveBeenCalled();
    expect(storage.snapshot()).toEqual(drafts);
  });

  it("exports and imports redacted offline bundles through the dialog without native file dialogs", async () => {
    const provider = createFakeProvider();
    const api = createFakeApi();
    const runtime = makeRuntime();
    const draft = makeDraft({
      draft_id: DRAFT_ID,
      page_title: "Checkout token=topsecret",
      summary: "Bearer supersecretvalue and atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz",
      upload_state: "local",
    });
    const storage = createFakeStorage([redactDesktopDraft(draft)]);
    const downloadBundle = vi.fn();
    renderModule({ provider, api, runtime, storage, downloadBundle });
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /Display 1/ });
    await waitFor(() =>
      expect(screen.getByTestId("capture-drafts-panel")).toHaveTextContent("Checkout"),
    );
    await user.click(screen.getByRole("button", { name: "Export offline bundle" }));
    expect(await screen.findByRole("heading", { name: "Export offline bundle" })).toBeInTheDocument();
    const bundleArea = screen.getByLabelText("Bundle JSON");
    const bundleJson = (bundleArea as HTMLTextAreaElement).value;
    expect(bundleJson).toContain("atrium.capture.desktop-offline");
    expect(bundleJson).toContain("[REDACTED]");
    expect(bundleJson).not.toContain("topsecret");
    expect(bundleJson).not.toContain("supersecretvalue");
    expect(bundleJson).not.toContain("atr_pat_TEST_");
    expect(bundleJson).not.toContain("idempotency_key");
    expect(bundleJson).not.toContain("os_keyring");
    expect(bundleJson).not.toContain("profile-1");
    await user.click(screen.getByRole("button", { name: "Download JSON" }));
    expect(downloadBundle).toHaveBeenCalledWith(
      expect.stringMatching(/^atrium-capture-desktop-offline-.*\.json$/),
      bundleJson,
    );
    await user.click(screen.getByRole("button", { name: "Close" }));

    // Import invalid JSON shows typed error.
    await user.click(screen.getByRole("button", { name: "Import offline bundle" }));
    expect(await screen.findByRole("heading", { name: "Import offline bundle" })).toBeInTheDocument();
    fireEvent.change(screen.getByTestId("capture-offline-import-json"), {
      target: { value: "{" },
    });
    await user.click(screen.getByRole("button", { name: "Import bundle" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The offline bundle is invalid.");

    // Import a valid bundle exported from another store.
    const tampered = JSON.parse(bundleJson) as { drafts: Array<{ summary: string }> };
    tampered.drafts[0]!.summary = "Imported token=importsecret";
    fireEvent.change(screen.getByTestId("capture-offline-import-json"), {
      target: { value: JSON.stringify(tampered) },
    });
    await user.click(screen.getByRole("button", { name: "Import bundle" }));
    await waitFor(() =>
      expect(screen.getByTestId("capture-notice")).toHaveTextContent("Imported 1 draft(s)."),
    );
    expect(storage.snapshot()).toContainEqual(redactDesktopDraft(draft));
    const imported = storage.snapshot().find(item => item.draft_id !== draft.draft_id)!;
    expect(imported.upload_state).toBe("local");
    expect(imported.summary).toContain("Imported");
    expect(imported.summary).not.toContain("importsecret");
    expect(imported.summary).toContain("[REDACTED]");
    expect(JSON.stringify(storage.snapshot())).not.toContain("atr_pat_TEST_");
  });
});

describe("P9 Capture → design study auto-generation and deep link", () => {
  const STUDY_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01";

  function uploadedDraft() {
    return makeDraft({
      draft_id: DRAFT_ID,
      page_title: "Checkout page",
      summary: "Fix the overlapping checkout button",
      upload_state: "uploaded",
      receipt: defaultReceipt(),
    });
  }

  it("ignores an earlier study response after changing the capture destination", async () => {
    const user = userEvent.setup();
    let finish!: () => void;
    const pending = new Promise<void>((resolve) => { finish = resolve; });
    const createDesignStudy = vi.fn(async (request: CaptureCreateDesignStudyRequest) => {
      await pending;
      return {
        project_id: request.project_id,
        study_id: STUDY_ID,
        title: request.title,
        state: "generating",
        status: "brief_ready",
        revision: 1,
        generation_started: true,
        deep_link: captureDesignStudyDeepLink(request.project_id, STUDY_ID),
      };
    });
    renderModule({
      storage: createFakeStorage([uploadedDraft()]),
      initialDraftId: DRAFT_ID,
      createDesignStudy,
    });
    await screen.findByTestId("capture-editor");
    const action = screen.getByTestId("capture-create-study");
    expect(action).toBeEnabled();
    await user.click(action);
    await waitFor(() => expect(createDesignStudy).toHaveBeenCalledOnce());
    const project = document.getElementById("capture-project")!;
    await user.selectOptions(project, "");
    await act(async () => { finish(); await pending; });
    expect(project).toHaveValue("");
    expect(screen.queryByTestId("capture-design-study-result")).toBeNull();
    expect(screen.queryByTestId("capture-open-design-study")).toBeNull();
    expect(screen.queryByTestId("capture-notice")).toBeNull();
    expect(screen.getByTestId("capture-create-study")).toBeEnabled();
  });

  it("creates a study through the auto-start generation API and makes Open design study the primary deep link", async () => {
    const user = userEvent.setup();
    const api = createFakeApi();
    const storage = createFakeStorage([uploadedDraft()]);
    let restore!: () => void;
    const loading = new Promise<void>((resolve) => { restore = resolve; });
    const list = storage.list.bind(storage);
    vi.spyOn(storage, "list").mockImplementationOnce(async () => {
      await loading;
      return list();
    });
    const onOpenDesignStudy = vi.fn();
    const createDesignStudy = vi.fn(async (request: CaptureCreateDesignStudyRequest) => ({
      project_id: request.project_id,
      study_id: STUDY_ID,
      title: request.title,
      state: "generating",
      status: "brief_ready",
      revision: 1,
      generation_started: true,
      // Even if a caller supplies a legacy task-target link, Capture renders the canonical
      // Studio study detail deep link and never opens a DesignStudy task.
      deep_link: `atrium://open?window=hub&project_id=${request.project_id}&task_id=0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03`,
    }));
    renderModule({
      api,
      storage,
      runtime: makeRuntime(),
      initialDraftId: DRAFT_ID,
      createDesignStudy,
      onOpenDesignStudy,
    });

    expect(await screen.findByText("Loading local drafts…")).toBeVisible();
    expect(screen.queryByTestId("capture-inspector")).toBeNull();
    expect(screen.queryByTestId("capture-create-study")).toBeNull();
    expect(createDesignStudy).not.toHaveBeenCalled();
    await act(async () => { restore(); await loading; });
    expect(await screen.findByLabelText("Summary")).toHaveValue("Fix the overlapping checkout button");
    expect(screen.getByTestId("capture-create-study")).toBeEnabled();
    await user.click(screen.getByTestId("capture-create-study"));
    await waitFor(() => expect(createDesignStudy).toHaveBeenCalledTimes(1));
    const request = createDesignStudy.mock.calls[0]![0];
    expect(request).toMatchObject({
      project_id: PROJECT_ID,
      capture_id: CAPTURE_ID,
      round_id: ROUND_ID,
      title: "Checkout page",
    });
    expect(request.brief).toContain("Fix the overlapping checkout button");
    expect(request.brief).toContain("Checkout page");
    expect(request.idempotency_key).toMatch(/^desktop-design_study:/);
    // Never creates a DesignStudy backing task.
    expect(api.calls.createTask).toHaveLength(0);

    const result = await screen.findByTestId("capture-design-study-result");
    expect(result).toHaveAttribute("role", "status");
    expect(result).toHaveTextContent("Design study created — generating variants");
    expect(result).toHaveTextContent("Generating variants");
    expect(result).toHaveTextContent(STUDY_ID);
    expect(screen.getByTestId("capture-notice")).toHaveTextContent(
      "Design study created — generating variants",
    );

    const link = screen.getByTestId("capture-open-design-study");
    expect(link.tagName).toBe("A");
    const expectedDeepLink = `atrium://open?window=studio&project_id=${PROJECT_ID}&study_id=${STUDY_ID}`;
    expect(link).toHaveAttribute("href", expectedDeepLink);
    expect(link).toHaveAttribute("data-deep-link", expectedDeepLink);
    expect(link).toHaveAttribute("data-project-id", PROJECT_ID);
    expect(link).toHaveAttribute("data-study-id", STUDY_ID);
    expect(link).toHaveTextContent("Open design study");
    expect(link).toHaveClass("bg-brand");
    expect(screen.getByRole("link", { name: "Open design study" })).toBe(link);

    await user.click(link);
    expect(onOpenDesignStudy).toHaveBeenCalledWith({
      projectId: PROJECT_ID,
      studyId: STUDY_ID,
    });
    expect(api.calls.createTask).toHaveLength(0);
  });

  it("surfaces a retryable create-study error and reuses the idempotency key on retry", async () => {
    const user = userEvent.setup();
    const storage = createFakeStorage([uploadedDraft()]);
    const createDesignStudy = vi
      .fn()
      .mockRejectedValueOnce(apiError(503, "internal_error", { status: 503, retryable: true }))
      .mockImplementation(async (request: CaptureCreateDesignStudyRequest) => ({
        project_id: request.project_id,
        study_id: STUDY_ID,
        title: request.title,
        state: "generating",
        status: "brief_ready",
        revision: 1,
        generation_started: true,
        deep_link: captureDesignStudyDeepLink(request.project_id, STUDY_ID),
      }));
    renderModule({
      api: createFakeApi(),
      storage,
      runtime: makeRuntime(),
      initialDraftId: DRAFT_ID,
      createDesignStudy,
    });
    await screen.findByTestId("capture-editor");
    await user.click(screen.getByTestId("capture-create-study"));
    expect(await screen.findByTestId("capture-action-error")).toHaveTextContent(
      "The server failed to create the design study. Try again later.",
    );
    expect(screen.queryByTestId("capture-design-study-result")).toBeNull();
    await user.click(screen.getByTestId("capture-create-study"));
    await screen.findByTestId("capture-design-study-result");
    expect(createDesignStudy).toHaveBeenCalledTimes(2);
    const firstKey = (createDesignStudy.mock.calls[0]![0] as CaptureCreateDesignStudyRequest)
      .idempotency_key;
    const secondKey = (createDesignStudy.mock.calls[1]![0] as CaptureCreateDesignStudyRequest)
      .idempotency_key;
    expect(secondKey).toBe(firstKey);
    await user.click(screen.getByTestId("capture-create-study"));
    await waitFor(() => expect(createDesignStudy).toHaveBeenCalledTimes(3));
    const newStudyKey = (createDesignStudy.mock.calls[2]![0] as CaptureCreateDesignStudyRequest)
      .idempotency_key;
    expect(newStudyKey).toMatch(/^desktop-design_study:/);
    expect(newStudyKey).not.toBe(firstKey);
    expect(await screen.findByTestId("capture-design-study-result")).toHaveTextContent(STUDY_ID);
  });

  it("renders Czech design-study labels and the deep-link action", async () => {
    const user = userEvent.setup();
    const storage = createFakeStorage([uploadedDraft()]);
    const createDesignStudy = vi.fn(async (request: CaptureCreateDesignStudyRequest) => ({
      project_id: request.project_id,
      study_id: STUDY_ID,
      title: request.title,
      state: "generating",
      status: "brief_ready",
      revision: 1,
      generation_started: true,
      deep_link: captureDesignStudyDeepLink(request.project_id, STUDY_ID),
    }));
    renderModule({
      api: createFakeApi(),
      storage,
      runtime: makeRuntime(),
      locale: "cs",
      initialDraftId: DRAFT_ID,
      createDesignStudy,
    });
    await screen.findByTestId("capture-editor");
    await user.click(screen.getByRole("button", { name: "Vytvořit designovou studii" }));
    const link = await screen.findByRole("link", { name: "Otevřít designovou studii" });
    expect(link).toHaveAttribute(
      "href",
      `atrium://open?window=studio&project_id=${PROJECT_ID}&study_id=${STUDY_ID}`,
    );
  });
});

it("discusses the uploaded screenshot in Czech and includes only reviewed changes", async () => {
  const api = createFakeApi();
  const turns: import("../src/modules/capture/types").CaptureTurn[] = [];
  api.conversation = async (project_id, capture_id, request) => {
    expect([project_id, capture_id]).toEqual([PROJECT_ID, CAPTURE_ID]);
    if (request) turns.push({ ...request, status: "completed", turn_id: request.request_id,
      answer: request.draft ? "Zde je návrh" : "Jaký je postup?",
      ...(request.draft ? { documentation: "Návrh", acceptance_criteria: "Test" } : {}) });
    return { project_id, capture_id, turns: [...turns] };
  };
  const storage = createFakeStorage();
  renderModule({ api, storage, locale: "cs" });
  const user = userEvent.setup();
  await screen.findByRole("button", { name: /Display 1/ });
  await user.click(screen.getByTestId("capture-capture-button"));
  await user.click(await screen.findByText("Nahrát a probrat s AI"));
  expect(await screen.findByAltText(CAPTURE_ID)).toHaveAttribute("src", PNG_DATA_URL);
  expect(storage.snapshot()[0]?.receipt?.capture_id).toBe(CAPTURE_ID);
  await user.type(screen.getByRole("textbox", { name: "Otázka ke snímku" }), "Soukromá otázka");
  await user.click(screen.getByText("Odeslat otázku"));
  expect(await screen.findByText("Jaký je postup?")).toBeVisible();
  await user.click(screen.getByText("Navrhnout dokumentaci"));
  await screen.findByText("Zde je návrh");
  await user.click(screen.getByText("Zavřít diskusi"));
  await user.click(screen.getByText("Nahrát a probrat s AI"));
  expect(await screen.findByText("Soukromá otázka")).toBeVisible();
  fireEvent.change(screen.getByLabelText("Dokumentace"), { target: { value: "Schváleno" } });
  fireEvent.change(screen.getByLabelText("Kritéria přijetí"), { target: { value: "Čitelné" } });
  await user.click(screen.getByLabelText(/Připojit zkontrolovaný/));
  await user.click(screen.getByTestId("capture-create-task"));
  await screen.findByTestId("capture-action-result");
  expect(api.calls.upload).toHaveLength(1);
  expect(api.calls.createTask[0]?.request.approved_draft).toEqual({ turn_id: turns[1]?.turn_id, documentation: "Schváleno", acceptance_criteria: "Čitelné" });
  expect(JSON.stringify(api.calls.createTask)).not.toContain("Soukromá");
});

it("shows cancellation separately and never resends a cancelled question on reopen", async () => {
  const api = createFakeApi();
  const questions: string[] = [];
  api.conversation = async (project_id, capture_id, request) => {
    if (request) questions.push(request.question);
    return { project_id, capture_id, turns: [
      { turn_id: ROUND_ID, question: "Zrušený dotaz", draft: false, status: "cancelled" },
    ] };
  };
  renderModule({ api, locale: "cs" });
  const user = userEvent.setup();
  await screen.findByRole("button", { name: /Display 1/ });
  await user.click(screen.getByTestId("capture-capture-button"));
  await user.click(await screen.findByText("Nahrát a probrat s AI"));
  expect(await screen.findByText("Dotaz byl zrušen.")).toBeVisible();
  expect(screen.getByText("Zrušený dotaz")).toBeVisible();
  expect(screen.queryByText("Zkusit diskusi znovu")).toBeNull();
  await user.click(screen.getByText("Zavřít diskusi"));
  await user.click(screen.getByText("Nahrát a probrat s AI"));
  expect(await screen.findByText("Dotaz byl zrušen.")).toBeVisible();
  expect(questions).toEqual([]);
});

it("keeps task intake usable on AI failure and drops discussion on project changes", async () => {
  const api = createFakeApi();
  api.conversation = async () => { throw Error(); };
  renderModule({ api });
  const user = userEvent.setup();
  await screen.findByRole("button", { name: /Display 1/ });
  await user.click(screen.getByTestId("capture-capture-button"));
  await user.click(await screen.findByText("Upload and discuss with AI"));
  expect(await screen.findByText(/AI unavailable/)).toBeVisible();
  await user.click(screen.getByTestId("capture-create-task"));
  await screen.findByTestId("capture-action-result");
  expect(api.calls.createTask[0]?.request.approved_draft).toBeUndefined();
  fireEvent.change(document.getElementById("capture-project")!, { target: { value: "" } });
  expect(screen.queryByAltText(CAPTURE_ID)).toBeNull();
});

it.each([false, true])("retry replaces the draft and requires fresh approval (approve again: %s)", async (approveAgain) => {
  const api = createFakeApi();
  const original = { turn_id: ROUND_ID, documentation: "Earlier draft", acceptance_criteria: "Earlier check" };
  const updated = { turn_id: DRAFT_ID_2, documentation: "Replacement draft", acceptance_criteria: "Replacement check" };
  let lostRequest: string | undefined;
  api.conversation = async (project_id, capture_id, request) => {
    if (request && !lostRequest) {
      lostRequest = request.request_id;
      throw Error("response lost");
    }
    if (request) expect(request.request_id).toBe(lostRequest);
    const drafts = request ? [original, updated] : [original];
    return { project_id, capture_id, turns: drafts.map(d => ({ ...d, question: "Draft", draft: true, status: "completed", answer: "Ready" })) };
  };
  renderModule({ api });
  const user = userEvent.setup();
  await screen.findByRole("button", { name: /Display 1/ });
  await user.click(screen.getByTestId("capture-capture-button"));
  await user.click(await screen.findByText("Upload and discuss with AI"));
  await screen.findByDisplayValue(original.documentation);
  await user.click(screen.getByText("Draft documentation"));
  await screen.findByText(/AI unavailable/);
  const approve = screen.getByLabelText(/Include the reviewed text/);
  await user.click(approve);
  expect(approve).toBeChecked();
  await user.click(screen.getByText("Retry discussion"));
  await screen.findByDisplayValue(updated.documentation);
  expect(approve).not.toBeChecked();
  if (approveAgain) await user.click(approve);
  await user.click(screen.getByTestId("capture-create-task"));
  await screen.findByTestId("capture-action-result");
  expect(api.calls.createTask[0]?.request.approved_draft).toEqual(approveAgain ? updated : undefined);
});

it("switching screenshots after approval clears the discussion and the submitted draft", async () => {
  const api = createFakeApi();
  const storage = createFakeStorage([
    makeDraft({ page_title: "First image", upload_state: "uploaded", receipt: defaultReceipt() }),
    makeDraft({ draft_id: DRAFT_ID_2, page_title: "Other image", upload_state: "uploaded", receipt: { ...defaultReceipt(), capture_id: DRAFT_ID_2 } }),
  ]);
  api.conversation = async (project_id, capture_id) => ({ project_id, capture_id, turns: capture_id === CAPTURE_ID ? [{
    turn_id: ROUND_ID, question: "Private question", draft: true, status: "completed", documentation: "Private draft", acceptance_criteria: "First check",
  }] : [] });
  renderModule({ api, storage });
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: /Restore: First image/ }));
  await user.click(await screen.findByText("Upload and discuss with AI"));
  await user.click(await screen.findByLabelText(/Include the reviewed text/));
  expect(screen.getByLabelText(/Include the reviewed text/)).toBeChecked();
  await user.click(screen.getByRole("button", { name: /Restore: Other image/ }));
  await user.click(await screen.findByText("Upload and discuss with AI"));
  expect(await screen.findByAltText(DRAFT_ID_2)).toBeVisible();
  expect(screen.queryByText("Private question")).toBeNull();
  expect(screen.queryByDisplayValue("Private draft")).toBeNull();
  await user.click(screen.getByTestId("capture-create-task"));
  await screen.findByTestId("capture-action-result");
  expect(api.calls.createTask[0]?.capture_id).toBe(DRAFT_ID_2);
  expect(api.calls.createTask[0]?.request.approved_draft).toBeUndefined();
});
