import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import { rangeQuery } from "../src/app/views/MetricsView";
import {
  createFakeApi,
  createPreferencesCache,
  fixtureAlerts,
  fixtureMetrics,
  fixtureStorage,
  networkError,
} from "./fakes";

function renderView(
  api: ReturnType<typeof createFakeApi>,
  initialView: Parameters<typeof OpsApp>[0]["initialView"],
) {
  return render(
    <OpsApp api={api} initialView={initialView} preferencesCache={createPreferencesCache()} />,
  );
}

describe("Metrics view", () => {
  it("renders cards, accessible SVG charts and table alternatives with range queries", async () => {
    const user = userEvent.setup();
    const getMetrics = vi.fn(async (_query: Record<string, unknown>) => fixtureMetrics());
    const api = createFakeApi({ getMetrics });
    renderView(api, "metrics");
    expect(await screen.findByTestId("ops-metrics")).toBeInTheDocument();
    const throughput = await screen.findByTestId("metrics-throughput-panel");
    expect(
      within(throughput).getByRole("img", { name: "Run throughput chart" }),
    ).toBeInTheDocument();
    const throughputTable = within(throughput).getByRole("table", { name: "Run throughput table" });
    expect(within(throughputTable).getAllByText(/Dec 15, 2026/).length).toBeGreaterThanOrEqual(2);
    expect(within(throughputTable).getAllByText("4").length).toBeGreaterThan(0);
    const costPanel = await screen.findByTestId("metrics-cost-panel");
    expect(within(costPanel).getByRole("img", { name: "Cost and tokens chart" })).toBeInTheDocument();
    expect(within(costPanel).getByRole("table", { name: "Cost and tokens table" })).toBeInTheDocument();
    expect(screen.getAllByText("Total runs").length).toBeGreaterThan(0);
    expect(screen.getByText("1.2346 cost units")).toBeInTheDocument();
    expect(screen.getByText("1.7 min")).toBeInTheDocument();
    expect(screen.getByText("7.5 min")).toBeInTheDocument();
    expect(screen.getAllByText("timeout").length).toBeGreaterThan(0);
    expect(screen.getByTestId("metrics-tasks-panel")).toHaveTextContent("11");
    expect(getMetrics.mock.calls.length).toBeGreaterThanOrEqual(1);
    const initialQuery = getMetrics.mock.calls[0]?.[0] as
      | { bucket?: string; from?: string; to?: string }
      | undefined;
    expect(initialQuery?.bucket).toBe("hour");
    expect(initialQuery?.from).toMatch(/Z$/);
    expect(initialQuery?.to).toMatch(/Z$/);

    await user.selectOptions(screen.getByLabelText("Range"), "7d");
    await waitFor(() => {
      expect(getMetrics.mock.calls.some(([query]) => query.bucket === "day")).toBe(true);
    });
  });

  it("handles empty buckets and errors", async () => {
    const emptyMetrics = fixtureMetrics();
    emptyMetrics.throughput = [];
    emptyMetrics.cost.by_bucket = [];
    emptyMetrics.failures.by_reason = [];
    const { unmount } = renderView(createFakeApi({ getMetrics: vi.fn().mockResolvedValue(emptyMetrics) }), "metrics");
    expect(await screen.findAllByText("No time buckets in this window.")).toHaveLength(2);
    expect(screen.getAllByText("No data.").length).toBeGreaterThanOrEqual(1);
    unmount();

    renderView(createFakeApi({ getMetrics: vi.fn().mockRejectedValue(networkError()) }), "metrics");
    expect(await screen.findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    expect(rangeQuery("7d", new Date("2026-12-15T12:00:00.000Z"))).toEqual({
      from: "2026-12-08T12:00:00.000Z",
      to: "2026-12-15T12:00:00.000Z",
      bucket: "day",
    });
  });
});

describe("Alerts view", () => {
  it("renders alert states with text/icons, measured values and thresholds", async () => {
    renderView(createFakeApi(), "alerts");
    const panel = await screen.findByTestId("alerts-list");
    expect(within(panel).getByText("Workers offline")).toBeInTheDocument();
    expect(within(panel).getByText("Artifact quota usage")).toBeInTheDocument();
    expect(within(panel).getByText("Oldest queued age")).toBeInTheDocument();
    const rows = panel.querySelectorAll("tbody tr");
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveAttribute("data-state", "warning");
    expect(rows[1]).toHaveAttribute("data-state", "critical");
    expect(rows[2]).toHaveAttribute("data-state", "normal");
    expect(within(rows[0] as HTMLElement).getByText("Warning")).toBeInTheDocument();
    expect(within(rows[1] as HTMLElement).getByText("Critical")).toBeInTheDocument();
    expect(within(rows[1] as HTMLElement).getByText("100%")).toBeInTheDocument();
    expect(within(rows[2] as HTMLElement).getByText("1 min")).toBeInTheDocument();
    expect(within(rows[0] as HTMLElement).getByText("Offline non-revoked workers.")).toBeInTheDocument();
    expect((rows[0] as HTMLElement).querySelector("svg")).not.toBeNull();
    expect(screen.getByTestId("alerts-summary")).toHaveTextContent("Highest state: Critical");
  });

  it("handles empty and error states", async () => {
    const empty = fixtureAlerts();
    empty.items = [];
    empty.summary = { normal: 0, warning: 0, critical: 0, total: 0, highest: "normal" };
    const { unmount } = renderView(createFakeApi({ getAlerts: vi.fn().mockResolvedValue(empty) }), "alerts");
    expect(await screen.findByText("No alerts evaluated.")).toBeInTheDocument();
    unmount();
    renderView(createFakeApi({ getAlerts: vi.fn().mockRejectedValue(networkError()) }), "alerts");
    expect(await screen.findByRole("alert")).toHaveTextContent(/server is unreachable/i);
  });
});

describe("Storage view", () => {
  it("renders storage summary, retention, projects and verifier backup status", async () => {
    renderView(createFakeApi(), "storage");
    expect(await screen.findByTestId("ops-storage")).toBeInTheDocument();
    const summary = await screen.findByTestId("storage-summary");
    expect(within(summary).getByText("Yes")).toBeInTheDocument();
    expect(within(summary).getByText("10")).toBeInTheDocument();
    expect(within(summary).getByText("1.4 MiB")).toBeInTheDocument();
    const retention = screen.getByTestId("storage-retention");
    expect(within(retention).getByText("7 d")).toBeInTheDocument();
    const backup = screen.getByTestId("storage-backup");
    expect(within(backup).getByText("Healthy")).toBeInTheDocument();
    expect(within(backup).getByText("Verified blobs")).toBeInTheDocument();
    expect(within(backup).getAllByText("11").length).toBeGreaterThan(0);
    expect(
      within(backup).getByText(/no backup success is claimed without verification/i),
    ).toBeInTheDocument();
    const projects = screen.getByTestId("storage-projects");
    expect(within(projects).getByText("P702 Project")).toBeInTheDocument();
    expect(within(projects).getByText("100%")).toBeInTheDocument();
    expect(within(projects).getByText("Within quota")).toBeInTheDocument();
  });

  it("surfaces unhealthy verification and over-quota states", async () => {
    const unhealthy = fixtureStorage();
    unhealthy.backup_verification.healthy = false;
    unhealthy.backup_verification.missing_blobs = 2;
    unhealthy.backup_verification.hash_mismatches = 1;
    unhealthy.projects[0]!.over_quota = true;
    renderView(createFakeApi({ getStorage: vi.fn().mockResolvedValue(unhealthy) }), "storage");
    const backup = await screen.findByTestId("storage-backup");
    expect(within(backup).getByText("Attention required")).toBeInTheDocument();
    expect(within(backup).getByText("Missing blobs")).toBeInTheDocument();
    const projects = screen.getByTestId("storage-projects");
    expect(within(projects).getByText("Over quota")).toBeInTheDocument();
  });
});
