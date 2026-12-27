import { describe, expect, it, vi } from "vitest";
import {
  CaptureQueue,
  type CaptureUploadResult,
  type DesktopCaptureDraft,
} from "../src/modules/capture";
import {
  DRAFT_ID, DRAFT_ID_2, FIXED_NOW, apiError, createFakeApi, createFakeStorage, defaultReceipt,
  makeDraft, makeRuntime,
} from "./p5_05_fakes";

function gate<T = void>() {
  let release!: (value: T | PromiseLike<T>) => void;
  const ready = new Promise<T>(resolve => { release = resolve; });
  return { ready, release };
}

function setup(initial: DesktopCaptureDraft[] = [makeDraft({ upload_state: "queued" })]) {
  const storage = createFakeStorage(initial);
  const runtime = makeRuntime();
  const started = gate();
  const reply = gate<CaptureUploadResult>();
  const api = createFakeApi({ async upload() { started.release(); return reply.ready; } });
  const open = (client = api) => new CaptureQueue({
    storage, api: client, getContext: () => runtime, now: () => FIXED_NOW, autoSchedule: false,
  });
  const queue = open();
  return { queue, storage, api, runtime, started, reply, open };
}

describe("Capture: only a durable draft revision may be sent or receive a receipt", () => {
  it.each(["enqueue", "queued", "reserving"] as const)(
    "retries a failed cancellation during %s without sending the old draft",
    async stage => {
      const { queue, storage, api, reply, open } = setup([
        makeDraft({ upload_state: stage === "enqueue" ? "local" : "queued" }),
      ]);
      await queue.init();
      const saving = gate();
      const proceed = gate();
      const save = storage.save.bind(storage);
      const writes = vi.spyOn(storage, "save");
      if (stage !== "queued") {
        writes.mockImplementationOnce(async (...args) => {
          saving.release();
          await proceed.ready;
          return save(...args);
        });
      }
      writes.mockRejectedValueOnce(new Error("locked"));
      reply.release({ receipt: defaultReceipt() });
      if (stage === "enqueue") {
        let current = true;
        const enqueuing = queue.enqueue(makeDraft(), () => current);
        await saving.ready;
        current = false;
        proceed.release();
        await expect(enqueuing).rejects.toMatchObject({ code: "storage_error" });
      } else if (stage === "reserving") {
        const sending = queue.flush();
        await saving.ready;
        const cancellation = queue.cancel(DRAFT_ID);
        proceed.release();
        await Promise.all([sending, cancellation]);
      } else {
        await expect(queue.cancel(DRAFT_ID)).rejects.toMatchObject({ code: "storage_error" });
      }
      expect(queue.getSnapshot()).toMatchObject({ storageError: "storage_error", canRetryStorage: true });
      expect(api.calls.upload).toEqual([]);
      await queue.retryStorage();
      expect(api.calls.upload).toEqual([]);
      expect(storage.snapshot()[0]?.upload_state).toBe("local");
      expect(queue.getSnapshot()).toMatchObject({ storageError: null, canRetryStorage: false });
      const restarted = open();
      await restarted.init();
      await restarted.flush();
      expect(api.calls.upload).toEqual([]);
    },
  );

  it("keeps a cancelled upload on hold even if a later local retry fails again", async () => {
    const { queue, api, storage, reply } = setup();
    await queue.init();
    reply.release({ receipt: defaultReceipt() });
    vi.spyOn(storage, "save").mockRejectedValueOnce(new Error("locked")).mockRejectedValueOnce(new Error("locked"));
    await expect(queue.cancel(DRAFT_ID)).rejects.toMatchObject({ code: "storage_error" });
    await queue.flush();
    expect(api.calls.upload).toEqual([]);
    expect(queue.getSnapshot().canRetryStorage).toBe(true);
    await queue.flush();
    expect(storage.snapshot()[0]?.upload_state).toBe("local");
    expect(api.calls.upload).toEqual([]);
  });

  it("reloads the stored revision on explicit restore without losing a pending receipt", async () => {
    const { queue, api, storage, reply } = setup();
    await queue.init();
    const save = storage.save.bind(storage);
    vi.spyOn(storage, "save").mockImplementationOnce(save).mockRejectedValueOnce(new Error("locked"));
    reply.release({ receipt: defaultReceipt() });
    await queue.flush();
    const restored = await queue.reloadDraft(DRAFT_ID);
    expect(restored).toMatchObject({ upload_state: "uploaded", receipt: defaultReceipt() });
    await queue.flush();
    expect(storage.snapshot()[0]).toEqual(restored);
    expect(api.calls.upload).toHaveLength(1);
  });

  it("reload during HTTP does not detach the pending response from the active revision", async () => {
    const { queue, api, storage, started, reply } = setup();
    await queue.init();
    const sending = queue.flush();
    await started.ready;
    expect((await queue.reloadDraft(DRAFT_ID))?.upload_state).toBe("uploading");
    reply.release({ receipt: defaultReceipt() });
    await sending;
    expect(storage.snapshot()[0]).toMatchObject({ upload_state: "uploaded", receipt: defaultReceipt() });
    expect(api.calls.upload).toHaveLength(1);
  });

  it("retries a failed read even when the editor already has a cached revision", async () => {
    const { queue, storage, api } = setup([makeDraft()]);
    await queue.init();
    const reads = vi.spyOn(storage, "load").mockRejectedValueOnce(new Error("locked"));
    await expect(queue.reloadDraft(DRAFT_ID)).rejects.toMatchObject({ code: "storage_error" });
    expect(queue.getSnapshot().canRetryStorage).toBe(true);
    await queue.retryStorage();
    expect(reads).toHaveBeenCalledTimes(2);
    expect(queue.getSnapshot()).toMatchObject({ storageError: null, canRetryStorage: false });
    expect(queue.getSnapshot().drafts).toEqual(storage.snapshot());
    expect(api.calls.upload).toEqual([]);
  });

  it("does not silently replace a failed read with a different window's edits on storage retry", async () => {
    const { queue, storage, api } = setup([makeDraft()]);
    await queue.init();
    vi.spyOn(storage, "load").mockRejectedValueOnce(new Error("locked"));
    await expect(queue.reloadDraft(DRAFT_ID)).rejects.toMatchObject({ code: "storage_error" });
    const remote = makeDraft({ summary: "Other window" });
    storage.seed([remote]);
    await queue.retryStorage();
    expect(queue.getSnapshot()).toMatchObject({ storageError: "draft_changed", canRetryStorage: false });
    expect(queue.getSnapshot().drafts[0]?.summary).toBe("");
    await expect(queue.reloadDraft(DRAFT_ID)).resolves.toEqual(remote);
    expect(api.calls.upload).toEqual([]);
  });

  it("keeps an unrelated replacement out of the editor when a reservation conflicts", async () => {
    const { queue, api, storage, reply } = setup();
    await queue.init();
    const latest = makeDraft({ summary: "Other version", upload_state: "uploaded", receipt: defaultReceipt() });
    storage.seed([latest]);
    reply.release({ receipt: defaultReceipt() });
    await queue.flush();
    expect(queue.getSnapshot().storageError).toBe("draft_changed");
    expect(queue.getSnapshot().drafts[0]?.receipt).toBeNull();
    expect(api.calls.upload).toEqual([]);
    await expect(queue.reloadDraft(DRAFT_ID)).resolves.toEqual(latest);
    expect(queue.getSnapshot().storageError).toBeNull();
  });

  it("does not resend an already receipted draft with a corrupt queue state", async () => {
    const invalid = makeDraft({ upload_state: "queued", receipt: defaultReceipt() });
    const { queue, storage, api, reply } = setup([invalid]);
    reply.release({ receipt: defaultReceipt() });
    await queue.init();
    await queue.flush();
    expect(api.calls.upload).toEqual([]);
    expect(storage.snapshot()).toEqual([invalid]);
    expect(queue.getSnapshot().drafts).toEqual([]);
    expect(queue.getSnapshot().storageError).toBeTruthy();
  });

  it("does not send an older version after another window already finished it", async () => {
    const { queue, storage, open, reply } = setup();
    const secondApi = createFakeApi();
    const second = open(secondApi);
    await Promise.all([queue.init(), second.init()]);
    reply.release({ receipt: defaultReceipt() });
    await queue.flush();
    await second.flush();
    expect(secondApi.calls.upload).toEqual([]);
    expect(second.getSnapshot().drafts).toEqual(storage.snapshot());
    expect(second.getSnapshot().storageError).toBeNull();
  });

  it("a rejected retry cannot keep a stale receipt write pending if another window resolved it", async () => {
    const { queue, storage, api, reply } = setup();
    await queue.init();
    const save = storage.save.bind(storage);
    vi.spyOn(storage, "save").mockImplementationOnce(save).mockRejectedValueOnce(new Error("disk full"));
    reply.release({ receipt: defaultReceipt() });
    await queue.flush();
    expect(queue.getSnapshot().canRetryStorage).toBe(true);
    const saved = storage.snapshot()[0]!;
    storage.seed([{ ...saved, upload_state: "uploaded", receipt: defaultReceipt() }]);
    await queue.retryStorage();
    expect(queue.getSnapshot().drafts).toEqual(storage.snapshot());
    expect(queue.getSnapshot().storageError).toBeNull();
    expect(queue.getSnapshot().canRetryStorage).toBe(false);
    expect(api.calls.upload).toHaveLength(1);
  });

  it.each(["success", "failure"])("preserves edits to an in-flight draft after a late %s", async outcome => {
    const { queue, reply, started, api, storage } = setup();
    await queue.init();
    const sending = queue.flush();
    await started.ready;
    const edit = await queue.editDraft(DRAFT_ID, { summary: "Review the second screen" });
    if (outcome === "success") reply.release({ receipt: defaultReceipt() });
    else reply.release(Promise.reject(apiError(503, "network_error")));
    await sending;
    expect(edit.forked).toBe(true);
    expect(edit.draft.draft_id).not.toBe(DRAFT_ID);
    expect(edit.draft.idempotency_key).not.toBe(api.calls.upload[0]!.idempotency_key);
    expect(storage.snapshot().find(item => item.draft_id === DRAFT_ID)).toMatchObject({
      upload_state: outcome === "success" ? "uploaded" : "queued",
      summary: "",
      receipt: outcome === "success" ? defaultReceipt() : null,
    });
    const savedEdit = storage.snapshot().find(item => item.draft_id === edit.draft.draft_id);
    expect(savedEdit).toMatchObject({ upload_state: "local", summary: "Review the second screen", receipt: null });
    expect(queue.getSnapshot().drafts).toContainEqual(savedEdit);
  });

  it.each(["success", "failure"])("does not revive a deleted draft after %s", async outcome => {
    const { queue, storage, started, reply } = setup();
    await queue.init();
    const sending = queue.flush();
    await started.ready;
    await queue.deleteDraft(DRAFT_ID);
    if (outcome === "success") reply.release({ receipt: defaultReceipt() });
    else reply.release(Promise.reject(apiError(403, "forbidden")));
    await sending;
    expect(storage.snapshot()).toEqual([]);
    expect(queue.getSnapshot().drafts).toEqual([]);
  });

  it("never attaches a delayed receipt to a replacement with the same id", async () => {
    const { queue, storage, started, reply } = setup();
    await queue.init();
    const sending = queue.flush();
    await started.ready;
    await queue.deleteDraft(DRAFT_ID);
    const replacement = await queue.saveLocal(makeDraft({ summary: "New draft" }));
    reply.release({ receipt: defaultReceipt() });
    await sending;
    expect(storage.snapshot()).toEqual([replacement]);
    expect(queue.getSnapshot().drafts).toEqual([replacement]);
  });

  it.each(["cancel", "delete", "edit", "sign-out", "dispose"])(
    "rechecks %s requested while the upload marker is being written",
    async change => {
      const { queue, api, storage, runtime, reply } = setup();
      await queue.init();
      const writing = gate();
      const resume = gate();
      const save = storage.save.bind(storage);
      vi.spyOn(storage, "save").mockImplementationOnce(async (...args) => {
        writing.release();
        await resume.ready;
        return save(...args);
      });
      reply.release({ receipt: defaultReceipt() });
      const sending = queue.flush();
      await writing.ready;
      let action: Promise<unknown> | undefined;
      if (change === "cancel") action = queue.cancel(DRAFT_ID);
      if (change === "delete") action = queue.deleteDraft(DRAFT_ID);
      if (change === "edit") action = queue.editDraft(DRAFT_ID, { summary: "Unsynced edit" });
      if (change === "sign-out") runtime.authStatus = "signed_out";
      if (change === "dispose") queue.dispose();
      resume.release();
      await Promise.all([sending, action]);
      expect(api.calls.upload).toEqual([]);
      if (change === "delete") expect(storage.snapshot()).toEqual([]);
      else {
        expect(storage.snapshot()).toHaveLength(1);
        expect(storage.snapshot()[0]).toMatchObject({
          draft_id: DRAFT_ID, receipt: null, summary: change === "edit" ? "Unsynced edit" : "",
          upload_state: change === "edit" || change === "cancel" ? "local" : "queued",
        });
      }
    },
  );

  it("a second queue sees the upload in progress and cannot take it over", async () => {
    const { queue, started, reply, open, storage } = setup();
    await queue.init();
    const sending = queue.flush();
    await started.ready;
    const secondApi = createFakeApi();
    const second = open(secondApi);
    await second.init();
    await second.flush();
    expect(secondApi.calls.upload).toEqual([]);
    expect(second.getSnapshot().drafts[0]?.upload_state).toBe("uploading");
    reply.release({ receipt: defaultReceipt() });
    await sending;
    expect(storage.snapshot()[0]?.receipt).toEqual(defaultReceipt());
    await second.flush();
    expect(second.getSnapshot().drafts).toEqual(storage.snapshot());
    expect(secondApi.calls.upload).toEqual([]);
  });

  it("two windows which loaded a queued draft before either sent it upload only once", async () => {
    const { queue, open, started, reply, storage } = setup();
    const secondApi = createFakeApi();
    const second = open(secondApi);
    await Promise.all([queue.init(), second.init()]);
    const sending = queue.flush();
    await started.ready;
    await second.flush();
    reply.release({ receipt: defaultReceipt() });
    await sending;
    expect(secondApi.calls.upload).toEqual([]);
    expect(storage.snapshot()[0]).toMatchObject({ upload_state: "uploaded", receipt: defaultReceipt() });
  });

  it("refuses a stale edit and delete even when the timestamps did not change", async () => {
    const { queue, storage, open } = setup([makeDraft()]);
    const other = open();
    await Promise.all([queue.init(), other.init()]);
    const { draft } = await queue.editDraft(DRAFT_ID, { summary: "First window" });
    await expect(other.editDraft(DRAFT_ID, { summary: "Second window" })).rejects.toMatchObject({ code: "draft_changed" });
    await expect(other.deleteDraft(DRAFT_ID)).rejects.toMatchObject({ code: "draft_changed" });
    expect(storage.snapshot()).toEqual([draft]);
  });

  it.each(["save", "edit", "delete", "enqueue", "cancel", "retry"])(
    "never shows %s as completed if persistence fails",
    async action => {
      const draft = makeDraft({ upload_state: action === "cancel" ? "queued" : "local" });
      const { queue, storage, api } = setup(action === "save" ? [] : [draft]);
      await queue.init();
      const before = queue.getSnapshot().drafts;
      vi.spyOn(storage, action === "delete" ? "delete" : "save").mockRejectedValueOnce(new Error("disk full"));
      const operation = {
        save: () => queue.saveLocal(draft), edit: () => queue.editDraft(DRAFT_ID, { summary: "New version" }),
        enqueue: () => queue.enqueue(draft), delete: () => queue.deleteDraft(DRAFT_ID),
        cancel: () => queue.cancel(DRAFT_ID), retry: () => queue.retry(DRAFT_ID),
      }[action]!;
      await expect(operation()).rejects.toMatchObject({ code: "storage_error" });
      expect(queue.getSnapshot().drafts).toEqual(before);
      expect(storage.snapshot()).toEqual(before);
      expect(queue.getSnapshot().storageError).toBe("storage_error");
      expect(api.calls.upload).toEqual([]);
    },
  );

  it("never sends without a saved uploading state and retries a failed receipt write locally", async () => {
    const { queue, api, storage, reply } = setup();
    await queue.init();
    reply.release({ receipt: defaultReceipt() });
    const save = storage.save.bind(storage);
    const saves = vi.spyOn(storage, "save").mockRejectedValueOnce(new Error("disk full"));
    await queue.flush();
    expect(api.calls.upload).toEqual([]);
    expect(queue.getSnapshot().storageError).toBe("storage_error");
    expect(storage.snapshot()[0]?.upload_state).toBe("queued");
    saves.mockImplementationOnce(save).mockRejectedValueOnce(new Error("disk full"));
    await queue.flush();
    expect(api.calls.upload).toHaveLength(1);
    expect(queue.getSnapshot().storageError).toBe("storage_error");
    expect(queue.getSnapshot().drafts[0]?.receipt).toBeNull();
    expect(storage.snapshot()[0]?.upload_state).toBe("uploading");
    await queue.flush();
    expect(queue.getSnapshot().storageError).toBeNull();
    expect(api.calls.upload).toHaveLength(1);
    expect(storage.snapshot()[0]?.receipt).toEqual(defaultReceipt());
  });

  it("imports a colliding bundle as a copy without replacing the original receipt", async () => {
    const original = makeDraft({ upload_state: "uploaded", receipt: defaultReceipt() });
    const { queue, storage } = setup([original]);
    await queue.init();
    await queue.upsertMany([makeDraft({ summary: "From another device" })]);
    expect(storage.snapshot()).toContainEqual(original);
    const copy = storage.snapshot().find(item => item.draft_id !== DRAFT_ID);
    expect(copy).toMatchObject({ summary: "From another device", upload_state: "local", receipt: null });
    expect(copy?.idempotency_key).not.toBe(original.idempotency_key);
  });

  it("leaves no partial import when a later draft exceeds the disk quota", async () => {
    const { queue, storage } = setup([]);
    await queue.init();
    const save = storage.save.bind(storage);
    vi.spyOn(storage, "save").mockImplementationOnce(save)
      .mockRejectedValueOnce(apiError(0, "draft_quota_exceeded", { status: null }));
    await expect(queue.upsertMany([makeDraft(), makeDraft({ draft_id: DRAFT_ID_2 })]))
      .rejects.toMatchObject({ code: "draft_quota_exceeded" });
    expect(storage.snapshot()).toEqual([]);
    expect(queue.getSnapshot().drafts).toEqual([]);
  });

  it("warns when rollback cannot remove a copy changed by another window", async () => {
    const { queue, storage, api } = setup([]);
    await queue.init();
    const save = storage.save.bind(storage);
    vi.spyOn(storage, "save").mockImplementationOnce(save).mockImplementationOnce(async () => {
      storage.seed([{ ...storage.snapshot()[0]!, summary: "Other window" }]);
      throw new Error("locked");
    });
    await expect(queue.upsertMany([makeDraft(), makeDraft({ draft_id: DRAFT_ID_2 })]))
      .rejects.toMatchObject({ code: "draft_import_partial" });
    expect(storage.snapshot()).toMatchObject([{ summary: "Other window", upload_state: "local" }]);
    expect(queue.getSnapshot().drafts).toEqual(storage.snapshot());
    expect(api.calls.upload).toEqual([]);
  });
});
