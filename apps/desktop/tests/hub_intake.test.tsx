import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { BoardView } from "../src/modules/hub/BoardView";
import { TaskCreateDialog } from "../src/modules/hub/TaskCreateDialog";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { derivePermissions, type HubPermissions } from "../src/modules/hub/permissions";
import { HubApiError } from "../src/modules/hub/types";
import { createFakeHubApi, makeSession, makeTask, PROJECT_ID } from "./p6_03_fakes";

afterEach(() => vi.restoreAllMocks());

function delayedFiles() {
  const pending = new Map<string, FileReader>();
  vi.spyOn(FileReader.prototype, "readAsDataURL").mockImplementation(function (this: FileReader, file: Blob) {
    pending.set((file as File).name, this);
  });
  return async (name: string, bytes: string | null) => {
    const reader = pending.get(name)!;
    expect(reader).toBeDefined();
    await act(async () => {
      if (bytes === null) reader.dispatchEvent(new ProgressEvent("error"));
      else {
        Object.defineProperty(reader, "result", { value: `data:text/plain;base64,${btoa(bytes)}` });
        reader.dispatchEvent(new ProgressEvent("load"));
      }
    });
  };
}

async function composer() {
  const api = createFakeHubApi();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const user = userEvent.setup({ delay: null });
  const session = makeSession();
  const permissions = derivePermissions(session, { id: PROJECT_ID, status: "active" });
  const board = (changes: Partial<HubPermissions>, account = session.account.id, project = PROJECT_ID, transport = api) =>
    <QueryClientProvider client={client}>
      <HubI18nProvider locale="en">
        <BoardView api={transport} projectId={project} currentAccountId={account}
          permissions={{ ...permissions, ...changes }} onSelectTask={() => undefined} />
      </HubI18nProvider>
    </QueryClientProvider>;
  const view = render(board({}));
  const open = async () => {
    await user.click(await screen.findByRole("button", { name: "New task" }));
    return within(await screen.findByRole("dialog", { name: "New task" }));
  };
  const dialog = await open();
  await user.type(dialog.getByLabelText("Message"), "Check receipts");
  return {
    api, user, open, dialog,
    replaceClient: () => view.rerender(board({}, undefined, undefined, createFakeHubApi())),
    change: (rights: Partial<HubPermissions>, account?: string, project?: string) =>
      view.rerender(board(rights, account, project)),
  };
}

function text(name: string) {
  return new File([name], name, { type: "text/plain" });
}

describe("Hub task composer", () => {
  it("confirms the original backlog task in Czech after a lost response", async () => {
    const api = createFakeHubApi();
    const user = userEvent.setup({ delay: null });
    const created = vi.fn();
    const submit = vi.spyOn(api, "createTask").mockRejectedValue(new HubApiError(504));
    const receipt = makeTask({ project_id: PROJECT_ID, status: "backlog", kind: "implementation" });
    const replay = vi.fn(async () => receipt).mockRejectedValueOnce(new HubApiError(404));
    api.replayTask = replay;
    render(<HubI18nProvider locale="cs">
      <TaskCreateDialog api={api} projectId={PROJECT_ID} canWrite canQueue={false}
        onCreated={created} onClose={() => undefined} />
    </HubI18nProvider>);
    await user.type(screen.getByLabelText("Zpráva"), "Účtenky");
    await user.click(screen.getByRole("button", { name: "Uložit bez spuštění" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/zkontrolujte tabuli/);
    await user.click(screen.getByRole("button", { name: "Ověřit odeslání" }));
    expect(created).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Uložit bez spuštění" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Ověřit odeslání" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Ověřit odeslání" }));
    expect(created).toHaveBeenCalledWith(receipt);
    expect(replay.mock.calls).toEqual([...submit.mock.calls, ...submit.mock.calls]);
    expect(submit).toHaveBeenCalledTimes(1);
  });

  it("checks a lost intake once, without rereading files or resending the create", async () => {
    const finish = delayedFiles();
    const { api, dialog, user } = await composer();
    await user.upload(dialog.getByLabelText("Attach files"), text("private.txt"));
    await finish("private.txt", "secret");
    const create = api.createIntake;
    let receipt!: Awaited<ReturnType<typeof create>>;
    const submit = vi.fn(async (...args: Parameters<typeof create>) => {
      receipt = await create(...args);
      throw new TypeError("disconnected");
    });
    api.createIntake = submit;
    const replay = vi.fn(async () => receipt);
    api.replayIntake = replay;
    await user.dblClick(dialog.getByRole("button", { name: "Send to Aria" }));
    const check = await dialog.findByRole("button", { name: "Check submission" });
    expect(dialog.getByLabelText("Message")).toBeDisabled();
    expect(dialog.getByRole("button", { name: "Remove private.txt" })).toBeDisabled();
    expect(replay).not.toHaveBeenCalled();
    expect(submit).toHaveBeenCalledWith(PROJECT_ID, { message: "Check receipts",
      attachments: [{ filename: "private.txt", data_base64: btoa("secret") }] }, expect.stringMatching(/.+/));
    await user.dblClick(check);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(replay.mock.calls).toEqual(submit.mock.calls);
    expect(submit).toHaveBeenCalledTimes(1);
    expect(FileReader.prototype.readAsDataURL).toHaveBeenCalledTimes(1);
    expect(api.state.artifacts).toHaveLength(1);
  });

  it("can check again after a 404 before the original intake commits", async () => {
    const { api, dialog, user } = await composer();
    const create = api.createIntake;
    const submit = vi.spyOn(api, "createIntake").mockRejectedValue(new HubApiError(504));
    let receipt: Awaited<ReturnType<typeof create>> | undefined;
    const replay = vi.fn(async () => {
      if (!receipt) throw new HubApiError(404);
      return receipt;
    });
    api.replayIntake = replay;
    const send = dialog.getByRole("button", { name: "Send to Aria" });
    await user.upload(dialog.getByLabelText("Attach files"), text("private.txt"));
    await waitFor(() => expect(send).toBeEnabled());
    await user.click(send);
    const check = await dialog.findByRole("button", { name: "Check submission" });
    await user.click(check);
    expect(dialog.getByRole("button", { name: "Check submission" })).toBeEnabled();
    expect(send).toBeDisabled();
    expect(replay).toHaveBeenCalledTimes(1);
    receipt = await create(...submit.mock.calls[0]!);
    await user.click(dialog.getByRole("button", { name: "Check submission" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(replay.mock.calls).toEqual([...submit.mock.calls, ...submit.mock.calls]);
    expect(submit).toHaveBeenCalledTimes(1);
    expect(api.state.artifacts).toHaveLength(1);
  });

  it.each([401, 403, "permission", "deadline", "rollback"])("discards the frozen attachment after %s", async reason => {
    const { api, dialog, user, change } = await composer();
    const start = Date.now();
    const clock = vi.spyOn(Date, "now").mockReturnValue(start);
    const replay = vi.fn().mockRejectedValue(new HubApiError(typeof reason === "number" ? reason : 404));
    api.replayIntake = replay;
    api.failNext.createIntake = new HubApiError(502);
    const send = dialog.getByRole("button", { name: "Send to Aria" });
    await user.upload(dialog.getByLabelText("Attach files"), text("private.txt"));
    await waitFor(() => expect(send).toBeEnabled());
    await user.click(send);
    const check = await dialog.findByRole("button", { name: "Check submission" });
    if (typeof reason === "number") await user.click(check);
    else if (reason === "permission") {
      change({ canQueueTask: false });
      change({});
    } else {
      clock.mockReturnValue(start + 23 * 3600_000 - 1);
      act(() => { window.dispatchEvent(new Event("focus")); });
      expect(check).toBeEnabled();
      expect(dialog.getByText("private.txt")).toBeVisible();
      clock.mockReturnValue(reason === "deadline" ? start + 23 * 3600_000 : start - 1);
      act(() => { window.dispatchEvent(new Event("focus")); });
      clock.mockReturnValue(start);
    }
    expect(dialog.queryByText("private.txt")).toBeNull();
    expect(dialog.getByRole("alert")).toHaveTextContent(/Board/);
    expect(dialog.getByRole("button", { name: "Cancel" })).toBeEnabled();
    for (const name of ["Check submission", "Send to Aria", "Save to backlog"]) {
      expect(dialog.getByRole("button", { name })).toBeDisabled();
    }
    expect(replay).toHaveBeenCalledTimes(typeof reason === "number" ? 1 : 0);
    expect(api.calls.filter(c => c.method === "createIntake")).toHaveLength(1);
  });

  it("expires a pending check on the timer without requiring interaction or a reply", async () => {
    const { api, dialog } = await composer();
    api.failNext.createIntake = new HubApiError(504);
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    api.replayIntake = async () => {
      await pending;
      throw new HubApiError(404);
    };
    vi.useFakeTimers({ toFake: ["Date", "performance", "setTimeout", "clearTimeout"] });
    try {
      await act(async () => { fireEvent.click(dialog.getByRole("button", { name: "Send to Aria" })); });
      fireEvent.click(dialog.getByRole("button", { name: "Check submission" }));
      act(() => { vi.advanceTimersByTime(23 * 3600_000 - 1); });
      expect(dialog.getByLabelText("Message")).toHaveValue("Check receipts");
      expect(dialog.getByRole("button", { name: "Cancel" })).toBeDisabled();
      act(() => { vi.advanceTimersByTime(1); });
      expect(dialog.getByLabelText("Message")).toHaveValue("");
      expect(dialog.getByRole("button", { name: "Cancel" })).toBeEnabled();
      await act(async () => finish());
      expect(dialog.getByRole("button", { name: "Check submission" })).toBeDisabled();
      expect(dialog.getByRole("button", { name: "Save to backlog" })).toBeDisabled();
    } finally {
      vi.useRealTimers();
    }
  });

  it.each(["create", "check"])("ignores a late %s result at exactly 23 hours", async mode => {
    const { api, dialog, user } = await composer();
    const start = Date.now();
    const clock = vi.spyOn(Date, "now").mockReturnValue(start);
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    const late = async () => {
      await pending;
      return { task: makeTask({ project_id: PROJECT_ID, status: "ready", kind: "implementation" }), artifacts: [] };
    };
    if (mode === "create") api.createIntake = late;
    else api.failNext.createIntake = new HubApiError(504);
    api.replayIntake = late;
    await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
    if (mode === "check") await user.click(await dialog.findByRole("button", { name: "Check submission" }));
    clock.mockReturnValue(start + 23 * 3600_000);
    await act(async () => finish());
    expect(screen.queryByText("Task created")).toBeNull();
    expect(dialog.getByRole("alert")).toHaveTextContent(/Board/);
    expect(dialog.getByLabelText("Message")).toHaveValue("");
  });

  it.each([403, 404, 503, "mismatch"])("keeps both writes locked after backlog check: %s", async failure => {
    const { api, dialog, user, open } = await composer();
    const submit = vi.spyOn(api, "createTask").mockRejectedValue(new HubApiError(408));
    const replay = vi.fn(async () => {
      if (typeof failure === "number") throw new HubApiError(failure);
      return makeTask({ project_id: "other", status: "backlog" });
    });
    api.replayTask = replay;
    const save = dialog.getByRole("button", { name: "Save to backlog" });
    await user.click(save);
    await user.click(await dialog.findByRole("button", { name: "Check submission" }));
    expect(dialog.getByRole("alert")).toHaveTextContent(/Board/);
    if (failure === 403) expect(dialog.getByRole("button", { name: "Check submission" })).toBeDisabled();
    expect(save).toBeDisabled();
    expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled();
    expect(replay.mock.calls).toEqual(submit.mock.calls);
    expect(submit).toHaveBeenCalledTimes(1);
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    const fresh = await open();
    await user.type(fresh.getByLabelText("Message"), "Check receipts");
    await user.click(fresh.getByRole("button", { name: "Save to backlog" }));
    expect(submit.mock.calls[1]?.[2]).not.toBe(submit.mock.calls[0]?.[2]);
  });

  it("ignores a late receipt after changing the account during a check", async () => {
    const { api, dialog, user, change, open } = await composer();
    let finish!: () => void;
    const waiting = new Promise<void>(resolve => { finish = resolve; });
    api.failNext.createIntake = new HubApiError(502);
    api.replayIntake = async () => {
      await waiting;
      return { task: makeTask({ project_id: PROJECT_ID, status: "ready", kind: "implementation" }), artifacts: [] };
    };
    await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
    await user.click(await dialog.findByRole("button", { name: "Check submission" }));
    change({}, "new-author");
    const fresh = await open();
    await user.type(fresh.getByLabelText("Message"), "Other draft");
    await act(async () => finish());
    expect(fresh.getByLabelText("Message")).toHaveValue("Other draft");
    expect(screen.queryByText("Task created")).toBeNull();
  });

  it.each(["deadline", "permission", "account", "project"])("stops a check after a change of %s", async reason => {
    const { api, dialog, user, change } = await composer();
    const replay = vi.fn();
    api.replayIntake = replay;
    api.failNext.createIntake = new HubApiError(502);
    await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
    const check = await dialog.findByRole("button", { name: "Check submission" });
    if (reason === "deadline") vi.spyOn(Date, "now").mockReturnValue(Date.now() + 23 * 3600_000);
    if (reason === "permission") {
      change({ canQueueTask: false });
      change({});
    }
    if (reason === "account") change({}, "other");
    if (reason === "project") change({}, undefined, "other");
    await user.click(check);
    expect(replay).not.toHaveBeenCalled();
    expect(api.calls.filter(c => c.method === "createIntake")).toHaveLength(1);
  });

  it("discards private text and pending files when the API client changes at the same project and account", async () => {
    const finish = delayedFiles();
    const { user, dialog, open, replaceClient } = await composer();
    await user.upload(dialog.getByLabelText("Attach files"), text("private.txt"));
    replaceClient();
    expect(screen.queryByRole("dialog")).toBeNull();
    const fresh = await open();
    await finish("private.txt", "secret");
    expect(fresh.getByLabelText("Message")).toHaveValue("");
    expect(fresh.queryByText("private.txt")).toBeNull();
  });

  it("reserves each selected file immediately, waits for all reads and sends them in selection order", async () => {
    const finish = delayedFiles();
    const { user, dialog, api } = await composer();
    const files = dialog.getByLabelText("Attach files");
    const send = dialog.getByRole("button", { name: "Send to Aria" });
    await user.upload(files, text("first.txt"));
    expect(send).toBeDisabled();
    expect(dialog.queryByRole("button", { name: "Save to backlog" })).not.toBeInTheDocument();
    expect(dialog.getByText("first.txt")).toBeVisible();
    await user.upload(files, text("second.txt"));
    await finish("second.txt", "second.txt");
    expect(send).toBeDisabled();
    await user.click(send);
    expect(api.state.artifacts).toHaveLength(0);
    await finish("first.txt", "first.txt");
    await user.click(send);
    expect(await screen.findByText("Check receipts")).toBeVisible();
    expect(api.state.artifacts.map(item => item.filename)).toEqual(["first.txt", "second.txt"]);
    expect(api.calls.filter(c => c.method === "createIntake").map(c => c.args[1])).toEqual([
      { message: "Check receipts", attachments: ["first.txt", "second.txt"].map(filename =>
        ({ filename, data_base64: btoa(filename) })) },
    ]);
  });

  it("keeps a failed file visible and blocks sending until it is removed", async () => {
    const finish = delayedFiles();
    const { user, dialog, api } = await composer();
    await user.upload(dialog.getByLabelText("Attach files"), text("missing.txt"));
    await finish("missing.txt", null);
    expect(dialog.getByRole("alert")).toHaveTextContent("Could not read missing.txt.");
    expect(dialog.queryByRole("button", { name: "Check submission" })).toBeNull();
    expect(api.calls.some(c => c.method === "createIntake")).toBe(false);
    expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled();
    await user.click(dialog.getByRole("button", { name: "Remove missing.txt" }));
    expect(dialog.queryByRole("alert")).not.toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Save to backlog" }));
    expect(await screen.findByText("Check receipts")).toBeVisible();
    expect(api.state.board.items[0]?.status).toBe("backlog");
    expect(api.state.artifacts).toHaveLength(0);
  });

  it("counts pending reads against the five-file limit and ignores results for removed files", async () => {
    const finish = delayedFiles();
    const { user, dialog, api } = await composer();
    const files = dialog.getByLabelText("Attach files");
    for (let i = 0; i < 6; i++) await user.upload(files, text(`${i}.txt`));
    expect(dialog.getByRole("alert")).toHaveTextContent("at most 5 files");
    expect(dialog.getAllByTestId("hub-new-task-attachment")).toHaveLength(5);
    expect(dialog.queryByText("5.txt")).not.toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Remove 2.txt" }));
    for (let i = 0; i < 5; i++) await finish(`${i}.txt`, `${i}.txt`);
    await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
    expect(await screen.findByText("Check receipts")).toBeVisible();
    expect(api.state.artifacts.map(a => a.filename)).toEqual(["0.txt", "1.txt", "3.txt", "4.txt"]);
  });

  it("does not copy a cancelled form's late file into the next task", async () => {
    const finish = delayedFiles();
    const { user, dialog, open, api } = await composer();
    await user.upload(dialog.getByLabelText("Attach files"), text("private.txt"));
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    const fresh = await open();
    await user.type(fresh.getByLabelText("Message"), "Different task");
    await finish("private.txt", "private.txt");
    expect(fresh.queryByText("private.txt")).not.toBeInTheDocument();
    await user.click(fresh.getByRole("button", { name: "Send to Aria" }));
    expect(await screen.findByText("Different task")).toBeVisible();
    expect(api.state.artifacts).toHaveLength(0);
  });

  it.each(["account", "project"])("discards the form on %s change", async field => {
    const { user, dialog, open, change } = await composer();
    await user.upload(dialog.getByLabelText("Attach files"), text("private.txt"));
    await dialog.findByText("private.txt");
    change({}, field === "account" ? "other-user" : undefined, field === "project" ? "other-project" : undefined);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const fresh = await open();
    expect(fresh.getByLabelText("Message")).toHaveValue("");
    expect(fresh.queryByText("private.txt")).not.toBeInTheDocument();
  });

  it.each([{ canWriteTask: false }, { readOnlyProject: true }])("preserves text and blocks both actions with %o", async rights => {
    const { change, dialog, api } = await composer();
    change(rights);
    expect(dialog.getByLabelText("Message")).toHaveValue("Check receipts");
    expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled();
    expect(dialog.getByRole("button", { name: "Save to backlog" })).toBeDisabled();
    expect(dialog.getByRole("alert")).toBeVisible();
    expect(api.calls.some(c => ["createIntake", "createTask"].includes(c.method))).toBe(false);
  });

  it("allows saving text only to backlog with write but no queue right", async () => {
    const { change, dialog, api, user } = await composer();
    change({ canQueueTask: false });
    expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled();
    expect(dialog.getByLabelText("Attach files")).toBeDisabled();
    await user.click(dialog.getByRole("button", { name: "Save to backlog" }));
    expect(await screen.findByText("Check receipts")).toBeVisible();
    expect(api.state.board.items[0]?.status).toBe("backlog");
    expect(api.calls.some(c => c.method === "createIntake")).toBe(false);
  });

  it("keeps a rejected submission readable and prevents resending it under stale grants", async () => {
    const { user, dialog, api } = await composer();
    api.failNext.createIntake = new HubApiError(403, { code: "forbidden", message: "Access changed" });
    const send = dialog.getByRole("button", { name: "Send to Aria" });
    await user.click(send);
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(dialog.getByLabelText("Message")).toHaveValue("Check receipts");
    expect(send).toBeDisabled();
    await user.click(send);
    expect(api.calls.filter(c => c.method === "createIntake")).toHaveLength(1);
    expect(api.state.board.items.some(t => t.title === "Check receipts")).toBe(false);
  });

  it.each(["backlog", "intake", "attachment", "missing attachment"])(
    "keeps the message and blocks duplicate submission on an unverified %s response", async mismatch => {
      const { api, dialog, user } = await composer();
      const other = makeTask({ title: "Other project task", project_id: "other" });
      api.createTask = async () => other;
      api.createIntake = async () => ({
        task: mismatch === "intake" ? other : makeTask(),
        artifacts: mismatch === "attachment" ? [{
          ...api.state.runDetail.evidence.artifacts[0]!, project_id: PROJECT_ID, task_id: "another",
        }] : [],
      });
      const send = dialog.getByRole("button", { name: mismatch === "backlog" ? "Save to backlog" : "Send to Aria" });
      if (mismatch.includes("attachment")) {
        await user.upload(dialog.getByLabelText("Attach files"), text("request.txt"));
        await waitFor(() => expect(send).toBeEnabled());
      }
      await user.click(send);
      expect(await dialog.findByRole("alert")).toBeVisible();
      expect(dialog.getByLabelText("Message")).toHaveValue("Check receipts");
      expect(send).toBeDisabled();
      expect(screen.queryByText("Other project task")).toBeNull();
      expect(screen.queryByText("Task created")).toBeNull();
    },
  );

  it("freezes the form while sending and ignores a late completion after changing account", async () => {
    const { change, user, dialog, api, open } = await composer();
    const original = api.createIntake;
    let done!: () => void;
    const wait = new Promise<void>(resolve => { done = resolve; });
    api.createIntake = async (...args) => {
      await wait;
      return original(...args);
    };
    await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
    expect(dialog.getByLabelText("Message")).toBeDisabled();
    expect(dialog.getByLabelText("Attach files")).toBeDisabled();
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeVisible();
    change({}, "second-author");
    const fresh = await open();
    await user.type(fresh.getByLabelText("Message"), "New author");
    await act(async () => done());
    expect(fresh.getByLabelText("Message")).toHaveValue("New author");
    expect(screen.queryByText("Task created")).not.toBeInTheDocument();
    expect(api.state.board.items.filter(t => t.title === "Check receipts")).toHaveLength(1);
  });

  it.each(["Send", "Backlog"])("validates Unicode text without truncating the draft for %s", async mode => {
    const { user, dialog, api } = await composer();
    const message = dialog.getByLabelText("Message");
    const send = dialog.getByRole("button", { name: "Send to Aria" });
    const save = dialog.getByRole("button", { name: "Save to backlog" });
    const limit = "Check receipts\n" + "🧾".repeat(7985);
    await user.clear(message);
    await user.paste(limit + "x");
    expect(message).toHaveValue(limit + "x");
    expect(send).toBeDisabled();
    expect(save).toBeDisabled();
    expect(dialog.getByRole("alert")).toHaveTextContent(/message.*8000/i);
    await user.keyboard("{Backspace}");
    expect(send).toBeEnabled();
    const advanced = dialog.getByRole("button", { name: "Advanced" });
    await user.click(advanced);
    const acceptance = dialog.getByLabelText("Acceptance criteria (optional)");
    await user.click(acceptance);
    const criteria = "🧾".repeat(16000);
    await user.paste(criteria + "x");
    await user.click(advanced);
    expect(send).toBeDisabled();
    expect(save).toBeDisabled();
    expect(dialog.getByRole("alert")).toHaveTextContent(/acceptance criteria.*16000/i);
    await user.click(advanced);
    const draft = dialog.getByLabelText("Acceptance criteria (optional)");
    expect(draft).toHaveValue(criteria + "x");
    await user.click(draft);
    await user.keyboard("{End}{Backspace}");
    await user.click(advanced);
    expect(dialog.queryByRole("alert")).toBeNull();
    await user.click(mode === "Send" ? send : save);
    expect(await screen.findByText("Check receipts")).toBeVisible();
    const calls = api.calls.filter(c => ["createIntake", "createTask"].includes(c.method));
    expect(calls).toHaveLength(1);
    expect(calls[0]?.args[1]).toMatchObject({
      ...(mode === "Send" ? { message: limit } : { title: "Check receipts", description: limit.split("\n")[1] }),
      acceptance_criteria: criteria,
    });
  });

  it.each(["Send", "Backlog"])("keeps collapsed options and validates the priority for %s", async mode => {
    const { user, dialog, api } = await composer();
    const advanced = dialog.getByRole("button", { name: "Advanced" });
    await user.click(advanced);
    await user.selectOptions(dialog.getByLabelText("Role"), "programmer");
    await user.selectOptions(dialog.getByLabelText("Kind"), "visual_task");
    await user.type(dialog.getByLabelText("Acceptance criteria (optional)"), "The receipt matches");
    const priority = dialog.getByLabelText("Priority");
    const button = dialog.getByRole("button", { name: mode === "Send" ? "Create task" : "Save to backlog" });
    for (const invalid of ["3e5", "1.2", "1000001", "-1000001"]) {
      await user.clear(priority);
      await user.type(priority, invalid);
      expect(button).toBeDisabled();
      expect(dialog.getByRole("alert")).toHaveTextContent(/priority/i);
    }
    await user.clear(priority);
    await user.type(priority, "-12");
    await user.click(advanced);
    await user.click(button);
    expect(await screen.findByText("Check receipts")).toBeVisible();
    expect(api.state.board.items[0]).toMatchObject({
      kind: "visual_task", priority: -12, status: mode === "Send" ? "ready" : "backlog",
    });
    const sent = api.calls.find(c => c.method === (mode === "Send" ? "createIntake" : "createTask"));
    expect(sent?.args[1]).toMatchObject({
      kind: "visual_task", role_key: "programmer", acceptance_criteria: "The receipt matches",
    });
  });
});
