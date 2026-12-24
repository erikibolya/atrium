import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { DesktopUpdates } from "../src/app/runtime/desktop-updates";
import { I18nProvider } from "../src/lib/i18n";
import { SETTINGS_EVENTS, type DesktopInstallResult } from "../src/lib/runtime/types";
import { createFakeRuntime } from "./helpers/fake-runtime";

afterEach(() => { vi.useRealTimers(); });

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
