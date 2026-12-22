import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import { logsExportJson, sanitizeLogEntry, toLogsQuery } from "../src/app/views/LogsView";
import {
  createFakeApi,
  createPreferencesCache,
  fixtureLogs,
  fixtureQueue,
  fixtureRuns,
  networkError,
} from "./fakes";

function renderView(
  api: ReturnType<typeof createFakeApi>,
  initialView: Parameters<typeof OpsApp>[0]["initialView"],
  renderAction?: Parameters<typeof OpsApp>[0]["renderAction"],
) {
  return render(
    <OpsApp
      api={api}
      initialView={initialView}
      preferencesCache={createPreferencesCache()}
      {...(renderAction ? { renderAction } : {})}
    />,
  );
}

describe("Queue and run monitor", () => {
  it("opens project runs from Hub and carries the launch project into Logs", async () => {
    const project = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e29";
    const previous = location.href;
    history.replaceState(null, "", `?project_id=${project}&other=ignored`);
    try {
      const api = createFakeApi();
      const runs = vi.spyOn(api, "getRuns");
      const logs = vi.spyOn(api, "getLogs");
      renderView(api, undefined);
      expect(await screen.findByLabelText("Project filter")).toHaveValue(project);
      expect(runs.mock.calls[0]?.[0]).toMatchObject({ project_id: project });
      expect(screen.getByRole("link", { name: /Back to Hub/ })).toHaveAttribute(
        "href", `atrium://open?window=hub&project_id=${project}`,
      );
      await userEvent.click(screen.getByRole("button", { name: "Logs" }));
      expect(await screen.findByLabelText("Project ID")).toHaveValue(project);
      expect(logs.mock.calls[0]?.[0]).toMatchObject({ project_id: project });
    } finally {
      history.replaceState(null, "", previous);
    }
  });

  it("ignores malformed launch IDs", async () => {
    const previous = location.href;
    history.replaceState(null, "", "?project_id=broken");
    try {
      renderView(createFakeApi(), "queue");
      expect(await screen.findByLabelText("Project filter")).toHaveValue("");
      expect(screen.queryByRole("link", { name: /Back to Hub/ })).toBeNull();
    } finally {
      history.replaceState(null, "", previous);
    }
  });

  it("renders queue health, project loop table, run filters, run detail and pagination", async () => {
    const user = userEvent.setup();
    const page2 = fixtureRuns();
    page2.items = [
      {
        ...fixtureRuns().items[0]!,
        run_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e52",
        task_title: "Second page run",
      },
    ];
    page2.has_more = false;
    page2.next_cursor = undefined;
    const getRuns = vi.fn(async (query: { cursor?: string; category?: string; project_id?: string }) =>
      query.cursor ? page2 : fixtureRuns(),
    );
    const api = createFakeApi({ getRuns });
    renderView(api, "queue", ({ target, canMutate }) => (
      <button type="button" data-testid="action-slot-button">
        {target.kind}:{canMutate ? "yes" : "no"}
      </button>
    ));
    expect(await screen.findByTestId("ops-queue-runs")).toBeInTheDocument();
    expect(await screen.findByTestId("queue-health")).toBeInTheDocument();
    expect(screen.getAllByText("P702 Project").length).toBeGreaterThan(0);
    expect(screen.getByText(/Queued 3 · Running 2/)).toBeInTheDocument();
    expect((await screen.findAllByText("Stuck task atr_pat_TEST_task_secret")).length).toBeGreaterThan(0);
    expect(screen.getByText(/Stuck criteria/)).toBeInTheDocument();

    const categorySelect = screen.getByLabelText("Category");
    await user.selectOptions(categorySelect, "stuck");
    await waitFor(() => {
      expect(
        getRuns.mock.calls.some(([query]) => query.category === "stuck"),
      ).toBe(true);
    });

    await user.selectOptions(screen.getByLabelText("Project filter"), "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20");
    await waitFor(() => {
      expect(
        getRuns.mock.calls.some(
          ([query]) =>
            query.category === "stuck" &&
            query.project_id === "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
        ),
      ).toBe(true);
    });

    await user.click(
      screen.getByRole("button", {
        name: "Inspect run: 0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50",
      }),
    );
    expect(await screen.findByTestId("run-detail")).toBeInTheDocument();
    expect(screen.getByTestId("run-detail").querySelector("dl > div")).toHaveClass("grid-cols-1", "sm:grid-cols-[minmax(7.5rem,auto)_minmax(0,1fr)]");
    expect(within(screen.getByTestId("run-detail")).getByText("verify")).toBeInTheDocument();
    expect(screen.getByTestId("action-slot-button")).toHaveTextContent("run:yes");

    await user.click(screen.getByRole("button", { name: "Load older runs" }));
    expect(await screen.findByText("Second page run")).toBeInTheDocument();
    expect(getRuns.mock.calls.some(([query]) => query.cursor === "cursor-runs-2")).toBe(true);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Load older runs" })).toBeNull());
  });

  it("renders a stopped project loop with localized stop reason and detail", async () => {
    const queue = fixtureQueue();
    queue.health.loops = { active: 0, paused: 0, draining: 0, stopped: 1, total: 1 };
    queue.projects[0] = {
      ...queue.projects[0]!,
      loop_state: "stopped",
      loop_stop_reason: "repeated_failure",
      loop_stop_detail: "The last 3 task-attributable terminal runs all failed.",
      loop_stopped_at: "2026-12-15T12:30:00.000Z",
    };
    const api = createFakeApi({ getQueue: vi.fn().mockResolvedValue(queue) });
    renderView(api, "queue");
    await screen.findByTestId("queue-health");
    expect(screen.getAllByText("Stopped").length).toBeGreaterThan(0);
    const detail = await screen.findByTestId("loop-stop-detail");
    expect(detail).toHaveTextContent("Stop reason: Repeated failure");
    expect(detail).toHaveTextContent("The last 3 task-attributable terminal runs all failed.");
  });

  it("shows empty and error states for runs", async () => {
    const user = userEvent.setup();
    const empty = createFakeApi({
      getRuns: vi.fn().mockResolvedValue({
        server_time: fixtureRuns().server_time,
        as_of: fixtureRuns().as_of,
        as_of_seq: 1,
        summary: {
          active: 0,
          stuck: 0,
          awaiting_review: 0,
          recent_failed: 0,
          recent_failed_window_ms: 86400000,
          expired_leases: 0,
        },
        stuck_criteria: "criteria",
        items: [],
        has_more: false,
      }),
    });
    const { unmount } = renderView(empty, "queue");
    expect(await screen.findByText("No runs match this filter.")).toBeInTheDocument();
    unmount();

    const getRuns = vi
      .fn()
      .mockRejectedValueOnce(networkError())
      .mockResolvedValueOnce(fixtureRuns());
    const errorApi = createFakeApi({ getRuns });
    renderView(errorApi, "queue");
    expect(await screen.findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    await user.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(getRuns).toHaveBeenCalledTimes(2));
  });
});

describe("Logs viewer", () => {
  it("applies filters, paginates, shows retention caveat and renders messages as text", async () => {
    const user = userEvent.setup();
    const page2 = fixtureLogs();
    page2.items = [
      {
        seq: 0,
        timestamp: "2026-12-15T12:30:00.000Z",
        level: "debug",
        target: "atrium_server::worker",
        message: "older entry",
      },
    ];
    page2.has_more = false;
    page2.next_cursor = undefined;
    const getLogs = vi.fn(async (query: { cursor?: string }) =>
      query.cursor ? page2 : fixtureLogs(),
    );
    const api = createFakeApi({ getLogs });
    renderView(api, "logs");
    expect(await screen.findByTestId("ops-logs")).toBeInTheDocument();
    expect(await screen.findByTestId("logs-list")).toBeInTheDocument();
    expect(
      screen.getByText(/entries are lost on restart and are not aggregated/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/2 \/ 2,000 entries/)).toBeInTheDocument();
    expect(screen.getAllByText("Redacted").length).toBeGreaterThan(0);
    const messageButton = screen.getByRole("button", {
      name: "Open log detail: #2",
    });
    expect(messageButton).toHaveTextContent("<script>alert('xss')</script>");
    expect(document.querySelector("script")).toBeNull();

    await user.selectOptions(screen.getByLabelText("Level"), "warn");
    await user.type(screen.getByLabelText("Target"), "atrium_server::http");
    await user.type(screen.getByLabelText("Request ID"), "req-9");
    await user.type(screen.getByLabelText("Since (UTC RFC 3339)"), "2026-12-15T12:00:00.000Z");
    await user.type(screen.getByLabelText("Text search"), "login");
    await user.click(screen.getByRole("button", { name: "Apply filters" }));
    await waitFor(() => {
      const last = getLogs.mock.calls.at(-1)?.[0];
      expect(last).toMatchObject({
        level: "warn",
        target: "atrium_server::http",
        request_id: "req-9",
        since: "2026-12-15T12:00:00.000Z",
        q: "login",
        limit: 50,
      });
    });

    await user.click(screen.getByRole("button", { name: "Load older entries" }));
    expect(await screen.findByText("older entry")).toBeInTheDocument();
    expect(getLogs.mock.calls.some(([query]) => query.cursor === "cursor-logs-2")).toBe(true);

    await user.click(screen.getByRole("button", { name: "Clear filters" }));
    await waitFor(() => {
      const last = getLogs.mock.calls.at(-1)?.[0];
      expect(last).toEqual({ limit: 50 });
    });
  });

  it("opens a read-only JSON detail dialog, copies and closes on Escape", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const api = createFakeApi();
    renderView(api, "logs");
    const trigger = await screen.findByRole("button", { name: "Open log detail: #2" });
    trigger.focus();
    await user.click(trigger);
    const dialog = await screen.findByTestId("log-detail-dialog");
    expect(within(dialog).getByText("Log entry detail")).toBeInTheDocument();
    const pre = dialog.querySelector("pre");
    expect(pre).not.toBeNull();
    expect(pre?.textContent).toContain('"authorization": "[REDACTED]"');
    expect(pre?.textContent).toContain("<script>alert('xss')</script>");
    expect(dialog.querySelector("script")).toBeNull();
    expect(screen.queryByText(/TEST_HEADER/)).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Copy JSON" }));
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(await within(dialog).findByText("Copied to clipboard")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByTestId("log-detail-dialog")).toBeNull());
  });

  it("sanitizes exported log JSON and handles empty/error states", async () => {
    const item = fixtureLogs().items[0]!;
    const sanitized = sanitizeLogEntry(item);
    expect(JSON.stringify(sanitized)).not.toContain("token_hash");
    expect(logsExportJson([item])).toContain("[REDACTED]");
    expect(toLogsQuery({ level: "", target: " ", requestId: "", projectId: "", workerId: "", actorId: "", q: "", since: "" })).toEqual({ limit: 50 });

    const empty = createFakeApi({
      getLogs: vi.fn().mockResolvedValue({
        server_time: fixtureLogs().server_time,
        as_of: fixtureLogs().as_of,
        items: [],
        has_more: false,
        retention: fixtureLogs().retention,
      }),
    });
    const { unmount } = renderView(empty, "logs");
    expect(await screen.findByText("No log entries match the current filters.")).toBeInTheDocument();
    unmount();

    const failing = createFakeApi({ getLogs: vi.fn().mockRejectedValue(networkError()) });
    renderView(failing, "logs");
    expect(await screen.findByRole("alert")).toHaveTextContent(/server is unreachable/i);
  });
});
