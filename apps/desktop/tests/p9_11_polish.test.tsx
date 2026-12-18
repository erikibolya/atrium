import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import type { AccountPreferencesView, PreferencesCache } from "../src/modules/hub/types";
import {
  PROJECT_ID,
  ROLE_ID,
  TASK_ID,
  createFakeHubApi,
  makeAgent,
  makeRole,
  makeSession,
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

const designerRole = makeRole({
  id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f31",
  key: "designer",
  name: "Designer",
  agent_name: "designer-agent",
});
const orchestratorRole = makeRole({
  id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f32",
  key: "orchestrator",
  name: "Orchestrator",
  agent_name: "orchestrator-agent",
});
const orchestratorAgent = makeAgent({
  id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f41",
  name: "Aria",
  role_key: "orchestrator",
  role_id: orchestratorRole.id,
  desk_index: 1,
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

describe("P9-11 role selector and orchestrator singleton polish", () => {
  it("includes Designer in role selectors and protects the Orchestrator singleton", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        roles: [makeRole({ id: ROLE_ID }), designerRole, orchestratorRole],
        agents: [makeAgent(), orchestratorAgent],
      },
    });
    const dialog = await openSettingsTab(api, user, "Roles & Agents");
    const orchestratorCard = dialog.querySelector(
      '[data-agent-orchestrator-singleton="true"]',
    ) as HTMLElement | null;
    await waitFor(() => expect(orchestratorCard).not.toBeNull());
    expect(within(orchestratorCard!).getByText("Aria")).toBeInTheDocument();
    expect(within(orchestratorCard!).getByText("System-managed")).toBeInTheDocument();
    const disableButton = orchestratorCard!.querySelector(
      '[data-agent-action="disable"]',
    ) as HTMLButtonElement;
    const deleteButton = orchestratorCard!.querySelector(
      '[data-agent-action="delete"]',
    ) as HTMLButtonElement;
    expect(disableButton).toBeDisabled();
    expect(deleteButton).toBeDisabled();
    expect(disableButton.getAttribute("title")).toContain("system-managed singleton");

    // New agents cannot select the Orchestrator role, but Designer is available.
    await user.click(within(dialog).getByRole("button", { name: "New agent" }));
    const agentDialog = await screen.findByRole("dialog", { name: "Create agent" });
    const roleSelect = within(agentDialog).getByLabelText("Role") as HTMLSelectElement;
    const optionValues = Array.from(roleSelect.options).map((option) => option.value);
    expect(optionValues).toContain("designer");
    expect(optionValues).toContain("programmer");
    expect(optionValues).not.toContain("orchestrator");
    await user.click(within(agentDialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create agent" })).not.toBeInTheDocument(),
    );

    // Editing the singleton keeps role and status locked.
    await user.click(orchestratorCard!.querySelector('[data-agent-action="edit"]') as HTMLElement);
    const editDialog = await screen.findByRole("dialog", { name: "Edit agent" });
    expect(within(editDialog).getByLabelText("Role")).toBeDisabled();
    expect(within(editDialog).getByLabelText("Status")).toBeDisabled();
    await user.click(within(editDialog).getByRole("button", { name: "Cancel" }));
    expect(api.calls.some((call) => call.method === "deleteAgent")).toBe(false);
    expect(
      api.calls.some(
        (call) =>
          call.method === "updateAgent" &&
          call.args[1] === orchestratorAgent.id,
      ),
    ).toBe(false);

  }, 30000);

  it("exposes Designer in metrics and knowledge role filters and badges the roster singleton", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        roles: [makeRole({ id: ROLE_ID }), designerRole, orchestratorRole],
        agents: [makeAgent(), orchestratorAgent],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const rosterBadge = await waitFor(() => {
      const element = document.querySelector("[data-roster-orchestrator-singleton]");
      expect(element).not.toBeNull();
      return element as HTMLElement;
    });
    expect(rosterBadge).toHaveTextContent("System-managed");

    await user.click(screen.getByRole("tab", { name: /Metrics/ }));
    const panel = await screen.findByRole("region", { name: "Metrics summary" });
    const roleFilter = within(panel).getByLabelText("Role filter") as HTMLSelectElement;
    expect(Array.from(roleFilter.options).map((option) => option.value)).toContain("designer");

    await user.click(screen.getByRole("tab", { name: /Knowledge/ }));
    const knowledge = await screen.findByRole("region", { name: /Knowledge/ });
    const scopeSelect = await within(knowledge).findByLabelText("Scope");
    await user.selectOptions(scopeSelect, "role");
    const knowledgeRole = within(knowledge).getByLabelText("Role key") as HTMLSelectElement;
    expect(Array.from(knowledgeRole.options).map((option) => option.value)).toContain("designer");
  }, 30000);
});
