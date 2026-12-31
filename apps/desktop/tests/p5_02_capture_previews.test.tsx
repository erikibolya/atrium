import * as React from "react";
import { createHash, webcrypto } from "node:crypto";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CaptureModule, createTauriCaptureApi } from "../src/modules/capture";
import {
  CAPTURE_ID, DRAFT_ID, PROJECT_ID, PROJECT_ID_2, ROUND_ID, TINY_WEBM_DATA_URL,
  createFakeProvider, createFakeStorage, defaultReceipt, makeDraft, makeRuntime,
} from "./p5_05_fakes";

const rgba = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAC0lEQVR4nGNgQAcAABIAAXfx+gAAAAAASUVORK5CYII=";
const rgb = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADElEQVR4nGNgIB0AAAA0AAF2Xq7DAAAAAElFTkSuQmCC";
const owner = { profileId: "profile-1", accountId: "alice", serverUrl: "https://atrium.example.test" };
const source = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50";
const thumb = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e51";
const annotated = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e52";

beforeEach(() => { vi.stubGlobal("crypto", webcrypto); });
afterEach(() => { vi.unstubAllGlobals(); });

function setup(video = false) {
  const png = video ? rgb : rgba;
  const item = {
    kind: video ? "contact_sheet" : "thumbnail", artifact_id: thumb, source_artifact_id: source,
    status: "ready", width: video ? 4 : 2, height: video ? 4 : 2, mime: "image/png",
    sha256: `sha256:${createHash("sha256").update(Buffer.from(png, "base64")).digest("hex")}`,
    size_bytes: atob(png).length, created_at: "2026-12-16T10:00:00.000Z",
    timestamps_ms: video ? [0, 250, 500, 750] : undefined,
  };
  const draft = makeDraft({
    upload_state: "uploaded", receipt: defaultReceipt(), kind: video ? "video" : "screenshot",
    media: { ...makeDraft().media, width: 2, height: 2, duration_ms: video ? 1000 : null,
      mime: video ? "video/webm" : "image/png" },
    ...(video && { media_data_url: TINY_WEBM_DATA_URL }),
  });
  const storage = createFakeStorage([draft]);
  const capture = {
    schema_version: 1, id: CAPTURE_ID, project_id: PROJECT_ID, round_id: ROUND_ID, source: "desktop",
    status: "submitted", kind: draft.kind, media: { ...draft.media, artifact_id: source, sha256: `sha256:${"a".repeat(64)}` },
    derivation: { status: "ready", artifacts: video ? [item] : [item, { ...item, kind: "annotated_png", artifact_id: annotated }] },
  };
  const descriptor = { project_id: PROJECT_ID, mime: item.mime, size_bytes: item.size_bytes, sha256: item.sha256,
    state: "available", preview_url: "https://invalid.example/ignored", artifacts: [] };
  const binary = { status: 200, body: "", preview_state: "available", content_type: "image/png", body_base64: png };
  const invoke = vi.fn(async (_command: string, args?: Record<string, unknown>) => {
    const { path } = args!.request as { path: string };
    if (path === `/api/v1/captures/${CAPTURE_ID}`) return { status: 200, body: JSON.stringify(capture) };
    const id = path.split("/")[4];
    if (path.endsWith("/descriptor")) return { status: 200, body: JSON.stringify({ ...descriptor, artifact_id: id }) };
    return binary;
  });
  const provider = createFakeProvider();
  const api = createTauriCaptureApi(invoke, owner);
  const view = (connection: "online" | "offline") => (
    <CaptureModule provider={provider} storage={storage} runtime={makeRuntime({ connection })}
      api={api} initialDraftId={DRAFT_ID} locale={video ? "cs" : "en"} />
  );
  const { rerender } = render(view("online"));
  return { invoke, storage, draft, capture, item, descriptor, binary, view, rerender };
}

it("discards a pending selection offline and waits for a new click after reconnecting", async () => {
  const { invoke, view, rerender, capture, storage, draft } = setup();
  const panel = within(await screen.findByRole("region", { name: "Server previews" }));
  let finish!: () => void;
  invoke.mockImplementationOnce(() => new Promise(resolve => {
    finish = () => resolve({ status: 200, body: JSON.stringify(capture) });
  }));
  fireEvent.click(panel.getByText("Thumbnail"));
  rerender(view("offline"));
  expect(panel.getByText(/Preview unavailable/)).toBeVisible();
  rerender(view("online"));
  await act(async () => finish());
  expect(panel.getByText("Thumbnail")).toHaveAttribute("aria-expanded", "false");
  expect(panel.queryByRole("img")).toBeNull();
  expect(invoke).toHaveBeenCalledOnce();
  fireEvent.click(panel.getByText("Annotated PNG"));
  expect(await panel.findByRole("img", { name: "Annotated PNG" })).toBeVisible();
  expect(storage.snapshot()).toEqual([draft]);
});

it("offers retry after a stalled request and ignores its late response", async () => {
  const { invoke, capture } = setup();
  const panel = within(await screen.findByRole("region", { name: "Server previews" }));
  let finish!: () => void;
  invoke.mockImplementationOnce(() => new Promise(resolve => {
    finish = () => resolve({ status: 200, body: JSON.stringify(capture) });
  }));
  vi.useFakeTimers();
  try {
    fireEvent.click(panel.getByText("Thumbnail"));
    await act(async () => { await vi.advanceTimersByTimeAsync(15_000); });
    await act(async () => finish());
    expect(panel.getByText(/Preview unavailable/)).toBeVisible();
    expect(invoke).toHaveBeenCalledOnce();
  } finally {
    vi.useRealTimers();
  }
  fireEvent.click(panel.getByText("Retry preview"));
  expect(await panel.findByRole("img", { name: "Thumbnail" })).toBeVisible();
});

it("reads only selected server previews through the account proxy and preserves the uploaded original", async () => {
  const { invoke, storage, draft } = setup();
  const user = userEvent.setup();
  const panel = within(await screen.findByRole("region", { name: "Server previews" }));
  expect(panel.getByText(/original capture and annotations remain authoritative/)).toBeVisible();
  expect(invoke).not.toHaveBeenCalled();
  const button = panel.getByRole("button", { name: "Thumbnail" });
  button.focus();
  await user.keyboard("{Enter}");
  expect(await panel.findByRole("img", { name: "Thumbnail" })).toHaveAttribute("src", `data:image/png;base64,${rgba}`);
  const path = `/api/v1/artifacts/${thumb}/preview`;
  expect(invoke.mock.calls).toEqual([
    { path: `/api/v1/captures/${CAPTURE_ID}` }, { path: `${path}/descriptor` }, { path, response_binary: true },
  ].map(request => ["api_request", { owner, profileId: owner.profileId, request: { method: "GET", ...request } }]));
  await user.click(panel.getByRole("button", { name: "Annotated PNG" }));
  expect(await panel.findByRole("img", { name: "Annotated PNG" })).toHaveClass("max-w-full", "max-h-[30vh]");
  expect(invoke.mock.lastCall?.[1]?.request).toMatchObject({ path: `/api/v1/artifacts/${annotated}/preview` });
  await user.keyboard("{Escape}");
  expect(panel.queryByRole("img")).toBeNull();
  expect(panel.getByRole("button", { name: "Annotated PNG" })).toHaveFocus();
  expect(screen.getByTestId("capture-editor")).toBeVisible();
  expect(storage.snapshot()).toEqual([draft]);
  fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "edited" } });
  expect(screen.queryByText("Server previews")).toBeNull();
});

it("maps four actual frame times to the Czech 2×2 sheet, with a retry after decode failure", async () => {
  setup(true);
  const panel = within(await screen.findByRole("region", { name: "Náhledy ze serveru" }));
  const show = panel.getByRole("button", { name: "Přehled snímků videa" });
  expect(show).toHaveClass("max-w-full", "whitespace-normal", "h-auto");
  fireEvent.click(show);
  const image = await panel.findByRole("img");
  expect(image).toHaveAttribute("src", `data:image/png;base64,${rgb}`);
  expect(panel.getByRole("list")).toHaveClass("grid-cols-2");
  expect(panel.getAllByRole("listitem").map(li => li.textContent)).toEqual(["0 ms", "250 ms", "500 ms", "750 ms"]);
  fireEvent.error(image);
  expect(panel.getByText(/Náhled není dostupný/)).toBeVisible();
  expect(panel.queryByRole("list")).toBeNull();
  const retry = panel.getByRole("button", { name: "Načíst náhled znovu" });
  expect(retry).toHaveClass("max-w-full", "whitespace-normal", "h-auto");
  fireEvent.click(retry);
  expect(await panel.findByRole("img")).toBeVisible();
});

it.each([1000, 10_000])("shows a WebM frame at the measured endpoint (%i ms)", async duration => {
  const { item, capture, draft, storage } = setup(true);
  capture.media.duration_ms = duration;
  item.timestamps_ms = [0, 250, 500, duration];
  const panel = within(await screen.findByRole("region", { name: "Náhledy ze serveru" }));
  fireEvent.click(panel.getByRole("button"));
  expect(await panel.findByRole("img")).toBeVisible();
  expect(panel.getAllByRole("listitem").map(li => li.textContent)).toEqual(["0 ms", "250 ms", "500 ms", `${duration} ms`]);
  expect(storage.snapshot()).toEqual([draft]);
});

it.each([
  ["unavailable", 1, ({ capture }) => { capture.derivation.status = "unavailable"; }],
  ["wrong project", 1, ({ capture }) => { capture.project_id = PROJECT_ID_2; }],
  ["wrong source", 1, ({ item }) => { item.source_artifact_id = annotated; }],
  ["invalid timestamps", 1, ({ item }) => { item.timestamps_ms = [0, 1, 1, 2]; }],
  ["after last frame", 1, ({ item }) => { item.timestamps_ms = [0, 250, 500, 1001]; }],
  ["oversize", 1, ({ item }) => { item.size_bytes = 524289; }],
  ["foreign descriptor", 2, ({ descriptor }) => { descriptor.project_id = PROJECT_ID_2; }],
  ["bad digest", 3, ({ descriptor, item }) => { descriptor.sha256 = item.sha256 = `sha256:${"b".repeat(64)}`; }],
  ["wrong geometry", 3, ({ item }) => { item.width = 6; }],
  ["external URL", 3, ({ binary }) => { binary.body_base64 = "https://invalid.example/"; }],
] satisfies [string, number, (fixture: ReturnType<typeof setup>) => void][])("fails closed: %s", async (_, count, change) => {
  const fixture = setup(true);
  change(fixture);
  const panel = within(await screen.findByRole("region", { name: "Náhledy ze serveru" }));
  fireEvent.click(panel.getByRole("button"));
  expect(await panel.findByText(/Náhled není dostupný/)).toBeVisible();
  expect(panel.queryByRole("img")).toBeNull();
  expect(fixture.invoke).toHaveBeenCalledTimes(count);
});
