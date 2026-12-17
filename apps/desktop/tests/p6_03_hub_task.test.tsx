import { describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import {
  HubApiError,
  type AccountPreferencesView,
  type PreferencesCache,
} from "../src/modules/hub/types";
import {
  createFakeHubApi,
  makeFeedback,
  makeProject,
  makeRunDetail,
  makeSession,
  makeTask,
  PROJECT_ID,
  SECOND_TASK_ID,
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

async function openTask(
  api: ReturnType<typeof createFakeHubApi>,
  user: ReturnType<typeof userEvent.setup>,
) {
  render(<HubModule api={api} preferencesCache={memoryCache()} />);
  await screen.findByText("Add receipt PDF export");
  await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
  const detail = await screen.findByRole("region", { name: "Overview" });
  return detail;
}

describe("Hub task detail, evidence and human review", () => {
  it("renders task fields, feedback history, run evidence and records a human approval", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    const detail = await openTask(api, user);

    expect(detail).toHaveAttribute("data-hub-view", "task");
    expect(detail).toHaveClass("bg-canvas");
    expect(within(detail).getByRole("heading", { name: "Add receipt PDF export" })).toBeInTheDocument();
    // Untrusted description text is rendered as text, never as markup/script.
    const description = within(detail).getByText(/Export a receipt as PDF/);
    expect(description.textContent).toContain("<script>alert(1)</script>");
    expect(detail.querySelector("script")).toBeNull();
    expect(within(detail).getByText("Receipt PDF contains totals and tax lines.")).toBeInTheDocument();
    expect(
      within(detail).getAllByText("Check the pagination test before retrying.").length,
    ).toBeGreaterThan(0);

    // Feedback history with signature, findings and source/verdict badges.
    const feedbackList = detail.querySelector("[data-feedback-list]") as HTMLElement;
    expect(within(feedbackList).getByText("Add a test for the footer overlap.")).toBeInTheDocument();
    expect(within(feedbackList).getByText("Reviewer agent")).toBeInTheDocument();
    expect(within(feedbackList).getByText("Changes requested")).toBeInTheDocument();
    expect(within(feedbackList).getByText(/Missing pagination check/)).toBeInTheDocument();
    expect(within(feedbackList).getByText("Signature sig-abc")).toBeInTheDocument();

    // Run evidence loads automatically for the selected run.
    await waitFor(() =>
      expect(screen.getByText("12 passing (0 failing)")).toBeInTheDocument(),
    );
    const evidence = screen.getByText("12 passing (0 failing)");
    expect(evidence.tagName).toBe("PRE");
    expect(screen.getByText("2 files changed, 48 insertions(+), 3 deletions(-)")).toBeInTheDocument();
    expect(screen.getByText("src/receipt.ts")).toBeInTheDocument();
    expect(screen.getByText("Verify passed")).toHaveClass("bg-success-bg", "text-success");
    expect(screen.getByText("Exit code 0")).toBeInTheDocument();
    // Agent stats and artifacts.
    expect(screen.getByText("1,200")).toBeInTheDocument();
    expect(screen.getByText("450")).toBeInTheDocument();
    expect(screen.getByText("0.125")).toBeInTheDocument();
    expect(screen.getByText("receipt.pdf")).toBeInTheDocument();
    expect(screen.getByText(/sha256:aaaaaaaa/)).toBeInTheDocument();
    expect(screen.getByText("run.started")).toBeInTheDocument();
    expect(screen.getByText("run.log")).toBeInTheDocument();
    expect(screen.getByText("2 events")).toBeInTheDocument();
    // Review compare summary: agent evidence vs awaiting human gate.
    expect(screen.getAllByText("Awaiting human decision").length).toBeGreaterThan(0);
    expect(screen.getByText(/Agent verdict \(evidence only\)/)).toBeInTheDocument();
    expect(screen.getByText(/Agent review looks good; human decision required\./)).toBeInTheDocument();

    // Human approve with confirmation + typed consequences.
    await user.click(screen.getByRole("button", { name: "Approve" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Approve this run?")).toBeInTheDocument();
    expect(
      within(dialog).getByText(/Merging remains a separate server policy gate/),
    ).toBeInTheDocument();
    expect(within(dialog).queryByText(/merge.*automatically/i)).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Submit decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(
      await screen.findByText("Review recorded: run Succeeded, task Done"),
    ).toBeInTheDocument();
    const reviewCall = api.calls.find((call) => call.method === "submitReview");
    expect(reviewCall?.args[1]).toEqual({ decision: "approve" });
    await waitFor(() =>
      expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "done"),
    );
    // Persisted review decision is visible in feedback history.
    await waitFor(() =>
      expect(
        within(detail.querySelector("[data-feedback-list]") as HTMLElement).getByText("Human"),
      ).toBeInTheDocument(),
    );
  });

  it("requires feedback for reject and request-changes decisions", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    await openTask(api, user);
    await screen.findAllByText("Awaiting human decision");

    await user.click(screen.getByRole("button", { name: "Reject" }));
    let dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Reject this run?")).toBeInTheDocument();
    const submit = within(dialog).getByRole("button", { name: "Submit decision" });
    expect(submit).toBeDisabled();
    expect(within(dialog).getByText(/Feedback is required to reject or request changes\./)).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Review feedback"), "Footer still overlaps at 1440px.");
    expect(submit).toBeEnabled();
    await user.click(submit);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.calls.find((call) => call.method === "submitReview")?.args[1]).toEqual({
      decision: "reject",
      feedback: "Footer still overlaps at 1440px.",
    });
    expect(
      await screen.findByText("Review recorded: run Failed, task Blocked"),
    ).toBeInTheDocument();

    // Request changes flow requires feedback too (fresh run awaiting a human decision).
    cleanup();
    const changesApi = createFakeHubApi();
    await openTask(changesApi, user);
    await screen.findAllByText("Awaiting human decision");
    await user.click(screen.getByRole("button", { name: "Request changes" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Request changes?")).toBeInTheDocument();
    const submitChanges = within(dialog).getByRole("button", { name: "Submit decision" });
    expect(submitChanges).toBeDisabled();
    await user.type(within(dialog).getByLabelText("Review feedback"), "Add a regression test.");
    await user.click(submitChanges);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const calls = changesApi.calls.filter((call) => call.method === "submitReview");
    expect(calls.at(-1)?.args[1]).toEqual({
      decision: "request_changes",
      feedback: "Add a regression test.",
    });
  });

  it("wires queue, cancel confirm, unblock and split actions to APIs with expected revisions", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: { task: makeTask({ status: "backlog", revision: 4 }) },
    });
    await openTask(api, user);

    // Queue task.
    expect(screen.getByRole("button", { name: "Queue task" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Queue task" }));
    await waitFor(() => expect(screen.getByText("Task queued")).toBeInTheDocument());
    expect(api.calls.find((call) => call.method === "queueTask")?.args).toEqual([TASK_ID, 4]);
    await waitFor(() =>
      expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "ready"),
    );

    // Cancel requires destructive confirm with typed consequences and safe default focus.
    await user.click(screen.getByRole("button", { name: "Cancel task" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Cancel this task?")).toBeInTheDocument();
    expect(within(dialog).getByText("The task is marked cancelled.")).toBeInTheDocument();
    expect(within(dialog).getByText(/cannot be undone/)).toBeInTheDocument();
    const cancelButton = dialog.querySelector("[data-confirm-cancel]") as HTMLElement;
    await waitFor(() => expect(cancelButton).toHaveFocus());
    expect(within(dialog).getByRole("button", { name: "Cancel task" })).toHaveClass("bg-danger");
    await user.click(dialog.querySelector("[data-confirm-accept]") as HTMLElement);
    await waitFor(() => expect(screen.getByText("Task cancelled")).toBeInTheDocument());
    const cancelCall = api.calls.find((call) => call.method === "cancelTask");
    expect(cancelCall?.args[0]).toBe(TASK_ID);
    expect((cancelCall?.args[1] as { expected_revision: number }).expected_revision).toBe(5);
    await waitFor(() =>
      expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "cancelled"),
    );
  });

  it("unblocks and splits blocked tasks through dialogs", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        task: makeTask({
          status: "blocked",
          revision: 7,
          needs_attention_reason: "Retry budget exhausted.",
        }),
        feedback: makeFeedback({ task_status: "blocked", task_revision: 7 }),
        runs: [],
      },
    });
    await openTask(api, user);
    expect(screen.getByText(/Retry budget exhausted\./)).toBeInTheDocument();

    // Split dialog.
    await user.click(screen.getByRole("button", { name: "Split task" }));
    let dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Split into child tasks")).toBeInTheDocument();
    const splitSubmit = within(dialog).getByRole("button", { name: "Split task" });
    expect(splitSubmit).toBeDisabled();
    await user.type(within(dialog).getByLabelText("Child titles"), "Fix footer overlap\nAdd regression test");
    expect(splitSubmit).toBeEnabled();
    await user.click(splitSubmit);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Created 2 child tasks")).toBeInTheDocument();
    const splitCall = api.calls.find((call) => call.method === "splitTask");
    expect(splitCall?.args[1]).toMatchObject({
      expected_revision: 7,
      children: [{ title: "Fix footer overlap" }, { title: "Add regression test" }],
    });

    // Unblock dialog with reason, extra attempts and streak reset.
    await user.click(screen.getByRole("button", { name: "Unblock task" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Reset the task and return it to Ready.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Unblock reason"), "Human verified the failure.");
    const extra = within(dialog).getByLabelText("Grant extra attempts");
    await user.clear(extra);
    await user.type(extra, "5");
    await user.click(within(dialog).getByLabelText("Reset feedback signature streak"));
    await user.click(within(dialog).getByRole("button", { name: "Unblock task" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Task unblocked")).toBeInTheDocument();
    const unblockCall = api.calls.find((call) => call.method === "unblockTask");
    expect(unblockCall?.args[1]).toMatchObject({
      reset_signature_streak: true,
      grant_extra_attempts: 5,
      reason: "Human verified the failure.",
      expected_revision: 8,
    });
    await waitFor(() =>
      expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "ready"),
    );
  });

  it("prefills a continue-with-attempts action for agent-budget blocks", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        task: makeTask({
          status: "blocked",
          revision: 9,
          attempts_used: 3,
          max_attempts: 3,
          needs_attention_reason: "agent_budget",
        }),
        feedback: makeFeedback({
          task_status: "blocked",
          task_revision: 9,
          attempts_used: 3,
          max_attempts: 3,
          decisions: {
            items: [
              {
                id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e82",
                run_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e91",
                task_id: TASK_ID,
                source: "reviewer_agent",
                verdict: "reject",
                feedback: "Fix cancelled jobs being counted as failed and add a test.",
                feedback_signature: "sig-review",
                findings: [],
                policy_snapshot: {},
                created_at: "2026-12-15T11:40:00.000Z",
              },
            ],
            has_more: false,
          },
        }),
        runs: [],
      },
    });
    await openTask(api, user);
    const button = screen.getByRole("button", { name: "Continue with +2 attempts" });
    await user.click(button);
    const dialog = await screen.findByRole("dialog");
    expect(dialog.querySelector("[data-unblock-agent-budget]")).not.toBeNull();
    expect(within(dialog).getByText(/attempt budget is exhausted/i)).toBeInTheDocument();
    expect(
      within(dialog).getByText(/Fix cancelled jobs being counted as failed and add a test\./),
    ).toBeInTheDocument();
    const extra = within(dialog).getByLabelText("Grant extra attempts") as HTMLInputElement;
    expect(extra.value).toBe("2");
    await user.click(within(dialog).getByRole("button", { name: "Continue with +2 attempts" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const unblockCall = api.calls.find((call) => call.method === "unblockTask");
    expect(unblockCall?.args[1]).toMatchObject({
      grant_extra_attempts: 2,
      expected_revision: 9,
    });
  });

  it("hides or disables role-restricted and human-only controls", async () => {
    const user = userEvent.setup();
    // Viewer cannot mutate tasks or review.
    const viewerApi = createFakeHubApi({
      state: {
        session: makeSession({
          available_projects: [
            { id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout-revamp", status: "active", role: "viewer" },
          ],
        }),
      },
    });
    const { unmount } = render(<HubModule api={viewerApi} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("region", { name: "Overview" });
    await screen.findAllByText("Awaiting human decision");
    expect(screen.queryByRole("button", { name: "Queue task" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancel task" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Split task" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Approve" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reject" })).not.toBeInTheDocument();
    expect(
      screen.getByText("Human sessions only; tokens cannot approve or reject."),
    ).toBeInTheDocument();
    unmount();

    // PAT with write scopes can queue but cannot perform human-only review.
    const patApi = createFakeHubApi({
      state: {
        session: makeSession({
          principal: {
            kind: "pat",
            account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
            global_role: "member",
            scopes: ["task:read", "task:queue", "task:write"],
            project_ids: [PROJECT_ID],
            read_only: false,
          },
          csrf_token: undefined,
        }),
      },
    });
    render(<HubModule api={patApi} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("region", { name: "Overview" });
    await screen.findAllByText("Awaiting human decision");
    expect(screen.getByRole("button", { name: "Queue task" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Approve" })).not.toBeInTheDocument();
    expect(
      screen.getByText("Human sessions only; tokens cannot approve or reject."),
    ).toBeInTheDocument();
  });

  it("surfaces action errors and handles archived projects as read-only", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    api.queueTask = async () => {
      throw new HubApiError(409, {
        code: "revision_conflict",
        message: "Resource revision does not match.",
        details: { revision: 9 },
      });
    };
    const first = render(
      <HubModule api={api} preferencesCache={memoryCache()} />,
    ).unmount;
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("region", { name: "Overview" });
    await user.click(screen.getByRole("button", { name: "Queue task" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Action failed. This changed elsewhere. Reload and try again.");
    first();

    // Archived project: read-only banner and no mutating actions.
    const archivedApi = createFakeHubApi({
      state: {
        projects: [makeProject({ status: "archived", archived_at: "2026-12-01T00:00:00.000Z" })],
        session: makeSession({
          available_projects: [
            {
              id: PROJECT_ID,
              name: "Checkout Revamp",
              slug: "checkout-revamp",
              status: "archived",
              role: "manager",
            },
          ],
        }),
      },
    });
    const { unmount } = render(<HubModule api={archivedApi} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("region", { name: "Overview" });
    expect(screen.getAllByText("Archived project is read-only.").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Queue task" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancel task" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Approve" })).not.toBeInTheDocument();
    unmount();
  });

  it("stops an active run with confirmation and shows run evidence failure states", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "running" }),
        runs: [
          {
            ...makeRunDetail().run,
            status: "running",
            finished_at: undefined,
          },
        ],
        runDetail: makeRunDetail({
          run: { ...makeRunDetail().run, status: "running", finished_at: undefined },
        }),
      },
    });
    await openTask(api, user);
    await screen.findAllByText("Awaiting human decision");
    await user.click(screen.getByRole("button", { name: "Stop run" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Stop this run?")).toBeInTheDocument();
    expect(within(dialog).getByText("Requests cancellation of the active run.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Stop reason"), "Operator stopped it.");
    await user.click(within(dialog).getByRole("button", { name: "Stop run" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Run cancellation requested")).toBeInTheDocument();
    expect(api.calls.find((call) => call.method === "cancelRun")?.args[1]).toBe("Operator stopped it.");
  });

  it("shows task dependencies with status and edits them in the task dialog", async () => {
    const user = userEvent.setup();
    const pendingDependencyId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e46";
    const doneDependency = makeTask({
      id: SECOND_TASK_ID,
      title: "Prepare receipt data",
      status: "done",
      depends_on_task_ids: [],
    });
    const pendingDependency = makeTask({
      id: pendingDependencyId,
      title: "Verify tax totals",
      status: "ready",
      depends_on_task_ids: [],
    });
    const api = createFakeHubApi({
      state: {
        task: makeTask({
          depends_on_task_ids: [SECOND_TASK_ID, pendingDependencyId],
        }),
        projectTasks: [
          makeTask({ depends_on_task_ids: [SECOND_TASK_ID, pendingDependencyId] }),
          doneDependency,
          pendingDependency,
        ],
      },
    });
    const detail = await openTask(api, user);
    const dependencies = await waitFor(() => {
      const list = detail.querySelector("[data-task-dependencies]") as HTMLElement | null;
      expect(list).not.toBeNull();
      return list as HTMLElement;
    });
    const doneRow = dependencies.querySelector(
      `[data-task-dependency="${SECOND_TASK_ID}"]`,
    ) as HTMLElement;
    expect(doneRow).toHaveAttribute("data-dependency-state", "done");
    expect(within(doneRow).getByText("Prepare receipt data")).toBeInTheDocument();
    expect(within(doneRow).getAllByText("Done").length).toBeGreaterThan(0);
    const pendingRow = dependencies.querySelector(
      `[data-task-dependency="${pendingDependencyId}"]`,
    ) as HTMLElement;
    expect(pendingRow).toHaveAttribute("data-dependency-state", "pending");
    expect(within(pendingRow).getByText("Verify tax totals")).toBeInTheDocument();
    expect(within(pendingRow).getByText("Pending")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Edit task" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Dependencies")).toBeInTheDocument();
    const doneCheckbox = within(dialog).getByRole("checkbox", {
      name: /Prepare receipt data/,
    }) as HTMLInputElement;
    const pendingCheckbox = within(dialog).getByRole("checkbox", {
      name: /Verify tax totals/,
    }) as HTMLInputElement;
    expect(doneCheckbox).toBeChecked();
    expect(pendingCheckbox).toBeChecked();
    expect(within(dialog).queryByRole("checkbox", { name: /Add receipt PDF export/ })).toBeNull();
    await user.click(pendingCheckbox);
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Task updated")).toBeInTheDocument();
    const updateCall = api.calls.find((call) => call.method === "updateTask");
    expect(updateCall?.args[1]).toMatchObject({
      depends_on_task_ids: [SECOND_TASK_ID],
    });
    await waitFor(() => {
      const updatedList = detail.querySelector("[data-task-dependencies]") as HTMLElement;
      expect(updatedList.querySelectorAll("[data-task-dependency]")).toHaveLength(1);
      expect(
        updatedList.querySelector(`[data-task-dependency="${SECOND_TASK_ID}"]`),
      ).not.toBeNull();
    });
  });

  it("hides generic run review controls for autonomy-linked tasks", async () => {
    const user = userEvent.setup();
    const autonomyTask = makeTask({
      autonomy_session_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f06",
      autonomy_proposal_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f07",
      autonomy_scope: "autonomy:schedule-1",
    });
    const api = createFakeHubApi({
      state: {
        task: autonomyTask,
        projectTasks: [autonomyTask],
      },
    });
    const detail = await openTask(api, user);
    await waitFor(() =>
      expect(detail.querySelector('[data-review-autonomy-only="true"]')).not.toBeNull(),
    );
    expect(
      within(detail).getByText(/Autonomy-linked work is decided on the Autonomy tab/),
    ).toBeInTheDocument();
    expect(within(detail).queryByRole("button", { name: "Approve" })).toBeNull();
    expect(within(detail).queryByRole("button", { name: "Request changes" })).toBeNull();
  });
});
