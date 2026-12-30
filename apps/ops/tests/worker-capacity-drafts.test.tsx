import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { WorkersView } from "../src/app/views/WorkersView";
import { OpsI18nProvider } from "../src/lib/i18n";
import { deriveOpsPermissions } from "../src/lib/permissions";
import {
  createFakeApi, fixtureWorkerCapacityResponse, fixtureWorkerDetail, fixtureWorkers,
  makeAdminSession, networkError, WORKER_ID,
} from "./fakes";

const capacity = () => screen.getByLabelText("Capacity override");
const build = () => screen.getByLabelText("Build capacity override");
const edit = (field: HTMLElement, value: string) => fireEvent.change(field, { target: { value } });

async function setup(beforeSave?: () => Promise<void>) {
  const user = userEvent.setup();
  const server = fixtureWorkerDetail();
  server.capacity_override = 2;
  server.build_capacity_override = 3;
  const api = createFakeApi({
    updateWorkerCapacity: async (id, body) => {
      await beforeSave?.();
      return {
        data: fixtureWorkerCapacityResponse(id, body),
        idempotentReplay: false,
        requestId: "capacity-save",
      };
    },
    getWorkerDetail: async (id) => ({
      ...server,
      ...fixtureWorkers().workers.find((worker) => worker.worker_id === id)!,
    }),
  });
  const view = (accountId: string, refreshKey = 0) => (
    <OpsI18nProvider locale="en">
      <WorkersView api={api} refreshKey={refreshKey} onAuthError={() => false}
        permissions={{ ...deriveOpsPermissions(makeAdminSession()), accountId }} />
    </OpsI18nProvider>
  );
  const { rerender } = render(view("first"));
  const select = async (name: string) => {
    await user.click(await screen.findByRole("button", { name: `Inspect worker: ${name}` }));
    expect(await screen.findByTestId("worker-detail")).toHaveTextContent(name);
  };
  await select("wsl-worker-1");
  expect(capacity()).toHaveValue(2);
  expect(build()).toHaveValue(3);
  edit(capacity(), "8");
  edit(build(), "4");
  return {
    server, select,
    switchAccount: () => rerender(view("second")),
    refresh: () => rerender(view("first", 1)),
    save: async (button: string, patch: Record<string, number | null>) => {
      const reads = () => api.calls.filter(({ method }) => method === "getWorkerDetail").length;
      const before = reads();
      await user.click(screen.getByTestId(`worker-${button}`));
      expect(api.calls.filter(({ method }) => method === "updateWorkerCapacity").at(-1)?.args)
        .toStrictEqual([WORKER_ID, { reason_code: "maintenance", ...patch }]);
      await waitFor(() => expect(reads()).toBeGreaterThan(before));
      await screen.findByTestId("worker-capacity-controls");
    },
  };
}

it("keeps the build draft when saving capacity and adopts the refreshed server value", async () => {
  const { server, save } = await setup();
  server.capacity_override = 7;
  await save("capacity-set", { capacity_override: 8 });
  expect(capacity()).toHaveValue(7);
  expect(build()).toHaveValue(4);
  server.build_capacity_override = 4;
  server.capacity_override = 6;
  await save("build-capacity-set", { build_capacity_override: 4 });
  expect(capacity()).toHaveValue(6);
  expect(build()).toHaveValue(4);
});

it("keeps the regular draft when saving build capacity first", async () => {
  const { server, save } = await setup();
  server.build_capacity_override = 5;
  await save("build-capacity-set", { build_capacity_override: 4 });
  expect(build()).toHaveValue(5);
  expect(capacity()).toHaveValue(8);
  server.capacity_override = 8;
  await save("capacity-set", { capacity_override: 8 });
  expect(capacity()).toHaveValue(8);
  expect(build()).toHaveValue(5);
});

it("clears only the requested override in either direction", async () => {
  const { server, save } = await setup();
  delete server.build_capacity_override;
  await save("build-capacity-clear", { build_capacity_override: null });
  expect(build()).toHaveValue(null);
  expect(capacity()).toHaveValue(8);
  edit(build(), "4");
  delete server.capacity_override;
  await save("capacity-clear", { capacity_override: null });
  expect(capacity()).toHaveValue(null);
  expect(build()).toHaveValue(4);
});

it("retains both drafts after a failed save", async () => {
  await setup(async () => { throw networkError(); });
  await userEvent.click(screen.getByTestId("worker-capacity-set"));
  expect(await screen.findByRole("alert")).toBeVisible();
  expect(capacity()).toHaveValue(8);
  expect(build()).toHaveValue(4);
  expect(screen.getByTestId("worker-build-capacity-set")).toBeEnabled();
});

it("locks both controls across refresh and ignores a late save from the previous account", async () => {
  let finish!: () => void;
  const pending = new Promise<void>((resolve) => { finish = resolve; });
  const { refresh, switchAccount } = await setup(() => pending);
  await userEvent.click(screen.getByTestId("worker-capacity-set"));
  refresh();
  await screen.findByTestId("worker-capacity-controls");
  expect(capacity()).toBeDisabled();
  expect(build()).toBeDisabled();
  expect(screen.getByTestId("worker-build-capacity-clear")).toBeDisabled();
  switchAccount();
  await screen.findByTestId("worker-capacity-controls");
  expect(capacity()).toBeEnabled();
  edit(capacity(), "11");
  await act(async () => { finish(); });
  expect(capacity()).toHaveValue(11);
  expect(build()).toHaveValue(3);
});

it("refreshes reverted fields and preserves an explicitly emptied draft", async () => {
  const { server, refresh } = await setup();
  edit(build(), "");
  edit(capacity(), "2");
  server.capacity_override = 9;
  refresh();
  await waitFor(() => expect(capacity()).toHaveValue(9));
  expect(build()).toHaveValue(null);
});

it("discards drafts across workers and accounts", async () => {
  const { select, switchAccount } = await setup();
  await select("offline-worker");
  expect(capacity()).toHaveValue(2);
  expect(build()).toHaveValue(3);
  edit(capacity(), "9");
  edit(build(), "5");
  switchAccount();
  await screen.findByTestId("worker-capacity-controls");
  expect(capacity()).toHaveValue(2);
  expect(build()).toHaveValue(3);
});
