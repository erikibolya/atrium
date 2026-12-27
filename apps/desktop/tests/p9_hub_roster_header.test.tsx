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
      runs: [makeRun({ status: "running", agent_id: AGENT_ID })],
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
    expect(within(roster).getByRole("heading", { name: "Team roster" })).toHaveAttribute("title", "Checkout Revamp");
    expect(within(roster).queryByText("Live")).toBeNull();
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
    expect(developmentToggle).toHaveAccessibleDescription("Agents 2 · active 2 · tasks 2 · roles 1 · boosts 0");
    expect(within(roster).getByRole("list", { name: "Design agents" })).toContainElement(scribeRow);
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

    expect(within(roster).queryByRole("button", { name: "Hire" })).toBeNull();
    await user.click(within(roster).getByRole("button", { name: "New agent" }));
    dialog = await screen.findByRole("dialog", { name: "Project settings" });
    expect(within(dialog).getByRole("tab", { name: "Roles & Agents" })).toHaveAttribute("aria-selected", "true");
    expect(within(dialog).getByRole("button", { name: "New agent" })).toBeEnabled();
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

    // Hub tabs and project actions share the same header.
    for (const tabName of ["Board", "Knowledge", "Runs", "Autonomy", "Audits", "Metrics", "Theme"]) {
      expect(within(header).getByRole("tab", { name: tabName })).toBeInTheDocument();
    }

    // Board toolbar is retained intact.
    const board = await screen.findByRole("region", { name: "Board" });
    expect(within(board).getByRole("tab", { name: /^Queued/ })).toBeInTheDocument();
    expect(within(board).getByRole("tab", { name: /^In progress/ })).toBeInTheDocument();
    expect(within(board).getByRole("tab", { name: /^Blocked/ })).toBeInTheDocument();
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
    // jsdom starts at 1024px (the docked breakpoint) and caches matchMedia results.
    const wide = window.matchMedia("(min-width: 64rem)");
    const matches = vi.spyOn(wide, "matches", "get").mockReturnValue(false);
    const match = window.matchMedia.bind(window);
    vi.spyOn(window, "matchMedia").mockImplementation(query => query === wide.media ? wide : match(query));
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
    const drawer = await screen.findByRole("dialog", { name: "Team roster" });
    expect(drawer).toHaveClass("fixed");
    const panel = within(drawer).getByRole("complementary", { name: "Team roster" });
    expect(panel).toHaveAttribute("data-roster-mode", "drawer");
    const closeButton = within(panel).getByRole("button", { name: "Close roster" });
    await user.click(closeButton);
    const docked = await screen.findByRole("complementary", { name: "Team roster" });
    expect(docked).toHaveAttribute("data-roster-mode", "docked");
    expect(docked).toHaveClass("hidden", "lg:flex");
    expect(screen.getByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
    await user.click(toggle);
    expect(await screen.findByRole("dialog", { name: "Team roster" })).toBeVisible();
    matches.mockReturnValue(true);
    await act(async () => { wide.dispatchEvent(new Event("change")); });
    expect(screen.queryByRole("dialog", { name: "Team roster" })).toBeNull();
    expect(screen.getByRole("complementary", { name: "Team roster" })).toHaveAttribute("data-roster-mode", "docked");
  });


  it("marks only the agent_id-assigned agent busy and leaves same-role peers active", async () => {
    const peerAgentId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f96";
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        teams: [makeTeam()],
        roles: [makeRole()],
        agents: [
          makeAgent({ id: AGENT_ID, name: "Builder", desk_index: 0 }),
          makeAgent({ id: peerAgentId, name: "Peer", desk_index: 1 }),
        ],
        runs: [
          makeRun({ status: "running", task_id: TASK_ID, agent_id: peerAgentId }),
        ],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    await waitFor(() =>
      expect(roster.querySelector(`[data-roster-agent="${peerAgentId}"]`)).not.toBeNull(),
    );
    const builderRow = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
    const peerRow = roster.querySelector(`[data-roster-agent="${peerAgentId}"]`) as HTMLElement;

    await waitFor(() => expect(within(peerRow).getByText("Peer")).toBeInTheDocument());
    expect(builderRow).toHaveAttribute("data-agent-state", "active");
    expect(within(builderRow).getByText("Active")).toBeInTheDocument();
    expect(peerRow).toHaveAttribute("data-agent-state", "busy");
    expect(within(peerRow).getByText("Current run: Running")).toBeInTheDocument();
    expect(roster.querySelector('[data-roster-role-runs="1"]')).toHaveTextContent("Programmer");
    expect(roster.querySelector("[data-roster-legacy-fallback]")).toBeNull();
    expect(
      api.calls.some((call) => call.method === "getTask" && call.args[0] === TASK_ID),
    ).toBe(true);
  });

  it("renders a flat team list in canonical role order with readable names", async () => {
    const roles = [
      makeRole({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa1", key: "qa", name: "QA" }),
      makeRole({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa2", key: "reviewer", name: "Reviewer" }),
      makeRole({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa3", key: "cybersec", name: "Cybersec" }),
      makeRole({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa4", key: "programmer", name: "Programmer" }),
      makeRole({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa5", key: "designer", name: "Designer" }),
      makeRole({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fa6", key: "orchestrator", name: "Orchestrator" }),
    ];
    const agents = [
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb1", "qa", "Quinn"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb2", "reviewer", "Vera"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb3", "cybersec", "Cass"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb4", "programmer", "Builder"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb5", "designer", "Dana"],
      ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fb6", "orchestrator", "Aria"],
    ].map(([id, roleKey, name], index) => {
      const role = roles.find((item) => item.key === roleKey)!;
      return makeAgent({
        id: id!,
        role_id: role.id,
        role_key: roleKey!,
        name: name!,
        desk_index: index,
      });
    });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        teams: [makeTeam()],
        roles,
        agents,
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    const list = await within(roster).findByRole("list", { name: "Development agents" });
    expect(list.children).toHaveLength(6);
    expect(roster.querySelector("[data-roster-role-group]")).toBeNull();
    expect(within(list).queryByRole("button")).toBeNull();
    const order = Array.from(list.children).map((row) =>
      row.querySelector("[data-agent-role]")?.getAttribute("data-agent-role"),
    );
    expect(order).toEqual([
      "orchestrator",
      "designer",
      "programmer",
      "reviewer",
      "qa",
      "cybersec",
    ]);
    expect(within(list).getByText("Builder")).toHaveClass("font-semibold", "[overflow-wrap:anywhere]");
    expect(within(list).getByText("System-managed")).toBeInTheDocument();
  });

  it("shows the running model, agent override, role default or explicit unset on each row", async () => {
    const api = createFakeHubApi({
      state: {
        teams: [makeTeam()],
        roles: [makeRole({ model: "Role model" })],
        agents: [
          makeAgent({ active_model: "Running model", model: "Configured model" }),
          makeAgent({ id: "override", name: "Dana", model: "Agent model" }),
          makeAgent({ id: "inherit", name: "Vera", model: "  ", role_key: undefined }),
          makeAgent({ id: "unset", name: "Quinn", model: undefined, role_id: undefined, role_key: undefined }),
        ],
        runs: [makeRun({ status: "running", agent_id: AGENT_ID })],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const list = await screen.findByRole("list", { name: "Development agents" });
    for (const [name, model] of [
      ["Builder", "Running model"], ["Dana", "Agent model"],
      ["Vera", "Role model"], ["Quinn", "Model not set"],
    ] as const) {
      expect(within(list).getByText(name).closest("li")).toHaveTextContent(model);
    }
    expect(list).not.toHaveTextContent("Configured model");
  });

  it("shows legacy unassigned runs as a role-level fallback without marking peers busy", async () => {
    const peerAgentId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f97";
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        teams: [makeTeam()],
        roles: [makeRole()],
        agents: [
          makeAgent({ id: AGENT_ID, name: "Builder", desk_index: 0 }),
          makeAgent({ id: peerAgentId, name: "Peer", desk_index: 1 }),
        ],
        runs: [makeRun({ status: "running", task_id: TASK_ID })],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const roster = await screen.findByRole("complementary", { name: "Team roster" });
    await waitFor(() =>
      expect(roster.querySelector(`[data-roster-agent="${peerAgentId}"]`)).not.toBeNull(),
    );
    const builderRow = roster.querySelector(`[data-roster-agent="${AGENT_ID}"]`) as HTMLElement;
    const peerRow = roster.querySelector(`[data-roster-agent="${peerAgentId}"]`) as HTMLElement;
    expect(builderRow).toHaveAttribute("data-agent-state", "active");
    expect(peerRow).toHaveAttribute("data-agent-state", "active");
    const legacy = roster.querySelector("[data-roster-legacy-fallback]") as HTMLElement;
    expect(legacy).not.toBeNull();
    expect(legacy).toHaveAttribute("data-roster-legacy-fallback", "1");
    expect(legacy).toHaveTextContent("Unassigned role run: 1");
    expect(roster.querySelector('[data-roster-role-runs="1"]')).toHaveTextContent("Programmer");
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
    expect(within(roster).getByText("1 active run")).toBeInTheDocument();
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
    api.state.agents = [makeAgent({ model: undefined })];
    api.state.roles = [makeRole({ model: undefined })];
    api.state.preferences = makePreferences({ locale: "cs" });
    render(
      <HubModule
        api={api}
        preferencesCache={memoryCache(makePreferences({ locale: "cs" }))}
      />,
    );
    expect(await screen.findByRole("tab", { name: "Tabule" })).toBeInTheDocument();
    const roster = await screen.findByRole("complementary", { name: "Soupiska týmu" });
    expect(await within(roster).findByText("Model nenastaven")).toBeInTheDocument();
    expect(await screen.findByText("Živé aktualizace")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Otevřít v" })).toBeInTheDocument();
    expect(within(roster).getByRole("button", { name: "Nový tým" })).toBeInTheDocument();
    expect(within(roster).getByRole("heading", { name: "Soupiska týmu" })).toBeVisible();
    expect(within(roster).queryByText("Aktivní")).toBeNull();
  });
});
