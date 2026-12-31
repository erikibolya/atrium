import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ProjectSettingsDialog } from "../src/modules/hub/ProjectSettingsDialog";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { BudgetBoostsTab } from "../src/modules/hub/settings/BudgetBoostsTab";
import {
  createFakeHubApi, makeProject, makeSession, OTHER_ACCOUNT_ID, PROJECT_ID, TASK_ID, TEAM_ID,
} from "./p6_03_fakes";

const start = () => screen.getByRole("button", { name: "Start boost" });
const preview = () => screen.getByRole("button", { name: "Preview boost" });
const summary = () => document.querySelector("[data-agent-boost-preview]");
function edit(field: string, value: string) {
  fireEvent.change(document.getElementById(`hub-agent-boost-${field}`)!, { target: { value } });
}
async function approve() {
  await waitFor(() => expect(preview()).toBeEnabled());
  fireEvent.click(preview());
  await waitFor(() => expect(start()).toBeEnabled());
  expect(summary()).toHaveAttribute("data-can-start", "true");
}
function setup() {
  const api = createFakeHubApi();
  const tab = (projectId = PROJECT_ID, canManage = true, client = api) => (
    <HubI18nProvider locale="en">
      <BudgetBoostsTab api={client} projectId={projectId} canManage={canManage} />
    </HubI18nProvider>
  );
  const view = render(tab());
  return {
    api, tab, ...view,
    starts: () => api.calls.filter(call => call.method === "startTemporaryAgentBoost"),
  };
}

describe("Temporary boost preview", () => {
  it.each([
    ["duration", "role", "reviewer"],
    ["duration", "count", "3"],
    ["duration", "minutes", "45"],
    ["duration", "mode", "auto"],
    ["duration", "team", TEAM_ID],
    ["auto", "ceiling", "5"],
    ["taskset", "tasks", `${TASK_ID}, ${OTHER_ACCOUNT_ID}`],
  ])("invalidates %s after changing %s even if restored", async (mode, field, value) => {
    const { api, starts } = setup();
    edit("mode", mode);
    if (mode === "taskset") edit("tasks", TASK_ID);
    await approve();
    const original = (document.getElementById(`hub-agent-boost-${field}`) as HTMLInputElement).value;
    edit(field, value);
    fireEvent.click(start());
    expect(starts()).toEqual([]);
    expect(summary()).toBeNull();
    edit(field, original);
    expect(start()).toBeDisabled();
    expect(api.state.temporaryAgentBoosts).toEqual([]);
  });

  it.each(["project", "permissions", "api"])("discards approval on %s change", async change => {
    const { rerender, tab } = setup();
    await approve();
    rerender(tab(change === "project" ? "other" : PROJECT_ID, change !== "permissions",
      change === "api" ? createFakeHubApi() : undefined));
    rerender(tab());
    expect(start()).toBeDisabled();
    expect(summary()).toBeNull();
  });

  it("isolates two managers in the same project", async () => {
    const api = createFakeHubApi();
    const project = makeProject();
    const client = new QueryClient();
    const session = makeSession();
    session.available_projects[0]!.role = "manager";
    const dialog = (id: string) => (
      <QueryClientProvider client={client}>
        <HubI18nProvider locale="en">
          <ProjectSettingsDialog open project={project} api={api} onOpenChange={vi.fn()}
            initialTab="budgets" session={{ ...session, account: { ...session.account, id },
              principal: { ...session.principal, account_id: id } }} />
        </HubI18nProvider>
      </QueryClientProvider>
    );
    const view = render(dialog(session.account.id));
    await approve();
    view.rerender(dialog(OTHER_ACCOUNT_ID));
    expect(start()).toBeDisabled();
    expect(summary()).toBeNull();
  });

  it.each([false, true])("ignores late A after restoring A (newer preview: %s)", async newer => {
    const { api } = setup();
    const result = await api.previewTemporaryAgentBoost(PROJECT_ID, {
      mode: "duration", roles: [{ role_key: "programmer", agents: 1 }], duration_minutes: 30,
    });
    let finish!: () => void;
    vi.spyOn(api, "previewTemporaryAgentBoost").mockImplementationOnce(() =>
      new Promise(resolve => { finish = () => resolve(result); }));
    await waitFor(() => expect(preview()).toBeEnabled());
    fireEvent.click(preview());
    edit("role", "reviewer");
    edit("role", "programmer");
    if (!newer) {
      await act(async () => finish());
      expect(summary()).toBeNull();
      expect(start()).toBeDisabled();
      await approve();
      return;
    }
    expect(start()).toBeDisabled();
    expect(preview()).toBeEnabled();
    edit("mode", "auto");
    edit("ceiling", "4");
    edit("minutes", "45");
    await approve();
    await act(async () => finish());
    expect(summary()).toHaveTextContent("4 of 4 granted");
    fireEvent.click(start());
    await waitFor(() => expect(api.state.temporaryAgentBoosts[0]?.ceiling).toBe(4));
    expect(api.calls.find(call => call.method === "startTemporaryAgentBoost")?.args).toEqual([
      PROJECT_ID, { mode: "auto", duration_minutes: 45, ceiling: 4, team_id: TEAM_ID },
    ]);
  });

  it("pins resolved team and claimable tasks, consumes approval on the first click", async () => {
    const { api, starts } = setup();
    const original = api.previewTemporaryAgentBoost;
    vi.spyOn(api, "previewTemporaryAgentBoost").mockImplementationOnce(async (project, input) => ({
      ...await original(project, input), team_id: TEAM_ID, task_ids: [TASK_ID],
    }));
    edit("mode", "taskset");
    await approve();
    expect(summary()).toHaveTextContent(TASK_ID);
    expect(summary()).toHaveTextContent("Development");
    const button = start();
    act(() => { button.click(); button.click(); });
    expect(button).toBeDisabled();
    expect(starts().map(call => call.args)).toEqual([[PROJECT_ID, {
      mode: "taskset", roles: [{ role_key: "programmer", agents: 1 }],
      team_id: TEAM_ID, task_ids: [TASK_ID],
    }]]);
    await waitFor(() => expect(api.state.temporaryAgentBoosts[0]?.task_ids).toEqual([TASK_ID]));
    expect(start()).toBeDisabled();
  });

  it.each(["team", "tasks"])("blocks a response with different %s", async mismatch => {
    const { api, starts } = setup();
    const original = api.previewTemporaryAgentBoost;
    vi.spyOn(api, "previewTemporaryAgentBoost").mockImplementationOnce(async (project, input) => ({
      ...await original(project, input),
      team_id: mismatch === "team" ? "another-team" : TEAM_ID,
      task_ids: mismatch === "tasks" ? ["another-task"] : [TASK_ID],
    }));
    await waitFor(() => expect(preview()).toBeEnabled());
    edit("team", TEAM_ID);
    edit("mode", "taskset");
    edit("tasks", TASK_ID);
    fireEvent.click(preview());
    expect(await screen.findByRole("alert")).toHaveTextContent("Check the selection");
    expect(start()).toBeDisabled();
    expect(starts()).toEqual([]);
  });

  it("rejects a claimable snapshot with no recipients", async () => {
    setup();
    edit("mode", "taskset");
    await waitFor(() => expect(preview()).toBeEnabled());
    fireEvent.click(preview());
    await waitFor(() => expect(preview()).toBeEnabled());
    expect(start()).toBeDisabled();
    expect(screen.getByRole("alert")).toBeVisible();
  });

  it.each(["preview", "start"])("requires new approval after failed %s", async action => {
    const { api } = setup();
    await approve();
    const method = action === "preview" ? "previewTemporaryAgentBoost" : "startTemporaryAgentBoost";
    vi.spyOn(api, method).mockRejectedValueOnce(new Error("offline"));
    fireEvent.click(action === "preview" ? preview() : start());
    await screen.findByRole("alert");
    expect(start()).toBeDisabled();
    expect(summary()).toBeNull();
    expect(api.state.temporaryAgentBoosts).toEqual([]);
  });
});
