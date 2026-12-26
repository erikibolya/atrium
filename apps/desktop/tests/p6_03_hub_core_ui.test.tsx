import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient } from "@tanstack/react-query";
import { createFetchTransport, createHubApi, HubModule } from "../src/modules/hub";
import type {
  AccountPreferencesView,
  PreferencesCache,
} from "../src/modules/hub/types";
import { HubApiError } from "../src/modules/hub/types";
import { queryKeys, RealtimeQueryBridge } from "../src/lib/events/reconcile";
import type { EventEnvelope } from "../src/lib/events/types";
import {
  createFakeHubApi,
  makeProject,
  makeSession,
  makeTask,
  makeAgent,
  PROJECT_ID,
  TASK_ID,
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

async function openProjectSettings(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "More actions" }));
  await user.click(await screen.findByRole("menuitem", { name: "Project settings" }));
  return screen.findByRole("dialog", { name: "Project settings" });
}

let eventSeq = 100;
function makeEnvelope(
  type: string,
  overrides: Partial<EventEnvelope> = {},
): EventEnvelope {
  eventSeq += 1;
  return {
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(eventSeq).padStart(4, "0")}`,
    seq: eventSeq,
    stream_id: `project:${PROJECT_ID}`,
    type,
    version: 1,
    project_id: PROJECT_ID,
    occurred_at: "2026-12-16T11:00:00.000Z",
    actor: { kind: "user", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99" },
    payload: {},
    ...overrides,
  };
}

describe("Hub navigation and partial loading", () => {
  it("refreshes the roster model when a run starts without reopening project settings", async () => {
    const queryClient = new QueryClient();
    const api = createFakeHubApi({state: {agents: [makeAgent({model:"Configured default"})]}});
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    expect(await screen.findByText("Configured default")).toBeVisible();
    api.state.agents[0]!.active_model = "New dispatch";
    new RealtimeQueryBridge(queryClient).apply(makeEnvelope("run.status_changed"));
    expect(await screen.findByText("New dispatch")).toBeVisible();
    expect(screen.queryByText("Configured default")).toBeNull();
  });
  it("keeps daily work first and lets keyboard users reach advanced sections and settings", async () => {
    const user = userEvent.setup();
    render(<HubModule api={createFakeHubApi()} preferencesCache={memoryCache()} connectionSlot={null} />);
    const nav = await screen.findByRole("tablist", { name: "Hub sections" });
    const tabs = within(nav).getAllByRole("tab");
    expect(tabs.slice(0, 3).map(tab => tab.textContent)).toEqual(["Board", "Runs", "Knowledge"]);
    expect(document.querySelector("[data-connection]")).toBeNull();
    const advanced = within(nav).getByRole("group", { name: "Advanced" });
    expect(within(advanced).getAllByRole("tab").map(tab => tab.getAttribute("aria-label"))).toEqual([
      "Autonomy", "Audits", "Environments", "Metrics", "Theme",
    ]);
    await user.click(within(nav).getByRole("tab", { name: "Knowledge" }));
    await user.keyboard("{ArrowRight}");
    expect(within(advanced).getByRole("tab", { name: "Autonomy" })).toHaveFocus();
    expect(await screen.findByRole("tabpanel", { name: "Autonomy" })).toBeVisible();
    await user.keyboard("{Home}");
    expect(await screen.findByText("Add receipt PDF export")).toBeVisible();
    const settings = await openProjectSettings(user);
    expect(within(settings).getByRole("tab", { name: "General" })).toHaveClass("text-sm");
    expect(settings.querySelector('[class*="text-[10px]"],[class*="text-[11px]"]')).toBeNull();
  });

  it("retries the archive independently without dropping the active board", async () => {
    const user = userEvent.setup();
    let activeCalls = 0;
    let archiveCalls = 0;
    let finishRetry!: () => void;
    const retry = new Promise<void>(resolve => { finishRetry = resolve; });
    const api = createFakeHubApi();
    const wire = createHubApi(createFetchTransport({
      baseUrl: "https://atrium.example.test",
      fetchImpl: async (input) => {
        if (String(input).includes("status=archived")) {
          if (++archiveCalls === 1) return Response.json({ error: { code: "unavailable" } }, { status: 503 });
          await retry;
          return Response.json({ items: [makeProject({ id: "archive", status: "archived" })], has_more: false });
        }
        activeCalls++;
        return Response.json({ items: [makeProject()], has_more: false });
      },
    }));
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<HubModule api={{ ...wire, ...api, listProjects: wire.listProjects }} queryClient={client} preferencesCache={memoryCache()} />);
    const card = await screen.findByText("Add receipt PDF export");
    const warning = await screen.findByRole("alert");
    expect(warning).toHaveTextContent("Could not load archived projects");
    await user.click(within(warning).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(within(warning).getByRole("button", { name: "Retry" })).toBeDisabled());
    expect(card).toBeVisible();
    finishRetry();
    await waitFor(() => expect(warning).not.toBeInTheDocument());
    expect(card).toBeVisible();
    expect(activeCalls).toBe(1);
    expect(archiveCalls).toBe(2);
    expect(client.getQueryData([...queryKeys.projects, "archived"])).toMatchObject([{ id: "archive" }]);
  });

  it("keeps active replacement projects accessible when the archive fails in settings", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: { projects: [makeProject(), makeProject({ id: "second", name: "Second project" })] },
    });
    const splitApi = {
      ...api,
      listArchivedProjects: async () => { throw new Error("unavailable"); },
      listProjects: async (scope?: "active") => {
        if (!scope) throw new Error("archive unavailable");
        return api.listProjects();
      },
    };
    render(<HubModule api={splitApi} preferencesCache={memoryCache()} />);
    const dialog = await openProjectSettings(user);
    await user.click(within(dialog).getByRole("button", { name: "Delete permanently" }));
    const confirm = within(await screen.findByTestId("permanent-delete-dialog"));
    expect(await confirm.findByRole("option", { name: "Second project" })).toBeInTheDocument();
    expect(confirm.getByRole("alert")).toHaveTextContent("Could not load archived projects");
  });
});

describe("Hub board/task realtime React Query integration", () => {
  it("refetches the board when the realtime bridge invalidates the project board query", async () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const api = createFakeHubApi();
    const bridge = new RealtimeQueryBridge(queryClient);
    render(
      <HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />,
    );
    await screen.findByText("Add receipt PDF export");

    const card = api.state.board.items.find((item) => item.id === TASK_ID)!;
    card.title = "Add receipt PDF export v2";
    bridge.apply(
      makeEnvelope("task.updated", {
        resource: { kind: "task", id: TASK_ID, revision: 9 },
        payload: { title: "Add receipt PDF export v2" },
      }),
    );

    await waitFor(() =>
      expect(screen.getByText("Add receipt PDF export v2")).toBeInTheDocument(),
    );
    expect(screen.queryByText("Add receipt PDF export")).not.toBeInTheDocument();
  }, 20000);

  it("updates task detail live from task cache patches and feedback invalidations", async () => {
    const user = userEvent.setup();
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const api = createFakeHubApi();
    const bridge = new RealtimeQueryBridge(queryClient);
    render(
      <HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />,
    );
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const detail = await screen.findByRole("region", { name: "Overview" });

    bridge.apply(
      makeEnvelope("task.updated", {
        resource: { kind: "task", id: TASK_ID, revision: 10 },
        payload: { title: "Live updated task title" },
      }),
    );
    await waitFor(() =>
      expect(within(detail).getByRole("heading", { name: "Live updated task title" })).toBeInTheDocument(),
    );

    bridge.apply(
      makeEnvelope("task.status_changed", {
        resource: { kind: "task", id: TASK_ID, revision: 11 },
        payload: { from_status: "backlog", to_status: "blocked", reason: "Needs human help" },
      }),
    );
    await waitFor(() =>
      expect(document.querySelector("[data-task-status]")).toHaveAttribute(
        "data-task-status",
        "blocked",
      ),
    );
    expect(within(detail).getByText(/Needs human help/)).toBeInTheDocument();

    api.state.task = { ...api.state.task, retry_guidance: "Live retry guidance" };
    bridge.apply(
      makeEnvelope("task.feedback_updated", {
        resource: { kind: "task", id: TASK_ID, revision: 12 },
        payload: {},
      }),
    );
    await waitFor(() =>
      expect(within(detail).getByText("Live retry guidance")).toBeInTheDocument(),
    );
  }, 20000);
});

describe("Hub task authoring and editing", () => {
  it("saves a specialist task to backlog without submitting intake or queuing work", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", {name:"New task"}));
    const dialog = within(await screen.findByRole("dialog",{name:"New task"}));
    await user.type(dialog.getByLabelText("Message"), "Pilot task\nCheck the worker.");
    await user.click(dialog.getByRole("button",{name:"Advanced"}));
    await user.selectOptions(dialog.getByLabelText("Role"), "programmer");
    await user.type(dialog.getByLabelText("Acceptance criteria (optional)"),"Tests pass");
    await user.click(dialog.getByRole("button",{name:"Save to backlog"}));
    expect(await screen.findByText("Pilot task")).toBeVisible();
    expect(api.state.board.items.find(t=>t.title==="Pilot task")).toMatchObject({
      status:"backlog", description:"Check the worker.",
    });
    expect(api.calls.find(c=>c.method==="createTask")?.args[1]).toMatchObject({
      role_key:"programmer", acceptance_criteria:"Tests pass",
    });
    expect(api.calls.some(c=>["queueTask","createIntake"].includes(c.method))).toBe(false);
  });
  it("creates a task from the board dialog with all authored fields and refreshes the board", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");

    await user.click(screen.getByRole("button", { name: "New task" }));
    const dialog = await screen.findByRole("dialog", { name: "New task" });
    expect(within(dialog).queryByLabelText("Title")).not.toBeInTheDocument();
    await user.type(
      within(dialog).getByLabelText("Message"),
      "Ship audit report\nWrite the audit summary.",
    );
    await user.click(within(dialog).getByRole("button", { name: "Advanced" }));
    await user.type(
      within(dialog).getByLabelText("Acceptance criteria (optional)"),
      "Report lists all findings.",
    );
    await user.selectOptions(within(dialog).getByLabelText("Kind"), "audit");
    const priority = within(dialog).getByLabelText("Priority");
    await user.clear(priority);
    await user.type(priority, "7");
    await user.selectOptions(within(dialog).getByLabelText("Role"), "programmer");
    await user.click(within(dialog).getByRole("button", { name: "Create task" }));

    await waitFor(() => expect(screen.queryByRole("dialog", { name: "New task" })).not.toBeInTheDocument());
    expect(await screen.findByText("Task created")).toBeInTheDocument();
    const createCall = api.calls.find((call) => call.method === "createIntake");
    expect(createCall?.args[0]).toBe(PROJECT_ID);
    expect(createCall?.args[1]).toMatchObject({
      message: "Ship audit report\nWrite the audit summary.",
      acceptance_criteria: "Report lists all findings.",
      kind: "audit",
      priority: 7,
      role_key: "programmer",
    });
    expect((createCall?.args[1] as Record<string, unknown>).title).toBeUndefined();
    await waitFor(() =>
      expect(screen.getByText("Ship audit report")).toBeInTheDocument(),
    );
    expect(api.calls.filter((call) => call.method === "getBoard").length).toBeGreaterThanOrEqual(2);
  }, 20000);

  it("defaults to Talk to Aria with attachments and no Title field", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");

    await user.click(screen.getByRole("button", { name: "New task" }));
    const dialog = await screen.findByRole("dialog", { name: "New task" });
    expect(within(dialog).queryByLabelText("Title")).not.toBeInTheDocument();
    await user.type(
      within(dialog).getByLabelText("Message"),
      "Export receipts for last month",
    );
    const file = new File(["receipt-image"], "receipt.png", { type: "image/png" });
    await user.upload(within(dialog).getByLabelText("Attach files"), file);
    await waitFor(() =>
      expect(within(dialog).getByTestId("hub-new-task-attachment")).toHaveTextContent(
        "receipt.png",
      ),
    );
    await user.click(within(dialog).getByRole("button", { name: "Send to Aria" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "New task" })).not.toBeInTheDocument(),
    );
    const createCall = api.calls.find((call) => call.method === "createIntake");
    expect(createCall?.args[0]).toBe(PROJECT_ID);
    const intake = createCall?.args[1] as Record<string, unknown>;
    expect(intake).toMatchObject({
      message: "Export receipts for last month",
      attachments: [{ filename: "receipt.png" }],
    });
    expect(intake.title).toBeUndefined();
    expect(intake.role_key).toBeUndefined();
    expect(intake.kind).toBeUndefined();
    expect(await screen.findByText("Export receipts for last month")).toBeInTheDocument();
    expect(api.state.artifacts[0]).toMatchObject({
      filename: "receipt.png",
      kind: "intake_attachment",
    });
  }, 20000);

  it("shows task attachments in task detail", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    api.state.artifacts = [
      {
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a01",
        project_id: PROJECT_ID,
        task_id: TASK_ID,
        filename: "receipt.png",
        mime: "image/png",
        size_bytes: 2048,
        sha256: "0".repeat(64),
        kind: "intake_attachment",
        created_at: "2026-12-15T11:00:00.000Z",
      },
    ];
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const detail = await screen.findByRole("region", { name: "Overview" });
    const section = await within(detail).findByRole("heading", { name: "Attachments" });
    expect(section.parentElement).toHaveTextContent("receipt.png");
    expect(api.calls.some((call) => call.method === "listProjectArtifacts")).toBe(true);
  }, 20000);

  it("edits task fields, retry guidance and deletes the task after confirmation", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        task: makeTask({ revision: 4 }),
        session: makeSession({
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
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const detail = await screen.findByRole("region", { name: "Overview" });

    await user.click(screen.getByRole("button", { name: "Edit task" }));
    let dialog = await screen.findByRole("dialog", { name: "Edit task" });
    const titleInput = within(dialog).getByLabelText("Title");
    await user.clear(titleInput);
    await user.type(titleInput, "Edited receipt task");
    const descriptionInput = within(dialog).getByLabelText("Description");
    await user.clear(descriptionInput);
    await user.type(descriptionInput, "Updated description");
    const acceptanceInput = within(dialog).getByLabelText("Acceptance criteria");
    await user.clear(acceptanceInput);
    await user.type(acceptanceInput, "Updated acceptance");
    const priorityInput = within(dialog).getByLabelText("Priority");
    await user.clear(priorityInput);
    await user.type(priorityInput, "9");
    const roleInput = within(dialog).getByLabelText("Role");
    await user.clear(roleInput);
    await user.type(roleInput, "reviewer");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));

    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Edit task" })).not.toBeInTheDocument());
    expect(await screen.findByText("Task updated")).toBeInTheDocument();
    const updateCall = api.calls.find((call) => call.method === "updateTask");
    expect(updateCall?.args[1]).toMatchObject({
      title: "Edited receipt task",
      description: "Updated description",
      acceptance_criteria: "Updated acceptance",
      priority: 9,
      role_key: "reviewer",
      expected_revision: 4,
    });
    expect(within(detail).getByRole("heading", { name: "Edited receipt task" })).toBeInTheDocument();
    expect(api.state.task.title).toBe("Edited receipt task");

    await user.click(screen.getByRole("button", { name: "Edit retry guidance" }));
    dialog = await screen.findByRole("dialog", { name: "Edit retry guidance" });
    const guidance = within(dialog).getByLabelText("Retry guidance");
    await user.clear(guidance);
    await user.type(guidance, "Check the new regression test.");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit retry guidance" })).not.toBeInTheDocument(),
    );
    expect(await screen.findByText("Retry guidance updated")).toBeInTheDocument();
    const retryCall = api.calls.find((call) => call.method === "updateRetryGuidance");
    expect(retryCall?.args[1]).toMatchObject({
      retry_guidance: "Check the new regression test.",
      expected_revision: 5,
    });
    expect(within(detail).getByText("Check the new regression test.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "More task actions" }));
    await user.click(await screen.findByRole("menuitem", { name: "Delete task" }));
    const confirm = await screen.findByText("Delete this task?");
    const confirmDialog = confirm.closest('[role="dialog"]') as HTMLElement;
    expect(
      within(confirmDialog).getByText("The task is removed from the board and task detail."),
    ).toBeInTheDocument();
    await user.click(within(confirmDialog).getByRole("button", { name: "Delete task" }));

    await waitFor(() => expect(api.calls.some((call) => call.method === "deleteTask")).toBe(true));
    expect(api.calls.find((call) => call.method === "deleteTask")?.args[0]).toBe(TASK_ID);
    expect(await screen.findByText("Task deleted")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("No tasks in this tab.")).toBeInTheDocument());
  }, 20000);
});

describe("Hub project creation, settings and lifecycle", () => {
  it("creates a project with repository, branch, verify command and review policy", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(await screen.findByRole("button", { name: "More actions" }));
    await user.click(await screen.findByRole("menuitem", { name: "New project" }));
    const dialog = await screen.findByRole("dialog", { name: "Create project" });
    await user.type(within(dialog).getByLabelText("Project name"), "Payments v2");
    await user.type(within(dialog).getByLabelText("Repository URL (optional)"), "https://github.com/acme/payments");
    const branch = within(dialog).getByLabelText("Default branch");
    await user.clear(branch);
    await user.type(branch, "main");
    await user.type(within(dialog).getByLabelText("Verify command (optional)"), "npm test");
    await user.selectOptions(within(dialog).getByLabelText("Review policy"), "full_autonomy");
    await user.click(within(dialog).getByRole("button", { name: "Create project" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create project" })).not.toBeInTheDocument(),
    );
    expect(await screen.findByText("Project created")).toBeInTheDocument();
    const createCall = api.calls.find((call) => call.method === "createProject");
    expect(createCall?.args[0]).toMatchObject({
      name: "Payments v2",
      repository_url: "https://github.com/acme/payments",
      default_branch: "main",
      verify_command: "npm test",
      review_policy: "full_autonomy",
    });
    expect(await screen.findByRole("heading", { name: "Payments v2" })).toBeInTheDocument();
  }, 20000);

  it("edits project settings, archives, restores and deletes with shared cache updates", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        projects: [
          makeProject({
            repository_url: "https://github.com/acme/checkout",
            verify_command: "npm run verify",
            revision: 3,
          }),
        ],
        session: makeSession({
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
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    let dialog = await openProjectSettings(user);
    expect(within(dialog).getByLabelText("Project name")).toHaveValue("Checkout Revamp");
    expect(within(dialog).getByLabelText("Repository URL (optional)")).toHaveValue(
      "https://github.com/acme/checkout",
    );
    expect(within(dialog).getByLabelText("Verify command (optional)")).toHaveValue("npm run verify");

    const nameInput = within(dialog).getByLabelText("Project name");
    await user.clear(nameInput);
    await user.type(nameInput, "Checkout Revamp 2");
    const repoInput = within(dialog).getByLabelText("Repository URL (optional)");
    await user.clear(repoInput);
    await user.type(repoInput, "https://github.com/acme/checkout-v2");
    const branchInput = within(dialog).getByLabelText("Default branch");
    await user.clear(branchInput);
    await user.type(branchInput, "main");
    const verifyInput = within(dialog).getByLabelText("Verify command (optional)");
    await user.clear(verifyInput);
    await user.type(verifyInput, "npm run verify:ci");
    await user.selectOptions(within(dialog).getByLabelText("Review policy"), "full_autonomy");
    await user.click(within(dialog).getByRole("button", { name: "Save project" }));

    await waitFor(() =>
      expect(within(dialog).getByText("Project settings saved")).toBeInTheDocument(),
    );
    const updateCall = api.calls.find((call) => call.method === "updateProject");
    expect(updateCall?.args[0]).toBe(PROJECT_ID);
    expect(updateCall?.args[1]).toMatchObject({
      name: "Checkout Revamp 2",
      repository_url: "https://github.com/acme/checkout-v2",
      default_branch: "main",
      verify_command: "npm run verify:ci",
      review_policy: "full_autonomy",
      expected_revision: 3,
    });
    await waitFor(() => expect(api.state.projects[0]!.name).toBe("Checkout Revamp 2"));
    expect(
      await screen.findByRole("heading", { name: "Checkout Revamp 2", hidden: true }),
    ).toBeInTheDocument();

    // Archive from settings dialog with confirmation.
    await user.click(within(dialog).getByRole("button", { name: "Archive project" }));
    const archiveTitle = await screen.findByText("Archive this project?");
    const archiveConfirm = archiveTitle.closest('[role="dialog"]') as HTMLElement;
    await user.click(within(archiveConfirm).getByRole("button", { name: "Archive project" }));
    await waitFor(() =>
      expect(within(dialog).getByText("Project archived")).toBeInTheDocument(),
    );
    expect(api.state.projects[0]!.status).toBe("archived");
    expect(within(dialog).getByRole("button", { name: "Restore project" })).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Restore project" }));
    await waitFor(() =>
      expect(within(dialog).getByText("Project restored")).toBeInTheDocument(),
    );
    expect(api.state.projects[0]!.status).toBe("active");
    expect(api.calls.some((call) => call.method === "restoreProject")).toBe(true);

    await user.click(within(dialog).getByRole("button", { name: "Delete project" }));
    const deleteTitle = await screen.findByText("Delete this project?");
    const deleteConfirm = deleteTitle.closest('[role="dialog"]') as HTMLElement;
    await user.click(within(deleteConfirm).getByRole("button", { name: "Delete project" }));
    await waitFor(() => expect(api.calls.some((call) => call.method === "deleteProject")).toBe(true));
    expect(api.state.projects).toHaveLength(0);
    expect(await screen.findByText("Project deleted")).toBeInTheDocument();
  }, 20000);

  it("persists the project agent output language setting while preserving other settings", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        projects: [
          makeProject({
            settings: { agent_timeout_ms: 600000, output_language: "cs" },
          }),
        ],
        session: makeSession({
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
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const dialog = await openProjectSettings(user);
    const languageSelect = within(dialog).getByLabelText("Agent output language");
    expect(languageSelect).toHaveValue("cs");
    expect(within(languageSelect).getByRole("option", { name: "Czech (CS)" })).toBeInTheDocument();
    expect(
      within(languageSelect).getByRole("option", { name: "English (EN)" }),
    ).toBeInTheDocument();
    await user.selectOptions(languageSelect, "en");
    await user.click(within(dialog).getByRole("button", { name: "Save project" }));

    await waitFor(() =>
      expect(within(dialog).getByText("Project settings saved")).toBeInTheDocument(),
    );
    const updateCall = api.calls.find((call) => call.method === "updateProject");
    expect(updateCall?.args[1]).toMatchObject({
      settings: { agent_timeout_ms: 600000, output_language: "en" },
    });
    expect(api.state.projects[0]!.settings).toMatchObject({
      agent_timeout_ms: 600000,
      output_language: "en",
    });
  }, 20000);

  it("tolerates unavailable restore/delete endpoints gracefully", async () => {
    const user = userEvent.setup();
    const archived = makeProject({
      status: "archived",
      archived_at: "2026-12-01T10:00:00.000Z",
      revision: 5,
    });
    const api = createFakeHubApi({
      state: {
        projects: [archived],
        session: makeSession({
          available_projects: [
            {
              id: PROJECT_ID,
              name: archived.name,
              slug: archived.slug,
              status: "archived",
              role: "manager",
            },
          ],
        }),
      },
    });
    api.restoreProject = async () => {
      throw new HubApiError(404, { code: "not_found", message: "Not found." });
    };
    api.deleteProject = async () => {
      throw new HubApiError(405, { code: "method_not_allowed", message: "Method not allowed." });
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const dialog = await openProjectSettings(user);
    await user.click(within(dialog).getByRole("button", { name: "Restore project" }));
    await waitFor(() =>
      expect(
        within(dialog).getByText("This action is not available on this server version."),
      ).toBeInTheDocument(),
    );
    expect(api.state.projects[0]!.status).toBe("archived");

    await user.click(within(dialog).getByRole("button", { name: "Delete project" }));
    const deleteTitle = await screen.findByText("Delete this project?");
    const deleteConfirm = deleteTitle.closest('[role="dialog"]') as HTMLElement;
    await user.click(within(deleteConfirm).getByRole("button", { name: "Delete project" }));
    await waitFor(() =>
      expect(
        within(dialog).getByText("This action is not available on this server version."),
      ).toBeInTheDocument(),
    );
    expect(api.state.projects).toHaveLength(1);
    expect(screen.getByRole("dialog", { name: "Project settings" })).toBeInTheDocument();
  }, 20000);
});
