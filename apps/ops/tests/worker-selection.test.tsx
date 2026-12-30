import { expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import { opsActionRenderer } from "../src/features/actions";
import type { WorkerHealthStatus } from "../src/lib/types";
import {
  createFakeApi, createPreferencesCache, fixtureStaleSnapshot, fixtureWorkerDetail, fixtureWorkers,
} from "./fakes";

function setup(status: WorkerHealthStatus = "idle") {
  const list = fixtureWorkers();
  list.workers[0]!.status = status;
  const api = createFakeApi({
    getWorkers: async () => list,
    getWorkerDetail: async (id) => ({
      ...fixtureWorkerDetail(),
      ...list.workers.find((worker) => worker.worker_id === id)!,
      build_status: fixtureStaleSnapshot().workers.find((worker) => worker.worker_id === id)!,
    }),
  });
  render(
    <OpsApp
      api={api}
      initialView="workers"
      renderAction={opsActionRenderer}
      preferencesCache={createPreferencesCache()}
    />,
  );
  return { user: userEvent.setup(), api };
}

const inspect = (name: string) =>
  screen.findByRole("button", { name: `Inspect worker: ${name}` });

it("removes the hidden worker's actions and does not restore selection when cleared", async () => {
  const { user, api } = setup();
  await user.click(await inspect("wsl-worker-1"));
  const detail = await screen.findByTestId("worker-detail");
  expect(within(detail).getByRole("button", { name: "Revoke worker" })).toBeEnabled();
  const filter = screen.getByLabelText("Status filter");
  await user.selectOptions(filter, "offline");
  expect(screen.queryByTestId("worker-detail")).toBeNull();
  expect(screen.getAllByRole("button", { name: "Revoke worker" })).toHaveLength(1);
  await user.selectOptions(filter, "all");
  expect(await inspect("wsl-worker-1")).toHaveAttribute("aria-pressed", "false");
  expect(api.calls.some(({ method }) => method === "revokeWorker")).toBe(false);
});

it("keeps the audit reason local to the inspected worker", async () => {
  const { user } = setup();
  await user.click(await inspect("wsl-worker-1"));
  const reason = "Capacity control Reason";
  await user.selectOptions(await screen.findByLabelText(reason), "deploy");
  await user.click(await inspect("offline-worker"));
  const detail = await screen.findByTestId("worker-detail");
  expect(detail).toHaveTextContent("offline-worker");
  expect(within(detail).getByLabelText(reason)).toHaveValue("maintenance");
});

it("opens the selected detail by keyboard, explains stale builds and returns to the row", async () => {
  const { user, api } = setup();
  const row = await inspect("offline-worker");
  row.focus();
  await user.keyboard("{Enter}");
  const detail = await screen.findByTestId("worker-detail");
  const back = screen.getByRole("button", { name: "Back to worker list" });
  expect(back).toHaveFocus();
  expect(detail).toHaveTextContent("Offline");
  expect(detail).toHaveTextContent(/stale build does not mean the worker has stopped/i);
  expect(detail).toHaveTextContent("Build commit mismatch");
  expect(detail).toHaveTextContent("Reported: deadbeef");
  expect(detail).toHaveTextContent(`Expected: ${fixtureStaleSnapshot().expected_commit}`);
  await user.tab();
  expect(within(detail).getByRole("button", { name: "Request update" })).toHaveFocus();
  await user.tab();
  expect(within(detail).getByRole("button", { name: "Revoke worker" })).toHaveFocus();
  await user.keyboard("{Enter}");
  const dialog = await screen.findByTestId("reasoned-action-dialog");
  expect(dialog).toHaveTextContent("offline-worker");
  expect(dialog).toHaveTextContent("Bound agent tokens are revoked");
  await user.keyboard("{Escape}");
  expect(screen.queryByTestId("reasoned-action-dialog")).toBeNull();
  expect(api.calls.some(({ method }) => method === "revokeWorker")).toBe(false);
  back.focus();
  await user.keyboard("{Enter}");
  expect(row).toHaveFocus();
});

it("explains the effect of revocation during drain before confirmation", async () => {
  const { user } = setup("draining");
  await user.click(await inspect("wsl-worker-1"));
  const detail = await screen.findByTestId("worker-detail");
  expect(detail).toHaveTextContent("Draining lets active work finish");
  expect(detail).toHaveTextContent("prevents the worker from submitting results");
  expect(within(detail).getByRole("button", { name: "Revoke worker" })).toBeEnabled();
});

it("shows why updates are unavailable without hovering a disabled button", async () => {
  const { user } = setup("revoked");
  await user.click(await inspect("wsl-worker-1"));
  const detail = await screen.findByTestId("worker-detail");
  expect(detail).toHaveTextContent("Worker is revoked; updates cannot be scheduled.");
  expect(within(detail).getByTestId("request-worker-update")).toBeDisabled();
  expect(within(detail).getByRole("button", { name: "Revoke worker" })).toBeDisabled();
});
