import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import {
  WORKER_ID,
  createFakeApi,
  createPreferencesCache,
  fixtureOverview,
  fixtureWorkerCapacityResponse,
  fixtureWorkerDetail,
  fixtureWorkers,
  makePatSession,
  networkError,
} from "./fakes";

function renderView(api: ReturnType<typeof createFakeApi>, initialView: Parameters<typeof OpsApp>[0]["initialView"]) {
  return render(
    <OpsApp
      api={api}
      initialView={initialView}
      preferencesCache={createPreferencesCache()}
    />,
  );
}

describe("Ops overview and workers views", () => {
  it("renders runtime, readiness, worker/queue/run/storage and alert summaries", async () => {
    const api = createFakeApi();
    renderView(api, "overview");
    expect(await screen.findByTestId("ops-overview")).toBeInTheDocument();
    const runtime = await screen.findByTestId("overview-runtime");
    expect(within(runtime).getByText("atrium-server")).toBeInTheDocument();
    expect(within(runtime).getByText("0.1.0")).toBeInTheDocument();
    expect(within(runtime).getAllByText("abc1234").length).toBeGreaterThan(0);
    expect(within(runtime).getByText("Enabled")).toBeInTheDocument();
    expect(within(screen.getByTestId("overview-readiness")).getByText("Ready")).toBeInTheDocument();
    expect(within(screen.getByTestId("overview-readiness")).getByText("4 ms")).toBeInTheDocument();
    expect(within(screen.getByTestId("overview-workers")).getByText("2")).toBeInTheDocument();
    const queue = screen.getByTestId("overview-queue");
    expect(within(queue).getByText("15 min")).toBeInTheDocument();
    expect(within(queue).getByText("Temporary boosts")).toBeInTheDocument();
    expect(within(queue).getByText("Temporary agents")).toBeInTheDocument();
    expect(within(queue).getByText("9")).toBeInTheDocument();
    expect(within(queue).getByText("11")).toBeInTheDocument();
    expect(within(screen.getByTestId("overview-runs")).getByText("Stuck")).toBeInTheDocument();
    expect(within(screen.getByTestId("overview-storage")).getByText("1.4 MiB")).toBeInTheDocument();
    const alerts = screen.getByTestId("overview-alerts");
    expect(within(alerts).getAllByText("Critical").length).toBeGreaterThan(0);
    expect(within(alerts).getByText("Normal 7 · Warning 1 · Critical 1")).toBeInTheDocument();
    expect(screen.getByText(/Snapshot Dec 15, 2026, 12:35:00 PM UTC/)).toBeInTheDocument();
    // No raw data leaks from fixture extra fields.
    expect(document.body.innerHTML).not.toContain("TEST_PASSWORD");
  });

  it("shows loading then error with retry that recovers", async () => {
    const user = userEvent.setup();
    let resolveFirst: ((value: ReturnType<typeof fixtureOverview>) => void) | undefined;
    const first = new Promise<ReturnType<typeof fixtureOverview>>((resolve) => {
      resolveFirst = resolve;
    });
    const getOverview = vi
      .fn()
      .mockReturnValueOnce(first)
      .mockRejectedValueOnce(networkError())
      .mockResolvedValueOnce(fixtureOverview());
    const api = createFakeApi({ getOverview });
    renderView(api, "overview");
    expect(await screen.findByText("Loading overview…")).toBeInTheDocument();
    resolveFirst?.(fixtureOverview());
    expect(await screen.findByTestId("overview-runtime")).toBeInTheDocument();

    const errorApi = createFakeApi({ getOverview });
    // use a dedicated api for error/retry to avoid multiple calls from the first mount
    getOverview.mockReset();
    getOverview
      .mockRejectedValueOnce(networkError())
      .mockResolvedValueOnce(fixtureOverview());
    render(
      <OpsApp api={errorApi} initialView="overview" preferencesCache={createPreferencesCache()} />,
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    await user.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(getOverview).toHaveBeenCalledTimes(2));
  });

  it("navigates via the activity rail and renders workers list, filters and detail", async () => {
    const user = userEvent.setup();
    const api = createFakeApi();
    renderView(api, "overview");
    await screen.findByTestId("ops-overview");
    const rail = screen.getByRole("navigation", { name: "Ops sections" });
    const workersButton = within(rail).getByRole("button", { name: "Workers & services" });
    expect(within(rail).getByRole("button", { name: "Overview" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    workersButton.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByTestId("ops-workers")).toBeInTheDocument();
    expect(workersButton).toHaveAttribute("aria-current", "page");
    expect(await screen.findByText("wsl-worker-1")).toBeInTheDocument();
    expect(screen.getByText("offline-worker")).toBeInTheDocument();
    expect(screen.getAllByText("Idle").length).toBeGreaterThan(0);
    expect(screen.getByText("Offline", { selector: "[data-slot='ops-state-badge'] span" })).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Status filter"), "offline");
    expect(screen.queryByText("wsl-worker-1")).not.toBeInTheDocument();
    expect(screen.getByText("offline-worker")).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Status filter"), "all");
    await user.type(screen.getByLabelText("Filter by name or commit"), "abc1234");
    expect(screen.getByText("wsl-worker-1")).toBeInTheDocument();
    expect(screen.queryByText("offline-worker")).not.toBeInTheDocument();
    await user.clear(screen.getByLabelText("Filter by name or commit"));

    await user.click(screen.getByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    expect(await screen.findByTestId("worker-detail")).toBeInTheDocument();
    await waitFor(() => {
      expect(api.calls.some((call) => call.method === "getWorkerDetail")).toBe(true);
    });
    const detail = screen.getByTestId("worker-detail");
    expect(within(detail).getByText("run_task")).toBeInTheDocument();
    expect(within(detail).getByText("bubblewrap")).toBeInTheDocument();
    expect(within(detail).getByText("playwright-web 0.1.0")).toBeInTheDocument();
    expect(within(detail).getByText("node 22.11.0")).toBeInTheDocument();
    expect(within(detail).getByText("P702 Project")).toBeInTheDocument();
    expect(within(detail).getByText("fresh")).toBeInTheDocument();
  });

  it("distinguishes Git checkouts from command slots while an update waits", async () => {
    const user = userEvent.setup();
    const workers = fixtureWorkers();
    const detail = fixtureWorkerDetail();
    workers.workers[0]!.active_leases = 2;
    workers.workers[0]!.used_slots = 1;
    Object.assign(detail, workers.workers[0], { desired_state: "update" });
    renderView(createFakeApi({
      getWorkers: vi.fn().mockResolvedValue(workers),
      getWorkerDetail: vi.fn().mockResolvedValue(detail),
    }), "workers");
    const inspect = await screen.findByRole("button", { name: "Inspect worker: wsl-worker-1" });
    const row = inspect.closest("tr")!;
    expect(row).toHaveTextContent("1 / 2");
    expect(row).toHaveTextContent("Git checkouts: 1");
    expect(screen.getByText("offline-worker").closest("tr")).not.toHaveTextContent("Git checkouts");
    await user.click(inspect);
    const panel = await screen.findByTestId("worker-detail");
    expect(panel).toHaveTextContent("Git checkouts: 1");
    expect(panel).toHaveTextContent("1 / 2");
    expect(within(panel).getByText("update")).toBeVisible();
    expect(panel).toHaveTextContent(/waiting for commands and Git checkouts to finish/i);
  });

  it("shows capacity projection and sets/clears overrides from the worker detail", async () => {
    const user = userEvent.setup();
    const detail = fixtureWorkerDetail();
    detail.capacity_override = 2;
    detail.build_capacity_override = 3;
    Object.assign(detail.capabilities!, {
      disk: {
        pressure: "stop", local_free_bytes: 850 * 2 ** 30, host_free_bytes: 33 * 2 ** 30,
        host_required: true, cleanup_enabled: true, removed_bytes: 8 * 2 ** 30, cache_gib: 20,
      },
    });
    const updateWorkerCapacity = vi.fn(
      async (workerId: string, body: Parameters<ReturnType<typeof createFakeApi>["updateWorkerCapacity"]>[1]) => ({
        data: fixtureWorkerCapacityResponse(workerId, body),
        idempotentReplay: false,
        requestId: "req-capacity-ui",
      }),
    );
    const api = createFakeApi({
      getWorkerDetail: vi.fn().mockResolvedValue(detail),
      updateWorkerCapacity,
    });
    renderView(api, "workers");
    expect(await screen.findByText("wsl-worker-1")).toBeInTheDocument();
    // Table shows effective/recommended/build capacity.
    const row = screen.getByText("wsl-worker-1").closest("tr");
    expect(row).not.toBeNull();
    expect(within(row!).getByText(/Recommended capacity 4/)).toBeInTheDocument();
    expect(within(row!).getByText(/Build capacity 2/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    const detailPanel = await screen.findByTestId("worker-detail");
    const capacity = within(detailPanel).getByTestId("worker-capacity-controls");
    expect(within(capacity).getByText("Recommended capacity")).toBeInTheDocument();
    expect(within(capacity).getByText("Build capacity")).toBeInTheDocument();
    const capacityInput = within(capacity).getByLabelText("Capacity override");
    const buildInput = within(capacity).getByLabelText("Build capacity override");
    expect(capacityInput).toHaveValue(2);
    expect(buildInput).toHaveValue(3);
    const live = within(detailPanel).getByTestId("worker-opencode-live");
    expect(within(live).getByText("OpenCode live probe")).toBeInTheDocument();
    expect(within(live).getByText("Online")).toBeInTheDocument();
    expect(within(live).getByText("OpenCode API reachable.")).toBeInTheDocument();
    expect(within(live).getByText(/ses_live_1/)).toBeInTheDocument();
    const hardware = within(detailPanel).getByTestId("worker-hardware");
    expect(within(hardware).getByText("Hardware profile")).toBeInTheDocument();
    expect(within(hardware).getByText("Logical cores")).toBeInTheDocument();
    expect(within(hardware).getByText("8")).toBeInTheDocument();
    expect(within(hardware).getByText("4")).toBeInTheDocument();
    expect(within(hardware).getByText("16 GiB")).toBeInTheDocument();
    const disk = within(detailPanel).getByTestId("worker-disk");
    expect(within(disk).getByText("Low disk space · new work paused")).toBeVisible();
    for (const value of ["850 GiB", "33 GiB", "8 GiB", "20 GiB"]) {
      expect(within(disk).getByText(value)).toBeVisible();
    }

    // Set capacity override with a selected typed reason.
    await user.clear(capacityInput);
    await user.type(capacityInput, "1");
    await user.selectOptions(
      within(capacity).getByLabelText("Capacity control Reason"),
      "deploy",
    );
    const setButton = within(capacity).getByTestId("worker-capacity-set");
    expect(setButton).toBeEnabled();
    expect(capacityInput).toHaveValue(1);
    await user.click(setButton);
    await waitFor(() => expect(updateWorkerCapacity).toHaveBeenCalledTimes(1));
    expect(updateWorkerCapacity.mock.calls[0]?.[0]).toBe(WORKER_ID);
    expect(updateWorkerCapacity.mock.calls[0]?.[1]).toEqual({
      reason_code: "deploy",
      capacity_override: 1,
    });
    expect(await within(capacity).findByRole("status")).toHaveTextContent(
      "Capacity overrides saved",
    );

    // Clear capacity override.
    await user.click(within(capacity).getByTestId("worker-capacity-clear"));
    await waitFor(() => expect(updateWorkerCapacity).toHaveBeenCalledTimes(2));
    expect(updateWorkerCapacity.mock.calls[1]?.[1]).toEqual({
      reason_code: "deploy",
      capacity_override: null,
    });

    // Set and clear build override independently.
    await user.clear(buildInput);
    await user.type(buildInput, "4");
    await user.click(within(capacity).getByTestId("worker-build-capacity-set"));
    await waitFor(() => expect(updateWorkerCapacity).toHaveBeenCalledTimes(3));
    expect(updateWorkerCapacity.mock.calls[2]?.[1]).toEqual({
      reason_code: "deploy",
      build_capacity_override: 4,
    });
    await user.click(within(capacity).getByTestId("worker-build-capacity-clear"));
    await waitFor(() => expect(updateWorkerCapacity).toHaveBeenCalledTimes(4));
    expect(updateWorkerCapacity.mock.calls[3]?.[1]).toEqual({
      reason_code: "deploy",
      build_capacity_override: null,
    });
  });

  it("disables capacity override controls for read-only and out-of-range input", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      getSession: vi.fn().mockResolvedValue(
        makePatSession({ readOnly: true, scopes: ["ops:read"] }),
      ),
      getWorkerDetail: vi.fn().mockResolvedValue(fixtureWorkerDetail()),
    });
    render(
      <OpsApp
        api={api}
        initialView="workers"
        preferencesCache={createPreferencesCache()}
      />,
    );
    await screen.findByText("wsl-worker-1");
    await user.click(screen.getByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    const detailPanel = await screen.findByTestId("worker-detail");
    const capacity = within(detailPanel).getByTestId("worker-capacity-controls");
    expect(within(capacity).getByLabelText("Capacity override")).toBeDisabled();
    expect(within(capacity).getByTestId("worker-capacity-set")).toBeDisabled();
    expect(within(capacity).getByTestId("worker-capacity-clear")).toBeDisabled();
    expect(within(capacity).getByTestId("worker-build-capacity-set")).toBeDisabled();
  });

  it("injects P7-03 action slots only when a renderer is supplied and respects permissions", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      getWorkerDetail: vi.fn().mockResolvedValue(fixtureWorkerDetail()),
    });
    const { unmount } = render(
      <OpsApp
        api={api}
        initialView="workers"
        preferencesCache={createPreferencesCache()}
        renderAction={({ target, canMutate }) => (
          <button type="button">
            Action for {target.kind} {target.id.slice(0, 4)} {canMutate ? "enabled" : "disabled"}
          </button>
        )}
      />,
    );
    await screen.findByText("wsl-worker-1");
    expect(screen.getAllByText(/Action for worker/).length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    const detail = await screen.findByTestId("worker-detail");
    const slots = await within(detail).findAllByText(/Action for worker 0193 enabled/);
    expect(slots.length).toBeGreaterThan(0);
    expect(slots[0]!.closest("[data-slot='ops-action-slot']")).toHaveAttribute(
      "data-can-mutate",
      "true",
    );
    unmount();

    const plain = createFakeApi();
    const { container } = render(
      <OpsApp api={plain} initialView="workers" preferencesCache={createPreferencesCache()} />,
    );
    await screen.findByText("wsl-worker-1");
    expect(container.querySelector("[data-slot='ops-action-slot']")).toBeNull();
  });
});
