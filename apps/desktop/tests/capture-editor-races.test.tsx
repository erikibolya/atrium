import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { CaptureModule } from "../src/modules/capture";
import {
  DRAFT_ID, DRAFT_ID_2, FIXED_NOW, createFakeApi, createFakeProvider, createFakeStorage,
  defaultReceipt, makeDraft, makeRuntime,
} from "./p5_05_fakes";

function deferred() {
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  return { pending, release: () => act(async () => release()) };
}

function editor(uploaded: boolean, initialDraftId?: string, accountId?: string) {
  const original = makeDraft({
    summary: "First version", page_title: "First",
    ...(uploaded ? { upload_state: "uploaded", receipt: defaultReceipt() } : {}),
  });
  const other = makeDraft({ draft_id: DRAFT_ID_2, summary: "Second version", page_title: "Second" });
  const storage = createFakeStorage([original, other]);
  const api = createFakeApi();
  const provider = createFakeProvider();
  const onDirtyChange = vi.fn();
  const props = { accountId, api, provider, storage, initialDraftId, runtime: makeRuntime(), now: () => FIXED_NOW, onDirtyChange };
  const view = render(<CaptureModule {...props} />);
  return { ...view, ...props, original, other };
}

describe("Capture editor during local IO", () => {
  it("keeps all media acquisition controls locked while restoring from setup", async () => {
    const { provider, storage } = editor(false);
    const restore = await screen.findByRole("button", { name: "Restore: First" });
    const consent = await screen.findByRole("checkbox", { name: /record the selected source/ });
    fireEvent.click(consent);
    expect(screen.getByTestId("capture-video-start")).toBeEnabled();
    const gate = deferred();
    const load = storage.load.bind(storage);
    const reading = vi.spyOn(storage, "load").mockImplementationOnce(async id => {
      await gate.pending;
      return load(id);
    });
    fireEvent.click(restore);
    await waitFor(() => expect(reading).toHaveBeenCalledOnce());
    for (const id of ["capture-video-start", "capture-capture-button", "capture-import-button", "capture-import-input"]) {
      expect(screen.getByTestId(id)).toBeDisabled();
    }
    fireEvent.click(screen.getByTestId("capture-video-start"));
    await gate.release();
    expect(await screen.findByLabelText("Summary")).toHaveValue("First version");
    expect(provider.calls.startVideo).toHaveLength(0);
    expect(screen.queryByTestId("capture-recording-indicator")).toBeNull();
  });

  it("preserves newer typing and the original revision during an explicit slow restore", async () => {
    const { storage, other, onDirtyChange } = editor(false, DRAFT_ID);
    const summary = await screen.findByLabelText("Summary");
    const gate = deferred();
    const load = storage.load.bind(storage);
    const reading = vi.spyOn(storage, "load").mockImplementationOnce(async id => {
      await gate.pending;
      return load(id);
    });
    fireEvent.click(screen.getByRole("button", { name: "Restore: Second" }));
    await waitFor(() => expect(reading).toHaveBeenCalledOnce());
    fireEvent.change(summary, { target: { value: "Newer edit" } });
    await gate.release();
    expect(screen.getByLabelText("Summary")).toHaveValue("Newer edit");
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()).toEqual([expect.objectContaining({ draft_id: DRAFT_ID, summary: "Newer edit" }), other]);
  });

  it.each(["automatic", "save", "create-task"])(
    "keeps one copy when typing and changing projects during a slow %s fork", async mode => {
      const { storage, other, original, onDirtyChange, api } = editor(true, DRAFT_ID, mode === "automatic" ? undefined : "alice");
      const summary = await screen.findByLabelText("Summary");
      const gate = deferred();
      const save = storage.save.bind(storage);
      const writing = vi.spyOn(storage, "save").mockImplementationOnce(async (...args) => {
        await gate.pending;
        return save(...args);
      });
      fireEvent.change(summary, { target: { value: "First edit" } });
      if (mode !== "automatic") fireEvent.click(screen.getByTestId(`capture-${mode === "save" ? "save-draft" : "create-task"}`));
      await waitFor(() => expect(writing).toHaveBeenCalled());
      fireEvent.change(summary, { target: { value: "Second edit" } });
      fireEvent.change(summary, { target: { value: "Latest edit" } });
      fireEvent.change(document.getElementById("capture-project")!, { target: { value: "" } });
      await gate.release();
      expect(screen.getByLabelText("Summary")).toHaveValue("Latest edit");
      expect(document.getElementById("capture-project")).toHaveValue("");
      expect(onDirtyChange).toHaveBeenLastCalledWith(true);
      const copies = () => storage.snapshot().slice(2).filter(d => !d.idempotency_key.startsWith("capture-recovery:"));
      expect(copies()).toHaveLength(1);
      const { draft_id, idempotency_key } = copies()[0]!;
      expect(draft_id).not.toBe(DRAFT_ID);
      expect(idempotency_key).not.toBe(original.idempotency_key);
      fireEvent.click(screen.getByTestId("capture-save-draft"));
      await screen.findByText("Draft saved locally.");
      await waitFor(() => expect(storage.snapshot()).toHaveLength(3));
      expect(storage.snapshot()).toEqual([original, other, expect.objectContaining({
        draft_id, idempotency_key, summary: "Latest edit", project_id: null, upload_state: "local", receipt: null,
      })]);
      expect(onDirtyChange).toHaveBeenLastCalledWith(false);
      expect(api.calls.upload).toEqual([]);
      expect(api.calls.createTask).toEqual([]);
    },
  );

  it("uses the committed baseline when an edit is undone during Save", async () => {
    const { storage, original, onDirtyChange } = editor(false, DRAFT_ID);
    const summary = await screen.findByLabelText("Summary");
    const gate = deferred();
    const save = storage.save.bind(storage);
    const writing = vi.spyOn(storage, "save").mockImplementationOnce(async (...args) => {
      await gate.pending;
      return save(...args);
    });
    fireEvent.change(summary, { target: { value: "On disk" } });
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await waitFor(() => expect(writing).toHaveBeenCalledOnce());
    fireEvent.change(summary, { target: { value: original.summary } });
    await gate.release();
    expect(storage.snapshot()[0]?.summary).toBe("On disk");
    expect(screen.getByLabelText("Summary")).toHaveValue(original.summary);
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    fireEvent.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(storage.snapshot()[0]?.summary).toBe(original.summary);
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);
  });
});
