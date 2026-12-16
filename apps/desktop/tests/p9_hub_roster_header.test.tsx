import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import type {
  AccountPreferencesView,
  PreferencesCache,
  ProjectView,
} from "../src/modules/hub/types";
import {
  AGENT_ID,
  PROJECT_ID,
  TASK_ID,
  createFakeHubApi,
  makeAgent,
  makePreferences,
  makeProject,
  makeRole,
  makeRun,
  makeSession,
  makeTeam,
} from "./p6_03_fakes";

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

const SECOND_TEAM_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f91";
const SECOND_AGENT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f92";

function rosterFixtureApi() {
  const designTeam = makeTeam({
    id: SECOND_TEAM_ID,
    name: "Design",
    slug: "design",
    is_default: false,
    counts: { agents: 1, active_agents: 1, tasks: 0, roles: 0, boosts: 0 },
  });
  const scribe = makeAgent({
    id: SECOND_AGENT_ID,
    name: "Scribe",
    role_key: "reviewer",
    team_id: SECOND_TEAM_ID,
    team_name: "Design",
    desk_index: 1,
  });
  const disabled = makeAgent({
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f93",
    name: "Retired",
    role_key: "programmer",
    status: "disabled",
    desk_index: 2,
  });
  return createFakeHubApi({
    state: {
      session: managerSession(),
      teams: [
        makeTeam({ counts: { agents: 2, active_agents: 2, tasks: 2, roles: 1, boosts: 0 } }),
        designTeam,
      ],
      roles: [
        makeRole(),
        makeRole({
          id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f94",
          key: "reviewer",
          name: "Reviewer",
          team_id: SECOND_TEAM_ID,
          team_name: "Design",
        }),
      ],
      agents: [makeAgent(), scribe, disabled],
      runs: [makeRun({ status: "running" })],
    },
  });
}

async function openOverflowAndSelect(
  user: ReturnType<typeof userEvent.setup>,
  itemName: string,
) {
  await user.click(await screen.findByRole("button", { name: "More actions" }));
  await user.click(await screen.findByRole("menuitem", { name: itemName }));
}

describe("Hub roster panel and merged header", () => {
  it("renders a collapsible team/agent roster with role, state and run info plus compact admin links", async () => {
    const user = userEvent.setup({ delay: null });
    const api = rosterFixtureApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);

    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    expect(roster).toHaveAttribute("data-roster-readonly", "false");
    expect(within(roster).getByText("Checkout Revamp")).toBeInTheDocument();
    expect(within(roster).getByText("Live")).toBeInTheDocument();
    await waitFor(() => expect(within(roster).getByText("Builder")).toBeInTheDocument());

    const builderRow = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
    expect(within(builderRow).getByText("Programmer")).toBeInTheDocument();
    expect(builderRow).toHaveAttribute("data-agent-state", "busy");
    expect(within(builderRow).getByText("Busy")).toBeInTheDocument();
    expect(within(builderRow).getByText("Current run: Running")).toBeInTheDocument();

    const scribeRow = roster.querySelector(`[data-roster-agent="${SECOND_AGENT_ID}"]`) as HTMLElement;
    expect(scribeRow).toHaveAttribute("data-agent-state", "active");
    expect(within(scribeRow).getByText("Active")).toBeInTheDocument();
    expect(within(scribeRow).getByText("Reviewer")).toBeInTheDocument();

    const retiredRow = roster.querySelector(
      '[data-roster-agent="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f93"]',
    ) as HTMLElement;
    expect(retiredRow).toHaveAttribute("data-agent-state", "disabled");
    expect(within(retiredRow).getByText("Disabled")).toBeInTheDocument();

    // Teams are collapsible groups.
    const developmentToggle = within(roster).getByRole("button", { name: "Development" });
    expect(developmentToggle).toHaveAttribute("aria-expanded", "true");
    await user.click(developmentToggle);
    expect(developmentToggle).toHaveAttribute("aria-expanded", "false");
    expect(within(roster).queryByText("Builder")).not.toBeInTheDocument();
    await user.click(developmentToggle);
    expect(within(roster).getByText("Builder")).toBeInTheDocument();

    // Compact admin entry points open the relevant project settings tab.
    await user.click(within(roster).getByRole("button", { name: "New team" }));
    let dialog = await screen.findByRole("dialog", { name: "Project settings" });
    await waitFor(() =>
      expect(within(dialog).getByRole("tab", { name: "Teams" })).toHaveAttribute(
        "aria-selected",
        "true",
      ),
    );
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await user.click(within(roster).getByRole("button", { name: "Boost" }));
    dialog = await screen.findByRole("dialog", { name: "Project settings" });
    await waitFor(() =>
      expect(within(dialog).getByRole("tab", { name: "Budgets & Boosts" })).toHaveAttribute(
        "aria-selected",
        "true",
      ),
    );
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(within(roster).getByRole("button", { name: "New agent" })).toBeInTheDocument();
    expect(within(roster).getByRole("button", { name: "Hire" })).toBeInTheDocument();
    expect(api.calls.some((call) => call.method === "listTeams" && call.args[0] === PROJECT_ID)).toBe(
      true,
    );
    expect(api.calls.some((call) => call.method === "listAgents" && call.args[0] === PROJECT_ID)).toBe(
      true,
    );
  });

  it("renders one merged header with Open in menu and overflow, removes duplicate project controls, and keeps the board toolbar", async () => {
    const user = userEvent.setup({ delay: null });
    const onOpenModule = vi.fn();
    const api = rosterFixtureApi();
    render(
      <HubModule
        api={api}
        preferencesCache={memoryCache()}
        onOpenModule={onOpenModule}
      />,
    );
    await screen.findByText("Add receipt PDF export");
    const header = document.querySelector('[data-hub-header="merged"]') as HTMLElement;
    expect(header).not.toBeNull();
    expect(within(header).getByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(within(header).getByText("Live updates")).toBeInTheDocument();
    expect(within(header).queryByText(/Projects/)).not.toBeInTheDocument();
    expect(within(header).queryByLabelText("Switch project")).not.toBeInTheDocument();
    expect(within(header).queryByRole("combobox")).not.toBeInTheDocument();
    expect(within(header).queryByRole("button", { name: "New project" })).not.toBeInTheDocument();
    expect(within(header).queryByRole("button", { name: "Project settings" })).not.toBeInTheDocument();
    expect(within(header).queryByRole("button", { name: "Archive project" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: /Projects/ })).not.toBeInTheDocument();

    await user.click(within(header).getByRole("button", { name: "Open in" }));
    expect(await screen.findByRole("menuitem", { name: "Design" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Capture" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Brief" })).toBeInTheDocument();
    await user.click(screen.getByRole("menuitem", { name: "Design" }));
    expect(onOpenModule).toHaveBeenCalledWith("design", { projectId: PROJECT_ID });

    await user.click(within(header).getByRole("button", { name: "More actions" }));
    expect(await screen.findByRole("menuitem", { name: "Project settings" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "New project" })).toBeInTheDocument();
    await user.keyboard("{Escape}");

    // Hub tabs remain below the merged header.
    for (const tabName of ["Board", "Knowledge", "Runs", "Autonomy", "Audits", "Metrics", "Theme"]) {
      expect(screen.getByRole("tab", { name: tabName })).toBeInTheDocument();
    }

    // Board toolbar is retained intact.
    const board = await screen.findByRole("region", { name: "Board" });
    expect(within(board).getByRole("tab", { name: /^Queued/ })).toBeInTheDocument();
    expect(within(board).getByRole("tab", { name: /^In progress/ })).toBeInTheDocument();
    expect(within(board).getByRole("tab", { name: /^Failed/ })).toBeInTheDocument();
    expect(within(board).getByRole("tab", { name: /^Done/ })).toBeInTheDocument();
    expect(within(board).getByLabelText("Search tasks")).toBeInTheDocument();
    expect(within(board).getByLabelText("Priority")).toBeInTheDocument();
    expect(within(board).getByRole("button", { name: "New task" })).toBeInTheDocument();
  });

  it("renders archived projects with a read-only roster while keeping settings archive/delete reachable", async () => {
    const user = userEvent.setup({ delay: null });
    const archived = makeProject({
      status: "archived",
      archived_at: "2026-12-16T09:00:00.000Z",
    });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        projects: [archived],
        teams: [makeTeam()],
        agents: [makeAgent()],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    expect(roster).toHaveAttribute("data-roster-readonly", "true");
    expect(await screen.findByText("Archived project is read-only.")).toBeInTheDocument();
    expect(within(roster).getByText("Archived")).toBeInTheDocument();
    expect(within(roster).getByText("Archived roster is read-only.")).toBeInTheDocument();
    await waitFor(() => expect(within(roster).getByText("Builder")).toBeInTheDocument());
    expect(within(roster).queryByRole("button", { name: "New team" })).not.toBeInTheDocument();
    expect(within(roster).queryByRole("button", { name: "New agent" })).not.toBeInTheDocument();
    expect(within(roster).queryByRole("button", { name: "Hire" })).not.toBeInTheDocument();
    expect(within(roster).queryByRole("button", { name: "Boost" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(screen.getAllByText("Archived").length).toBeGreaterThan(0);

    await openOverflowAndSelect(user, "Project settings");
    const dialog = await screen.findByRole("dialog", { name: "Project settings" });
    expect(within(dialog).getByRole("button", { name: "Restore project" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Delete project" })).toBeInTheDocument();
  });

  it("turns the roster into a drawer on narrow widths while keeping the active project in the header", async () => {
    const user = userEvent.setup({ delay: null });
    const api = rosterFixtureApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    expect(roster).toHaveClass("hidden", "lg:flex");
    expect(roster).toHaveAttribute("data-roster-mode", "docked");
    expect(screen.getByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();

    const toggle = screen.getByRole("button", { name: "Open roster" });
    expect(toggle).toHaveClass("lg:hidden");
    await user.click(toggle);
    expect(roster).toHaveAttribute("data-roster-mode", "drawer");
    expect(roster).toHaveClass("fixed");
    const closeButton = within(roster).getByRole("button", { name: "Close roster" });
    await user.click(closeButton);
    expect(roster).toHaveAttribute("data-roster-mode", "docked");
    expect(roster).toHaveClass("hidden", "lg:flex");
    expect(screen.getByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
  });


  it("maps active runs to agents by the run task role instead of roster order", async () => {
    const reviewerRoleId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f95";
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        teams: [makeTeam()],
        roles: [
          makeRole(),
          makeRole({
            id: reviewerRoleId,
            key: "reviewer",
            name: "Reviewer",
          }),
        ],
        agents: [
          makeAgent({
            id: SECOND_AGENT_ID,
            role_id: reviewerRoleId,
            role_key: "reviewer",
            name: "Scribe",
            desk_index: 0,
          }),
          makeAgent(),
        ],
        runs: [makeRun({ status: "running", task_id: TASK_ID })],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    await waitFor(() =>
      expect(roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`)).not.toBeNull(),
    );
    const scribeRow = roster.querySelector(
      `[data-roster-agent="${SECOND_AGENT_ID}"]`,
    ) as HTMLElement;
    const builderRow = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;

    await waitFor(() => expect(within(builderRow).getByText("Programmer")).toBeInTheDocument());
    expect(within(scribeRow).getByText("Reviewer")).toBeInTheDocument();
    expect(scribeRow).toHaveAttribute("data-agent-state", "active");
    expect(builderRow).toHaveAttribute("data-agent-state", "busy");
    expect(within(builderRow).getByText("Current run: Running")).toBeInTheDocument();
    expect(
      api.calls.some((call) => call.method === "getTask" && call.args[0] === TASK_ID),
    ).toBe(true);
  });

  it("keeps roles and active runs in the final roster state when enrichment resolves first", async () => {
    const api = rosterFixtureApi();
    const listTeams = api.listTeams.bind(api);
    const listAgents = api.listAgents.bind(api);
    let releaseCore: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      releaseCore = resolve;
    });
    api.listTeams = async (projectId) => {
      await gate;
      return listTeams(projectId);
    };
    api.listAgents = async (projectId) => {
      await gate;
      return listAgents(projectId);
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await waitFor(() => expect(api.calls.some((call) => call.method === "listRoles")).toBe(true));
    expect(await screen.findByText("Loading roster…")).toBeInTheDocument();

    await act(async () => {
      releaseCore();
    });
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    await waitFor(() =>
      expect(roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`)).not.toBeNull(),
    );
    const builderRow = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
    expect(within(builderRow).getByText("Programmer")).toBeInTheDocument();
    expect(within(builderRow).getByText("Current run: Running")).toBeInTheDocument();
    expect(within(roster).getByText("1 active runs")).toBeInTheDocument();
  });

  it("shows a loading state while the projects query is still pending", async () => {
    const api = rosterFixtureApi();
    let resolveProjects: (projects: ProjectView[]) => void = () => undefined;
    api.listProjects = () =>
      new Promise<ProjectView[]>((resolve) => {
        resolveProjects = resolve;
      });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    expect(await screen.findByText("Loading Hub…")).toBeInTheDocument();
    expect(screen.queryByRole("complementary", { name: "Team roster" })).not.toBeInTheDocument();

    await act(async () => {
      resolveProjects(api.state.projects);
    });
    expect(await screen.findByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(await screen.findByRole("complementary", { name: "Team roster" })).toBeInTheDocument();
  });

  it("hides roster admin links unless the principal can manage project settings", async () => {
    const api = createFakeHubApi({
      state: {
        session: makeSession(),
        teams: [makeTeam()],
        roles: [makeRole()],
        agents: [makeAgent()],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    await waitFor(() => expect(within(roster).getByText("Builder")).toBeInTheDocument());
    expect(within(roster).queryByRole("button", { name: "New team" })).not.toBeInTheDocument();
    expect(within(roster).queryByRole("button", { name: "New agent" })).not.toBeInTheDocument();
    expect(within(roster).queryByRole("button", { name: "Hire" })).not.toBeInTheDocument();
    expect(within(roster).queryByRole("button", { name: "Boost" })).not.toBeInTheDocument();
  });

  it("localizes the merged header and roster in Czech", async () => {
    const api = rosterFixtureApi();
    api.state.preferences = makePreferences({ locale: "cs" });
    render(
      <HubModule
        api={api}
        preferencesCache={memoryCache(makePreferences({ locale: "cs" }))}
      />,
    );
    expect(await screen.findByRole("tab", { name: "Tabule" })).toBeInTheDocument();
    const roster = await screen.findByRole("complementary", { name: "Soupiska týmu" });
    expect(await screen.findByText("Živé aktualizace")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Otevřít v" })).toBeInTheDocument();
    expect(within(roster).getByRole("button", { name: "Nový tým" })).toBeInTheDocument();
    expect(within(roster).getAllByText("Aktivní").length).toBeGreaterThan(0);
  });
});
