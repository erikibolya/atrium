import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { DesktopUpdates } from "../src/app/runtime/desktop-updates";
import { I18nProvider } from "../src/lib/i18n";
import { SETTINGS_EVENTS, type DesktopInstallResult, type DesktopUpdateCheck } from "../src/lib/runtime/types";
import { createFakeRuntime } from "./helpers/fake-runtime";

afterEach(() => { vi.useRealTimers(); });

const startupStatus = {
  configured: true, check_on_startup: true, channel: "dev", current_version: "0.1.7", status: "updater_configured",
};
const available: DesktopUpdateCheck = {
  ...startupStatus, status: "update_available",
  offer: { id: "linux", version: "0.1.8", notes: "Signed Linux update", size_bytes: 4096 },
};

function discover(check: () => Promise<DesktopUpdateCheck>, label: "hub" | "brief" = "hub", startup = true) {
  const { bridge, emit } = createFakeRuntime();
  bridge.updaterStatus = async () => ({ ...startupStatus, check_on_startup: startup });
  const request = vi.fn(check);
  bridge.updaterCheck = request;
  const install = vi.fn(async () => { throw { code: "update_hash_mismatch", message: "Invalid" }; });
  bridge.updaterInstall = install;
  const view = render(
    <I18nProvider locale="en">
      <DesktopUpdates native={bridge} windowLabel={label}><main><textarea aria-label="Draft" /></main></DesktopUpdates>
    </I18nProvider>,
  );
  return { request, install, emit, ...view };
}

it("offers the signed Linux update on Hub startup and requires confirmation before installing", async () => {
  const { request, install } = discover(async () => available);
  expect(await screen.findByText("Signed Linux update")).toBeVisible();
  expect(screen.getByText("Atrium 0.1.8 is available (4 KB)")).toBeVisible();
  expect(request).toHaveBeenCalledExactlyOnceWith(true);
  const button = screen.getByRole("button", { name: "Install and restart" });
  expect(button).toBeDisabled();
  expect(install).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("checkbox", { name: /saved my work/i }));
  fireEvent.click(button);
  expect(await screen.findByRole("alert")).toHaveTextContent("update_hash_mismatch");
  expect(install).toHaveBeenCalledExactlyOnceWith("linux");
});

it("keeps other windows and builds without startup discovery quiet", async () => {
  for (const [label, enabled] of [["brief", true], ["hub", false]] as const) {
    const app = discover(async () => available, label, enabled);
    await act(async () => {});
    expect(app.request).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
    app.unmount();
  }
});

it("keeps current, unreachable and rejected channels silent at startup but reports manual errors", async () => {
  for (const code of ["", "update_network", "update_signature_invalid"]) {
    const app = discover(async () => {
      if (code) throw { code, message: "Failed" };
      return { ...startupStatus, status: "updater_current", offer: null };
    });
    await act(async () => {});
    expect(app.request).toHaveBeenCalledExactlyOnceWith(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    if (code) {
      await act(async () => app.emit(SETTINGS_EVENTS.checkUpdates, null));
      expect(screen.getByRole("alert")).toHaveTextContent(code);
    }
    app.unmount();
  }
});

it("does not interrupt a draft or steal focus when the startup reply arrives", async () => {
  let resolve!: (value: DesktopUpdateCheck) => void;
  const app = discover(() => new Promise(done => { resolve = done; }));
  await act(async () => {});
  const draft = screen.getByLabelText("Draft");
  draft.focus();
  fireEvent.change(draft, { target: { value: "private changes" } });
  await act(async () => resolve(available));
  expect(draft).toHaveFocus();
  expect(draft).toHaveValue("private changes");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(app.install).not.toHaveBeenCalled();
});

it("reuses a pending startup check for the tray and never reopens a dismissed dialog", async () => {
  let resolve!: (value: DesktopUpdateCheck) => void;
  const app = discover(() => new Promise(done => { resolve = done; }));
  await act(async () => {});
  await act(async () => app.emit(SETTINGS_EVENTS.checkUpdates, null));
  expect(screen.getByRole("dialog")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  await act(async () => resolve(available));
  expect(app.request).toHaveBeenCalledExactlyOnceWith(true);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(app.install).not.toHaveBeenCalled();
});

async function startInstall() {
  vi.useFakeTimers();
  const { bridge, emit } = createFakeRuntime();
  let checks = 0;
  bridge.updaterCheck = async () => ({
    configured: true, current_version: "0.1.3", channel: "dev", status: "update_available",
    offer: { id: `offer-${++checks}`, version: "0.1.4", notes: "", size_bytes: 5555555 },
  });
  let rejectFirst!: (cause: unknown) => void;
  const install = vi.fn((_id: string) => new Promise<void>((_, reject) => { rejectFirst ??= reject; }));
  const result = vi.fn(async (_id: string): Promise<DesktopInstallResult | null> => null);
  bridge.updaterInstall = install;
  bridge.updaterInstallResult = result;
  render(
    <I18nProvider locale="en">
      <DesktopUpdates native={bridge} windowLabel="hub"><main /></DesktopUpdates>
    </I18nProvider>,
  );
  await act(async () => emit(SETTINGS_EVENTS.checkUpdates, null));
  const confirm = () => {
    fireEvent.click(screen.getByRole("checkbox", { name: /saved my work/i }));
    fireEvent.click(screen.getByRole("button", { name: "Install and restart" }));
    expect(screen.getByText("Downloading and verifying the installer…")).toBeVisible();
  };
  confirm();
  expect(install).toHaveBeenCalledExactlyOnceWith("offer-1");
  return { emit, install, result, confirm, bridge, rejectFirst };
}

const tick = () => act(async () => { await vi.advanceTimersByTimeAsync(30_000); });

it("recovers the initiating window after a veto with a lost install reply and permits a fresh check", async () => {
  const { emit, result, confirm, install } = await startInstall();
  await act(async () => emit(SETTINGS_EVENTS.prepareUpdate, "restart-1"));
  expect(screen.getByText("Preparing to restart Atrium…")).toBeVisible();
  result.mockResolvedValue({ offer_id: "offer-1", request_id: "restart-1", code: "update_work_pending" });
  await act(async () => emit(SETTINGS_EVENTS.finishUpdate, "restart-1"));
  expect(screen.getByRole("alert")).toHaveTextContent("update_work_pending");
  expect(result).toHaveBeenCalledWith("offer-1");
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "Check again" })); });
  expect(screen.getByRole("checkbox")).not.toBeChecked();
  confirm();
  expect(install).toHaveBeenLastCalledWith("offer-2");
});

it("recovers a lost failure before preparation only from the matching terminal result", async () => {
  const { result } = await startInstall();
  result.mockRejectedValueOnce(new Error("IPC interrupted"))
    .mockImplementationOnce(() => new Promise(() => {}))
    .mockResolvedValueOnce({ offer_id: "old-offer", request_id: null, code: "update_network" });
  await tick();
  await tick();
  await tick();
  expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
  result.mockResolvedValue({ offer_id: "offer-1", request_id: null, code: "update_network" });
  await tick();
  expect(screen.getByRole("alert")).toHaveTextContent("update_network");
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("recovers a lost finish and lost readiness replies, and ignores a replayed preparation", async () => {
  const { emit, result, bridge } = await startInstall();
  bridge.updaterReady = () => new Promise(() => {});
  await act(async () => emit(SETTINGS_EVENTS.prepareUpdate, "restart-1"));
  result.mockResolvedValue({ offer_id: "offer-1", request_id: "restart-1", code: "update_work_pending" });
  await tick();
  expect(screen.getByRole("alert")).toHaveTextContent("update_work_pending");
  await act(async () => emit(SETTINGS_EVENTS.prepareUpdate, "restart-1"));
  expect(screen.getByRole("button", { name: "Check again" })).toBeVisible();
  result.mockClear();
  await tick();
  expect(result).not.toHaveBeenCalled();
});

it("accepts a direct native failure before finish even if result queries are lost", async () => {
  const { emit, result, rejectFirst } = await startInstall();
  result.mockImplementation(() => new Promise(() => {}));
  await act(async () => emit(SETTINGS_EVENTS.prepareUpdate, "restart-1"));
  await act(async () => rejectFirst({ code: "update_work_pending", message: "Veto", request_id: "restart-1" }));
  expect(screen.getByRole("alert")).toHaveTextContent("update_work_pending");
  await act(async () => emit(SETTINGS_EVENTS.finishUpdate, "restart-1"));
  expect(screen.getByRole("alert")).toHaveTextContent("update_work_pending");
});

it("keeps a different window's restart frozen when a delayed early failure is confirmed", async () => {
  const { emit, result, rejectFirst } = await startInstall();
  await act(async () => rejectFirst(new Error("IPC interrupted")));
  expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
  await act(async () => emit(SETTINGS_EVENTS.prepareUpdate, "other-restart"));
  result.mockResolvedValue({ offer_id: "offer-1", request_id: null, code: "update_expired" });
  await tick();
  expect(screen.getByText("Preparing to restart Atrium…")).toBeVisible();
  expect(fireEvent.keyDown(document.body, { key: "a" })).toBe(false);
  await act(async () => emit(SETTINGS_EVENTS.finishUpdate, "other-restart"));
  expect(screen.getByRole("alert")).toHaveTextContent("update_expired");
});

it("keeps a slow handoff locked across stale events, a late command rejection and a stale result", async () => {
  const { result, emit, confirm, rejectFirst } = await startInstall();
  let resolveOld!: () => void;
  result.mockImplementationOnce(() => new Promise(resolve => {
    resolveOld = () => resolve({ offer_id: "offer-1", request_id: "restart-1", code: "update_work_pending" });
  }));
  await tick();
  await act(async () => emit(SETTINGS_EVENTS.prepareUpdate, "restart-1"));
  result.mockResolvedValueOnce({ offer_id: "offer-1", request_id: "restart-1", code: "update_work_pending" });
  await act(async () => emit(SETTINGS_EVENTS.finishUpdate, "restart-1"));
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "Check again" })); });
  confirm();
  await act(async () => emit(SETTINGS_EVENTS.prepareUpdate, "restart-2"));
  await act(async () => {
    rejectFirst({ code: "update_work_pending", message: "Veto" });
    resolveOld();
    emit(SETTINGS_EVENTS.prepareUpdate, "restart-1");
    emit(SETTINGS_EVENTS.finishUpdate, "restart-1");
  });
  await tick();
  await tick();
  expect(result).toHaveBeenLastCalledWith("offer-2");
  expect(screen.getByText("Preparing to restart Atrium…")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
  expect(fireEvent.keyDown(document.body, { key: "a" })).toBe(false);
  result.mockResolvedValue({ offer_id: "offer-2", request_id: "restart-2", code: "update_install_failed" });
  await act(async () => emit(SETTINGS_EVENTS.finishUpdate, "restart-2"));
  expect(screen.getByRole("alert")).toHaveTextContent("update_install_failed");
});
