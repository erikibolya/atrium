import { describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createHubApi, HubModule, type HubTransportRequest } from "../src/modules/hub";
import type {
  AccountPreferencesView,
  PreferencesCache,
} from "../src/modules/hub/types";
import {
  AGENT_ID,
  PROJECT_ID,
  ROLE_ID,
  TASK_ID,
  TEAM_ID,
  createFakeHubApi,
  makeAgent,
  makeModelAvailabilityPause,
  makePreferences,
  makeRole,
  makeRun,
  makeSession,
  makeTask,
  makeTeam,
} from "./p6_03_fakes";

const REVIEWER_ROLE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01";
const REVIEWER_AGENT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb9";
const OTHER_TEAM_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb0";
const OTHER_ROLE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb1";
const OTHER_AGENT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb2";

function memoryCache(initial?: AccountPreferencesView): PreferencesCache {
  let stored: AccountPreferencesView | null = initial ? JSON.parse(JSON.stringify(initial)) : null;
  return {
    load: () => (stored ? JSON.parse(JSON.stringify(stored)) : null),
    save: (value) => {
      stored = JSON.parse(JSON.stringify(value)) as AccountPreferencesView;
    },
    clear: () => {
      stored = null;
    },
  };
}

const managerSession = () =>
  makeSession({
    available_projects: [
      {
        id: PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "manager",
      },
    ],
  });

function reviewerRole() {
  return makeRole({
    id: REVIEWER_ROLE_ID,
    key: "reviewer",
    name: "Reviewer",
    model: "openai/reviewer-next#high",
    effective_model: "openai/reviewer-next#high",
    effective_model_name: "openai/reviewer-next",
    effective_variant: "high",
    effective_model_source: "global_default",
    effective_source: "global_default",
  });
}

function reviewerAgent(overrides: Parameters<typeof makeAgent>[0] = {}) {
  return makeAgent({
    id: REVIEWER_AGENT_ID,
    name: "Vera",
    role_id: REVIEWER_ROLE_ID,
    role_key: "reviewer",
    model: undefined,
    effective_model: "openai/reviewer-next#high",
    effective_model_name: "openai/reviewer-next",
    effective_variant: "high",
    effective_model_source: "global_default",
    effective_source: "global_default",
    desk_index: 3,
    ...overrides,
  });
}

async function openSettingsTab(
  user: ReturnType<typeof userEvent.setup>,
  tabName = "Roles & Agents",
) {
  await user.click(await screen.findByRole("button", { name: "More actions" }));
  await user.click(await screen.findByRole("menuitem", { name: "Project settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Project settings" });
  await user.click(within(dialog).getByRole("tab", { name: tabName }));
  return dialog;
}

describe("AT-S12 agent model source and unavailability warnings", () => {
  it("requests pauses for the current project and rejects mismatched or malformed replies", async () => {
    const calls: HubTransportRequest[] = [];
    const pause = makeModelAvailabilityPause();
    let body: unknown = {project_id: PROJECT_ID, generated_at: pause.created_at, items: [pause]};
    const api = createHubApi(async request => {
      calls.push(request);
      return {ok: true, status: 200, body};
    });
    expect(await api.listModelAvailability(PROJECT_ID)).toEqual([pause]);
    await api.listModelAvailability(PROJECT_ID, true);
    const path = `/api/v1/projects/${PROJECT_ID}/model-availability`;
    expect(calls).toEqual([{method: "GET", path}, {method: "GET", path, query: {include_resolved: true}}]);
    for (body of [
      {project_id: "foreign", items: [pause]},
      {project_id: PROJECT_ID, items: [{...pause, project_id: "foreign"}]},
      {project_id: PROJECT_ID, items: [{...pause, reason: null}]},
    ]) {
      await expect(api.listModelAvailability(PROJECT_ID)).rejects.toMatchObject({status: 502});
    }
  });

  it("shows the legacy active model in settings and names the worker for a missing reviewer model", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({state: {session: managerSession(), roles: [reviewerRole()],
      agents: [reviewerAgent({active_model: "live/reviewer"})], runs: [],
      modelAvailability: [makeModelAvailabilityPause({role_key: "reviewer", role_name: "Independent reviewer",
        worker_name: "Review worker", required_model: undefined, reason: "reviewer_model_missing"})],
    }});
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const dialog = await openSettingsTab(user);
    expect(await within(dialog).findByText(/Independent reviewer on worker Review worker has a missing model configuration/)).toBeVisible();
    const row = dialog.querySelector(`[data-agent-id="${REVIEWER_AGENT_ID}"]`) as HTMLElement;
    expect(row).toHaveTextContent("Current run: live/reviewer");
    expect(row).toHaveTextContent("Effective model: openai/reviewer-next#high");
    expect(row).toHaveAttribute("data-agent-model-unavailable", "true");
  });

  it("keeps the active model separate and retains the pause until a successful roster refresh", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({state: {
      session: managerSession(), agents: [makeAgent({active_model: "live/old", effective_model: "next/new#high",
        effective_model_source: "team_role", model: undefined})], runs: [],
      modelAvailability: [makeModelAvailabilityPause({worker_name: "Recovery worker"})],
    }});
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", {name: "Team roster"});
    const panel = within(roster);
    expect(await panel.findByText("live/old")).toBeVisible();
    expect(panel.getByText(/Effective model: next\/new#high/)).toBeVisible();
    expect(panel.getByText("Source: Team")).toBeVisible();
    expect(await panel.findByText(/Recovery worker/)).toBeVisible();
    const load = api.listModelAvailability;
    api.listModelAvailability = async () => { throw new Error("offline"); };
    const refresh = panel.getByRole("button", {name: "Refresh roster"});
    await user.click(refresh);
    const refreshStatus = await panel.findByText("Could not refresh model availability.");
    expect(refreshStatus).toBeVisible();
    expect(refreshStatus).toHaveAttribute("role", "status");
    expect(panel.getByRole("alert")).toHaveTextContent("Recovery worker");
    expect(panel.getByText(/Recovery worker/)).toBeVisible();
    api.listModelAvailability = load;
    api.state.modelAvailability = [];
    api.state.agents[0]!.effective_model = "next/fixed";
    await user.click(refresh);
    expect(await panel.findByText(/Effective model: next\/fixed/)).toBeVisible();
    await waitFor(() => expect(panel.queryByText(/Recovery worker/)).toBeNull());
    expect(panel.getByText("live/old")).toBeVisible();
    expect(panel.queryByText("Could not refresh model availability.")).toBeNull();
  });

  it("labels the one escalated implementation separately from the next model", async () => {
    const api = createFakeHubApi({state: {
      session: managerSession(),
      agents: [makeAgent({id: AGENT_ID, role_key: "programmer", effective_model: "acme/regular"})],
      runs: [makeRun({
        status: "running", task_id: TASK_ID, agent_id: AGENT_ID,
        agent_model: "acme/strong", agent_model_source: "escalation",
      })],
    }});
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", {name: "Team roster"});
    const snapshot = await within(roster).findByText(/Current run model · Programmer: acme\/strong/);
    expect(snapshot).toBeVisible();
    expect(snapshot).toHaveAttribute("data-agent-current-model-source", "escalation");
    expect(snapshot).toHaveTextContent("Escalation");
    expect(within(roster).getByText(/Effective model: acme\/regular/)).toBeVisible();
  });

  it("shows effective model source, role-specific current-run snapshots and role/worker warning in the compact roster (EN + CS)", async () => {
    const pause = makeModelAvailabilityPause({
      role_key: "programmer",
      role_name: "Programmer",
      worker_name: "WSL Worker 1",
      required_model: "deepseek/deepseek-flash",
      reason: "agent_model_not_offered",
    });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        teams: [makeTeam()],
        roles: [
          makeRole({
            effective_model: "deepseek/deepseek-flash",
            effective_model_source: "global_default",
          }),
          reviewerRole(),
        ],
        agents: [
          makeAgent({
            id: AGENT_ID,
            name: "Builder",
            role_key: "programmer",
            model: "deepseek/milo-agent#low",
            effective_model: "deepseek/milo-agent#low",
            effective_model_name: "deepseek/milo-agent",
            effective_variant: "low",
            effective_model_source: "agent",
            effective_source: "agent",
          }),
          reviewerAgent(),
        ],
        runs: [
          makeRun({
            task_id: TASK_ID,
            status: "running",
            agent_model: "deepseek/run-snapshot#high",
            agent_model_source: "project_role",
            reviewer_model: "openai/reviewer-run-snapshot#high",
            reviewer_model_source: "global_default",
          }),
        ],
        modelAvailability: [pause],
      },
    });
    const { unmount } = render(
      <HubModule api={api} preferencesCache={memoryCache()} />,
    );

    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    const row = await waitFor(() => {
      const node = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    });
    const effectiveNode = row.querySelector("[data-agent-effective-model]") as HTMLElement;
    expect(effectiveNode).toHaveAttribute("data-agent-effective-model", "deepseek/milo-agent#low");
    expect(effectiveNode).toHaveAttribute("data-agent-effective-variant", "low");
    expect(effectiveNode).toHaveAttribute("data-agent-model-source", "agent");
    expect(within(row).getByText(/Effective model: deepseek\/milo-agent#low/)).toBeInTheDocument();
    expect(within(row).getByText(/Variant: low/)).toBeInTheDocument();
    expect(within(row).getByText("Source: Agent")).toBeInTheDocument();
    expect(row).toHaveAttribute("data-agent-model-unavailable", "true");
    expect(within(row).getByText("Paused for this role")).toBeInTheDocument();

    // Current-run snapshots are role-specific and distinct from the next-work effective model.
    const agentSnapshot = row.querySelector("[data-agent-current-model]") as HTMLElement;
    expect(agentSnapshot).toHaveAttribute("data-agent-current-model", "deepseek/run-snapshot#high");
    expect(agentSnapshot).toHaveAttribute("data-agent-current-model-kind", "agent");
    expect(agentSnapshot).toHaveAttribute("data-agent-current-model-role", "programmer");
    expect(agentSnapshot).toHaveAttribute("data-agent-current-model-source", "project_role");
    expect(agentSnapshot).toHaveAttribute("data-agent-current-model-run", makeRun().id);
    expect(
      within(row).getByText(/Current run model · Programmer: deepseek\/run-snapshot#high/),
    ).toBeInTheDocument();
    expect(row).not.toHaveTextContent("openai/reviewer-run-snapshot#high");

    const reviewerRow = await waitFor(() => {
      const node = roster.querySelector(
        `[data-roster-agent="${REVIEWER_AGENT_ID}"]`,
      ) as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    });
    const reviewerSnapshot = reviewerRow.querySelector(
      "[data-agent-current-model]",
    ) as HTMLElement;
    expect(reviewerSnapshot).toHaveAttribute(
      "data-agent-current-model",
      "openai/reviewer-run-snapshot#high",
    );
    expect(reviewerSnapshot).toHaveAttribute("data-agent-current-model-kind", "reviewer");
    expect(reviewerSnapshot).toHaveAttribute("data-agent-current-model-role", "reviewer");
    expect(reviewerSnapshot).toHaveAttribute("data-agent-current-model-source", "global_default");
    expect(
      within(reviewerRow).getByText(
        /Current run model · Reviewer: openai\/reviewer-run-snapshot#high/,
      ),
    ).toBeInTheDocument();
    expect(reviewerRow).not.toHaveTextContent("deepseek/run-snapshot#high");
    expect(
      reviewerRow.querySelector("[data-agent-effective-model]"),
    ).toHaveAttribute("data-agent-effective-model", "openai/reviewer-next#high");

    const warning = roster.querySelector("[data-model-availability-warning='true']") as HTMLElement;
    expect(warning).not.toBeNull();
    expect(within(warning).getByText(/Programmer on worker WSL Worker 1 does not offer deepseek\/deepseek-flash/)).toBeInTheDocument();
    expect(
      within(warning).getByText(/Only the affected task is paused; no attempt was consumed\./),
    ).toBeInTheDocument();
    expect(warning.querySelector("[data-model-warning-role='programmer']")).toHaveAttribute(
      "data-model-warning-worker",
      "WSL Worker 1",
    );

    // Czech localization renders translated source, role-specific run models and warning text.
    unmount();
    const czech = createFakeHubApi({
      state: {
        session: managerSession(),
        preferences: makePreferences({ locale: "cs" }),
        teams: [makeTeam()],
        roles: [makeRole(), reviewerRole()],
        agents: [
          makeAgent({
            name: "Builder",
            effective_model: "deepseek/milo-agent#low",
            effective_variant: "low",
            effective_model_source: "team_role",
            effective_source: "team_role",
          }),
          reviewerAgent(),
        ],
        runs: [
          makeRun({
            status: "running",
            agent_model: "deepseek/run-snapshot#high",
            reviewer_model: "openai/reviewer-run-snapshot#high",
          }),
        ],
        modelAvailability: [pause],
      },
    });
    render(
      <HubModule
        api={czech}
        preferencesCache={memoryCache(makePreferences({ locale: "cs" }))}
      />,
    );
    const csRoster = await screen.findByRole("complementary", { name: "Soupiska týmu" });
    await waitFor(() =>
      expect(csRoster.querySelector(`[data-roster-agent="${AGENT_ID}"]`)).not.toBeNull(),
    );
    const csRow = csRoster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
    expect(within(csRow).getByText("Zdroj: Tým")).toBeInTheDocument();
    expect(within(csRow).getByText(/Efektivní model: deepseek\/milo-agent#low/)).toBeInTheDocument();
    expect(within(csRow).getByText(/Varianta: low/)).toBeInTheDocument();
    expect(
      within(csRow).getByText(
        /Model aktuálního běhu · Programátor: deepseek\/run-snapshot#high/,
      ),
    ).toBeInTheDocument();
    const csReviewerRow = csRoster.querySelector(
      `[data-roster-agent="${REVIEWER_AGENT_ID}"]`,
    ) as HTMLElement;
    expect(
      within(csReviewerRow).getByText(
        /Model aktuálního běhu · Hodnotitel: openai\/reviewer-run-snapshot#high/,
      ),
    ).toBeInTheDocument();
    const csWarning = csRoster.querySelector(
      "[data-model-availability-warning='true']",
    ) as HTMLElement;
    expect(within(csWarning).getByText("Model není dostupný")).toBeInTheDocument();
    expect(
      within(csWarning).getByText(
        /Programmer na workeru WSL Worker 1 nenabízí deepseek\/deepseek-flash\. Pozastaven je pouze dotčený úkol; žádný pokus nebyl spotřebován\./,
      ),
    ).toBeInTheDocument();
  }, 20000);

  it("attributes run snapshots only to the matching team-scoped role and agent, with recorded source", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        task: makeTask({ team_id: TEAM_ID, role_key: "programmer" }),
        teams: [
          makeTeam({ id: TEAM_ID, name: "Development" }),
          makeTeam({ id: OTHER_TEAM_ID, name: "Operations", slug: "operations" }),
        ],
        roles: [
          makeRole({
            id: ROLE_ID,
            key: "programmer",
            name: "Builder",
            team_id: TEAM_ID,
            team_name: "Development",
            effective_model: "openai/team-a-next#high",
            effective_model_source: "team_role",
          }),
          makeRole({
            id: OTHER_ROLE_ID,
            key: "programmer",
            name: "Builder B",
            team_id: OTHER_TEAM_ID,
            team_name: "Operations",
            effective_model: "google/team-b-next",
            effective_model_source: "team_role",
          }),
        ],
        agents: [
          makeAgent({
            id: AGENT_ID,
            name: "Builder",
            role_id: ROLE_ID,
            role_key: "programmer",
            team_id: TEAM_ID,
            team_name: "Development",
            effective_model: "openai/team-a-next#high",
            effective_model_source: "team_role",
          }),
          makeAgent({
            id: OTHER_AGENT_ID,
            name: "Builder B",
            role_id: OTHER_ROLE_ID,
            role_key: "programmer",
            team_id: OTHER_TEAM_ID,
            team_name: "Operations",
            desk_index: 1,
            model: undefined,
            effective_model: "google/team-b-next",
            effective_model_source: "team_role",
          }),
        ],
        runs: [
          makeRun({
            task_id: TASK_ID,
            status: "running",
            agent_model: "deepseek/team-a-run#high",
            agent_model_source: "team_role",
            reviewer_model: "openai/reviewer-run#high",
            reviewer_model_source: "global_default",
          }),
        ],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    const teamARow = await waitFor(() => {
      const node = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    });
    const teamASnapshot = teamARow.querySelector(
      "[data-agent-current-model]",
    ) as HTMLElement;
    expect(teamASnapshot).toHaveAttribute(
      "data-agent-current-model",
      "deepseek/team-a-run#high",
    );
    expect(teamASnapshot).toHaveAttribute("data-agent-current-model-role", "programmer");
    expect(
      within(teamARow).getByText(
        /Current run model · Builder: deepseek\/team-a-run#high · Recorded from: Team/,
      ),
    ).toBeInTheDocument();
    const teamBRow = roster.querySelector(
      `[data-roster-agent="${OTHER_AGENT_ID}"]`,
    ) as HTMLElement;
    expect(teamBRow).not.toBeNull();
    expect(teamBRow.querySelector("[data-agent-current-model]")).toBeNull();
    expect(teamBRow).not.toHaveTextContent("deepseek/team-a-run#high");

    const dialog = await openSettingsTab(user);
    await waitFor(() =>
      expect(dialog.querySelector(`[data-role-id="${OTHER_ROLE_ID}"]`)).not.toBeNull(),
    );
    const roleA = dialog.querySelector(`[data-role-id="${ROLE_ID}"]`) as HTMLElement;
    const roleB = dialog.querySelector(`[data-role-id="${OTHER_ROLE_ID}"]`) as HTMLElement;
    expect(roleA.querySelector("[data-role-current-model]")).toHaveAttribute(
      "data-role-current-model",
      "deepseek/team-a-run#high",
    );
    expect(
      within(roleA).getByText(
        /Current run model · Builder: deepseek\/team-a-run#high · Recorded from: Team/,
      ),
    ).toBeInTheDocument();
    expect(roleB.querySelector("[data-role-current-model]")).toBeNull();
    expect(roleB).not.toHaveTextContent("deepseek/team-a-run#high");
    const agentA = dialog.querySelector(`[data-agent-id="${AGENT_ID}"]`) as HTMLElement;
    const agentB = dialog.querySelector(
      `[data-agent-id="${OTHER_AGENT_ID}"]`,
    ) as HTMLElement;
    expect(agentA.querySelector("[data-agent-current-model]")).toHaveAttribute(
      "data-agent-current-model",
      "deepseek/team-a-run#high",
    );
    expect(agentB.querySelector("[data-agent-current-model]")).toBeNull();
    await user.selectOptions(dialog.querySelector("#hub-roles-filter-team") as HTMLSelectElement, OTHER_TEAM_ID);
    await waitFor(() => expect(dialog.querySelector(`[data-role-id="${ROLE_ID}"]`)).toBeNull());
    expect(dialog.querySelector(`[data-role-id="${OTHER_ROLE_ID}"]`)).not.toHaveTextContent("deepseek/team-a-run#high");
    expect(dialog.querySelector(`[data-agent-id="${AGENT_ID}"]`)).toHaveTextContent("Current run model · Builder:");
    cleanup();
  }, 30000);

  it("scopes snapshots and warnings to the resolved agent/team for a task without an explicit team", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        // Task created without an explicit team; resolution picks the deterministic Operations
        // agent for the shared programmer role key while Development's model is unavailable.
        task: makeTask({ team_id: undefined, role_key: "programmer" }),
        teams: [
          makeTeam({ id: TEAM_ID, name: "Development" }),
          makeTeam({
            id: OTHER_TEAM_ID,
            name: "Operations",
            slug: "operations",
            is_default: false,
          }),
        ],
        roles: [
          makeRole({
            id: ROLE_ID,
            key: "programmer",
            name: "Programmer",
            team_id: TEAM_ID,
            team_name: "Development",
            model: undefined,
            effective_model: "openai/alpha-next#high",
            effective_model_name: "openai/alpha-next",
            effective_variant: "high",
            effective_model_source: "team_role",
            effective_source: "team_role",
          }),
          makeRole({
            id: OTHER_ROLE_ID,
            key: "programmer",
            name: "Programmer",
            team_id: OTHER_TEAM_ID,
            team_name: "Operations",
            model: undefined,
            effective_model: "anthropic/beta-next",
            effective_model_name: "anthropic/beta-next",
            effective_variant: undefined,
            effective_model_source: "team_role",
            effective_source: "team_role",
          }),
        ],
        agents: [
          makeAgent({
            id: AGENT_ID,
            name: "Builder A",
            role_id: ROLE_ID,
            role_key: "programmer",
            team_id: TEAM_ID,
            team_name: "Development",
            desk_index: 0,
            model: undefined,
            effective_model: "openai/alpha-next#high",
            effective_model_name: "openai/alpha-next",
            effective_variant: "high",
            effective_model_source: "team_role",
            effective_source: "team_role",
          }),
          makeAgent({
            id: OTHER_AGENT_ID,
            name: "Builder B",
            role_id: OTHER_ROLE_ID,
            role_key: "programmer",
            team_id: OTHER_TEAM_ID,
            team_name: "Operations",
            desk_index: 1,
            model: undefined,
            effective_model: "anthropic/beta-next",
            effective_model_name: "anthropic/beta-next",
            effective_variant: undefined,
            effective_model_source: "team_role",
            effective_source: "team_role",
          }),
        ],
        runs: [
          makeRun({
            task_id: TASK_ID,
            status: "running",
            agent_model: "anthropic/beta-run#low",
            agent_model_source: "team_role",
            agent_id: OTHER_AGENT_ID,
            agent_team_id: OTHER_TEAM_ID,
            reviewer_model: undefined,
            reviewer_model_source: undefined,
            reviewer_agent_id: undefined,
            reviewer_team_id: undefined,
          }),
        ],
        modelAvailability: [
          makeModelAvailabilityPause({
            role_key: "programmer",
            role_name: "Programmer",
            worker_name: "WSL Alpha-limited Worker",
            required_model: "openai/alpha-next#high",
            reason: "agent_model_not_offered",
            team_id: TEAM_ID,
            agent_id: AGENT_ID,
          }),
        ],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    const rowB = await waitFor(() => {
      const node = roster.querySelector(
        `[data-roster-agent="${OTHER_AGENT_ID}"]`,
      ) as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    });
    const rowA = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
    const resolutionSnapshot = rowB.querySelector(
      "[data-agent-current-model]",
    ) as HTMLElement;
    expect(resolutionSnapshot).toHaveAttribute(
      "data-agent-current-model",
      "anthropic/beta-run#low",
    );
    expect(resolutionSnapshot).toHaveAttribute("data-agent-current-model-source", "team_role");
    expect(
      within(rowB).getByText(
        /Current run model · Programmer: anthropic\/beta-run#low · Recorded from: Team/,
      ),
    ).toBeInTheDocument();
    expect(rowB).toHaveAttribute("data-agent-state", "busy");
    expect(rowB).toHaveAttribute("data-agent-model-unavailable", "false");
    expect(rowB.querySelector("[data-agent-model-paused]")).toBeNull();
    expect(rowA.querySelector("[data-agent-current-model]")).toBeNull();
    expect(rowA).not.toHaveTextContent("anthropic/beta-run#low");
    expect(rowA).toHaveAttribute("data-agent-state", "active");
    expect(rowA).toHaveAttribute("data-agent-model-unavailable", "true");
    expect(rowA.querySelector("[data-agent-model-paused]")).not.toBeNull();
    expect(
      within(roster.querySelector("[data-model-availability-warning='true']") as HTMLElement)
        .getByText(
          /Programmer on worker WSL Alpha-limited Worker does not offer openai\/alpha-next#high/,
        ),
    ).toBeInTheDocument();

    const dialog = await openSettingsTab(user);
    await waitFor(() =>
      expect(dialog.querySelector(`[data-role-id="${OTHER_ROLE_ID}"]`)).not.toBeNull(),
    );
    const roleA = dialog.querySelector(`[data-role-id="${ROLE_ID}"]`) as HTMLElement;
    const roleB = dialog.querySelector(`[data-role-id="${OTHER_ROLE_ID}"]`) as HTMLElement;
    expect(roleB.querySelector("[data-role-current-model]")).toHaveAttribute(
      "data-role-current-model",
      "anthropic/beta-run#low",
    );
    expect(roleA.querySelector("[data-role-current-model]")).toBeNull();
    const settingsAgentB = dialog.querySelector(
      `[data-agent-id="${OTHER_AGENT_ID}"]`,
    ) as HTMLElement;
    const settingsAgentA = dialog.querySelector(`[data-agent-id="${AGENT_ID}"]`) as HTMLElement;
    expect(settingsAgentB.querySelector("[data-agent-current-model]")).toHaveAttribute(
      "data-agent-current-model",
      "anthropic/beta-run#low",
    );
    expect(settingsAgentB).toHaveAttribute("data-agent-model-unavailable", "false");
    expect(settingsAgentA.querySelector("[data-agent-current-model]")).toBeNull();
    expect(settingsAgentA).toHaveAttribute("data-agent-model-unavailable", "true");
    expect(settingsAgentA.querySelector("[data-agent-model-paused]")).not.toBeNull();
    expect(
      within(dialog.querySelector("[data-model-availability-warning='true']") as HTMLElement)
        .getByText(/Programmer on worker WSL Alpha-limited Worker/),
    ).toBeInTheDocument();
    cleanup();
  }, 30000);

  it("shows inheritance sources for all five layers in agent settings, role-specific run snapshots, hints inheritance, and clears warnings after recovery", async () => {
    const user = userEvent.setup({ delay: null });
    const pause = makeModelAvailabilityPause({
      role_key: "programmer",
      role_name: "Programmer",
      worker_name: "WSL Worker 2",
      required_model: "deepseek/deepseek-flash",
      reason: "agent_model_not_offered",
    });
    const agents = [
      makeAgent({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb1",
        name: "Agent Source",
        desk_index: 0,
        model: "deepseek/agent-model#low",
        effective_model: "deepseek/agent-model#low",
        effective_model_name: "deepseek/agent-model",
        effective_variant: "low",
        effective_model_source: "agent",
        effective_source: "agent",
      }),
      makeAgent({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb2",
        name: "Team Source",
        desk_index: 1,
        model: undefined,
        effective_model: "google/team-model",
        effective_model_name: "google/team-model",
        effective_variant: undefined,
        effective_model_source: "team_role",
        effective_source: "team_role",
      }),
      makeAgent({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb3",
        name: "Project Source",
        desk_index: 2,
        model: undefined,
        effective_model: "google/project-model#max",
        effective_model_name: "google/project-model",
        effective_variant: "max",
        effective_model_source: "project_role",
        effective_source: "project_role",
      }),
      makeAgent({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb4",
        name: "Global Source",
        desk_index: 3,
        model: undefined,
        effective_model: "openai/gpt-6.3-astra#high",
        effective_model_name: "openai/gpt-6.3-astra",
        effective_variant: "high",
        effective_model_source: "global_default",
        effective_source: "global_default",
      }),
      makeAgent({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb5",
        name: "Worker Source",
        desk_index: 4,
        model: undefined,
        effective_model: undefined,
        effective_model_name: undefined,
        effective_variant: undefined,
        effective_model_source: "worker_default",
        effective_source: "worker_default",
      }),
      reviewerAgent({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb6",
        name: "Reviewer Source",
        desk_index: 5,
      }),
    ];
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        teams: [makeTeam({ id: TEAM_ID })],
        roles: [
          makeRole({
            effective_model: "google/project-model#max",
            effective_model_source: "project_role",
            model: "google/project-model#max",
          }),
          reviewerRole(),
        ],
        agents,
        runs: [
          makeRun({
            status: "running",
            task_id: TASK_ID,
            agent_model: "deepseek/settings-run-agent#low",
            agent_model_source: "agent",
            reviewer_model: "openai/settings-run-reviewer#high",
            reviewer_model_source: "project_role",
          }),
        ],
        modelAvailability: [pause],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const dialog = await openSettingsTab(user);
    await waitFor(() =>
      expect(dialog.querySelector(`[data-role-id="${makeRole().id}"]`)).not.toBeNull(),
    );

    const settingsWarning = dialog.querySelector(
      "[data-model-availability-warning='true']",
    ) as HTMLElement;
    expect(settingsWarning).not.toBeNull();
    expect(within(settingsWarning).getByText(/Programmer on worker WSL Worker 2/)).toBeInTheDocument();
    expect(
      dialog.querySelector("[data-role-id]"),
    ).toHaveAttribute("data-role-effective-model", "google/project-model#max");
    expect(dialog.querySelector("[data-role-id]")).toHaveAttribute(
      "data-role-model-source",
      "project_role",
    );

    // Role rows distinguish the task-role run snapshot from the independent reviewer snapshot.
    await waitFor(() =>
      expect(dialog.querySelector("[data-role-current-model]")).not.toBeNull(),
    );
    const programmerRoleRow = dialog.querySelector(
      `[data-role-id="${makeRole().id}"]`,
    ) as HTMLElement;
    const roleAgentSnapshot = programmerRoleRow.querySelector(
      "[data-role-current-model]",
    ) as HTMLElement;
    expect(roleAgentSnapshot).toHaveAttribute(
      "data-role-current-model",
      "deepseek/settings-run-agent#low",
    );
    expect(roleAgentSnapshot).toHaveAttribute("data-role-current-model-kind", "agent");
    expect(roleAgentSnapshot).toHaveAttribute("data-role-current-model-role", "programmer");
    expect(roleAgentSnapshot).toHaveAttribute("data-role-current-model-source", "agent");
    expect(programmerRoleRow).not.toHaveTextContent("openai/settings-run-reviewer#high");
    const reviewerRoleRow = dialog.querySelector(
      `[data-role-id="${REVIEWER_ROLE_ID}"]`,
    ) as HTMLElement;
    const roleReviewerSnapshot = reviewerRoleRow.querySelector(
      "[data-role-current-model]",
    ) as HTMLElement;
    expect(roleReviewerSnapshot).toHaveAttribute(
      "data-role-current-model",
      "openai/settings-run-reviewer#high",
    );
    expect(roleReviewerSnapshot).toHaveAttribute("data-role-current-model-kind", "reviewer");
    expect(roleReviewerSnapshot).toHaveAttribute("data-role-current-model-role", "reviewer");
    expect(roleReviewerSnapshot).toHaveAttribute("data-role-current-model-source", "project_role");
    expect(
      within(reviewerRoleRow).getByText(
        /Current run model · Reviewer: openai\/settings-run-reviewer#high/,
      ),
    ).toBeInTheDocument();
    expect(reviewerRoleRow).toHaveAttribute(
      "data-role-effective-model",
      "openai/reviewer-next#high",
    );

    const expected = [
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb1", "deepseek/agent-model#low", "agent", "Agent"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb2", "google/team-model", "team_role", "Team"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb3", "google/project-model#max", "project_role", "Project"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb4", "openai/gpt-6.3-astra#high", "global_default", "Global role"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb5", "Worker default", "worker_default", "Worker"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb6", "openai/reviewer-next#high", "global_default", "Global role"],
    ] as const;
    for (const [id, model, source, label] of expected) {
      const row = dialog.querySelector(`[data-agent-id="${id}"]`) as HTMLElement;
      expect(row).not.toBeNull();
      expect(row).toHaveAttribute("data-agent-effective-model", model);
      expect(row).toHaveAttribute("data-agent-model-source", source);
      expect(within(row).getByText(new RegExp(`Source: ${label}`))).toBeInTheDocument();
      expect(within(row).getByText(new RegExp(`Effective model: ${model.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`))).toBeInTheDocument();
    }

    // Agent rows also show role-specific current-run snapshots separate from next-work settings.
    const programmerAgentRow = dialog.querySelector(
      '[data-agent-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb1"]',
    ) as HTMLElement;
    expect(
      programmerAgentRow.querySelector("[data-agent-current-model]"),
    ).toHaveAttribute("data-agent-current-model", "deepseek/settings-run-agent#low");
    expect(
      programmerAgentRow.querySelector("[data-agent-current-model]"),
    ).toHaveAttribute("data-agent-current-model-kind", "agent");
    expect(programmerAgentRow).not.toHaveTextContent("openai/settings-run-reviewer#high");
    const reviewerAgentRow = dialog.querySelector(
      '[data-agent-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb6"]',
    ) as HTMLElement;
    expect(
      reviewerAgentRow.querySelector("[data-agent-current-model]"),
    ).toHaveAttribute("data-agent-current-model", "openai/settings-run-reviewer#high");
    expect(
      reviewerAgentRow.querySelector("[data-agent-current-model]"),
    ).toHaveAttribute("data-agent-current-model-kind", "reviewer");
    expect(
      within(reviewerAgentRow).getByText(
        /Current run model · Reviewer: openai\/settings-run-reviewer#high/,
      ),
    ).toBeInTheDocument();
    expect(reviewerAgentRow).not.toHaveTextContent("deepseek/settings-run-agent#low");

    // Agent edit dialog explains inheritance and shows current effective model/source.
    const teamRow = dialog.querySelector(
      '[data-agent-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb2"]',
    ) as HTMLElement;
    await user.click(teamRow.querySelector('[data-agent-action="edit"]') as HTMLElement);
    const editDialog = await screen.findByRole("dialog", { name: "Edit agent" });
    expect(
      within(editDialog).getByText(
        "Leave empty to inherit the team, project or global role model.",
      ),
    ).toBeInTheDocument();
    const effectiveSummary = editDialog.querySelector(
      "[data-dialog-agent-effective-model]",
    ) as HTMLElement;
    expect(effectiveSummary).toHaveAttribute(
      "data-dialog-agent-effective-model",
      "google/team-model",
    );
    expect(effectiveSummary).toHaveAttribute("data-dialog-model-source", "team_role");
    expect(effectiveSummary).toHaveTextContent("Effective model: google/team-model");
    expect(effectiveSummary).toHaveTextContent("Source: Team");
    await user.click(within(editDialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Edit agent" })).not.toBeInTheDocument());

    // Recovery: the server clears the active pause and exposes the remedied model; refresh
    // removes the warning and keeps the updated inheritance indication and run snapshots.
    api.state.modelAvailability = [];
    api.state.agents = api.state.agents.map((agent) =>
      agent.id === "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb2"
        ? {
            ...agent,
            effective_model: "openai/gpt-6.3-astra",
            effective_model_source: "global_default",
            effective_source: "global_default",
          }
        : agent,
    );
    await user.click(within(dialog).getByRole("button", { name: "Refresh" }));
    await waitFor(() =>
      expect(dialog.querySelector("[data-model-availability-warning='true']")).toBeNull(),
    );
    await waitFor(() => {
      const recovered = dialog.querySelector(
        '[data-agent-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb2"]',
      ) as HTMLElement;
      expect(recovered).toHaveAttribute("data-agent-effective-model", "openai/gpt-6.3-astra");
      expect(recovered).toHaveAttribute("data-agent-model-source", "global_default");
      expect(within(recovered).getByText(/Source: Global role/)).toBeInTheDocument();
      expect(recovered).toHaveAttribute("data-agent-model-unavailable", "false");
      expect(
        recovered.querySelector("[data-agent-current-model]"),
      ).toHaveAttribute("data-agent-current-model", "deepseek/settings-run-agent#low");
    });
    expect(api.calls.filter((call) => call.method === "listModelAvailability").length).toBeGreaterThanOrEqual(2);
    cleanup();
  }, 30000);

  it("renders Czech settings labels, inheritance hint, role-specific run model and role/worker warning", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        preferences: makePreferences({ locale: "cs" }),
        agents: [
          makeAgent({
            name: "Builder",
            effective_model: "deepseek/milo-agent#low",
            effective_variant: "low",
            effective_model_source: "project_role",
            effective_source: "project_role",
          }),
        ],
        runs: [
          makeRun({
            status: "running",
            agent_model: "deepseek/cs-run-agent",
            reviewer_model: "openai/cs-run-reviewer#high",
          }),
        ],
        modelAvailability: [
          makeModelAvailabilityPause({
            role_name: "Reviewer",
            role_key: "reviewer",
            worker_name: "WSL Worker 3",
            required_model: "openai/gpt-6.3-astra#high",
            reason: "reviewer_model_not_offered",
          }),
        ],
      },
    });
    render(
      <HubModule
        api={api}
        preferencesCache={memoryCache(makePreferences({ locale: "cs" }))}
      />,
    );
    await screen.findByRole("tab", { name: "Tabule" });
    await user.click(await screen.findByRole("button", { name: "Další akce" }));
    await user.click(await screen.findByRole("menuitem", { name: "Nastavení projektu" }));
    const dialog = await screen.findByRole("dialog", { name: "Nastavení projektu" });
    await user.click(within(dialog).getByRole("tab", { name: "Role a agenti" }));
    await waitFor(() =>
      expect(dialog.querySelector(`[data-agent-id="${AGENT_ID}"]`)).not.toBeNull(),
    );
    const row = dialog.querySelector(`[data-agent-id="${AGENT_ID}"]`) as HTMLElement;
    expect(within(row).getByText(/Zdroj: Projekt/)).toBeInTheDocument();
    expect(within(row).getByText(/Efektivní model: deepseek\/milo-agent#low/)).toBeInTheDocument();
    expect(within(row).getByText(/Varianta: low/)).toBeInTheDocument();
    expect(
      within(row).getByText(
        /Model aktuálního běhu · Programátor: deepseek\/cs-run-agent/,
      ),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(
        dialog.querySelector("[data-role-current-model]"),
      ).not.toBeNull(),
    );
    const roleRow = dialog.querySelector(
      `[data-role-id="${makeRole().id}"]`,
    ) as HTMLElement;
    expect(
      within(roleRow).getByText(
        /Model aktuálního běhu · Programátor: deepseek\/cs-run-agent/,
      ),
    ).toBeInTheDocument();
    const warning = dialog.querySelector("[data-model-availability-warning='true']") as HTMLElement;
    expect(within(warning).getByText("Model není dostupný")).toBeInTheDocument();
    expect(
      within(warning).getByText(
        /Reviewer na workeru WSL Worker 3 nenabízí openai\/gpt-6.3-astra#high/,
      ),
    ).toBeInTheDocument();
    await user.click(row.querySelector('[data-agent-action="edit"]') as HTMLElement);
    const editDialog = await screen.findByRole("dialog", { name: "Upravit agenta" });
    expect(
      within(editDialog).getByText(
        "Ponechte prázdné pro zdědění modelu týmu, projektu nebo globální role.",
      ),
    ).toBeInTheDocument();
    expect(
      editDialog.querySelector("[data-dialog-agent-effective-model]"),
    ).toHaveTextContent("Efektivní model: deepseek/milo-agent#low");
  }, 30000);
});
