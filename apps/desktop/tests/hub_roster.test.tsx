import { QueryClient } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { RealtimeQueryBridge, queryKeys } from "../src/lib/events/reconcile";
import { HubApiError, HubModule } from "../src/modules/hub";
import {
  AGENT_ID, PROJECT_ID, ROLE_ID, RUN_ID, TASK_ID, createFakeHubApi, makeAgent,
  makeModelAvailabilityPause, makeRole, makeRun, makeRunEvents, makeSession, makeTask, makeTeam,
} from "./p6_03_fakes";

const unverified = /Could not verify the server response/;
const denied = () => new HubApiError(403, { code: "forbidden" });

function fixture() {
  const user = userEvent.setup({ delay: null });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 5000 } } });
  const bridge = new RealtimeQueryBridge(client);
  const session = makeSession();
  session.available_projects[0]!.role = "manager";
  const api = createFakeHubApi({ state: {
    session,
    task: makeTask({ role_key: "programmer" }),
    agents: [makeAgent({ name: "First builder" })],
    roles: [makeRole({ name: "Build operator" })],
    runs: [makeRun({ agent_id: AGENT_ID, agent_model: "local/current" })],
  } });
  const mount = async () => {
    render(<HubModule api={api} queryClient={client}
      preferencesCache={{ load: () => null, save: () => {}, clear: () => {} }} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    await within(roster).findByText(/local\/current/);
    return roster;
  };
  const settings = async (roster: HTMLElement) => {
    await user.click(within(roster).getByRole("button", { name: "New agent" }));
    const dialog = await screen.findByRole("dialog", { name: "Project settings" });
    await within(dialog).findByText("First builder");
    return dialog;
  };
  return { api, client, bridge, user, mount, settings };
}

describe("Hub live roster and role settings", () => {
  it("keeps a deleted task off the board, desks and model pauses when list replies lag behind", async () => {
    const { user, api, mount, client, bridge } = fixture();
    api.state.modelAvailability = [makeModelAvailabilityPause({ task_id: TASK_ID, worker_name: "Removed worker" })];
    api.state.needsAttention = {
      count: 1, items: [{ task_id: TASK_ID, title: "Removed item", reasons: ["configuration_failure"] }],
    };
    const roster = await mount();
    await within(roster).findByText(/Removed worker/);
    expect(await screen.findByRole("button", { name: /Add receipt PDF export/ })).toBeVisible();
    const reads = api.calls.filter(c => c.method === "getTask").length;
    await act(async () => {
      bridge.apply({ ...makeRunEvents()[0]!, type: "task.deleted", seq: 5,
        stream_id: `project:${PROJECT_ID}`, resource: { kind: "task", id: TASK_ID, revision: 15 },
        payload: { task_id: TASK_ID } });
      await client.refetchQueries({ type: "active" });
    });
    await waitFor(() => expect(roster).not.toHaveTextContent(/local\/current|Removed worker/));
    expect(roster.querySelector("[data-agent-current-run]")).toBeNull();
    expect(roster.querySelector("[data-roster-agent]")).toHaveAttribute("data-agent-state", "active");
    expect(screen.queryByRole("button", { name: /Add receipt PDF export/ })).toBeNull();
    expect(screen.getByRole("tab", { name: /^Queued/ })).toHaveAttribute("data-tab-count", "0");
    expect(screen.getByText("0 of 0 shown")).toBeVisible();
    expect(client.getQueryData(queryKeys.projectRuns(PROJECT_ID))).toMatchObject({ items: [] });
    expect(api.calls.filter(c => c.method === "getTask")).toHaveLength(reads);
    await user.click(screen.getByRole("tab", { name: /Needs attention/ }));
    expect(screen.queryByText("Removed item")).toBeNull();
  });

  it("removes a deleted task from offline board and pause snapshots without clearing their errors", async () => {
    const { api, client, bridge, mount } = fixture();
    const key = [...queryKeys.roster(PROJECT_ID), "model-availability"];
    api.state.modelAvailability = [
      makeModelAvailabilityPause({ task_id: TASK_ID, worker_name: "Removed worker" }),
      makeModelAvailabilityPause({ id: "survives", task_id: "other", worker_name: "Surviving worker" }),
    ];
    const roster = await mount();
    await within(roster).findByText(/Removed worker/);
    await screen.findByText("Add receipt PDF export");
    const offline = async () => { throw new HubApiError(0, { code: "network_error" }); };
    api.getBoard = offline;
    api.listModelAvailability = offline;
    await act(async () => {
      await client.refetchQueries({ queryKey: key });
      await client.refetchQueries({ queryKey: queryKeys.board(PROJECT_ID) });
    });
    await within(roster).findByText("Could not refresh model availability.");
    expect(roster).toHaveTextContent("Removed worker");
    expect(screen.getByText("Add receipt PDF export")).toBeVisible();
    await act(async () => {
      bridge.apply({ ...makeRunEvents()[0]!, type: "task.deleted", seq: 5,
        stream_id: `project:${PROJECT_ID}`, resource: { kind: "task", id: TASK_ID, revision: 15 },
        payload: { task_id: TASK_ID } });
      await client.refetchQueries({ queryKey: key });
    });
    await waitFor(() => expect(roster).not.toHaveTextContent("Removed worker"));
    expect(roster).toHaveTextContent("Surviving worker");
    expect(roster).toHaveTextContent("Could not refresh model availability.");
    expect(screen.queryByText("Add receipt PDF export")).toBeNull();
    expect(screen.getByRole("tab", { name: /^Queued/ })).toHaveAttribute("data-tab-count", "0");
    expect(client.getQueryState(key)?.status).toBe("error");
    expect(client.getQueryData(key)).toMatchObject({ items: [{ task_id: "other" }] });
  });

  it("removes a deleted child from the open goal and its counters after an older board reply", async () => {
    const { api, client, bridge, mount, user } = fixture();
    await mount();
    await user.click(screen.getByRole("tab", { name: /^In progress/ }));
    await screen.findByText("1 child needs attention");
    const goal = api.state.board.items.find(row => row.is_goal)!;
    const child = goal.children.find(row => row.needs_attention)!;
    await act(async () => {
      bridge.apply({ ...makeRunEvents()[0]!, type: "task.permanently_deleted", seq: 5,
        stream_id: `project:${PROJECT_ID}`, resource: { kind: "task", id: child.id, revision: 15 },
        payload: { task_id: child.id } });
      await client.refetchQueries({ queryKey: queryKeys.board(PROJECT_ID) });
    });
    await waitFor(() => expect(screen.queryByText(child.title)).toBeNull());
    expect(screen.queryByText("1 child needs attention")).toBeNull();
    expect(screen.getByText("Ship checkout redesign")).toBeVisible();
    expect(screen.getByRole("tab", { name: /^In progress/ })).toHaveAttribute("data-tab-count", "1");
    const cached = client.getQueriesData({ queryKey: queryKeys.board(PROJECT_ID), type: "active" });
    expect(cached[0]?.[1]).toMatchObject({ items: [{
      id: goal.id, child_count: 2, open_child_count: goal.open_child_count - 1, attention_child_count: 0,
    }] });
  });

  it("removes the released run's desk and models in both open views on the system event", async () => {
    const { api, mount, settings, bridge } = fixture();
    Object.assign(api.state.agents[0]!, { active_run_id: RUN_ID, active_task_id: TASK_ID, active_model: "local/current" });
    const roster = await mount();
    const dialog = await settings(roster);
    expect(roster.querySelector("[data-agent-current-run]")).toHaveAttribute("data-agent-current-run", RUN_ID);
    await waitFor(() => expect(dialog).toHaveTextContent("local/current"));
    // The agents response can predate the authoritative release in the run list.
    const event = makeRunEvents()[0]!;
    Object.assign(api.state.runs[0]!, { agent_released_at: event.occurred_at, revision: 4 });
    await act(async () => {
      bridge.apply({ ...event, type: "run.event", seq: 4, actor: { kind: "system", id: "system" },
        stream_id: `project:${PROJECT_ID}`, resource: { kind: "run", id: RUN_ID, revision: 4 },
        payload: { event_type: "run.agent_released", task_id: TASK_ID } });
    });
    await waitFor(() => expect(roster.querySelector("[data-roster-agent]")).toHaveAttribute("data-agent-state", "active"));
    expect(roster.querySelector("[data-agent-current-run]")).toBeNull();
    expect(roster).not.toHaveTextContent("local/current");
    expect(roster).toHaveTextContent("1 active run");
    await waitFor(() => expect(dialog).not.toHaveTextContent("local/current"));
    expect(dialog.querySelector("[data-agent-id]")).toHaveTextContent("First builder");
    expect(api.state.runs[0]?.agent_id).toBe(AGENT_ID);
  });

  it("keeps the newer assignment when an older suspended review is on a different page", async () => {
    const { api, mount, settings } = fixture();
    const historical = { ...api.state.runs[0]!, agent_released_at: "2026-12-15T12:06:00Z", agent_model: "local/old" };
    const fresh = makeRun({ id: "fresh", agent_id: AGENT_ID, agent_model: "local/current", status: "running" });
    api.listProjectRuns = async (_projectId, query) => query?.cursor
      ? { items: [fresh], has_more: false }
      : { items: [historical], has_more: true, next_cursor: "page2" };
    const roster = await mount();
    expect(roster).toHaveTextContent("2 active runs");
    expect(roster.querySelector("[data-agent-current-run]")).toHaveAttribute("data-agent-current-run", "fresh");
    expect(roster).not.toHaveTextContent("local/old");
    const dialog = await settings(roster);
    await waitFor(() => expect(dialog).toHaveTextContent("local/current"));
    expect(dialog).not.toHaveTextContent("local/old");
  });

  it.each(["agents", "teams", "roles", "runs", "task project", "task id", "denied", "task denied"] as const)(
    "drops the old roster and settings on refresh with %s missing or outside the project", async problem => {
      const { api, user, mount, settings } = fixture();
      const roster = await mount();
      const dialog = await settings(roster);
      const foreign = { project_id: "another", name: "Private elsewhere" };
      if (problem === "agents") api.listAgents = async () => [makeAgent(foreign)];
      if (problem === "teams") api.listTeams = async () => [makeTeam(foreign)];
      if (problem === "roles") api.listRoles = async () => [makeRole(foreign)];
      if (problem === "runs") api.listProjectRuns = async () => ({ items: [makeRun({
        ...foreign, agent_id: AGENT_ID, agent_model: "private/elsewhere",
      })], has_more: false });
      if (problem === "task project") api.getTask = async () => makeTask({ project_id: "another", role_key: "foreign" });
      if (problem === "task id") api.getTask = async () => makeTask({ id: "other", role_key: "foreign" });
      if (problem === "denied") api.listAgents = async () => { throw denied(); };
      if (problem === "task denied") api.getTask = async () => { throw denied(); };
      await user.click(within(dialog).getByRole("button", { name: "Refresh" }));
      const reason = problem.includes("denied") ? /do not have permission/ : unverified;
      await waitFor(() => expect(dialog).toHaveTextContent(reason));
      for (const panel of [dialog, roster]) {
        await waitFor(() => expect(panel).not.toHaveTextContent(/First builder|Build operator|Development|local\/current|Private elsewhere|private\/elsewhere|foreign/));
        expect(panel.querySelector("[data-agent-current-run], [data-agent-id], [data-role-id]")).toBeNull();
      }
      expect(within(dialog).queryByRole("button", { name: "New agent" })).toBeNull();
      expect(roster).toHaveTextContent(reason);
    },
  );

  it.each(["denied", "unverified"] as const)(
    "does not resurrect a private model pause on a subsequent offline refresh after %s", async problem => {
      const { api, user, mount } = fixture();
      api.state.modelAvailability = [makeModelAvailabilityPause({ worker_name: "Previous private worker" })];
      const roster = await mount();
      const panel = within(roster);
      expect(await panel.findByText(/Previous private worker/)).toBeVisible();
      const refresh = panel.getByRole("button", { name: "Refresh roster" });
      api.listModelAvailability = async () => {
        throw problem === "denied" ? denied() : new HubApiError(502, { code: "invalid_server_response" });
      };
      await user.click(refresh);
      await panel.findByText("Could not refresh model availability.");
      expect(roster).not.toHaveTextContent("Previous private worker");
      api.listModelAvailability = async () => { throw new Error("offline"); };
      await user.click(refresh);
      await waitFor(() => expect(refresh).toBeEnabled());
      expect(roster).not.toHaveTextContent("Previous private worker");
      expect(roster.querySelector("[data-agent-model-paused]")).toBeNull();
    },
  );

  it("ignores an earlier first response when an assignment changes during the initial read", async () => {
    const { api, client, mount, bridge } = fixture();
    const original = api.listAgents;
    let release!: () => void;
    const gate = new Promise<void>(resolve => { release = resolve; });
    api.listAgents = async () => {
      api.listAgents = original;
      await gate;
      return [makeAgent({ name: "Stale builder" })];
    };
    const mounting = mount();
    await waitFor(() => expect(api.listAgents).toBe(original));
    await act(async () => {
      bridge.apply({ ...makeRunEvents()[0]!, type: "run.status_changed", seq: 5,
        stream_id: `project:${PROJECT_ID}`, resource: { kind: "run", id: RUN_ID, revision: 3 },
        payload: { task_id: TASK_ID, to_status: "waiting_for_approval" } });
      release();
    });
    const roster = await mounting;
    expect(roster).toHaveTextContent("First builder");
    expect(roster).not.toHaveTextContent("Stale builder");
    expect(client.isFetching({ queryKey: queryKeys.roster(PROJECT_ID) })).toBe(0);
  });

  it.each(["agent", "role"] as const)("preserves the %s draft and blocks resubmission on a mismatched write", async kind => {
    const { user, api, mount, settings } = fixture();
    const dialog = await settings(await mount());
    const originalAgent = api.updateAgent;
    const originalRole = api.updateRole;
    api.updateAgent = async (...args) => ({ ...await originalAgent(...args), id: "other" });
    api.updateRole = async (...args) => ({ ...await originalRole(...args), project_id: "another" });
    const id = kind === "agent" ? AGENT_ID : ROLE_ID;
    await user.click(dialog.querySelector(`[data-${kind}-id="${id}"] [data-${kind}-action="edit"]`) as HTMLElement);
    const form = await screen.findByRole("dialog", { name: `Edit ${kind}` });
    const field = within(form).getByLabelText(kind === "agent" ? "Agent name" : "Role name");
    await user.clear(field);
    await user.type(field, "Hand edited");
    const save = within(form).getByRole("button", { name: `Save ${kind}` });
    await user.click(save);
    await waitFor(() => expect(form).toHaveTextContent(unverified));
    expect(field).toHaveValue("Hand edited");
    expect(save).toBeDisabled();
    await user.click(save);
    expect(api.calls.filter(call => call.method === (kind === "agent" ? "updateAgent" : "updateRole"))).toHaveLength(1);
    expect((kind === "agent" ? api.state.agents : api.state.roles)[0]?.name).toBe("Hand edited");
    expect(dialog.querySelector("[data-settings-notice]")).toBeNull();
  });

  it("does not announce a change to an agent with the wrong identity or status", async () => {
    const { user, api, mount, settings } = fixture();
    const dialog = await settings(await mount());
    api.updateAgent = async () => makeAgent({ name: "Unrelated" });
    await user.click(dialog.querySelector('[data-agent-action="disable"]') as HTMLElement);
    await waitFor(() => expect(dialog).toHaveTextContent(unverified));
    expect(dialog).not.toHaveTextContent(/Unrelated|Agent disabled/);
    expect(api.state.agents[0]?.status).toBe("active");
  });
});
