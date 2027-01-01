import { describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import type {
  AccountPreferencesView,
  PreferencesCache,
} from "../src/modules/hub/types";
import { HubApiError } from "../src/modules/hub/types";
import {
  AGENT_ID,
  AUDIT_REPORT_ID,
  BOOST_ID,
  OTHER_ACCOUNT_ID,
  PROJECT_ID,
  PROPOSAL_ID,
  ROLE_ID,
  SCHEDULE_ID,
  SESSION_ID,
  TASK_ID,
  TEAM_ID,
  createFakeHubApi,
  makeAgent,
  makeAuditReport,
  makeAutonomyDecision,
  makeAutonomyFeature,
  makeAutonomyProposal,
  makeAutonomyReport,
  makeAutonomySchedule,
  makeAutonomySession,
  makeBoost,
  makeBudgets,
  makeKnowledgeDoc,
  makeMembership,
  makeMetrics,
  makeProject,
  makeRole,
  makeRoleMetrics,
  makeSchedule,
  makeSession,
  DEFAULT_TEAM_COLOR,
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

const viewerSession = () =>
  makeSession({
    available_projects: [
      {
        id: PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "viewer",
      },
    ],
  });

async function openSettingsTab(
  api: ReturnType<typeof createFakeHubApi>,
  user: ReturnType<typeof userEvent.setup>,
  tabName: string,
) {
  render(<HubModule api={api} preferencesCache={memoryCache()} />);
  await screen.findByText("Add receipt PDF export");
  await user.click(await screen.findByRole("button", { name: "More actions" }));
  await user.click(await screen.findByRole("menuitem", { name: "Project settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Project settings" });
  await user.click(within(dialog).getByRole("tab", { name: tabName }));
  return dialog;
}

describe("P9 project settings parity tabs", () => {
  it("manages teams, team roles, archive/restore/default/delete and the deterministic draft assistant", async () => {
    const user = userEvent.setup({ delay: null });
    const unused = makeTeam({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f21",
      name: "Unused",
      slug: "unused",
      is_default: false,
      counts: { agents: 0, active_agents: 0, tasks: 0, roles: 0, boosts: 0 },
    });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        teams: [makeTeam(), unused],
      },
    });
    const dialog = await openSettingsTab(api, user, "Teams");
    await waitFor(() =>
      expect(dialog.querySelector(`[data-team-id="${TEAM_ID}"]`)).not.toBeNull(),
    );
    const defaultTeamCard = dialog.querySelector(`[data-team-id="${TEAM_ID}"]`) as HTMLElement;
    expect(within(defaultTeamCard).getByText("Development")).toBeInTheDocument();
    expect(within(defaultTeamCard).getByText("Default")).toBeInTheDocument();
    expect(api.calls.some((call) => call.method === "listTeams")).toBe(true);

    // Validation: empty name does not call createTeam.
    await user.click(within(dialog).getByRole("button", { name: "New team" }));
    let formDialog = await screen.findByRole("dialog", { name: "Create team" });
    await user.click(within(formDialog).getByRole("button", { name: "Create team" }));
    expect(within(formDialog).getByRole("alert")).toHaveTextContent("Team name is required.");
    expect(api.calls.some((call) => call.method === "createTeam")).toBe(false);
    await user.type(within(formDialog).getByLabelText("Team name"), "QA Team");
    await user.type(within(formDialog).getByLabelText("Description (optional)"), "Quality work");
    await user.selectOptions(within(formDialog).getByLabelText("Preset"), "custom");
    await user.click(within(formDialog).getByRole("button", { name: "Create team" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create team" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "createTeam")?.args[1]).toMatchObject({
      name: "QA Team",
      color: DEFAULT_TEAM_COLOR,
      icon: "code",
      preset: "custom",
      description: "Quality work",
    });
    expect(api.state.teams.some((team) => team.name === "QA Team")).toBe(true);
    expect(await within(dialog).findByText("Team created")).toBeInTheDocument();

    // Edit the created team.
    const created = api.state.teams.find((team) => team.name === "QA Team")!;
    const createdCard = dialog.querySelector(`[data-team-id="${created.id}"]`) as HTMLElement;
    await user.click(createdCard.querySelector('[data-team-action="edit"]') as HTMLElement);
    formDialog = await screen.findByRole("dialog", { name: "Edit team" });
    const nameInput = within(formDialog).getByLabelText("Team name");
    await user.clear(nameInput);
    await user.type(nameInput, "QA Guild");
    await user.click(within(formDialog).getByRole("button", { name: "Save team" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit team" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "updateTeam")?.args[2]).toMatchObject({
      name: "QA Guild",
      expected_revision: 1,
    });
    expect(api.state.teams.find((team) => team.id === created.id)?.name).toBe("QA Guild");

    // Team roles list filtered by team_id.
    const unusedCard = dialog.querySelector(`[data-team-id="${unused.id}"]`) as HTMLElement;
    await user.click(unusedCard.querySelector('[data-team-action="roles"]') as HTMLElement);
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listRoles").at(-1)?.args[1],
      ).toMatchObject({ team_id: unused.id }),
    );
    await waitFor(() =>
      expect(unusedCard.querySelector(`[data-team-roles="${unused.id}"]`)).not.toBeNull(),
    );
    expect(within(unusedCard).getByText("No roles scoped to this team.")).toBeInTheDocument();

    // Archive -> restore -> make default on the unused team.
    await user.click(unusedCard.querySelector('[data-team-action="archive"]') as HTMLElement);
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "archiveTeam")).toBe(true),
    );
    await waitFor(() =>
      expect(unusedCard.getAttribute("data-team-archived")).toBe("true"),
    );
    await user.click(unusedCard.querySelector('[data-team-action="restore"]') as HTMLElement);
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "restoreTeam")).toBe(true),
    );
    await waitFor(() =>
      expect(unusedCard.getAttribute("data-team-archived")).toBe("false"),
    );
    await user.click(within(unusedCard).getByRole("button", { name: "Make default" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "makeDefaultTeam")).toBe(true),
    );
    await waitFor(() =>
      expect(api.state.teams.find((team) => team.id === unused.id)?.is_default).toBe(true),
    );
    expect(api.state.teams.find((team) => team.id === TEAM_ID)?.is_default).toBe(false);

    // Delete requires confirmation and passes the team name confirmation.
    await user.click(createdCard.querySelector('[data-team-action="delete"]') as HTMLElement);
    const confirm = await screen.findByText("Delete this team?");
    const confirmDialog = confirm.closest('[role="dialog"]') as HTMLElement;
    expect(within(confirmDialog).getByText(/Deleting removes the team permanently/)).toBeInTheDocument();
    await user.click(within(confirmDialog).getByRole("button", { name: "Delete team" }));
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "deleteTeam")?.args).toEqual([
        PROJECT_ID,
        created.id,
        "QA Guild",
      ]),
    );
    await waitFor(() =>
      expect(api.state.teams.some((team) => team.id === created.id)).toBe(false),
    );

    // Deterministic draft assistant previews a draft, requires confirmation, then creates a role.
    await user.type(within(dialog).getByLabelText("Role name"), "QA Engineer");
    await user.type(within(dialog).getByLabelText("Brief (optional)"), "Test releases carefully");
    await user.selectOptions(within(dialog).getByLabelText("Team scope (optional)"), TEAM_ID);
    await user.click(within(dialog).getByRole("button", { name: "Generate draft" }));
    const draft = await waitFor(() => {
      const node = dialog.querySelector('[data-team-draft-result="qa_engineer"]') as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    });
    expect(within(draft).getByText(/Requires human confirmation/)).toBeInTheDocument();
    expect(within(draft).getByText(/deterministic_template/)).toBeInTheDocument();
    expect(api.calls.find((call) => call.method === "draftRoleAssistant")?.args[1]).toMatchObject({
      name: "QA Engineer",
      brief: "Test releases carefully",
      team_id: TEAM_ID,
    });
    expect(api.calls.some((call) => call.method === "createRole")).toBe(false);
    await user.click(draft.querySelector('[data-team-draft-confirm="true"]') as HTMLElement);
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "createRole")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "createRole")?.args[1]).toMatchObject({
      key: "qa_engineer",
      name: "QA Engineer",
      team_id: TEAM_ID,
      permissions: { edit: "ask", shell: "ask", subagent: "deny" },
    });
    expect(api.state.roles.some((role) => role.key === "qa_engineer")).toBe(true);
  }, 30000);

  it("authors shared/team roles and the agent roster with desk/capacity conflict errors and filters", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        agents: [makeAgent({ id: AGENT_ID, desk_index: 0, name: "Builder" })],
      },
    });
    const dialog = await openSettingsTab(api, user, "Roles & Agents");
    await waitFor(() =>
      expect(dialog.querySelector(`[data-role-id="${ROLE_ID}"]`)).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "listRoles")).toBe(true);
    expect(api.calls.some((call) => call.method === "listAgents")).toBe(true);
    expect(within(dialog).getByText("Active agents: 1 / 500")).toBeInTheDocument();

    // Role filters send query params.
    await user.selectOptions(within(dialog).getByLabelText("Scope"), "shared");
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listRoles").at(-1)?.args[1],
      ).toMatchObject({ scope: "shared" }),
    );
    await user.selectOptions(within(dialog).getByLabelText("Scope"), "");
    await user.selectOptions(within(dialog).getByLabelText("Filter by team"), TEAM_ID);
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listRoles").at(-1)?.args[1],
      ).toMatchObject({ team_id: TEAM_ID }),
    );

    // Create role validation + creation with prompt/model/permissions/team.
    await user.click(within(dialog).getByRole("button", { name: "New role" }));
    let roleDialog = await screen.findByRole("dialog", { name: "Create role" });
    await user.type(within(roleDialog).getByLabelText("Role key"), "Bad Key");
    await user.type(within(roleDialog).getByLabelText("Role name"), "Bad");
    await user.click(within(roleDialog).getByRole("button", { name: "Create role" }));
    expect(within(roleDialog).getByRole("alert")).toHaveTextContent(
      "Role key must be lowercase snake_case starting with a letter.",
    );
    expect(api.calls.some((call) => call.method === "createRole")).toBe(false);
    const keyInput = within(roleDialog).getByLabelText("Role key");
    await user.clear(keyInput);
    await user.type(keyInput, "designer");
    const roleName = within(roleDialog).getByLabelText("Role name");
    await user.clear(roleName);
    await user.type(roleName, "Designer");
    await user.selectOptions(within(roleDialog).getByLabelText("Team"), TEAM_ID);
    await user.type(within(roleDialog).getByLabelText("Agent name"), "designer-agent");
    await user.type(within(roleDialog).getByLabelText("Model (optional)"), "openai/gpt-5");
    await user.type(within(roleDialog).getByLabelText("System prompt"), "Design polished interfaces.");
    await user.selectOptions(within(roleDialog).getByLabelText("Edit"), "allow");
    await user.selectOptions(within(roleDialog).getByLabelText("Shell"), "deny");
    await user.click(within(roleDialog).getByRole("button", { name: "Create role" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create role" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "createRole")?.args[1]).toMatchObject({
      key: "designer",
      name: "Designer",
      team_id: TEAM_ID,
      agent_name: "designer-agent",
      model: "openai/gpt-5",
      prompt: "Design polished interfaces.",
      permissions: { edit: "allow", shell: "deny" },
    });
    const createdRole = api.state.roles.find((role) => role.key === "designer")!;
    expect(createdRole.name).toBe("Designer");
    expect(await within(dialog).findByText("Role created")).toBeInTheDocument();

    // Edit role (clear model, change prompt).
    const roleCard = (await waitFor(() => {
      const node = dialog.querySelector(`[data-role-id="${createdRole.id}"]`) as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    })) as HTMLElement;
    await user.click(roleCard.querySelector('[data-role-action="edit"]') as HTMLElement);
    roleDialog = await screen.findByRole("dialog", { name: "Edit role" });
    const modelInput = within(roleDialog).getByLabelText("Model (optional)");
    await user.clear(modelInput);
    const promptInput = within(roleDialog).getByLabelText("System prompt");
    await user.clear(promptInput);
    await user.type(promptInput, "Design accessible interfaces.");
    await user.click(within(roleDialog).getByRole("button", { name: "Save role" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit role" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "updateRole")?.args[2]).toEqual({
      model: null,
      prompt: "Design accessible interfaces.",
      expected_revision: 1,
    });
    expect(api.state.roles.find((role) => role.id === createdRole.id)?.model).toBeUndefined();
    expect(api.state.roles.find((role) => role.id === createdRole.id)?.permissions)
      .toEqual({ edit: "allow", shell: "deny" });

    // Agent filters.
    await user.selectOptions(within(dialog).getByLabelText("Role"), "programmer");
    await user.selectOptions(within(dialog).getByLabelText("Status"), "active");
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listAgents").at(-1)?.args[1],
      ).toMatchObject({ role_key: "programmer", status: "active" }),
    );

    // Create agent validation + desk conflict + success.
    await user.click(within(dialog).getByRole("button", { name: "New agent" }));
    let agentDialog = await screen.findByRole("dialog", { name: "Create agent" });
    await user.type(within(agentDialog).getByLabelText("Agent name"), "Iris");
    await user.selectOptions(within(agentDialog).getByLabelText("Role"), "designer");
    await user.selectOptions(within(agentDialog).getByLabelText("Team"), TEAM_ID);
    const deskInput = within(agentDialog).getByLabelText("Desk index");
    await user.type(deskInput, "abc");
    await user.click(within(agentDialog).getByRole("button", { name: "Create agent" }));
    expect(within(agentDialog).getByRole("alert")).toHaveTextContent(
      "Desk index must be an integer between 0 and 100000.",
    );
    await user.clear(deskInput);
    await user.type(deskInput, "0");
    await user.type(within(agentDialog).getByLabelText("Model (optional)"), "openai/gpt-5-mini");
    await user.type(within(agentDialog).getByLabelText("Avatar (optional)"), "iris");
    await user.click(within(agentDialog).getByRole("button", { name: "Create agent" }));
    expect(await within(agentDialog).findByRole("alert")).toHaveTextContent(
      "This desk is already occupied. Choose another desk index.",
    );
    expect(api.state.agents.some((agent) => agent.name === "Iris")).toBe(false);
    await user.clear(deskInput);
    await user.type(deskInput, "3");
    await user.click(within(agentDialog).getByRole("button", { name: "Create agent" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create agent" })).not.toBeInTheDocument(),
    );
    expect(api.calls.filter((call) => call.method === "createAgent").at(-1)?.args[1]).toMatchObject({
      name: "Iris",
      role_key: "designer",
      team_id: TEAM_ID,
      desk_index: 3,
      model: "openai/gpt-5-mini",
      avatar: "iris",
    });
    const iris = api.state.agents.find((agent) => agent.name === "Iris")!;
    expect(iris.desk_index).toBe(3);
    expect(await within(dialog).findByText("Agent created")).toBeInTheDocument();

    // Capacity conflict mapping.
    api.createAgent = async () => {
      throw new HubApiError(409, {
        code: "conflict",
        message: "Project agent capacity reached.",
      });
    };
    await user.click(within(dialog).getByRole("button", { name: "New agent" }));
    agentDialog = await screen.findByRole("dialog", { name: "Create agent" });
    await user.type(within(agentDialog).getByLabelText("Agent name"), "Overflow");
    await user.selectOptions(within(agentDialog).getByLabelText("Role"), "designer");
    await user.click(within(agentDialog).getByRole("button", { name: "Create agent" }));
    expect(await within(agentDialog).findByRole("alert")).toHaveTextContent(
      "Project agent capacity reached.",
    );
    await user.click(within(agentDialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create agent" })).not.toBeInTheDocument(),
    );

    // Toggle status and delete an agent.
    const irisCard = dialog.querySelector(`[data-agent-id="${iris.id}"]`) as HTMLElement;
    await user.click(irisCard.querySelector('[data-agent-action="disable"]') as HTMLElement);
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "updateAgent")?.args[2]).toMatchObject({
        status: "disabled",
        expected_revision: 1,
      }),
    );
    expect(api.state.agents.find((agent) => agent.id === iris.id)?.status).toBe("disabled");
    await waitFor(() =>
      expect(irisCard.querySelector('[data-agent-action="enable"]')).not.toBeNull(),
    );
    await user.click(irisCard.querySelector('[data-agent-action="delete"]') as HTMLElement);
    const deleteTitle = await screen.findByText("Delete this agent?");
    const deleteDialog = deleteTitle.closest('[role="dialog"]') as HTMLElement;
    await user.click(within(deleteDialog).getByRole("button", { name: "Delete agent" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "deleteAgent")).toBe(true),
    );
    expect(api.state.agents.some((agent) => agent.id === iris.id)).toBe(false);
  }, 30000);

  it("saves budget limits, grants/revokes boosts, validates working hours and manages members", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: { session: managerSession(), boosts: [makeBoost()] },
    });
    let dialog = await openSettingsTab(api, user, "Budgets & Boosts");
    await waitFor(() =>
      expect(within(dialog).getByLabelText("Project spend limit (USD)")).toHaveValue("5"),
    );
    expect(within(dialog).getByLabelText("Project token limit")).toHaveValue("100000");
    expect(api.calls.some((call) => call.method === "getBudgets")).toBe(true);
    expect(api.calls.some((call) => call.method === "listBoosts")).toBe(true);

    // Invalid budget number blocks save.
    const projectUsd = within(dialog).getByLabelText("Project spend limit (USD)");
    await user.clear(projectUsd);
    await user.type(projectUsd, "-5");
    await user.click(within(dialog).getByRole("button", { name: "Save budgets" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      "Limits must be non-negative numbers.",
    );
    expect(api.calls.some((call) => call.method === "putBudgets")).toBe(false);

    await user.clear(projectUsd);
    await user.type(projectUsd, "10");
    const dailyTokens = within(dialog).getByLabelText("Daily token limit");
    await user.clear(dailyTokens);
    await user.type(dailyTokens, "5000");
    await user.click(within(dialog).getByRole("button", { name: "Save budgets" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "putBudgets")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "putBudgets")?.args[1]).toMatchObject({
      project_limit_micros: 10_000_000,
      project_limit_tokens: 100_000,
      daily_limit_micros: 1_000_000,
      daily_limit_tokens: 5_000,
      expected_revision: 1,
    });
    expect(api.state.budgets.project.limit_micros).toBe(10_000_000);
    expect(await within(dialog).findByText("Budgets saved")).toBeInTheDocument();

    // Grant boost: validation then success.
    const boostCard = dialog.querySelector(`[data-boost-id="${BOOST_ID}"]`) as HTMLElement;
    await user.click(within(dialog).getByRole("button", { name: "Grant boost" }));
    let grantDialog = await screen.findByRole("dialog", { name: "Grant temporary boost" });
    const slotsInput = within(grantDialog).getByLabelText("Slots");
    await user.clear(slotsInput);
    await user.type(slotsInput, "0");
    await user.click(within(grantDialog).getByRole("button", { name: "Grant boost" }));
    expect(within(grantDialog).getByRole("alert")).toHaveTextContent(
      "Slots must be a positive integer.",
    );
    await user.clear(slotsInput);
    await user.type(slotsInput, "2");
    await user.selectOptions(within(grantDialog).getByLabelText("Team (optional)"), TEAM_ID);
    await user.type(within(grantDialog).getByLabelText("Starts at"), "2026-12-16T10:00");
    await user.type(within(grantDialog).getByLabelText("Expires at"), "2026-12-16T09:00");
    await user.type(within(grantDialog).getByLabelText("Reason (optional)"), "Design crunch");
    await user.click(within(grantDialog).getByRole("button", { name: "Grant boost" }));
    expect(within(grantDialog).getByRole("alert")).toHaveTextContent(
      "Expires at must be after starts at.",
    );
    const expiresInput = within(grantDialog).getByLabelText("Expires at");
    await user.clear(expiresInput);
    await user.type(expiresInput, "2026-12-16T12:00");
    await user.click(within(grantDialog).getByRole("button", { name: "Grant boost" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Grant temporary boost" })).not.toBeInTheDocument(),
    );
    const boostCall = api.calls.find((call) => call.method === "createBoost");
    expect(boostCall?.args[1]).toMatchObject({
      slots: 2,
      team_id: TEAM_ID,
      reason: "Design crunch",
      starts_at: new Date("2026-12-16T10:00").toISOString(),
      expires_at: new Date("2026-12-16T12:00").toISOString(),
    });
    expect(api.state.boosts.some((boost) => boost.slots === 2)).toBe(true);
    expect(await within(dialog).findByText("Boost granted")).toBeInTheDocument();

    // Revoke requires a reason, then persists.
    await user.click(boostCard.querySelector('[data-boost-action="revoke"]') as HTMLElement);
    let revokeDialog = await screen.findByRole("dialog", { name: "Revoke this boost?" });
    await user.click(within(revokeDialog).getByRole("button", { name: "Revoke boost" }));
    expect(within(revokeDialog).getByRole("alert")).toHaveTextContent(
      "A revocation reason is required.",
    );
    await user.type(within(revokeDialog).getByLabelText("Revocation reason"), "No longer needed");
    await user.click(within(revokeDialog).getByRole("button", { name: "Revoke boost" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Revoke this boost?" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "revokeBoost")?.args).toEqual([
      PROJECT_ID,
      BOOST_ID,
      "No longer needed",
    ]);
    expect(api.state.boosts.find((boost) => boost.id === BOOST_ID)?.status).toBe("revoked");
    expect(await within(dialog).findByText("Boost revoked")).toBeInTheDocument();
    cleanup();

    // Working hours tab with validation and day mask mapping.
    const scheduleApi = createFakeHubApi({
      state: {
        session: managerSession(),
        schedule: makeSchedule({
          enabled: true,
          timezone: "Europe/Prague",
          revision: 2,
          windows: [{ days: [], day_mask: 31, start: "09:00", end: "17:00" }],
        }),
      },
    });
    dialog = await openSettingsTab(scheduleApi, user, "Working hours");
    await waitFor(() =>
      expect(dialog.querySelector('[data-schedule-window="0"]')).not.toBeNull(),
    );
    expect(scheduleApi.calls.some((call) => call.method === "getSchedule")).toBe(true);
    const windowItem = dialog.querySelector('[data-schedule-window="0"]') as HTMLElement;
    expect(windowItem).toHaveAttribute("data-day-mask", "31");
    expect((within(windowItem).getByLabelText("Mon") as HTMLInputElement).checked).toBe(true);
    expect((within(windowItem).getByLabelText("Sat") as HTMLInputElement).checked).toBe(false);
    await user.click(within(windowItem).getByLabelText("Fri"));
    await waitFor(() => expect(windowItem).toHaveAttribute("data-day-mask", "15"));
    await user.click(within(windowItem).getByLabelText("Fri"));
    await waitFor(() => expect(windowItem).toHaveAttribute("data-day-mask", "31"));

    // Invalid start/end range is blocked client-side.
    const startInput = within(windowItem).getByLabelText("Start");
    const endInput = within(windowItem).getByLabelText("End");
    await user.clear(startInput);
    await user.type(startInput, "17:00");
    await user.clear(endInput);
    await user.type(endInput, "09:00");
    await user.click(within(dialog).getByRole("button", { name: "Save schedule" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      "Window end must be after start (no midnight crossing).",
    );
    expect(scheduleApi.calls.some((call) => call.method === "putSchedule")).toBe(false);
    await user.clear(startInput);
    await user.type(startInput, "09:00");
    await user.clear(endInput);
    await user.type(endInput, "17:00");
    await user.click(within(dialog).getByRole("button", { name: "Save schedule" }));
    await waitFor(() =>
      expect(scheduleApi.calls.some((call) => call.method === "putSchedule")).toBe(true),
    );
    expect(scheduleApi.calls.find((call) => call.method === "putSchedule")?.args[1]).toMatchObject({
      enabled: true,
      timezone: "Europe/Prague",
      finish_in_progress: true,
      expected_revision: 2,
      windows: [
        {
          days: [1, 2, 3, 4, 5],
          day_mask: 31,
          start: "09:00",
          end: "17:00",
        },
      ],
    });
    expect(scheduleApi.state.schedule.revision).toBe(3);
    expect(await within(dialog).findByText("Schedule saved")).toBeInTheDocument();
    cleanup();

    // Members tab list/add/update/remove with persistence.
    const memberApi = createFakeHubApi({
      state: {
        session: managerSession(),
        memberships: [
          makeMembership({ account_id: OTHER_ACCOUNT_ID, role: "viewer" }),
        ],
      },
    });
    dialog = await openSettingsTab(memberApi, user, "Members");
    await waitFor(() =>
      expect(dialog.querySelector(`[data-member-account="${OTHER_ACCOUNT_ID}"]`)).not.toBeNull(),
    );
    expect(memberApi.calls.some((call) => call.method === "listMemberships")).toBe(true);
    await user.click(within(dialog).getByRole("button", { name: "Add member" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Account ID is required.");
    expect(memberApi.calls.some((call) => call.method === "addMembership")).toBe(false);
    await user.type(within(dialog).getByLabelText("Account ID"), "not-a-uuid");
    await user.click(within(dialog).getByRole("button", { name: "Add member" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Enter a valid account UUID.");
    const newAccount = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f77";
    await user.clear(within(dialog).getByLabelText("Account ID"));
    await user.type(within(dialog).getByLabelText("Account ID"), newAccount);
    await user.selectOptions(within(dialog).getByLabelText("Project role"), "tester");
    await user.click(within(dialog).getByRole("button", { name: "Add member" }));
    await waitFor(() =>
      expect(memberApi.calls.find((call) => call.method === "addMembership")?.args[1]).toEqual({
        account_id: newAccount,
        role: "tester",
      }),
    );
    expect(memberApi.state.memberships.some((member) => member.account_id === newAccount)).toBe(true);
    expect(await within(dialog).findByText("Member added")).toBeInTheDocument();
    const memberRow = dialog.querySelector(`[data-member-account="${OTHER_ACCOUNT_ID}"]`) as HTMLElement;
    await user.selectOptions(within(memberRow).getByLabelText(/Role for/), "member");
    await waitFor(() =>
      expect(
        memberApi.calls.find((call) => call.method === "updateMembership")?.args,
      ).toEqual([PROJECT_ID, OTHER_ACCOUNT_ID, "member"]),
    );
    expect(memberApi.state.memberships.find((m) => m.account_id === OTHER_ACCOUNT_ID)?.role).toBe(
      "member",
    );
    await user.click(memberRow.querySelector('[data-member-remove="true"]') as HTMLElement);
    const removeTitle = await screen.findByText("Remove this member?");
    const removeDialog = removeTitle.closest('[role="dialog"]') as HTMLElement;
    await user.click(within(removeDialog).getByRole("button", { name: "Remove member" }));
    await waitFor(() =>
      expect(memberApi.calls.some((call) => call.method === "removeMembership")).toBe(true),
    );
    expect(memberApi.state.memberships.some((m) => m.account_id === OTHER_ACCOUNT_ID)).toBe(false);
  }, 30000);

  it("previews, starts and stops temporary externalist boosts", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { session: managerSession() } });
    const dialog = await openSettingsTab(api, user, "Budgets & Boosts");
    const section = () => dialog.querySelector('[data-agent-boosts="true"]') as HTMLElement | null;
    await waitFor(() => expect(section()).not.toBeNull());
    const panel = section() as HTMLElement;
    expect(within(panel).getByText("No temporary externalist boosts.")).toBeInTheDocument();
    expect(
      (within(panel).getByRole("button", { name: "Start boost" }) as HTMLButtonElement).disabled,
    ).toBe(true);

    await user.click(within(panel).getByRole("button", { name: "Preview boost" }));
    await waitFor(() =>
      expect(panel.querySelector('[data-agent-boost-preview="true"]')).not.toBeNull(),
    );
    const preview = panel.querySelector('[data-agent-boost-preview="true"]') as HTMLElement;
    expect(preview).toHaveAttribute("data-can-start", "true");
    expect(preview.textContent).toContain("1 of 1 granted");
    expect(preview.textContent).toContain("worker lanes available");
    expect(
      (within(panel).getByRole("button", { name: "Start boost" }) as HTMLButtonElement).disabled,
    ).toBe(false);

    await user.click(within(panel).getByRole("button", { name: "Start boost" }));
    await waitFor(() =>
      expect(panel.querySelector('[data-agent-boost-status="active"]')).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "startTemporaryAgentBoost")).toBe(true);
    expect(panel.textContent).toContain("Temporary programmer #1");
    expect(api.state.temporaryAgentBoosts).toHaveLength(1);
    expect(api.state.temporaryAgentBoosts[0]?.status).toBe("active");

    await user.click(within(panel).getByRole("button", { name: "Stop all boosts" }));
    await waitFor(() =>
      expect(panel.querySelector('[data-agent-boost-status="stopped"]')).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "stopAllTemporaryAgentBoosts")).toBe(true);
    expect(api.state.temporaryAgentBoosts[0]?.status).toBe("stopped");
    expect(api.state.temporaryAgentBoosts[0]?.agents?.[0]?.status).toBe("released");
    expect(await within(dialog).findByText("Temporary boosts stopped")).toBeInTheDocument();
  }, 30000);

  it("shows active temporary agent count on the board header", async () => {
    const api = createFakeHubApi({ state: { session: managerSession() } });
    await api.startTemporaryAgentBoost(PROJECT_ID, {
      mode: "duration",
      duration_minutes: 30,
      roles: [{ role_key: "programmer", agents: 1 }],
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const badge = await waitFor(() => {
      const node = document.querySelector('[data-temp-agent-boosts="1"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(badge).toHaveTextContent("Temporary agents: 1");
    expect(api.calls.some((call) => call.method === "listTemporaryAgentBoosts")).toBe(true);
  }, 30000);

  it("hides mutating settings controls for viewers", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { session: viewerSession() } });
    let dialog = await openSettingsTab(api, user, "Teams");
    await waitFor(() => expect(within(dialog).getByText("Development")).toBeInTheDocument());
    expect(within(dialog).getByText("Manager access is required to change these settings.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "New team" })).not.toBeInTheDocument();
    expect(dialog.querySelector('[data-team-action="edit"]')).toBeNull();
    expect(dialog.querySelector('[data-team-action="delete"]')).toBeNull();
    cleanup();

    dialog = await openSettingsTab(api, user, "Budgets & Boosts");
    await waitFor(() => expect(within(dialog).getByLabelText("Project spend limit (USD)")).toBeInTheDocument());
    expect(within(dialog).queryByRole("button", { name: "Save budgets" })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Grant boost" })).not.toBeInTheDocument();
    cleanup();

    dialog = await openSettingsTab(api, user, "Working hours");
    await waitFor(() =>
      expect(within(dialog).getByLabelText("Timezone (IANA)")).toBeInTheDocument(),
    );
    expect(within(dialog).queryByRole("button", { name: "Save schedule" })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Add window" })).not.toBeInTheDocument();
  }, 20000);
});

describe("P9 knowledge curation UI", () => {
  it("searches/filters, edits, pins, archives/restores/disables, supersedes, shows history and compares versions", async () => {
    const user = userEvent.setup({ delay: null });
    const previous = makeKnowledgeDoc({
      id: "doc-prev",
      stable_key: "receipt-policy",
      status: "superseded",
      title: "Receipt policy v1",
      body: "Old body",
      version: 1,
    });
    const active = makeKnowledgeDoc({
      id: "doc-active",
      stable_key: "receipt-policy",
      status: "active",
      title: "Receipt policy",
      body: "Run receipt tests before merging.",
      tags: ["Testing"],
      version: 2,
      supersedes_id: previous.id,
      revision: 4,
      created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    });
    const archived = makeKnowledgeDoc({
      id: "doc-archived",
      stable_key: "archived-note",
      status: "active",
      title: "Archived receipt note",
      body: "Archived body.",
      archived_at: "2026-12-10T10:00:00.000Z",
      review_after: "2026-12-20T00:00:00.000Z",
      pinned: true,
      revision: 2,
    });
    const proposed = makeKnowledgeDoc({
      id: "doc-proposed",
      stable_key: "proposed-note",
      status: "proposed",
      title: "Proposed receipt note",
      body: "Proposed body.",
      revision: 1,
      created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        knowledge: [active, previous, archived, proposed],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Knowledge/ }));
    const panel = await screen.findByRole("region", { name: "Knowledge" });
    await waitFor(() => expect(within(panel).getByText("Receipt policy")).toBeInTheDocument());

    // Search/filter uses the search endpoint with the full query.
    await user.type(within(panel).getByLabelText("Search knowledge"), "receipt");
    await user.selectOptions(within(panel).getByLabelText("Status"), "all");
    await user.selectOptions(within(panel).getByLabelText("Filter scope"), "project");
    await user.click(within(panel).getByLabelText("Include archived"));
    await user.type(within(panel).getByLabelText("Review due before"), "2026-12-31");
    await user.click(within(panel).getByRole("button", { name: "Apply filters" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "searchKnowledge")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "searchKnowledge")?.args[1]).toMatchObject({
      q: "receipt",
      status: ["active", "proposed", "rejected", "superseded"],
      scope: "project",
      include_archived: true,
      review_after: "2026-12-31T23:59:59.999Z",
    });
    await waitFor(() =>
      expect(panel.querySelector('[data-knowledge-doc="doc-archived"]')).not.toBeNull(),
    );
    expect(panel.querySelector('[data-knowledge-archived-badge="true"]')).not.toBeNull();
    // Archived active doc is still never mixed into Proposed.
    expect(
      panel.querySelector('[data-knowledge-section="proposed"] [data-knowledge-doc="doc-archived"]'),
    ).toBeNull();
    await user.click(within(panel).getByRole("button", { name: "Clear filters" }));
    await waitFor(() =>
      expect(api.calls.filter((call) => call.method === "listKnowledge").length).toBeGreaterThanOrEqual(2),
    );
    await waitFor(() =>
      expect(panel.querySelector('[data-knowledge-doc="doc-archived"]')).toBeNull(),
    );
    await waitFor(() =>
      expect(panel.querySelector('[data-knowledge-doc="doc-active"]')).not.toBeNull(),
    );

    // Edit active knowledge: validates, then persists fields/tags/review date.
    const activeCard = panel.querySelector('[data-knowledge-doc="doc-active"]') as HTMLElement;
    await user.click(panel.querySelector('[data-knowledge-edit="doc-active"]') as HTMLElement);
    let editDialog = await screen.findByRole("dialog", { name: "Edit knowledge" });
    expect(within(editDialog).getByLabelText("Title")).toHaveValue("Receipt policy");
    const editTitle = within(editDialog).getByLabelText("Title");
    await user.clear(editTitle);
    await user.type(editTitle, "Receipt policy updated");
    const editBody = within(editDialog).getByLabelText("Body");
    await user.clear(editBody);
    await user.type(editBody, "Run receipt tests before merging and deploying.");
    const tags = within(editDialog).getByLabelText("Tags (comma separated)");
    await user.clear(tags);
    await user.type(tags, "Testing, Release");
    await user.type(within(editDialog).getByLabelText("Review after (optional)"), "2026-12-20");
    await user.click(within(editDialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit knowledge" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "updateKnowledge")?.args).toEqual([
      "doc-active",
      expect.objectContaining({
        title: "Receipt policy updated",
        body: "Run receipt tests before merging and deploying.",
        tags: ["Testing", "Release"],
        scope: "project",
        role_key: null,
        review_after: "2026-12-20T00:00:00.000Z",
        expected_revision: 4,
      }),
    ]);
    expect(api.state.knowledge.find((doc) => doc.id === "doc-active")?.title).toBe(
      "Receipt policy updated",
    );
    await waitFor(() =>
      expect(within(panel).getByText("Knowledge updated")).toBeInTheDocument(),
    );

    // Editing a Proposed doc keeps it Proposed.
    const proposedCard = panel.querySelector('[data-knowledge-doc="doc-proposed"]') as HTMLElement;
    await user.click(panel.querySelector('[data-knowledge-edit="doc-proposed"]') as HTMLElement);
    editDialog = await screen.findByRole("dialog", { name: "Edit knowledge" });
    expect(within(editDialog).getByText(/Editing a proposal keeps it Proposed/)).toBeInTheDocument();
    const proposedTitle = within(editDialog).getByLabelText("Title");
    await user.clear(proposedTitle);
    await user.type(proposedTitle, "Proposed receipt note v2");
    await user.click(within(editDialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit knowledge" })).not.toBeInTheDocument(),
    );
    const proposedSection = panel.querySelector('[data-knowledge-section="proposed"]') as HTMLElement;
    const activeSection = panel.querySelector('[data-knowledge-section="active"]') as HTMLElement;
    await waitFor(() =>
      expect(within(proposedSection).getByText("Proposed receipt note v2")).toBeInTheDocument(),
    );
    expect(within(activeSection).queryByText("Proposed receipt note v2")).not.toBeInTheDocument();

    // Pin/unpin, disable/enable and archive/restore lifecycle actions.
    const activeCardNow = panel.querySelector('[data-knowledge-doc="doc-active"]') as HTMLElement;
    await user.click(panel.querySelector('[data-knowledge-pin="doc-active"]') as HTMLElement);
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "knowledgeLifecycleAction")?.args).toEqual([
        "doc-active",
        "pin",
        5,
      ]),
    );
    await waitFor(() =>
      expect(
        panel.querySelector('[data-knowledge-doc="doc-active"] [data-knowledge-pinned-badge="true"]'),
      ).not.toBeNull(),
    );
    const pinButton = panel.querySelector('[data-knowledge-pin="doc-active"]') as HTMLElement;
    await user.click(pinButton);
    await waitFor(() =>
      expect(api.state.knowledge.find((doc) => doc.id === "doc-active")?.pinned).toBe(false),
    );
    await user.click(panel.querySelector('[data-knowledge-toggle-disabled="doc-active"]') as HTMLElement);
    await waitFor(() =>
      expect(api.state.knowledge.find((doc) => doc.id === "doc-active")?.disabled_at).toBeTruthy(),
    );
    await waitFor(() =>
      expect(
        panel.querySelector('[data-knowledge-doc="doc-active"] [data-knowledge-disabled-badge="true"]'),
      ).not.toBeNull(),
    );
    await user.click(panel.querySelector('[data-knowledge-toggle-disabled="doc-active"]') as HTMLElement);
    await waitFor(() =>
      expect(api.state.knowledge.find((doc) => doc.id === "doc-active")?.disabled_at).toBeUndefined(),
    );
    await user.click(panel.querySelector('[data-knowledge-archive="doc-active"]') as HTMLElement);
    await waitFor(() =>
      expect(api.state.knowledge.find((doc) => doc.id === "doc-active")?.archived_at).toBeTruthy(),
    );
    await waitFor(() =>
      expect(
        panel.querySelector('[data-knowledge-doc="doc-active"] [data-knowledge-archived-badge="true"]'),
      ).not.toBeNull(),
    );
    await user.click(panel.querySelector('[data-knowledge-archive="doc-active"]') as HTMLElement);
    await waitFor(() =>
      expect(api.state.knowledge.find((doc) => doc.id === "doc-active")?.archived_at).toBeUndefined(),
    );

    // Supersede creates a Proposed revision and keeps the original active.
    await user.click(panel.querySelector('[data-knowledge-supersede="doc-active"]') as HTMLElement);
    const supersedeDialog = await screen.findByRole("dialog", { name: "Supersede this knowledge" });
    const supTitle = within(supersedeDialog).getByLabelText("Title");
    await user.clear(supTitle);
    await user.type(supTitle, "Receipt policy v3");
    const supBody = within(supersedeDialog).getByLabelText("Body");
    await user.clear(supBody);
    await user.type(supBody, "Updated policy body.");
    await user.type(within(supersedeDialog).getByLabelText("Change note (optional)"), "Tighten policy");
    await user.click(within(supersedeDialog).getByRole("button", { name: "Supersede" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Supersede this knowledge" })).not.toBeInTheDocument(),
    );
    const supersedeCall = api.calls.find((call) => call.method === "supersedeKnowledge");
    expect(supersedeCall?.args[0]).toBe("doc-active");
    expect(supersedeCall?.args[1]).toMatchObject({
      title: "Receipt policy v3",
      body: "Updated policy body.",
      note: "Tighten policy",
    });
    const createdRev = api.state.knowledge.find((doc) => doc.title === "Receipt policy v3")!;
    expect(createdRev.status).toBe("proposed");
    expect(await within(panel).findByText("Supersede draft created as Proposed.")).toBeInTheDocument();
    await waitFor(() =>
      expect(
        proposedSection.querySelector(`[data-knowledge-doc="${createdRev.id}"]`),
      ).not.toBeNull(),
    );
    expect(
      activeSection.querySelector(`[data-knowledge-doc="${createdRev.id}"]`),
    ).toBeNull();

    // History and compare dialogs.
    await user.click(panel.querySelector('[data-knowledge-history="doc-active"]') as HTMLElement);
    const historyDialog = await screen.findByRole("dialog", { name: "Version history" });
    await waitFor(() =>
      expect(historyDialog.querySelector("[data-knowledge-versions]")).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "getKnowledgeHistory")).toBe(true);
    expect(within(historyDialog).getByText("v2 · Active")).toBeInTheDocument();
    await user.click(within(historyDialog).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Version history" })).not.toBeInTheDocument(),
    );
    await user.click(panel.querySelector('[data-knowledge-compare="doc-active"]') as HTMLElement);
    const compareDialog = await screen.findByRole("dialog", { name: "Compare versions" });
    await waitFor(() =>
      expect(compareDialog.querySelector("[data-knowledge-compare-changes]")).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "compareKnowledge")).toBe(true);
    expect(compareDialog.querySelector('[data-knowledge-change="title"]')).not.toBeNull();
    expect(within(compareDialog).getAllByText("Receipt policy v1").length).toBeGreaterThan(0);
    expect(within(compareDialog).getAllByText("Receipt policy updated").length).toBeGreaterThan(0);
  }, 30000);

  it("keeps curation controls gated for non-managers/PATs", async () => {
    const user = userEvent.setup({ delay: null });
    const active = makeKnowledgeDoc({ id: "doc-active", status: "active", title: "Active guide" });
    const proposed = makeKnowledgeDoc({
      id: "doc-proposed",
      status: "proposed",
      title: "Proposed guide",
      created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    });
    const api = createFakeHubApi({
      state: {
        session: makeSession({
          principal: {
            kind: "pat",
            account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
            global_role: "member",
            scopes: ["knowledge:read", "knowledge:propose", "project:read"],
            project_ids: [PROJECT_ID],
            read_only: false,
          },
          available_projects: [
            {
              id: PROJECT_ID,
              name: "Checkout Revamp",
              slug: "checkout-revamp",
              status: "active",
              role: "manager",
            },
          ],
        }),
        knowledge: [active, proposed],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Knowledge/ }));
    const panel = await screen.findByRole("region", { name: "Knowledge" });
    await waitFor(() => expect(within(panel).getByText("Active guide")).toBeInTheDocument());
    expect(within(panel).getByText("Approval is human-only.")).toBeInTheDocument();
    expect(panel.querySelector("[data-knowledge-approve]")).toBeNull();
    expect(panel.querySelector('[data-knowledge-archive="doc-active"]')).toBeNull();
    expect(panel.querySelector('[data-knowledge-pin="doc-active"]')).toBeNull();
    expect(panel.querySelector('[data-knowledge-supersede="doc-active"]')).toBeNull();
    expect(panel.querySelector('[data-knowledge-edit="doc-active"]')).toBeNull();
    // PAT can edit its own proposal but cannot curate/approve.
    expect(panel.querySelector('[data-knowledge-edit="doc-proposed"]')).not.toBeNull();
    expect(panel.querySelector('[data-knowledge-history="doc-active"]')).not.toBeNull();
  }, 20000);
});

describe("P9 autonomy and audits tabs", () => {
  it("manages autonomy schedules, sessions, reports and proposals with the human-review banner", async () => {
    const user = userEvent.setup({ delay: null });
    const draft = makeAutonomySchedule({ state: "draft", cadence: "once" });
    const secondProposal = makeAutonomyProposal({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f19",
      title: "Reject me",
    });
    const requestFeature = makeAutonomyFeature({
      task_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f99",
      title: "Request changes feature",
    });
    const rejectFeature = makeAutonomyFeature({
      task_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f98",
      title: "Reject feature",
    });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        autonomySchedules: [draft],
        autonomySessions: [makeAutonomySession()],
        autonomyFeatures: [makeAutonomyFeature(), requestFeature, rejectFeature],
        autonomyReports: [makeAutonomyReport()],
        autonomyProposals: [makeAutonomyProposal(), secondProposal],
        autonomyDecisions: [makeAutonomyDecision()],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Autonomy/ }));
    const panel = await screen.findByRole("region", { name: "Autonomy" });
    expect(panel.querySelector('[data-autonomy-banner="human_approval"]')).not.toBeNull();
    expect(within(panel).getByText(/Autonomy requires human_approval review mode/)).toBeInTheDocument();
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "listAutonomySchedules")).toBe(true),
    );
    expect(api.calls.some((call) => call.method === "listAutonomySessions")).toBe(true);
    expect(api.calls.some((call) => call.method === "listAutonomyProposals")).toBe(true);
    expect(api.calls.some((call) => call.method === "listAutonomyDecisions")).toBe(true);
    expect(within(panel).getByText("Morning review")).toBeInTheDocument();

    // Create schedule validation then success.
    await user.click(within(panel).getByRole("button", { name: "New schedule" }));
    let scheduleDialog = await screen.findByRole("dialog", { name: "Create schedule" });
    await user.click(within(scheduleDialog).getByRole("button", { name: "Create schedule" }));
    expect(within(scheduleDialog).getByRole("alert")).toHaveTextContent(
      "Schedule name, timezone and start time are required.",
    );
    await user.type(within(scheduleDialog).getByLabelText("Schedule name"), "Nightly audit");
    const starts = within(scheduleDialog).getByLabelText("Starts at");
    await user.type(starts, "not-a-date");
    await user.click(within(scheduleDialog).getByRole("button", { name: "Create schedule" }));
    expect(within(scheduleDialog).getByRole("alert")).toHaveTextContent(
      "Starts at must be an ISO UTC timestamp.",
    );
    await user.clear(starts);
    await user.type(starts, "2026-12-17T02:00:00.000Z");
    const duration = within(scheduleDialog).getByLabelText("Duration (minutes)");
    await user.clear(duration);
    await user.type(duration, "1");
    await user.click(within(scheduleDialog).getByRole("button", { name: "Create schedule" }));
    expect(within(scheduleDialog).getByRole("alert")).toHaveTextContent(
      "Duration must be between 5 and 480 minutes.",
    );
    await user.clear(duration);
    await user.type(duration, "45");
    await user.selectOptions(within(scheduleDialog).getByLabelText("Cadence"), "daily");
    await user.type(within(scheduleDialog).getByLabelText("Local time (HH:mm)"), "bad");
    await user.click(within(scheduleDialog).getByRole("button", { name: "Create schedule" }));
    expect(within(scheduleDialog).getByRole("alert")).toHaveTextContent(
      "Daily and weekly cadences require local time HH:mm.",
    );
    const localTime = within(scheduleDialog).getByLabelText("Local time (HH:mm)");
    await user.clear(localTime);
    await user.type(localTime, "02:30");
    const budget = within(scheduleDialog).getByLabelText("Session budget cap (USD)");
    await user.clear(budget);
    await user.type(budget, "3");
    await user.click(within(scheduleDialog).getByLabelText("Enable immediately"));
    await user.click(within(scheduleDialog).getByRole("button", { name: "Create schedule" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create schedule" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "createAutonomySchedule")?.args[1]).toMatchObject({
      name: "Nightly audit",
      cadence: "daily",
      timezone: "UTC",
      starts_at: "2026-12-17T02:00:00.000Z",
      local_time: "02:30",
      duration_minutes: 45,
      budget_cap_micros: 3_000_000,
      max_proposals: 3,
      enabled: true,
    });
    expect(api.state.autonomySchedules.some((s) => s.name === "Nightly audit")).toBe(true);
    expect(await within(panel).findByText("Schedule created")).toBeInTheDocument();

    // Schedule edit + state actions on the draft schedule.
    const draftCard = panel.querySelector(`[data-autonomy-schedule="${SCHEDULE_ID}"]`) as HTMLElement;
    await user.click(draftCard.querySelector('[data-autonomy-action="edit"]') as HTMLElement);
    scheduleDialog = await screen.findByRole("dialog", { name: "Edit schedule" });
    const editName = within(scheduleDialog).getByLabelText("Schedule name");
    await user.clear(editName);
    await user.type(editName, "Morning review v2");
    await user.click(within(scheduleDialog).getByRole("button", { name: "Save schedule" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit schedule" })).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "updateAutonomySchedule")?.args[2]).toMatchObject({
      name: "Morning review v2",
      expected_revision: 1,
    });
    await user.click(draftCard.querySelector('[data-autonomy-action="enable"]') as HTMLElement);
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "autonomyScheduleAction")?.args).toEqual([
        PROJECT_ID,
        SCHEDULE_ID,
        "enable",
        2,
      ]),
    );
    await waitFor(() =>
      expect(draftCard.querySelector('[data-autonomy-action="pause"]')).not.toBeNull(),
    );
    await user.click(draftCard.querySelector('[data-autonomy-action="pause"]') as HTMLElement);
    await waitFor(() =>
      expect(api.state.autonomySchedules.find((s) => s.id === SCHEDULE_ID)?.state).toBe("paused"),
    );
    await waitFor(() =>
      expect(draftCard.querySelector('[data-autonomy-action="resume"]')).not.toBeNull(),
    );
    await user.click(draftCard.querySelector('[data-autonomy-action="resume"]') as HTMLElement);
    await waitFor(() =>
      expect(api.state.autonomySchedules.find((s) => s.id === SCHEDULE_ID)?.state).toBe("enabled"),
    );
    await user.click(draftCard.querySelector('[data-autonomy-action="cancel"]') as HTMLElement);
    await waitFor(() =>
      expect(api.state.autonomySchedules.find((s) => s.id === SCHEDULE_ID)?.state).toBe("cancelled"),
    );

    // Session filter, detail, report, reviewed and human stop.
    await user.selectOptions(within(panel).getByLabelText("Filter sessions"), "running");
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listAutonomySessions").at(-1)?.args[1],
      ).toMatchObject({ state: "running" }),
    );
    const sessionCard = panel.querySelector(`[data-autonomy-session="${SESSION_ID}"]`) as HTMLElement;
    await user.click(sessionCard.querySelector(`[data-autonomy-session-open="${SESSION_ID}"]`) as HTMLElement);
    const sessionDialog = await screen.findByRole("dialog", { name: "Session detail" });
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "getAutonomySession")).toBe(true),
    );
    await user.click(sessionDialog.querySelector("[data-autonomy-load-report]") as HTMLElement);
    await waitFor(() =>
      expect(sessionDialog.querySelector("[data-autonomy-report]")).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "getAutonomyReport")).toBe(true);
    expect(within(sessionDialog).getByText(/proposals_count/)).toBeInTheDocument();
    await user.type(within(sessionDialog).getByLabelText("Review note (optional)"), "Looks good");
    await user.click(sessionDialog.querySelector("[data-autonomy-report-reviewed-submit]") as HTMLElement);
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "markAutonomyReportReviewed")?.args).toEqual([
        PROJECT_ID,
        SESSION_ID,
        "Looks good",
        1,
      ]),
    );
    await waitFor(() =>
      expect(sessionDialog.querySelector('[data-autonomy-report-reviewed="true"]')).not.toBeNull(),
    );
    expect(api.state.autonomyReports[0]?.reviewed_at).toBeTruthy();

    // Report regeneration appends an immutable on-demand version and re-reads it.
    await user.click(sessionDialog.querySelector("[data-autonomy-regenerate-report]") as HTMLElement);
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "regenerateAutonomyReport")).toBe(true),
    );
    expect(await screen.findByText("Report regenerated")).toBeInTheDocument();
    expect(within(sessionDialog).getByText("v2")).toBeInTheDocument();

    // Per-feature review decisions: approve, request changes (note required) and reject.
    expect(sessionDialog.querySelector(`[data-autonomy-feature="${TASK_ID}"]`)).not.toBeNull();
    await user.click(
      sessionDialog.querySelector(`[data-autonomy-feature-approve="${TASK_ID}"]`) as HTMLElement,
    );
    let featureDialog = await screen.findByRole("dialog", { name: "Decide feature" });
    await user.click(featureDialog.querySelector("[data-autonomy-feature-decision-confirm]") as HTMLElement);
    await waitFor(() =>
      expect(
        api.calls.find((call) => call.method === "decideAutonomyFeature")?.args,
      ).toEqual([
        PROJECT_ID,
        SESSION_ID,
        TASK_ID,
        { decision: "approve", run_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70" },
      ]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Decide feature" })).not.toBeInTheDocument());
    expect(await screen.findByText("Feature approved")).toBeInTheDocument();

    const requestId = requestFeature.task_id;
    await user.click(
      sessionDialog.querySelector(`[data-autonomy-feature-request-changes="${requestId}"]`) as HTMLElement,
    );
    featureDialog = await screen.findByRole("dialog", { name: "Decide feature" });
    await user.click(featureDialog.querySelector("[data-autonomy-feature-decision-confirm]") as HTMLElement);
    expect(within(featureDialog).getByRole("alert")).toHaveTextContent(
      "Request changes and reject require a note.",
    );
    await user.type(within(featureDialog).getByLabelText("Decision note"), "Add a regression test");
    await user.click(featureDialog.querySelector("[data-autonomy-feature-decision-confirm]") as HTMLElement);
    await waitFor(() =>
      expect(
        api.calls.find(
          (call) =>
            call.method === "decideAutonomyFeature" &&
            (call.args[2] as string) === requestId,
        )?.args[3],
      ).toMatchObject({ decision: "request_changes", note: "Add a regression test" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Decide feature" })).not.toBeInTheDocument());
    expect(
      sessionDialog.querySelector(
        `[data-autonomy-feature="${requestId}"] [data-feature-decision="request_changes"]`,
      ),
    ).not.toBeNull();

    const rejectId = rejectFeature.task_id;
    await user.click(
      sessionDialog.querySelector(`[data-autonomy-feature-reject="${rejectId}"]`) as HTMLElement,
    );
    featureDialog = await screen.findByRole("dialog", { name: "Decide feature" });
    await user.type(within(featureDialog).getByLabelText("Decision note"), "Does not meet criteria");
    await user.click(featureDialog.querySelector("[data-autonomy-feature-decision-confirm]") as HTMLElement);
    await waitFor(() =>
      expect(
        api.calls.find(
          (call) =>
            call.method === "decideAutonomyFeature" &&
            (call.args[2] as string) === rejectId,
        )?.args[3],
      ).toMatchObject({ decision: "reject", note: "Does not meet criteria" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Decide feature" })).not.toBeInTheDocument());
    expect(
      sessionDialog.querySelector(
        `[data-autonomy-feature="${rejectId}"] [data-feature-decision="reject"]`,
      ),
    ).not.toBeNull();

    await user.click(sessionDialog.querySelector("[data-autonomy-stop-session]") as HTMLElement);
    const stopDetail = within(sessionDialog).getByLabelText("Stop detail (optional)");
    await user.type(stopDetail, "operator stop");
    await user.click(sessionDialog.querySelector("[data-autonomy-stop-confirm]") as HTMLElement);
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "stopAutonomySession")?.args).toEqual([
        PROJECT_ID,
        SESSION_ID,
        "operator stop",
      ]),
    );
    expect(api.state.autonomySessions.find((s) => s.id === SESSION_ID)?.state).toBe("stopped");
    expect(api.state.autonomySessions.find((s) => s.id === SESSION_ID)?.stop_detail).toBe(
      "operator stop",
    );
    await user.click(within(sessionDialog).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Session detail" })).not.toBeInTheDocument(),
    );
    expect(await within(panel).findByText("Session stopped")).toBeInTheDocument();

    // Proposal approve/reject.
    const proposalCard = panel.querySelector(`[data-autonomy-proposal="${PROPOSAL_ID}"]`) as HTMLElement;
    await user.click(proposalCard.querySelector(`[data-autonomy-proposal-approve="${PROPOSAL_ID}"]`) as HTMLElement);
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "approveAutonomyProposal")?.args).toEqual([
        PROJECT_ID,
        PROPOSAL_ID,
      ]),
    );
    expect(api.state.autonomyProposals.find((p) => p.id === PROPOSAL_ID)?.state).toBe("promoted");
    expect(await within(panel).findByText("Proposal approved and task created")).toBeInTheDocument();

    const rejectCard = panel.querySelector(
      `[data-autonomy-proposal="${secondProposal.id}"]`,
    ) as HTMLElement;
    await user.click(rejectCard.querySelector(`[data-autonomy-proposal-reject="${secondProposal.id}"]`) as HTMLElement);
    const rejectDialog = await screen.findByRole("dialog", { name: "Reject this proposal?" });
    await user.click(rejectDialog.querySelector("[data-autonomy-reject-confirm]") as HTMLElement);
    expect(within(rejectDialog).getByRole("alert")).toHaveTextContent(
      "Rejection feedback is required.",
    );
    await user.type(within(rejectDialog).getByLabelText("Rejection feedback"), "Duplicate work");
    await user.click(rejectDialog.querySelector("[data-autonomy-reject-confirm]") as HTMLElement);
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "rejectAutonomyProposal")?.args).toEqual([
        PROJECT_ID,
        secondProposal.id,
        "Duplicate work",
      ]),
    );
    expect(api.state.autonomyProposals.find((p) => p.id === secondProposal.id)?.state).toBe("rejected");
    expect(await within(panel).findByText("Proposal rejected")).toBeInTheDocument();
  }, 30000);

  it("shows the full-autonomy warning and localizes human_approval refusal", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        projects: [makeProject({ review_policy: "full_autonomy" })],
        autonomySchedules: [makeAutonomySchedule({ state: "draft" })],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Autonomy/ }));
    const panel = await screen.findByRole("region", { name: "Autonomy" });
    expect(panel.querySelector('[data-autonomy-banner="full_autonomy"]')).not.toBeNull();
    expect(
      within(panel).getByText(/This project uses full autonomy/),
    ).toBeInTheDocument();
    const scheduleCard = panel.querySelector(`[data-autonomy-schedule="${SCHEDULE_ID}"]`) as HTMLElement;
    await user.click(scheduleCard.querySelector('[data-autonomy-action="enable"]') as HTMLElement);
    const alert = await within(panel).findByRole("alert");
    expect(alert).toHaveTextContent(
      "Autonomy requires human_approval review mode; switch the project review policy first.",
    );
    expect(api.state.autonomySchedules.find((s) => s.id === SCHEDULE_ID)?.state).toBe("draft");
  }, 20000);

  it("lists audit reports, opens detail, creates audit tasks and remediation tasks", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        auditReports: [makeAuditReport()],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Audits/ }));
    const panel = await screen.findByRole("region", { name: "Audits" });
    await waitFor(() =>
      expect(within(panel).getByText("Audit found one configuration gap.")).toBeInTheDocument(),
    );
    expect(api.calls.some((call) => call.method === "listAuditReports")).toBe(true);

    // Severity filter sends query.
    await user.selectOptions(within(panel).getByLabelText("Severity"), "high");
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listAuditReports").at(-1)?.args[1],
      ).toMatchObject({ severity: ["high"] }),
    );

    // Create audit request via the dedicated creation-controls dialog.
    await user.click(within(panel).getByRole("button", { name: "New audit" }));
    const taskDialog = await screen.findByRole("dialog", { name: "Create audit request" });
    await user.selectOptions(within(taskDialog).getByTestId("hub-audit-request-scope"), "all");
    await user.selectOptions(within(taskDialog).getByTestId("hub-audit-request-mode"), "auto_create");
    await user.selectOptions(
      within(taskDialog).getByTestId("hub-audit-request-threshold"),
      "critical",
    );
    await user.type(
      within(taskDialog).getByTestId("hub-audit-request-focus"),
      "Audit repository secrets",
    );
    await user.click(within(taskDialog).getByRole("button", { name: "Start audit" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(api.calls.find((call) => call.method === "createAuditRequest")?.args[1]).toMatchObject({
      scope: "all",
      mode: "auto_create",
      auto_threshold: "critical",
      focus_note: "Audit repository secrets",
    });
    expect(api.state.auditRequests.length).toBeGreaterThan(0);
    expect(api.state.auditRequests[0]?.scope).toBe("all");
    expect(await within(panel).findByText("Audit request created")).toBeInTheDocument();

    // Open report detail, select a finding and create a remediation task.
    await user.click(panel.querySelector(`[data-audit-open="${AUDIT_REPORT_ID}"]`) as HTMLElement);
    await waitFor(() =>
      expect(panel.querySelector(`[data-audit-detail="${AUDIT_REPORT_ID}"]`)).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "getAuditReport")).toBe(true);
    expect(within(panel).getByText("Missing timeout")).toBeInTheDocument();
    expect(within(panel).getByText("src/http.rs:42")).toBeInTheDocument();
    expect(within(panel).getByText("artifacts/audit.log")).toBeInTheDocument();
    await user.click(panel.querySelector('[data-audit-remediate-selected="true"]') as HTMLElement);
    expect(await within(panel).findByRole("alert")).toHaveTextContent(
      "Select at least one finding.",
    );
    expect(api.calls.some((call) => call.method === "createRemediationTasks")).toBe(false);
    await user.click(within(panel).getByLabelText("Select finding missing-timeout"));
    const priority = within(panel).getByLabelText("Priority (optional)");
    await user.clear(priority);
    await user.type(priority, "5");
    await user.type(within(panel).getByLabelText("Role key (optional)"), "reviewer");
    await user.click(panel.querySelector('[data-audit-remediate-selected="true"]') as HTMLElement);
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "createRemediationTasks")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "createRemediationTasks")?.args).toEqual([
      AUDIT_REPORT_ID,
      {
        mode: "selected",
        finding_keys: ["missing-timeout"],
        priority: 5,
        role_key: "reviewer",
      },
    ]);
    expect(api.state.auditReports[0]?.remediation_links).toHaveLength(1);
    expect(await within(panel).findByText("Created 1 remediation tasks")).toBeInTheDocument();
    expect(panel.querySelector("[data-audit-remediation-links]")).not.toBeNull();

    // All-findings remediation also works.
    await user.click(panel.querySelector('[data-audit-remediate-all="true"]') as HTMLElement);
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "createRemediationTasks").at(-1)?.args[1],
      ).toMatchObject({ mode: "all", priority: 5, role_key: "reviewer" }),
    );
    await waitFor(() =>
      expect(api.state.auditReports[0]?.remediation_links.length).toBeGreaterThanOrEqual(2),
    );
  }, 30000);

  it("gates autonomy and audit mutations for viewers", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: viewerSession(),
        autonomySchedules: [makeAutonomySchedule({ state: "draft" })],
        autonomyProposals: [makeAutonomyProposal()],
        autonomySessions: [makeAutonomySession()],
        autonomyFeatures: [makeAutonomyFeature()],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Autonomy/ }));
    const autonomy = await screen.findByRole("region", { name: "Autonomy" });
    await waitFor(() => expect(within(autonomy).getByText("Morning review")).toBeInTheDocument());
    expect(within(autonomy).getByText("Manager access is required to change these settings.")).toBeInTheDocument();
    expect(within(autonomy).queryByRole("button", { name: "New schedule" })).not.toBeInTheDocument();
    expect(autonomy.querySelector('[data-autonomy-action="enable"]')).toBeNull();
    expect(autonomy.querySelector("[data-autonomy-proposal-approve]")).toBeNull();
    await user.click(autonomy.querySelector(`[data-autonomy-session-open="${SESSION_ID}"]`) as HTMLElement);
    const sessionDialog = await screen.findByRole("dialog", { name: "Session detail" });
    await waitFor(() => expect(sessionDialog.querySelector("[data-autonomy-session-detail]")).not.toBeNull());
    expect(sessionDialog.querySelector("[data-autonomy-stop-session]")).toBeNull();
    expect(sessionDialog.querySelector("[data-autonomy-feature-approve]")).toBeNull();
    await user.click(within(sessionDialog).getByRole("button", { name: "Close" }));
    await user.click(screen.getByRole("tab", { name: /Audits/ }));
    const audits = await screen.findByRole("region", { name: "Audits" });
    await waitFor(() => expect(within(audits).getByText(/Audit found/)).toBeInTheDocument());
    expect(within(audits).queryByRole("button", { name: "New audit task" })).not.toBeInTheDocument();
    await user.click(audits.querySelector(`[data-audit-open="${AUDIT_REPORT_ID}"]`) as HTMLElement);
    await waitFor(() => expect(audits.querySelector("[data-audit-detail]")).not.toBeNull());
    expect(audits.querySelector("[data-audit-remediation]")).toBeNull();
    expect(within(audits).queryByLabelText(/Select finding/)).not.toBeInTheDocument();
  }, 20000);
});

describe("P9 runs, metrics and artifact metadata", () => {
  it("lists/filters project runs, shows run detail with events and opens the task; tolerates 404", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { session: managerSession() } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Runs/ }));
    const panel = await screen.findByRole("region", { name: "Runs" });
    await waitFor(() =>
      expect(panel.querySelector('[data-run-id]')).not.toBeNull(),
    );
    expect(api.calls.some((call) => call.method === "listProjectRuns")).toBe(true);

    // Filter by status and task id.
    await user.selectOptions(within(panel).getByLabelText("Status"), "failed");
    await user.type(within(panel).getByLabelText("Task ID (optional)"), TASK_ID);
    await user.click(within(panel).getByRole("button", { name: "Apply filters" }));
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listProjectRuns").at(-1)?.args[1],
      ).toMatchObject({ status: ["failed"], task_id: TASK_ID }),
    );
    expect(await within(panel).findByText("No runs match the filters.")).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Clear filters" }));
    await waitFor(() => expect(panel.querySelector('[data-run-id]')).not.toBeNull());

    // Select run -> detail evidence/events.
    const runButton = within(panel).getByRole("button", { name: /Attempt 2/ });
    await user.click(runButton);
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "getRunDetail")).toBe(true),
    );
    expect(api.calls.some((call) => call.method === "listRunEvents")).toBe(true);
    await waitFor(() =>
      expect(within(panel).getByText("12 passing (0 failing)")).toBeInTheDocument(),
    );
    expect(within(panel).getByText("src/receipt.ts")).toBeInTheDocument();
    expect(within(panel).getByText("run.started")).toBeInTheDocument();
    expect(within(panel).getByText("receipt.pdf")).toBeInTheDocument();
    expect(within(panel).getByText("Implemented deterministic receipt export.")).toBeInTheDocument();
    expect(within(panel).getByText("Reviewer approved deterministic export.")).toBeInTheDocument();
    expect(within(panel).getByText(/Agent prompt excerpt with \[K1\]/)).toBeInTheDocument();
    expect(within(panel).getAllByText("Project guideline").length).toBeGreaterThan(0);
    const citations = panel.querySelector('[data-run-citations]')!;
    expect(citations.querySelectorAll('li')).toHaveLength(2);
    expect(citations.querySelector("ul")).toHaveTextContent("Agent prompt");
    expect(citations.querySelector("ul")).toHaveTextContent("Reviewer prompt");
    // Run detail renders the actual runtime-reported implementation and reviewer models.
    const agentModelLabel = within(panel).getByText("Agent model (actual)");
    expect(agentModelLabel).toBeInTheDocument();
    expect(within(panel).getByText("anthropic/claude-implementation")).toBeInTheDocument();
    expect(agentModelLabel.parentElement).toHaveTextContent(
      "Agent model (actual)anthropic/claude-implementation",
    );
    const reviewerModelLabel = within(panel).getByText("Reviewer model (actual)");
    expect(reviewerModelLabel).toBeInTheDocument();
    expect(within(panel).getByText("anthropic/claude-reviewer")).toBeInTheDocument();
    expect(reviewerModelLabel.parentElement).toHaveTextContent(
      "Reviewer model (actual)anthropic/claude-reviewer",
    );
    await user.click(panel.querySelector("[data-run-detail-open-task]") as HTMLElement);
    const detail = await screen.findByRole("region", { name: "Overview" });
    expect(within(detail).getByRole("heading", { name: "Add receipt PDF export" })).toBeInTheDocument();
    cleanup();

    // 404 tolerance.
    const oldApi = createFakeHubApi({ state: { session: managerSession() } });
    oldApi.listProjectRuns = async () => {
      throw new HubApiError(404, { code: "not_found", message: "Not found." });
    };
    render(<HubModule api={oldApi} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Runs/ }));
    const oldPanel = await screen.findByRole("region", { name: "Runs" });
    const unavailable = await waitFor(() => {
      const node = oldPanel.querySelector('[data-hub-state="unavailable"]') as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    });
    expect(unavailable).toHaveTextContent(
      "The project runs list is not available on this server version yet.",
    );
  }, 30000);

  it("upgrades metrics with period/bucket/role filters and role capacity/hiring projection", async () => {
    const user = userEvent.setup({ delay: null });
    const metrics = makeMetrics({
      role_metrics: [
        makeRoleMetrics(),
        makeRoleMetrics({
          role_key: "reviewer",
          capacity: {
            active_agents: 0,
            disabled_agents: 1,
            active_runs: 0,
            utilization_ratio: null,
            utilization_percent: null,
          },
          hiring_projection: {
            recommendation: "no_hire",
            rationale: "No queued work for this role.",
            suggested_extra_agents: 0,
            confidence: "low",
            evidence: {
              queue_depth: 0,
              ready_tasks: 0,
              active_agents: 0,
              active_runs: 0,
              runs_succeeded: 0,
              runs_failed: 0,
            },
          },
        }),
      ],
      role_filter: "programmer",
    });
    const api = createFakeHubApi({ state: { session: managerSession(), metrics } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Metrics/ }));
    const panel = await screen.findByRole("region", { name: "Metrics summary" });
    await waitFor(() =>
      expect(panel.querySelector('[data-role-metric="programmer"]')).not.toBeNull(),
    );
    // Default load keeps the legacy single-argument call.
    expect(api.calls.find((call) => call.method === "getMetrics")?.args).toEqual([PROJECT_ID]);
    const programmer = panel.querySelector('[data-role-metric="programmer"]') as HTMLElement;
    expect(within(programmer).getByText("Hire")).toBeInTheDocument();
    expect(within(programmer).getByText(/Queued work exceeds/)).toBeInTheDocument();
    expect(within(programmer).getByText("100%")).toBeInTheDocument();
    expect(within(programmer).getAllByText("Active agents").length).toBeGreaterThan(0);
    expect(within(programmer).getByText("Suggested extra agents")).toBeInTheDocument();
    expect(within(programmer).getByText("Confidence")).toBeInTheDocument();
    expect(within(programmer).getByText("Medium")).toBeInTheDocument();
    const reviewer = panel.querySelector('[data-role-metric="reviewer"]') as HTMLElement;
    expect(within(reviewer).getByText("No hire")).toBeInTheDocument();
    expect(within(reviewer).getAllByText("—").length).toBeGreaterThan(0);
    expect(panel.querySelector('[data-role-filter="programmer"]')).not.toBeNull();
    const design = panel.querySelector('[data-metrics-section="design"]') as HTMLElement;
    expect(design).not.toBeNull();
    expect(within(design).getByText("Studies")).toBeInTheDocument();
    expect(within(design).getByText("Variants")).toBeInTheDocument();
    expect(within(design).getByText("Design decisions")).toBeInTheDocument();
    expect(within(design).getByText("Render jobs")).toBeInTheDocument();
    expect(within(design).getAllByText("2").length).toBeGreaterThan(0);
    expect(within(design).getByText("4")).toBeInTheDocument();
    expect(within(design).getByText("1")).toBeInTheDocument();

    // Invalid timestamp is blocked client-side.
    const fromInput = within(panel).getByLabelText("From");
    await user.type(fromInput, "not-a-date");
    await user.click(within(panel).getByRole("button", { name: "Apply" }));
    expect(within(panel).getByRole("alert")).toHaveTextContent("Use UTC ISO timestamps");
    const metricsCallsBefore = api.calls.filter((call) => call.method === "getMetrics").length;
    expect(metricsCallsBefore).toBe(1);

    await user.clear(fromInput);
    await user.type(fromInput, "2026-12-14T12:00:00.000Z");
    await user.type(within(panel).getByLabelText("To"), "2026-12-15T12:00:00.000Z");
    await user.selectOptions(within(panel).getByLabelText("Bucket"), "day");
    await user.selectOptions(within(panel).getByLabelText("Role filter"), "programmer");
    await user.click(within(panel).getByRole("button", { name: "Apply" }));
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "getMetrics").at(-1)?.args,
      ).toEqual([
        PROJECT_ID,
        {
          from: "2026-12-14T12:00:00.000Z",
          to: "2026-12-15T12:00:00.000Z",
          bucket: "day",
          role_key: "programmer",
        },
      ]),
    );
    await user.click(within(panel).getByRole("button", { name: "Reset" }));
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "getMetrics").at(-1)?.args,
      ).toEqual([PROJECT_ID]),
    );
  }, 30000);

  it("loads artifact metadata and preview descriptor from task evidence", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { session: managerSession() } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const detail = await screen.findByRole("region", { name: "Overview" });
    await waitFor(() => expect(within(detail).getByText("receipt.pdf")).toBeInTheDocument());
    const artifact = api.state.runDetail.evidence.artifacts[0]!;
    await user.click(detail.querySelector(`[data-artifact-details="${artifact.id}"]`) as HTMLElement);
    await waitFor(() =>
      expect(
        api.calls.some((call) => call.method === "getArtifactMetadata"),
      ).toBe(true),
    );
    expect(
      api.calls.some((call) => call.method === "getArtifactPreviewDescriptor"),
    ).toBe(true);
    const metadata = await waitFor(() => {
      const node = detail.querySelector(`[data-artifact-metadata="${artifact.id}"]`) as HTMLElement;
      expect(node).not.toBeNull();
      return node;
    });
    expect(metadata).toHaveTextContent("report");
    expect(metadata).toHaveTextContent("Preview state: ready");
  }, 20000);
});
