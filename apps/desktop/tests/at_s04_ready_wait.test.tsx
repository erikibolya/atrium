import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { HubModule, createHubApi } from "../src/modules/hub";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import {
  READY_WAIT_REFRESH_MS,
  ReadyWaitNotice,
} from "../src/modules/hub/ReadyWaitNotice";
import type { ReadyWaitCause, ReadyWaitIncidentView } from "../src/modules/hub/types";
import { RealtimeQueryBridge, queryKeys } from "../src/lib/events/reconcile";
import type { EventEnvelope } from "../src/lib/events/types";
import { PROJECT_ID, TASK_ID, createFakeHubApi, makePreferences, makeReadyWait, makeSession } from "./p6_03_fakes";

const alertIncident: ReadyWaitIncidentView = {
  id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f70",
  project_id: PROJECT_ID,
  cause: "worker_unavailable",
  status: "open",
  severity: "critical",
  ready_task_count: 2,
  oldest_ready_at: "2026-12-15T12:28:00.000Z",
  oldest_wait_ms: 420_000,
  summary: "2 Ready task(s) waited over 5 min with no active worker.",
  explanation:
    "The supervisor found long-waiting Ready work, but no worker has a fresh heartbeat. This check did not enqueue or modify any work.",
  recommendation:
    "Start or reconnect a worker and verify its heartbeat, status and project allowlist.",
  task_ids: [TASK_ID],
  opened_at: "2026-12-15T12:34:00.000Z",
  last_observed_at: "2026-12-15T12:35:00.000Z",
};

describe("AT-S04 Hub Ready-queue notification", () => {
  it("explains an expired deadline even before a task has waited long enough for an incident", async () => {
    const api = createFakeHubApi({ state: {
      preferences: makePreferences({ locale: "cs" }),
      readyWait: makeReadyWait({ hold: { reason: "deadline", ready_count: 21 } }),
    } });
    render(<HubModule api={api} />);
    const status = (await screen.findByText("Čas pro spuštění dalších úkolů vypršel")).closest("section")!;
    expect(status).toHaveAttribute("role", "status");
    expect(status).toHaveTextContent("21 úkolů");
    await userEvent.click(status.querySelector("summary")!);
    expect(status).toHaveTextContent("Pro pokračování musí správce určit nový čas");
    expect(status).not.toHaveTextContent("No action needed");
    expect(status.querySelector("button")).toBeNull();
  });

  it("requires a fresh confirmation and duration before resuming the project after one preview", async () => {
    const session = makeSession();
    session.available_projects[0]!.role = "manager";
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: {
      session,
      readyWait: makeReadyWait({ hold: { reason: "preview_paused", ready_count: 21, preview_revision: 10 } }),
    } });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<HubModule api={api} queryClient={client} />);
    const heading = await screen.findByText("Project queue paused after a Design preview");
    await user.click(heading);
    const open = async () => user.click(await screen.findByRole("button", { name: "Resume project queue…" }));
    await open();
    const submit = () => screen.getByRole("button", { name: "Resume all eligible work" });
    const duration = () => screen.getByRole("spinbutton", { name: "Allow new starts for (minutes)" });
    expect(screen.getByRole("dialog")).toHaveTextContent("Checkout Revamp");
    expect(screen.getByRole("dialog")).toHaveTextContent("21");
    expect(screen.getByRole("dialog")).toHaveTextContent(/publish reviewed changes/);
    expect(submit()).toBeDisabled();
    await user.type(duration(), "61");
    expect(submit()).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(api.state.readyWait.hold?.preview_revision).toBe(10);
    await open();
    expect(duration()).toHaveValue(null);
    await user.type(duration(), "10");
    expect(submit()).toBeEnabled();
    api.state.readyWait.hold!.preview_revision = 11;
    await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.readyWait(PROJECT_ID) }); });
    await waitFor(() => expect(submit()).toBeDisabled());
    expect(screen.getByRole("alert")).toHaveTextContent("changed elsewhere");
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(api.calls.filter(c => c.method === "resumeProjectQueue")).toHaveLength(0);
    await open();
    await user.type(duration(), "5");
    const before = Date.now();
    await user.click(submit());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(heading).not.toBeInTheDocument());
    expect(api.state.readyWait.hold).toBeUndefined();
    const calls = api.calls.filter(c => c.method === "resumeProjectQueue");
    expect(calls).toHaveLength(1);
    expect(calls[0]!.args.slice(0, 2)).toEqual([PROJECT_ID, 11]);
    const deadline = Date.parse(String(calls[0]!.args[2]));
    expect(deadline).toBeGreaterThanOrEqual(before + 300_000);
    expect(deadline).toBeLessThanOrEqual(Date.now() + 300_000);
  });

  it.each(["member", "pat", "active"] as const)("keeps preview scope informational for %s", async kind => {
    const session = makeSession();
    if (kind !== "member") session.available_projects[0]!.role = "manager";
    if (kind === "pat") Object.assign(session.principal, { kind: "pat", scopes: ["project:write","task:read"] });
    const api = createFakeHubApi({ state: {
      session, readyWait: makeReadyWait({ hold: kind === "active"
        ? { reason: "preview_only", ready_count: 3 }
        : { reason: "preview_paused", ready_count: 3, preview_revision: 2 } }),
    } });
    render(<HubModule api={api} />);
    const heading = await screen.findByText(kind === "active" ? "Only one Design preview can start" :
      "Project queue paused after a Design preview");
    await userEvent.click(heading);
    expect(heading.closest("section")).toHaveTextContent("3 tasks");
    expect(screen.queryByRole("button", { name: "Resume project queue…" })).not.toBeInTheDocument();
  });

  it("sends an explicit versioned resume and rejects a different project, stale scope or deadline", async () => {
    const deadline = "2026-12-15T12:45:56.789Z";
    const response = { project_id: PROJECT_ID, revision: 6, state: "active", deadline_at: deadline };
    const wrong = [{ project_id: "other" }, { state: "stopped" }, { revision: 5 }, { deadline_at: null },
      { only_task_id: TASK_ID }, { only_generation_job_id: TASK_ID }];
    const api = createHubApi(async request => {
      expect(request).toMatchObject({ method: "POST", path: `/api/v1/projects/${PROJECT_ID}/loop/resume` });
      expect(request.body).toEqual({ expected_revision: 5, resume_all_tasks: true, deadline_at: deadline });
      return { status: 200, ok: true, body: { ...response, ...wrong.shift() } };
    });
    for (let i = 0; i < 6; i++) {
      await expect(api.resumeProjectQueue(PROJECT_ID, 5, deadline)).rejects.toMatchObject({ status: 502 });
    }
    await expect(api.resumeProjectQueue(PROJECT_ID, 5, deadline)).resolves.toBeUndefined();
  });

  it("keeps a normal wait compact and explains directly in Czech how to check prerequisites", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: {
      preferences: makePreferences({ locale: "cs", revision: 1 }),
      readyWait: makeReadyWait({ state: "waiting", cause: "dependencies", alert: false,
        total_ready_count: 21, primary_task_count: 12, long_waiting_count: 15,
        explanation: "Diagnostic explanation", recommendation: "Diagnostic recommendation" }),
    } });
    render(<HubModule api={api} />);
    const summary = await screen.findByText("Čeká se na předchozí úkoly");
    const notice = summary.closest("section")!;
    expect(notice).toHaveAttribute("role", "status");
    expect(notice).toHaveTextContent("12 úkolů");
    expect(notice).not.toHaveClass("bg-warning-bg");
    expect(screen.getByText("Diagnostic explanation")).not.toBeVisible();
    await user.click(summary);
    expect(screen.getByText(/V detailu úkolu otevřete/)).toBeVisible();
    expect(screen.getByText("Diagnostic explanation")).toBeVisible();
    expect(screen.getByText("Diagnostic recommendation")).toBeVisible();
    await user.click(summary);
    expect(screen.getByText("Diagnostic recommendation")).not.toBeVisible();
    expect(api.state.readyWait.primary_task_count).toBe(12);
  });

  it.each([
    ["cs", "Čeká se na podklady z Designu", "Zkontrolujte náhled schválené varianty v Designu."],
    ["en", "Waiting for Design references", "Check the approved variant’s preview in Design."],
  ] as const)("identifies a Design dependency and tells the user where to restore it (%s)", async (locale, title, action) => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: {
      preferences: makePreferences({ locale, revision: 1 }),
      readyWait: makeReadyWait({ state: "waiting", cause: "dependencies", alert: false,
        total_ready_count: 1, primary_task_count: 1, long_waiting_count: 1,
        design_waiting_count: 1, task_ids: [TASK_ID] }),
    } });
    render(<HubModule api={api} />);
    const summary = await screen.findByText(title);
    expect(summary.closest("section")).toHaveAttribute("role", "status");
    await user.click(summary);
    expect(screen.getByText(action, { exact: false })).toBeVisible();
    expect(screen.queryByText(/V detailu úkolu otevřete|Open Dependencies/)).not.toBeInTheDocument();
    expect(api.state.readyWait.task_ids).toEqual([TASK_ID]);
  });

  it.each([
    ["cs", "Čeká se na podklady z Capture", "Obnovte původní snímek, video nebo záznam aktivity"],
    ["en", "Waiting for Capture inputs", "Restore the original screenshot, video or trace"],
  ] as const)("explains missing Capture inputs without suggesting a worker restart (%s)", async (locale, title, action) => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: {
      preferences: makePreferences({ locale, revision: 1 }),
      readyWait: makeReadyWait({ state: "waiting", cause: "dependencies", alert: false,
        total_ready_count: 1, primary_task_count: 1, long_waiting_count: 1,
        capture_waiting_count: 1, task_ids: [TASK_ID] }),
    } });
    render(<HubModule api={api} />);
    const summary = await screen.findByText(title);
    expect(summary.closest("section")).toHaveAttribute("role", "status");
    await user.click(summary);
    expect(screen.getByText(action, { exact: false })).toBeVisible();
    expect(screen.queryByText(/V detailu úkolu otevřete|Open Dependencies|Check the approved variant/)).not.toBeInTheDocument();
    expect(api.state.readyWait.task_ids).toEqual([TASK_ID]);
  });

  it("keeps both recovery instructions when design and capture wait together", async () => {
    const api = createFakeHubApi({ state: {
      readyWait: makeReadyWait({ state: "waiting", cause: "dependencies", alert: false,
        total_ready_count: 2, primary_task_count: 2, long_waiting_count: 2,
        design_waiting_count: 1, capture_waiting_count: 1 }),
    } });
    render(<HubModule api={api} />);
    const notice = await screen.findByRole("status", {name: /Ready queue/i});
    await userEvent.click(notice.querySelector("summary")!);
    expect(screen.getByText(/Check the approved variant/)).toBeVisible();
    expect(screen.getByText(/Restore the original screenshot/)).toBeVisible();
  });

  it("shows the alert explanation and recommendation for an actionable incident", async () => {
    const api = createFakeHubApi({
      state: {
        readyWait: makeReadyWait({
          state: "alert",
          cause: "worker_unavailable",
          alert: true,
          total_ready_count: 2,
          long_waiting_count: 2,
          oldest_wait_ms: 420_000,
          task_ids: [TASK_ID],
          summary: alertIncident.summary,
          explanation: alertIncident.explanation,
          recommendation: alertIncident.recommendation,
          cause_counts: { worker_unavailable: 2 },
          open_incident: alertIncident,
          incidents: [alertIncident],
        }),
      },
    });
    render(<HubModule api={api} />);
    const banner = await screen.findByRole("alert");
    expect(banner).toHaveAttribute("data-hub-ready-wait", "alert");
    expect(banner).toHaveAttribute("data-ready-wait-cause", "worker_unavailable");
    expect(banner).toHaveTextContent("Worker unavailable");
    expect(banner.querySelector("summary")).toHaveTextContent("Worker unavailable");
    await userEvent.click(banner.querySelector("summary")!);
    expect(banner.querySelector("[data-ready-wait-recommendation]")).toBeVisible();
    expect(
      banner.querySelector("[data-ready-wait-explanation]")?.textContent,
    ).toContain("did not enqueue");
    expect(
      banner.querySelector("[data-ready-wait-recommendation]")?.textContent,
    ).toContain("Start or reconnect a worker");
    expect(api.calls.some((call) => call.method === "getReadyWait")).toBe(true);
  });

  it("shows the actionable cause count and age instead of aggregate legitimate waits", async () => {
    const api = createFakeHubApi({
      state: {
        readyWait: makeReadyWait({
          state: "alert",
          cause: "worker_unavailable",
          alert: true,
          total_ready_count: 3,
          long_waiting_count: 3,
          oldest_ready_at: "2026-12-15T10:00:00.000Z",
          oldest_wait_ms: 7_200_000,
          primary_task_count: 1,
          primary_oldest_ready_at: "2026-12-15T12:28:00.000Z",
          primary_oldest_wait_ms: 70_000,
          task_ids: [TASK_ID],
          summary: "1 Ready task(s) waited over 5 min with no active worker.",
          explanation: alertIncident.explanation,
          recommendation: alertIncident.recommendation,
          cause_counts: { worker_unavailable: 1, budget: 2 },
          open_incident: alertIncident,
          incidents: [alertIncident],
        }),
      },
    });
    render(<HubModule api={api} />);
    const banner = await screen.findByRole("alert");
    expect(banner).toHaveAttribute("data-hub-ready-wait", "alert");
    const count = banner.querySelector("[data-ready-wait-count]");
    expect(count).toHaveAttribute("data-ready-wait-count", "1");
    expect(count?.textContent).toBe("1 task");
    expect(count?.textContent).not.toContain("3 tasks");
    const oldest = banner.querySelector("[data-ready-wait-oldest]");
    expect(oldest).toHaveTextContent("1 min");
    expect(oldest?.textContent).not.toContain("120 min");
  });

  it("shows legitimate waits as a non-alert explanation and hides healthy state", async () => {
    const api = createFakeHubApi({
      state: {
        readyWait: makeReadyWait({
          state: "waiting",
          cause: "working_hours",
          alert: false,
          total_ready_count: 1,
          long_waiting_count: 1,
          oldest_wait_ms: 360_000,
          summary: "1 Ready task(s) are waiting for project working hours.",
          explanation: "Long-waiting Ready work is outside the project working hours window.",
          recommendation: "Wait for the next working-hours window or adjust the schedule.",
          cause_counts: { working_hours: 1 },
        }),
      },
    });
    const { unmount } = render(<HubModule api={api} />);
    await screen.findByText("Add receipt PDF export");
    const banner = await waitFor(() => {
      const element = document.querySelector('[data-hub-ready-wait="waiting"]');
      expect(element).not.toBeNull();
      return element as HTMLElement;
    });
    expect(banner).toHaveAttribute("data-ready-wait-cause", "working_hours");
    expect(banner.querySelector("summary")).toHaveTextContent("Outside working hours");
    expect(banner).toHaveTextContent("Wait for the next working-hours window");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    unmount();

    const healthy = createFakeHubApi();
    render(<HubModule api={healthy} />);
    await screen.findByText("Add receipt PDF export");
    expect(document.querySelector("[data-hub-ready-wait]")).toBeNull();
  });

  it("shows an unexplained wait without alert styling when no blocking cause is classified", async () => {
    const api = createFakeHubApi({
      state: {
        readyWait: makeReadyWait({
          state: "waiting",
          alert: false,
          total_ready_count: 1,
          long_waiting_count: 1,
          oldest_wait_ms: 300_000,
          summary: "1 Ready task(s) are waiting.",
          explanation:
            "Long-waiting Ready work has no blocking cause and capacity is not saturated.",
          recommendation: "Inspect the project loop, planner plan and worker polling in the Hub.",
          cause_counts: {},
        }),
      },
    });
    render(<HubModule api={api} />);
    await screen.findByText("Add receipt PDF export");
    const banner = await waitFor(() => {
      const element = document.querySelector('[data-hub-ready-wait="waiting"]');
      expect(element).not.toBeNull();
      return element as HTMLElement;
    });
    expect(banner).toHaveAttribute("data-ready-wait-cause", "none");
    expect(banner).toHaveTextContent("No blocking cause detected");
    expect(banner).toHaveTextContent("Inspect the project loop");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("wires the Hub API client to the project supervisor ready-wait endpoint", async () => {
    const requests: Array<{ path: string; method: string }> = [];
    const api = createHubApi(async (request) => {
      requests.push({ path: request.path, method: request.method });
      return {
        status: 200,
        ok: true,
        body: makeReadyWait({ state: "healthy" }),
      };
    });
    const view = await api.getReadyWait(PROJECT_ID);
    expect(view.state).toBe("healthy");
    expect(requests).toEqual([
      {
        method: "GET",
        path: `/api/v1/projects/${PROJECT_ID}/supervisor/ready-wait`,
      },
    ]);
  });

  it("updates the Hub incident live from supervisor realtime events without a manual refresh", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
    });
    const bridge = new RealtimeQueryBridge(queryClient);
    const api = createFakeHubApi();
    render(<HubModule api={api} queryClient={queryClient} />);
    await screen.findByText("Add receipt PDF export");
    await waitFor(() => {
      expect(api.calls.filter((call) => call.method === "getReadyWait")).toHaveLength(1);
    });
    expect(document.querySelector("[data-hub-ready-wait]")).toBeNull();

    api.state.readyWait = makeReadyWait({
      state: "alert",
      cause: "worker_unavailable",
      alert: true,
      total_ready_count: 1,
      long_waiting_count: 1,
      oldest_wait_ms: 420_000,
      task_ids: [TASK_ID],
      summary: alertIncident.summary,
      explanation: alertIncident.explanation,
      recommendation: alertIncident.recommendation,
      cause_counts: { worker_unavailable: 1 },
      open_incident: alertIncident,
      incidents: [alertIncident],
    });
    bridge.apply({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f31",
      seq: 21,
      stream_id: `project:${PROJECT_ID}`,
      type: "supervisor.ready_incident_opened",
      version: 1,
      project_id: PROJECT_ID,
      occurred_at: "2026-12-15T12:35:00.000Z",
      actor: { kind: "system", id: "supervisor" },
      resource: { kind: "supervisor_ready_incident", id: alertIncident.id, revision: 1 },
      payload: { incident_id: alertIncident.id, cause: "worker_unavailable" },
    } satisfies EventEnvelope);
    const opened = await screen.findByRole("alert");
    expect(opened).toHaveAttribute("data-hub-ready-wait", "alert");
    expect(opened).toHaveTextContent("Worker unavailable");

    api.state.readyWait = makeReadyWait({
      state: "healthy",
      open_incident: undefined,
      incidents: [
        {
          ...alertIncident,
          status: "resolved",
          resolution: "picked_up",
          resolved_at: "2026-12-15T12:36:00.000Z",
        },
      ],
    });
    bridge.apply({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f32",
      seq: 22,
      stream_id: `project:${PROJECT_ID}`,
      type: "supervisor.ready_incident_resolved",
      version: 1,
      project_id: PROJECT_ID,
      occurred_at: "2026-12-15T12:36:00.000Z",
      actor: { kind: "system", id: "supervisor" },
      resource: { kind: "supervisor_ready_incident", id: alertIncident.id, revision: 2 },
      payload: { incident_id: alertIncident.id, resolution: "picked_up" },
    } satisfies EventEnvelope);
    await waitFor(() => {
      expect(document.querySelector("[data-hub-ready-wait]")).toBeNull();
    });
    expect(queryClient.getQueryState(queryKeys.readyWait(PROJECT_ID))).toBeDefined();
    expect(api.calls.filter((call) => call.method === "getReadyWait")).toHaveLength(3);
  });

  it("clears the Hub incident live after pickup without a manual refresh", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
    });
    const bridge = new RealtimeQueryBridge(queryClient);
    const api = createFakeHubApi({
      state: {
        readyWait: makeReadyWait({
          state: "alert",
          cause: "worker_unavailable",
          alert: true,
          total_ready_count: 1,
          long_waiting_count: 1,
          oldest_wait_ms: 420_000,
          task_ids: [TASK_ID],
          summary: alertIncident.summary,
          explanation: alertIncident.explanation,
          recommendation: alertIncident.recommendation,
          cause_counts: { worker_unavailable: 1 },
          open_incident: alertIncident,
          incidents: [alertIncident],
        }),
      },
    });
    render(<HubModule api={api} queryClient={queryClient} />);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveAttribute("data-hub-ready-wait", "alert");
    const callsBeforeResolve = api.calls.filter(
      (call) => call.method === "getReadyWait",
    ).length;

    // A pickup advances the incident resource revision (1 -> 2); the resolved event must clear
    // the live alert by refetching the authoritative ready-wait view.
    api.state.readyWait = makeReadyWait({
      state: "healthy",
      open_incident: undefined,
      incidents: [
        {
          ...alertIncident,
          status: "resolved",
          resolution: "picked_up",
          resolved_at: "2026-12-15T12:36:00.000Z",
        },
      ],
    });
    bridge.apply({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f42",
      seq: 31,
      stream_id: `project:${PROJECT_ID}`,
      type: "supervisor.ready_incident_resolved",
      version: 1,
      project_id: PROJECT_ID,
      occurred_at: "2026-12-15T12:36:00.000Z",
      actor: { kind: "system", id: "supervisor" },
      resource: { kind: "supervisor_ready_incident", id: alertIncident.id, revision: 2 },
      payload: { incident_id: alertIncident.id, resolution: "picked_up" },
    } satisfies EventEnvelope);

    await waitFor(() => {
      expect(document.querySelector("[data-hub-ready-wait]")).toBeNull();
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    });
    expect(
      api.calls.filter((call) => call.method === "getReadyWait").length,
    ).toBeGreaterThan(callsBeforeResolve);
    const state = queryClient.getQueryData<{ state: string; open_incident?: unknown }>(
      queryKeys.readyWait(PROJECT_ID),
    );
    expect(state?.state).toBe("healthy");
    expect(state?.open_incident).toBeUndefined();
  });

  it("refreshes Hub diagnostics on a non-incident project event", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
    });
    const bridge = new RealtimeQueryBridge(queryClient);
    const api = createFakeHubApi({
      state: {
        readyWait: makeReadyWait({
          state: "waiting",
          cause: "working_hours",
          alert: false,
          total_ready_count: 1,
          long_waiting_count: 1,
          oldest_wait_ms: 360_000,
          summary: "1 Ready task(s) are waiting for project working hours.",
          explanation: "Outside the project working-hours window.",
          recommendation: "Wait for the next working-hours window.",
          cause_counts: { working_hours: 1 },
        }),
      },
    });
    render(<HubModule api={api} queryClient={queryClient} />);
    await screen.findByText("Add receipt PDF export");
    const initial = await waitFor(() => {
      const element = document.querySelector('[data-hub-ready-wait="waiting"]');
      expect(element).not.toBeNull();
      return element as HTMLElement;
    });
    expect(initial).toHaveAttribute("data-ready-wait-cause", "working_hours");
    const callsBefore = api.calls.filter((call) => call.method === "getReadyWait").length;

    // A task/run/budget/project state event changes the live diagnostics without emitting any
    // supervisor ready-incident event; the Hub must still refetch the authoritative view.
    api.state.readyWait = makeReadyWait({
      state: "waiting",
      cause: "dependencies",
      alert: false,
      total_ready_count: 1,
      long_waiting_count: 1,
      oldest_wait_ms: 420_000,
      summary: "1 Ready task(s) are waiting on open dependencies.",
      explanation: "Updated dependency explanation from a non-incident event.",
      recommendation: "Complete or cancel the blocking dependency.",
      cause_counts: { dependencies: 1 },
    });
    bridge.apply({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f51",
      seq: 41,
      stream_id: `project:${PROJECT_ID}`,
      type: "task.status_changed",
      version: 1,
      project_id: PROJECT_ID,
      occurred_at: "2026-12-15T12:36:00.000Z",
      actor: { kind: "worker", id: "worker-1" },
      resource: { kind: "task", id: TASK_ID, revision: 9 },
      payload: { task_id: TASK_ID, to_status: "running" },
    } satisfies EventEnvelope);

    await waitFor(() => {
      const element = document.querySelector('[data-hub-ready-wait="waiting"]');
      expect(element).toHaveAttribute("data-ready-wait-cause", "dependencies");
      expect(element).toHaveTextContent("Updated dependency explanation");
    });
    expect(
      api.calls.filter((call) => call.method === "getReadyWait").length,
    ).toBeGreaterThan(callsBefore);
  });

  it("polls Hub diagnostics when no realtime event is emitted", async () => {
    vi.useFakeTimers();
    try {
      const queryClient = new QueryClient({
        defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
      });
      const api = createFakeHubApi({
        state: {
          readyWait: makeReadyWait({
            state: "waiting",
            cause: "working_hours",
            alert: false,
            total_ready_count: 1,
            long_waiting_count: 1,
            oldest_wait_ms: 360_000,
            summary: "Waiting for working hours.",
            explanation: "Initial working-hours explanation.",
            recommendation: "Wait for the next working-hours window.",
            cause_counts: { working_hours: 1 },
          }),
        },
      });
      render(
        <QueryClientProvider client={queryClient}>
          <HubI18nProvider locale="en">
            <ReadyWaitNotice api={api} projectId={PROJECT_ID} />
          </HubI18nProvider>
        </QueryClientProvider>,
      );
      await act(async () => {
        await vi.advanceTimersByTimeAsync(0);
      });
      expect(
        document.querySelector('[data-hub-ready-wait="waiting"]'),
      ).toHaveAttribute("data-ready-wait-cause", "working_hours");
      const callsBefore = api.calls.filter((call) => call.method === "getReadyWait").length;

      api.state.readyWait = makeReadyWait({
        state: "waiting",
        cause: "budget",
        alert: false,
        total_ready_count: 1,
        long_waiting_count: 1,
        oldest_wait_ms: 420_000,
        summary: "Waiting on budget.",
        explanation: "Budget wait explanation picked up without any event.",
        recommendation: "Raise or reset the budget limit.",
        cause_counts: { budget: 1 },
      });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READY_WAIT_REFRESH_MS + 50);
      });
      const banner = document.querySelector('[data-hub-ready-wait="waiting"]');
      expect(banner).toHaveAttribute("data-ready-wait-cause", "budget");
      expect(banner).toHaveTextContent("Budget wait explanation picked up without any event");
      expect(
        api.calls.filter((call) => call.method === "getReadyWait").length,
      ).toBeGreaterThan(callsBefore);
    } finally {
      vi.useRealTimers();
    }
  });

  it("renders the explanation and recommendation for all six waiting causes and suppressed pause", async () => {
    const cases: Array<{
      cause: ReadyWaitCause;
      alert: boolean;
      label: string;
    }> = [
      { cause: "worker_unavailable", alert: true, label: "Worker unavailable" },
      { cause: "capacity", alert: true, label: "All workers are busy" },
      { cause: "dependencies", alert: false, label: "Waiting for prerequisites" },
      { cause: "working_hours", alert: false, label: "Outside working hours" },
      { cause: "review", alert: false, label: "Waiting for review" },
      { cause: "budget", alert: false, label: "Waiting for budget" },
    ];
    for (const entry of cases) {
      const api = createFakeHubApi({
        state: {
          readyWait: makeReadyWait({
            state: entry.alert ? "alert" : "waiting",
            cause: entry.cause,
            alert: entry.alert,
            total_ready_count: 1,
            long_waiting_count: 1,
            oldest_wait_ms: 360_000,
            summary: `Summary for ${entry.cause}`,
            explanation: `Explanation for ${entry.cause}`,
            recommendation: `Recommendation for ${entry.cause}`,
            cause_counts: { [entry.cause]: 1 },
          }),
        },
      });
      const { unmount } = render(<HubModule api={api} />);
      const banner = await waitFor(() => {
        const element = document.querySelector("[data-hub-ready-wait]");
        expect(element).not.toBeNull();
        return element as HTMLElement;
      });
      expect(banner).toHaveAttribute(
        "data-hub-ready-wait",
        entry.alert ? "alert" : "waiting",
      );
      expect(banner).toHaveAttribute("data-ready-wait-cause", entry.cause);
      expect(banner.getAttribute("role")).toBe(entry.alert ? "alert" : "status");
      expect(banner.querySelector("summary")).toHaveTextContent(entry.label);
      await userEvent.click(banner.querySelector("summary")!);
      expect(banner.querySelector("[data-ready-wait-explanation]")).toBeVisible();
      expect(
        banner.querySelector("[data-ready-wait-explanation]")?.textContent,
      ).toContain(`Explanation for ${entry.cause}`);
      expect(
        banner.querySelector("[data-ready-wait-recommendation]")?.textContent,
      ).toContain(`Recommendation for ${entry.cause}`);
      unmount();
    }

    const suppressedApi = createFakeHubApi({
      state: {
        readyWait: makeReadyWait({
          state: "suppressed",
          alert: false,
          total_ready_count: 1,
          long_waiting_count: 1,
          summary: "Ready work is paused or draining.",
          explanation: "Paused explanation.",
          recommendation: "Resume or finish drain recommendation.",
          cause_counts: {},
        }),
      },
    });
    render(<HubModule api={suppressedApi} />);
    const suppressed = await waitFor(() => {
      const element = document.querySelector('[data-hub-ready-wait="suppressed"]');
      expect(element).not.toBeNull();
      return element as HTMLElement;
    });
    expect(suppressed.getAttribute("role")).toBe("status");
    expect(suppressed.querySelector("summary")).toHaveTextContent("New work is on hold");
    expect(suppressed).toHaveTextContent("Ready work is paused or draining");
    expect(
      suppressed.querySelector("[data-ready-wait-recommendation]")?.textContent,
    ).toContain("Resume or finish drain");
  });
});
