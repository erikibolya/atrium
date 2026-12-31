import { describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient } from "@tanstack/react-query";
import { queryKeys } from "../src/lib/events/reconcile";
import { HubModule, catalogs } from "../src/modules/hub";
import {
  HubApiError,
  type AccountPreferencesView,
  type PreferencesCache,
  type RunEventView,
} from "../src/modules/hub/types";
import {
  createFakeHubApi,
  makeFeedback,
  makeProject,
  makeRunDetail,
  makeRunEvents,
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

function managerSession() {
  const session = makeSession();
  session.available_projects[0]!.role = "manager";
  return session;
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
  it("explains a forbidden merge that never received a lease", async () => {
    const user = userEvent.setup();
    const task = makeTask({ status: "blocked", kind: "audit", needs_attention_reason: "merge_not_allowed" });
    const api = createFakeHubApi({ state: {
      task, feedback: makeFeedback({ task_status: "blocked" }), runs: [],
    } });
    await openTask(api, user);
    expect(await screen.findByText("Merge not allowed for this task")).toBeVisible();
    expect(screen.getByText(/No worker started the merge/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Provide evidence" })).not.toBeInTheDocument();
  });

  it.each(["merge_reconciliation_required", "infrastructure_exhausted"])(
    "explains an unconfirmed merge and requires branch evidence before a fresh run (%s)", async reason => {
    const user = userEvent.setup();
    const task = makeTask({ status: "blocked", needs_attention_reason: reason });
    const api = createFakeHubApi({ state: {
      task, feedback: makeFeedback({
        task_status: "blocked",
        unblock_guidance: reason === "infrastructure_exhausted" ? "evidence" : undefined,
      }), runs: [],
    } });
    await openTask(api, user);
    expect(await screen.findByText("Merge outcome unknown")).toBeVisible();
    expect(screen.getByText(/Check the target branch for the approved commit/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Provide evidence" }));
    const dialog = within(await screen.findByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Unblock task" });
    expect(submit).toBeDisabled();
    const note = "Checked dev. The approved change is missing.";
    await user.type(dialog.getByLabelText("Evidence for the reviewer"), note);
    await user.click(submit);
    expect(await screen.findByText("Task unblocked")).toBeVisible();
    expect(api.state.task.retry_guidance).toBe(note);
    expect(api.state.task.status).toBe("ready");
    expect(api.calls.some(c => c.method === "queueTask")).toBe(false);
  });

  it("explains external review evidence and sends only the human's evidence at the displayed revision", async () => {
    const user = userEvent.setup();
    const task = makeTask({ status: "blocked", needs_attention_reason: "external_dependency" });
    const api = createFakeHubApi({ state: {
      task, feedback: makeFeedback({ task_status: "blocked" }), runs: [],
    } });
    const card = api.state.board.items.find((item) => item.tab === "queued")!;
    api.state.board.items = [{ ...card, tab: "failed", status: "blocked", needs_attention: true,
      needs_attention_reason: task.needs_attention_reason }];
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("tab", { name: "Blocked: 1" }));
    expect(await screen.findByText(/Waiting for evidence from the owner/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    expect(await screen.findByText(/Get the requested evidence/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Provide evidence" }));
    const dialog = within(await screen.findByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Unblock task" });
    const evidence = dialog.getByLabelText("Evidence for the reviewer");
    expect(evidence).toHaveValue("");
    expect(submit).toBeDisabled();
    await user.type(evidence, "   ");
    expect(submit).toBeDisabled();
    await user.type(evidence, "Signed record in docs/build.txt");
    await user.click(submit);
    expect(await screen.findByText("Task unblocked")).toBeVisible();
    expect(api.calls.find(c => c.method === "unblockTask")?.args).toEqual([TASK_ID, {
      expected_revision: 4, grant_extra_attempts: 0, reset_signature_streak: false,
      reason: "Guidance: Signed record in docs/build.txt",
    }]);
    expect(api.state.task.status).toBe("ready");
    expect(api.state.task.retry_guidance).toBe("Signed record in docs/build.txt");
  });

  it("offers a deliberate split of the latest review findings, skipping reset markers without granting attempts", async () => {
    const user = userEvent.setup();
    const feedback = makeFeedback({ task_status: "blocked" });
    const review = feedback.decisions.items[0]!;
    const second = { file: "src/other.ts", line: 42, severity: "blocker" as const, message: "Restore keyboard access" };
    review.findings.push(second);
    feedback.decisions.items.unshift({ ...review, id: "reset", source: "human", feedback: "reset",
      policy_snapshot: { action: "human_unblock" }, findings: [] });
    const api = createFakeHubApi({ state: {
      task: makeTask({ status: "blocked", needs_attention_reason: "scope_budget_escalation" }), feedback, runs: [],
    } });
    await openTask(api, user);
    expect(screen.getByText(/Split the remaining findings/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Split task" }));
    const dialog = within(await screen.findByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Split task" });
    expect(dialog.getByText(/src\/receipt.ts:14/)).toBeVisible();
    expect(submit).toBeDisabled();
    await user.click(dialog.getByRole("checkbox", { name: /Restore keyboard access/ }));
    expect(dialog.getByLabelText("Child titles")).toBeDisabled();
    await user.click(submit);
    expect(await screen.findByText("Created 1 child task")).toBeVisible();
    expect(api.calls.find(c => c.method === "splitTask")?.args).toEqual([TASK_ID, {
      expected_revision: 4, findings: [second],
    }]);
    expect(api.state.task.revision).toBe(5);
    const children = await screen.findByRole("list", { name: "Child tasks" });
    expect(within(children).getByText("Backlog")).toBeVisible();
    expect(within(children).getByText("Restore keyboard access")).toBeVisible();
    expect(api.state.projectTasks.filter(t => t.parent_id === TASK_ID)).toEqual([
      expect.objectContaining({ title: "Restore keyboard access", status: "backlog" }),
    ]);
    expect(api.calls.some(c => ["unblockTask","queueTask"].includes(c.method))).toBe(false);
  });

  it("requires a fresh scope and an explicit grant when review recovery is exhausted", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: {
      task: makeTask({ status: "blocked", needs_attention_reason: "agent_budget", attempts_used: 3 }),
      feedback: makeFeedback({ task_status: "blocked", unblock_guidance: "revised_scope" }), runs: [],
    } });
    await openTask(api, user);
    await user.click(screen.getByRole("button", { name: "Revise scope" }));
    const dialog = within(await screen.findByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Unblock task" });
    await user.type(dialog.getByLabelText("Revised scope"), "Only restore keyboard access.");
    const grant = dialog.getByLabelText("Grant extra attempts");
    expect(grant).toHaveValue(0);
    expect(submit).toBeDisabled();
    await user.clear(grant);
    await user.type(grant, "1");
    await user.click(submit);
    expect(await screen.findByText("Task unblocked")).toBeVisible();
    expect(api.state.task.max_attempts).toBe(4);
    expect(api.state.task.retry_guidance).toBe("Only restore keyboard access.");
  });

  it("keeps evidence submission human-only and never proposes findings superseded by approval", async () => {
    const user = userEvent.setup();
    const feedback = makeFeedback({ task_status: "blocked" });
    feedback.decisions.items.unshift({ ...feedback.decisions.items[0]!, id: "approved", verdict: "approve" });
    const api = createFakeHubApi({ state: {
      session: makeSession({ principal: { ...makeSession().principal, kind: "pat", project_ids: [PROJECT_ID],
        scopes: ["project:read", "task:read", "task:write", "task:review"] } }),
      task: makeTask({ status: "blocked", needs_attention_reason: "external_dependency" }), feedback, runs: [],
    } });
    await openTask(api, user);
    expect(screen.queryByRole("button", { name: /Provide evidence|Unblock task/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Split task" }));
    expect(within(await screen.findByRole("dialog")).queryByRole("checkbox")).toBeNull();
  });

  it.each(["Split task", "Revise scope"])("does not redirect %s to a refreshed revision", async button => {
    const user = userEvent.setup();
    const task = makeTask({ status: "blocked", needs_attention_reason: "scope_budget_escalation" });
    const api = createFakeHubApi({ state: { task, feedback: makeFeedback({ task_status: "blocked" }), runs: [] } });
    const queryClient = new QueryClient();
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await user.click(await screen.findByRole("button", { name: button }));
    const dialog = within(await screen.findByRole("dialog"));
    const split = button === "Split task";
    await user.type(dialog.getByLabelText(split ? "Child titles" : "Revised scope"), "Fix keyboard access.");
    const submit = dialog.getByRole("button", { name: split ? "Split task" : "Unblock task" });
    expect(submit).toBeEnabled();
    await act(async () => { queryClient.setQueryData(queryKeys.task(TASK_ID), { ...task, revision: 5 }); });
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(submit).toBeDisabled();
    await user.click(submit);
    expect(api.calls.some(c => ["splitTask", "unblockTask"].includes(c.method))).toBe(false);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("keeps the audit reason private when granting attempts requires new instructions", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: {
      task: makeTask({ status: "blocked", needs_attention_reason: "configuration_failure", max_attempts: 99 }),
      feedback: makeFeedback({ task_status: "blocked", unblock_guidance: "extra_attempts" }), runs: [],
    } });
    await openTask(api, user);
    await user.click(screen.getByRole("button", { name: "Unblock task" }));
    const dialog = within(await screen.findByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Unblock task" });
    const grant = dialog.getByLabelText("Grant extra attempts");
    await user.type(dialog.getByLabelText("Unblock reason"), "Operator approved.");
    await user.clear(grant);
    await user.type(grant, "1");
    const scope = dialog.getByLabelText("Revised scope");
    expect(scope).toHaveValue("");
    expect(submit).toBeDisabled();
    await user.type(scope, "Fix keyboard access.");
    await user.clear(grant);
    expect(dialog.getByLabelText("Unblock reason")).toHaveValue("Operator approved.");
    await user.type(grant, "2");
    expect(dialog.getByLabelText("Revised scope")).toHaveValue("Fix keyboard access.");
    expect(submit).toBeDisabled();
    await user.clear(grant);
    await user.type(grant, "1");
    await user.click(submit);
    expect(await screen.findByText("Task unblocked")).toBeVisible();
    expect(api.state.task.max_attempts).toBe(100);
    expect(api.state.task.retry_guidance).toBe("Fix keyboard access.");
    expect(api.calls.find(c => c.method === "unblockTask")?.args[1]).toMatchObject({
      expected_revision: 4, grant_extra_attempts: 1, reason: "Guidance: Fix keyboard access.",
    });
  });

  it("counts children already in the project and rejects duplicate titles and stale review findings", async () => {
    const user = userEvent.setup();
    const task = makeTask({ status: "blocked", needs_attention_reason: "scope_budget_escalation" });
    const feedback = makeFeedback({ task_status: "blocked" });
    const review = feedback.decisions.items[0]!;
    review.findings.push({ ...review.findings[0]!, message: "Missing   PAGINATION check" });
    review.findings.push({ ...review.findings[0]!, message: "Check keyboard navigation" });
    const api = createFakeHubApi({ state: {
      task, feedback, runs: [],
      projectTasks: [task, ...Array.from({ length: 18 }, (_, i) =>
        makeTask({ id: `existing-${i}`, parent_id: TASK_ID, title: `Existing ${i}` }))],
    } });
    const queryClient = new QueryClient();
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByText("Existing 17");
    await user.click(screen.getByRole("button", { name: "Split task" }));
    const dialog = within(await screen.findByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Split task" });
    expect(dialog.getAllByRole("checkbox")).toHaveLength(2);
    const titles = dialog.getByLabelText("Child titles");
    await user.type(titles, "Fix labels\nFix   LABELS");
    expect(submit).toBeDisabled();
    expect(dialog.getByText("Give each child a different title.")).toBeVisible();
    await user.clear(titles);
    await user.type(titles, "One\nTwo");
    expect(submit).toBeEnabled();
    await user.type(titles, "\nThree");
    expect(submit).toBeDisabled();
    expect(dialog.getByText(/up to 2 titles/)).toBeVisible();
    await user.clear(titles);
    await user.click(dialog.getByRole("checkbox", { name: /keyboard/ }));
    expect(submit).toBeEnabled();
    await act(async () => { queryClient.setQueryData(queryKeys.taskFeedback(TASK_ID), {
      ...feedback, decisions: { items: [{ ...review, id: "newer", verdict: "approve" }], has_more: false },
    }); });
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(submit).toBeDisabled();
    expect(api.calls.some(c => c.method === "splitTask")).toBe(false);
  });

  it("lets a member edit without offering manager-only deletion", async () => {
    const user = userEvent.setup();
    const detail = await openTask(createFakeHubApi(), user);
    expect(within(detail).getByRole("button", { name: "Edit task" })).toBeVisible();
    expect(within(detail).queryByRole("button", { name: "More task actions" })).toBeNull();
  });

  it("disables permanent deletion if the project becomes read-only during confirmation", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { session: managerSession(), runs: [] } });
    const queryClient = new QueryClient();
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await user.click(await screen.findByRole("button", { name: "More task actions" }));
    await user.click(await screen.findByRole("menuitem", { name: "Delete permanently" }));
    const dialog = within(await screen.findByRole("dialog"));
    await user.type(dialog.getByLabelText("Type the exact task title to confirm"), api.state.task.title);
    const button = dialog.getByRole("button", { name: "Delete permanently" });
    expect(button).toBeEnabled();
    await act(async () => { queryClient.setQueryData(queryKeys.projects, [makeProject({ status: "archived" })]); });
    await waitFor(() => expect(button).toBeDisabled());
    expect(dialog.getByRole("alert")).toHaveTextContent(/permission|read.only/i);
    await user.click(button);
    expect(api.calls.some(c => c.method === "permanentlyDeleteTask")).toBe(false);
  });

  it("never confirms an edit against a different task with the same revision", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { runs: [] } });
    const queryClient = new QueryClient();
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await user.click(await screen.findByRole("button", { name: "Edit task" }));
    const dialog = within(await screen.findByRole("dialog"));
    await user.type(dialog.getByLabelText("Title"), " (draft)");
    await act(async () => { queryClient.setQueryData(queryKeys.task(TASK_ID),
      makeTask({ id: SECOND_TASK_ID, title: "Another task" })); });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.queryByRole("heading", { name: "Another task" })).toBeNull();
    expect(api.calls.some(c => c.method === "updateTask")).toBe(false);
  });

  it("keeps the task readable and its permanent actions away from the retry controls", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: { session: managerSession(), runs: [] } });
    const detail = await openTask(api, user);
    expect(within(detail).queryByRole("button", { name: "Delete permanently" })).toBeNull();
    const technical = within(detail).getByText("Technical details");
    expect(within(detail).getByText("feat/receipt-pdf")).not.toBeVisible();
    expect(within(detail).getByText(/Export a receipt as PDF/)).toBeVisible();
    await user.click(technical);
    expect(within(detail).getByText("feat/receipt-pdf")).toBeVisible();
    expect(within(detail).getByText(TASK_ID)).toBeVisible();
    expect(within(detail).getByText("Revision")).toBeVisible();
    expect(detail).not.toHaveTextContent("{revision}");
    const more = within(detail).getByRole("button", { name: "More task actions" });
    await user.click(more);
    expect(await screen.findByRole("menuitem", { name: "Delete permanently" })).toBeVisible();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(more).toHaveFocus());
    expect(api.calls.some(c => /delet/i.test(c.method))).toBe(false);
  });

  it.each([
    ["Edit task", "Title", "Save"],
    ["Edit retry guidance", "Retry guidance", "Save"],
    ["Delete task", "", "Delete task"],
    ["Delete permanently", "Type the exact task title to confirm", "Delete permanently"],
  ] as const)("keeps %s on its original revision after a background refresh", async (label, field, confirm) => {
    const user = userEvent.setup({ delay: null });
    const task = makeTask();
    const api = createFakeHubApi({ state: { session: managerSession(), task, runs: [] } });
    const queryClient = new QueryClient();
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    if (label.startsWith("Delete")) {
      await user.click(await screen.findByRole("button", { name: "More task actions" }));
      await user.click(await screen.findByRole("menuitem", { name: label }));
    } else {
      await user.click(await screen.findByRole("button", { name: label }));
    }
    const dialog = within(await screen.findByRole("dialog"));
    const draft = confirm === "Save" ? "My unsaved text" : task.title;
    if (field) {
      await user.clear(dialog.getByLabelText(field));
      await user.type(dialog.getByLabelText(field), draft);
    }
    const submit = dialog.getByRole("button", { name: confirm });
    expect(submit).toBeEnabled();
    api.state.task = { ...task, revision: 5, description: "Newer description" };
    await act(async () => { queryClient.setQueryData(queryKeys.task(TASK_ID), api.state.task); });
    await waitFor(() => expect(submit).toBeDisabled());
    expect(dialog.getByRole("alert")).toBeVisible();
    if (field) expect(dialog.getByLabelText(field)).toHaveValue(draft);
    await user.click(submit);
    expect(api.calls.some(c => ["deleteTask", "permanentlyDeleteTask", "updateTask", "updateRetryGuidance"].includes(c.method))).toBe(false);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByText("Newer description")).toBeVisible();
  });

  it("uses the current task's guidance and stops when the feedback reports a newer revision", async () => {
    const user = userEvent.setup({ delay: null });
    const task = makeTask({ revision: 5, retry_guidance: "New guidance" });
    const api = createFakeHubApi({ state: { task, runs: [] } });
    api.getTaskFeedback = async () => makeFeedback({ task_revision: 4, retry_guidance: "Old guidance" });
    const queryClient = new QueryClient();
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await user.click(await screen.findByRole("button", { name: "Edit retry guidance" }));
    const dialog = within(await screen.findByRole("dialog"));
    const field = dialog.getByLabelText("Retry guidance");
    expect(field).toHaveValue("New guidance");
    await user.type(field, " plus a draft");
    await act(async () => { queryClient.setQueryData(queryKeys.taskFeedback(TASK_ID),
      makeFeedback({ task_revision: 6, retry_guidance: "Changed elsewhere" })); });
    await waitFor(() => expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled());
    expect(field).toHaveValue("New guidance plus a draft");
    expect(dialog.getByRole("alert")).toBeVisible();
  });

  it.each(["Delete task", "Delete permanently"])(
    "does not evict the task for a mismatched %s receipt", async label => {
      const user = userEvent.setup({ delay: null });
      const task = makeTask();
      const api = createFakeHubApi({ state: { session: managerSession(), task, runs: [] } });
      const queryClient = new QueryClient();
      const other = createFakeHubApi({ state: { task: { ...task, project_id: "another" } } });
      api.permanentlyDeleteTask = other.permanentlyDeleteTask;
      api.deleteTask = async () => ({ deleted: true, task_id: "another" });
      render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
      await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
      await user.click(await screen.findByRole("button", { name: "More task actions" }));
      await user.click(await screen.findByRole("menuitem", { name: label }));
      const dialog = within(await screen.findByRole("dialog"));
      const field = dialog.queryByLabelText("Type the exact task title to confirm");
      if (field) await user.type(field, task.title);
      const submit = dialog.getByRole("button", { name: label });
      expect(submit).toBeEnabled();
      await user.click(submit);
      expect(await dialog.findByRole("alert")).toBeVisible();
      expect(submit).toBeDisabled();
      if (field) expect(field).toHaveValue(task.title);
      expect(queryClient.getQueryData(queryKeys.task(task.id))).toEqual(task);
      expect(api.state.board.items.some(item => item.id === task.id)).toBe(true);
    },
  );

  it.each(["Edit task", "Edit retry guidance", "Delete task", "Delete permanently"])(
    "keeps %s open on a revision conflict and reloads the changed task on close", async label => {
      const user = userEvent.setup({ delay: null });
      const api = createFakeHubApi({ state: { session: managerSession(), runs: [] } });
      let attempts = 0;
      const conflict = async (): Promise<never> => {
        attempts++;
        api.state.task = { ...api.state.task, revision: 5, title: "Revised by someone else" };
        throw new HubApiError(409, { code: "revision_conflict", details: { revision: 5 } });
      };
      api.updateTask = api.updateRetryGuidance = api.deleteTask = api.permanentlyDeleteTask = conflict;
      const detail = within(await openTask(api, user));
      const deleting = label.startsWith("Delete");
      if (deleting) {
        await user.click(detail.getByRole("button", { name: "More task actions" }));
        await user.click(await screen.findByRole("menuitem", { name: label }));
      } else {
        await user.click(detail.getByRole("button", { name: label }));
      }
      const dialog = within(await screen.findByRole("dialog"));
      if (label === "Delete permanently") {
        await user.type(dialog.getByLabelText("Type the exact task title to confirm"), api.state.task.title);
      }
      const submit = dialog.getByRole("button", { name: deleting ? label : "Save" });
      await user.click(submit);
      expect(await dialog.findByRole("alert")).toBeVisible();
      expect(submit).toBeDisabled();
      await user.click(submit);
      expect(attempts).toBe(1);
      await user.click(dialog.getByRole("button", { name: "Cancel" }));
      expect(await detail.findByRole("heading", { name: "Revised by someone else" })).toBeVisible();
      expect(api.state.board.items.some(item => item.id === TASK_ID)).toBe(true);
    },
  );

  it("explains the blocked service on the board and requests proof without unblocking implementation", async () => {
    const user = userEvent.setup();
    const task = makeTask({ status: "blocked", needs_attention_reason: "goal_external_dependency" });
    const api = createFakeHubApi({ state: { task } });
    const card = api.state.board.items.find((item) => item.tab === "queued")!;
    api.state.board.items = [{ ...card, tab: "failed", status: "blocked", needs_attention: true,
      needs_attention_reason: task.needs_attention_reason }];
    const entry = {
      task_id: task.id, title: task.title, revision: task.revision, version: TASK_ID,
      status: "blocked", reason: "goal_external_dependency", build_commit: "a".repeat(40),
      requested_at: "2026-12-25T10:00:00Z", accepted_at: null,
      checks: [{
        key: "load", expected: "Two accounts after reload", test: "Repeat import and compare IDs",
        source: "Read real accounts", initial: "Empty test ledger",
        service: { environment: "alpha", operation: "ledger.read", import: true },
        environment_id: TASK_ID, deployment_id: null, outcome: "passed", fresh: false,
        reported_at: "2026-12-25T10:01:00Z", last_success: "2026-12-25T10:01:00Z", data_at_ms: null,
      }],
    };
    api.listAcceptance = async () => [structuredClone(entry)];
    api.repeatAcceptance = async (id, revision) => {
      expect([id, revision]).toEqual([task.id, task.revision]);
      entry.revision++;
      entry.checks[0]!.outcome = "offline";
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("tab", { name: "Blocked: 1" }));
    expect(await screen.findByText(/Waiting for a service check/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const panel = within(await screen.findByRole("region", { name: "Goal acceptance" }));
    expect(panel.getByText("0/1 verified")).toBeVisible();
    expect(panel.getByText("Read real accounts")).toBeVisible();
    expect(panel.getByText("Empty test ledger")).toBeVisible();
    expect(panel.getByText("Repeat import and compare IDs")).toBeVisible();
    expect(panel.getByText(/Build not confirmed/)).toBeVisible();
    expect(panel.queryByText(/· Verified/)).toBeNull();
    expect(screen.queryByRole("button", { name: /Unblock task|Queue task/ })).toBeNull();
    await user.click(panel.getByRole("button", { name: "Check again" }));
    expect(await panel.findByText(/Service unavailable/)).toBeVisible();
    expect(api.state.task.status).toBe("blocked");
  });
  it("shows the author, filters submissions and lets only the approver dispatch", async () => {
    const user = userEvent.setup();
    const task = makeTask({ status: "backlog", created_by_name: "Alex Example",
      pending_approver_id: makeSession().account.id });
    const api = createFakeHubApi({state: {task}});
    Object.assign(api.state.board.items.find(item => item.tab === "queued")!, task, { tab: "backlog" });
    const getBoard = api.getBoard.bind(api);
    let release!: () => void;
    const firstPage = new Promise<void>(resolve => { release = resolve; });
    api.getBoard = async (...args) => {
      const page = await getBoard(...args);
      await firstPage;
      return page;
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    // The separated Backlog tab depends on the first server snapshot.
    await waitFor(() => expect(api.boardCallCount).toBe(1), { timeout: 5000 });
    expect(document.querySelector('[data-board-tab="backlog"]')).toBeNull();
    await act(async () => release());
    await waitFor(() => expect(document.querySelector('[data-board-tab="backlog"]'))
      .toHaveAttribute("data-tab-count", "1"), { timeout: 5000 });
    await user.click(screen.getByRole("tab", {name: "Backlog: 1"}));
    expect(await screen.findByText("Submitted by Alex Example")).toBeVisible();
    expect(screen.getByText("Awaiting your approval")).toHaveClass("text-warning");
    await user.click(screen.getByRole("tab", {name: /Approvals/}));
    await user.click(await screen.findByRole("button", {name: /Add receipt PDF export/}));
    const detail = await screen.findByRole("region", {name:"Overview"});
    expect(within(detail).getByText("Submitted by Alex Example")).toBeVisible();
    await user.click(within(detail).getByRole("button", {name:"Approve and queue"}));
    await waitFor(() => expect(api.state.task.status).toBe("ready"));
    expect(screen.queryByText("Awaiting your approval")).toBeNull();
    cleanup();
    const other = createFakeHubApi({state:{task:{...task,pending_approver_id:"another-account"}}});
    const readonly = await openTask(other,user);
    expect(within(readonly).getByText("Awaiting approval")).toBeVisible();
    expect(within(readonly).queryByRole("button",{name:/Approve and queue|Queue task/})).toBeNull();
  });
  it.each([
    ["Approve", "run"], ["Reject", "task"], ["Request changes", "decision"], ["Approve", "run list"],
  ])("holds %s open with the original feedback when the %s changes", async (label, change) => {
    const user = userEvent.setup({ delay: null });
    const task = makeTask({ status: "review" });
    const api = createFakeHubApi({ state: { task } });
    const queryClient = new QueryClient();
    render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await user.click(await screen.findByRole("button", { name: label }));
    const dialog = within(await screen.findByRole("dialog"));
    const note = dialog.getByLabelText("Review feedback");
    const submit = dialog.getByRole("button", { name: "Submit decision" });
    await user.type(note, "Only for this revision");
    expect(submit).toBeEnabled();
    const detail = api.state.runDetail;
    const newer = { ...detail.run, revision: detail.run.revision + 1 };
    await act(async () => {
      if (change === "task") queryClient.setQueryData(queryKeys.task(task.id), { ...task, revision: task.revision + 1 });
      else if (change === "run list") queryClient.setQueryData(queryKeys.taskRuns(task.id), [newer]);
      else queryClient.setQueryData(queryKeys.runEvidence(detail.run.id), change === "run" ?
        { ...detail, run: newer } :
        { ...detail, evidence: { ...detail.evidence, review: { ...detail.evidence.review, awaiting_human: false } } });
    });
    await waitFor(() => expect(submit).toBeDisabled());
    expect(dialog.getByRole("alert")).toBeVisible();
    expect(note).toHaveValue("Only for this revision");
    await user.click(submit);
    expect(api.calls.some(c => c.method === "submitReview")).toBe(false);
    expect(api.state.feedback.decisions.items.every(d => d.source !== "human")).toBe(true);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("stops a second submission on a server review conflict and refreshes on close", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { task: makeTask({ status: "review" }) } });
    api.submitReview = async () => {
      api.state.runDetail.run.status = "cancelled";
      api.state.runDetail.run.revision++;
      throw new HubApiError(409, { code: "revision_conflict" });
    };
    await openTask(api, user);
    await user.click(await screen.findByRole("button", { name: "Approve" }));
    const dialog = within(await screen.findByRole("dialog"));
    await user.type(dialog.getByLabelText("Review feedback"), "Check first");
    const submit = dialog.getByRole("button", { name: "Submit decision" });
    await user.click(submit);
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(submit).toBeDisabled();
    expect(dialog.getByLabelText("Review feedback")).toHaveValue("Check first");
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Approve" })).toBeNull());
    expect(api.calls.filter(c => c.method === "getRunDetail").length).toBeGreaterThan(1);
  });

  it("renders task fields, feedback history, run evidence and records a human approval", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: { task: makeTask({ status: "review" }) } });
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
    const citations = detail.querySelector('[data-run-citations]')!;
    expect(citations.querySelectorAll('li')).toHaveLength(2);
    expect(citations.querySelector("ul")).toHaveTextContent("Agent prompt");
    expect(citations.querySelector("ul")).toHaveTextContent("Reviewer prompt");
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
    expect(reviewCall?.args).toEqual([makeRunDetail().run.id, { decision: "approve" }, 3]);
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
    const api = createFakeHubApi({ state: { task: makeTask({ status: "review" }) } });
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
    const changesApi = createFakeHubApi({ state: { task: makeTask({ status: "review" }) } });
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
    await user.click(within(dialog).getByLabelText("Reset the count of consecutive identical reviews"));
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
    await act(async () => {});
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

  it("shows a stopped run as blocked until an explicit retry and retains its history", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "running", attempts_used: 1, revision: 5 }),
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
    expect(within(dialog).getByText("The task will be blocked until you queue it again.")).toBeVisible();
    await user.type(within(dialog).getByLabelText("Stop reason"), "Operator stopped it.");
    await user.click(within(dialog).getByRole("button", { name: "Stop run" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Run cancellation requested")).toBeInTheDocument();
    expect(api.calls.find((call) => call.method === "cancelRun")?.args).toEqual([
      makeRunDetail().run.id, "Operator stopped it.", 3,
    ]);
    expect(await screen.findByText(/Run stopped by an operator/)).toBeVisible();
    expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "blocked");
    expect(document.querySelector("[data-task-attention-next-step]")).toHaveTextContent(
      "Check the last run before queuing the task again.",
    );
    expect(screen.queryByRole("button", { name: /Stop run|Approve|Unblock task/ })).toBeNull();
    expect(api.state.task).toMatchObject({ status: "blocked", revision: 6, attempts_used: 0 });
    expect(api.calls.some((call) => call.method === "queueTask")).toBe(false);
    await user.click(screen.getByRole("button", { name: "Queue task" }));
    await waitFor(() => expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "ready"));
    expect(api.calls.filter((call) => call.method === "queueTask").map(call => call.args)).toEqual([[TASK_ID, 6]]);
    expect(api.state.task).toMatchObject({ status: "ready", revision: 7, attempts_used: 0 });
    expect(api.state.runs[0]?.status).toBe("cancelled");
    expect(document.querySelector("[data-task-attention-reason]")).toBeNull();
    expect(catalogs.cs["review.stopConsequence2"]).toContain("znovu nezařadíte");
  });

  it("keeps the reason and shows a merge conflict inside the stop dialog", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: { task: makeTask({ status: "review", attempts_used: 1 }) } });
    api.cancelRun = async () => {
      throw new HubApiError(409, { code: "conflict", details: { reason_code: "merge_started" } });
    };
    await openTask(api, user);
    await user.click(await screen.findByRole("button", { name: "Stop run" }));
    const dialog = within(await screen.findByRole("dialog"));
    await user.type(dialog.getByLabelText("Stop reason"), "Check first");
    await user.click(dialog.getByRole("button", { name: "Stop run" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("The merge has started. Wait for the result.");
    expect(dialog.getByLabelText("Stop reason")).toHaveValue("Check first");
    expect(dialog.getByRole("button", { name: "Stop run" })).toBeDisabled();
    expect(api.state.task).toMatchObject({ status: "review", attempts_used: 1 });
    expect(api.calls.some((call) => call.method === "queueTask")).toBe(false);
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByText("Run cancellation requested")).toBeNull();
    api.cancelTask = async () => {
      throw new HubApiError(409, { code: "conflict", details: { reason_code: "merge_started" } });
    };
    await user.click(screen.getByRole("button", { name: "Cancel task" }));
    const taskDialog = within(await screen.findByRole("dialog"));
    const confirm = taskDialog.getByRole("button", { name: "Cancel task" });
    expect(confirm).toBeEnabled();
    await user.click(confirm);
    expect(await taskDialog.findByRole("alert")).toHaveTextContent("The merge has started. Wait for the result.");
    expect(confirm).toBeDisabled();
    expect(api.state.task).toMatchObject({ status: "review", attempts_used: 1 });
  });

  it("opens a cancelled prerequisite and explains why its successor is still waiting", async () => {
    const user = userEvent.setup({ delay: null });
    const task = makeTask({ status: "ready", depends_on_task_ids: [SECOND_TASK_ID] });
    const dependency = makeTask({ id: SECOND_TASK_ID, title: "Check source data", status: "cancelled" });
    const api = createFakeHubApi({ state: { task, projectTasks: [task, dependency] } });
    const getTask = api.getTask;
    api.getTask = async id => id === dependency.id ? dependency : getTask(id);
    const detail = await openTask(api, user);
    const list = await within(detail).findByRole("list", { name: "Dependencies" });
    expect(list).toHaveTextContent("Cancelled");
    expect(list).toHaveTextContent("Remove or replace this dependency to continue.");
    expect(list).not.toHaveTextContent(SECOND_TASK_ID);
    await user.click(within(list).getByRole("button", { name: dependency.title }));
    expect(await screen.findByRole("heading", { name: dependency.title })).toBeVisible();
    expect(api.state.task.depends_on_task_ids).toEqual([SECOND_TASK_ID]);
    expect(api.state.task.status).toBe("ready");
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
  it("shows automatic takeover reason and next step for lease expiry in run evidence", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "infrastructure",
      failure_reason: "lease_expired",
    };
    const recoveryEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb1",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "run.infrastructure_failure",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        outcome: "auto_takeover",
        task_status: "ready",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ed1",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "ready", infrastructure_attempts: 1 }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), recoveryEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "infrastructure",
              reason: "lease_expired",
              message: "Worker lease expired during implementation.",
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-failure="infrastructure"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveAttribute("data-run-failure-reason", "lease_expired");
    expect(failure).toHaveAttribute("data-run-recovery", "auto_takeover");
    expect(failure).toHaveTextContent("Infrastructure failure");
    expect(failure).toHaveTextContent("Reason:");
    expect(failure).toHaveTextContent("lease_expired");
    expect(failure).toHaveTextContent("Worker lease expired during implementation.");
    expect(failure).toHaveTextContent("Recovery:");
    expect(failure).toHaveTextContent("Automatic takeover");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("Next step:");
    expect(nextStep).toHaveTextContent("connection was lost, not a task failure");
    expect(nextStep).toHaveTextContent("requeued automatically without consuming an attempt");
    expect(nextStep).toHaveTextContent("replacement command is queued");
    expect(nextStep).toHaveTextContent("a worker will take over");
    expect(nextStep).not.toHaveTextContent("owns the lease");
  });

  it("shows non-connectivity infrastructure guidance for a queued replacement", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "infrastructure",
      failure_reason: "timeout",
    };
    const recoveryEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ebc",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "run.infrastructure_failure",
        failure_class: "infrastructure",
        failure_reason: "timeout",
        outcome: "auto_takeover",
        task_status: "ready",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9edc",
        next_step:
          "The task was requeued automatically without consuming a task attempt; a worker will take over.",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "ready", infrastructure_attempts: 1 }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), recoveryEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "infrastructure",
              reason: "timeout",
              message: "Command exceeded its time limit.",
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-recovery="auto_takeover"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveTextContent("timeout");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("infrastructure failure");
    expect(nextStep).toHaveTextContent("replacement command is queued");
    expect(nextStep).toHaveTextContent("a worker will take over");
    expect(nextStep).not.toHaveTextContent("connection");
    expect(nextStep).not.toHaveTextContent("owns the lease");
  });

  it("shows non-connectivity guidance for a scheduled merge infrastructure retry", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const runningRun = {
      ...baseDetail.run,
      status: "running" as const,
      finished_at: undefined,
    };
    const mergeRetryEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ebd",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "merge.retry_scheduled",
        failure_class: "infrastructure",
        failure_reason: "worktree_failed",
        outcome: "merge_retry",
        task_status: "review",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9edd",
        message: "Merge worktree operation failed.",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "review", infrastructure_attempts: 1 }),
        runs: [runningRun],
        runEvents: [...makeRunEvents(), mergeRetryEvent],
        runDetail: makeRunDetail({
          run: runningRun,
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-recovery="merge_retry"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveTextContent("worktree_failed");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("merge infrastructure failure");
    expect(nextStep).toHaveTextContent("stays in Review");
    expect(nextStep).toHaveTextContent("one idempotent merge retry was scheduled");
    expect(nextStep).toHaveTextContent("no second merge is started");
    expect(nextStep).not.toHaveTextContent("connection");
    expect(nextStep).not.toHaveTextContent("worker outage");
  });

  it("distinguishes a scheduled merge retry from automatic takeover", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const runningRun = {
      ...baseDetail.run,
      status: "running" as const,
      finished_at: undefined,
    };
    const mergeRetryEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb2",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "merge.lease_lost",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        outcome: "merge_retry",
        task_status: "review",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ed2",
        summary: "Merge command lease lost (infrastructure); one merge retry was scheduled.",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "review", infrastructure_attempts: 2 }),
        runs: [runningRun],
        runEvents: [...makeRunEvents(), mergeRetryEvent],
        runDetail: makeRunDetail({
          run: runningRun,
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector('[data-run-recovery="merge_retry"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveAttribute("data-run-failure", "infrastructure");
    expect(failure).toHaveAttribute("data-run-failure-reason", "lease_expired");
    expect(failure).toHaveTextContent("Merge command lease lost");
    expect(failure).toHaveTextContent("Merge retry scheduled");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("stays in Review");
    expect(nextStep).toHaveTextContent("one idempotent merge retry was scheduled");
    expect(nextStep).toHaveTextContent("no second merge is started");
    expect(nextStep).not.toHaveTextContent("requeued automatically");
  });

  it("shows budget blocking separately from automatic takeover and merge retry", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "infrastructure",
      failure_reason: "lease_expired",
    };
    const blockedEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb3",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "merge.failed",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        outcome: "budget_blocked",
        infrastructure_budget_exhausted: true,
        task_status: "blocked",
        run_status: "failed",
        message: "Merge command lease expired (infrastructure).",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({
          status: "blocked",
          infrastructure_attempts: 1,
          needs_attention_reason: "infrastructure_exhausted",
        }),
        feedback: makeFeedback({ task_status: "blocked" }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), blockedEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "infrastructure",
              reason: "lease_expired",
              message: "Merge command lease expired (infrastructure).",
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-recovery="budget_blocked"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveTextContent("Blocked after infrastructure budget exhausted");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("infrastructure budget was exhausted");
    expect(nextStep).toHaveTextContent("blocked for a human");
    expect(nextStep).toHaveTextContent("no duplicate merge was scheduled");
    expect(nextStep).toHaveTextContent("unblock the task");
    expect(nextStep).toHaveTextContent("Check the target branch for the approved commit");
    // The task overview also shows the block reason and next human step.
    expect(document.querySelector("[data-task-attention-reason]")).toHaveTextContent("Worker retries exhausted");
    expect(document.querySelector("[data-task-attention-reason]")).toHaveAttribute("data-reason-code", "infrastructure_exhausted");
    expect(document.querySelector("[data-task-attention-next-step]")).toHaveTextContent(
      "Check worker connectivity and infrastructure health, then unblock the task",
    );
  });

  it("clears a stale merge recovery notice once the retried merge completes on the same run", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const completedRun = {
      ...baseDetail.run,
      status: "succeeded" as const,
      finished_at: "2026-12-15T12:05:00.000Z",
    };
    const recoveryEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb4",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "merge.lease_lost",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        outcome: "merge_retry",
        task_status: "review",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ed4",
      },
    };
    const completedEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb5",
      seq: 4,
      type: "run.event",
      payload: {
        event_type: "merge.completed",
        merge_commit: "merge-final",
        task_status: "done",
        run_status: "succeeded",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "done" }),
        runs: [completedRun],
        runEvents: [...makeRunEvents(), recoveryEvent, completedEvent],
        runDetail: makeRunDetail({
          run: completedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: undefined,
            merge_commit: "merge-final",
          },
        }),
      },
    });
    await openTask(api, user);
    await waitFor(() =>
      expect(document.querySelectorAll("[data-run-events] li").length).toBe(4),
    );
    expect(document.querySelector("[data-run-failure]")).toBeNull();
    expect(screen.queryByText(/Merge retry scheduled/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Recovery:/)).not.toBeInTheDocument();
  });

  it("supersedes an earlier recovery notice with a later merge conflict failure", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "task_attributable",
      failure_reason: "merge_conflict",
    };
    const recoveryEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb6",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "merge.retry_scheduled",
        failure_class: "infrastructure",
        failure_reason: "timeout",
        outcome: "merge_retry",
        task_status: "review",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ed6",
      },
    };
    const conflictEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb7",
      seq: 4,
      type: "run.event",
      payload: {
        event_type: "merge.conflict",
        failure_reason: "merge_conflict",
        failure_class: "task_attributable",
        task_status: "blocked",
        run_status: "failed",
        target_unchanged: true,
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({
          status: "blocked",
          needs_attention_reason: "merge_conflict",
        }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), recoveryEvent, conflictEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "task_attributable",
              reason: "merge_conflict",
              message: "CONFLICT (content): Merge conflict in src/lib.rs",
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-failure="task_attributable"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveAttribute("data-run-failure-reason", "merge_conflict");
    expect(failure).toHaveAttribute("data-run-recovery", "none");
    expect(failure).toHaveTextContent("Task failure");
    expect(failure).toHaveTextContent("CONFLICT (content): Merge conflict in src/lib.rs");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("Review the failure details and retry guidance");
    expect(failure).not.toHaveTextContent("Merge retry scheduled");
    expect(failure).not.toHaveTextContent("one idempotent merge retry was scheduled");
    expect(document.querySelector("[data-task-attention-next-step]")).toHaveTextContent(
      "Resolve the merge conflict",
    );
  });

  it("keeps a run's takeover outcome independent of later task blocking", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "infrastructure",
      failure_reason: "lease_expired",
    };
    // Event from a server that did not persist an explicit outcome yet: the recorded event
    // payload says the task went Ready with a replacement command. The current task is blocked
    // later (for example by a subsequent run exhausting the infrastructure budget).
    const legacyRecoveryEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb8",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "run.infrastructure_failure",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        next_command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ed8",
        task_status: "ready",
        run_status: "failed",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({
          status: "blocked",
          infrastructure_attempts: 3,
          needs_attention_reason: "infrastructure_exhausted",
        }),
        feedback: makeFeedback({ task_status: "blocked" }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), legacyRecoveryEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "infrastructure",
              reason: "lease_expired",
              message: "Worker lease expired during implementation.",
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-recovery="auto_takeover"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveTextContent("Automatic takeover");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("requeued automatically without consuming an attempt");
    expect(nextStep).not.toHaveTextContent("infrastructure budget was exhausted");
    // The task overview still surfaces the current block reason and human next step.
    expect(document.querySelector("[data-task-attention-reason]")).toHaveTextContent("Worker retries exhausted");
    expect(document.querySelector("[data-task-attention-reason]")).toHaveAttribute("data-reason-code", "infrastructure_exhausted");
  });

  it("shows no_action guidance instead of automatic takeover when no replacement was scheduled", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "infrastructure",
      failure_reason: "lease_expired",
    };
    const noActionEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb9",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "run.infrastructure_failure",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        outcome: "no_action",
        infrastructure_budget_exhausted: false,
        task_status: "review",
        run_status: "failed",
        next_command_id: null,
        summary: "Worker lease was lost (connection lost), not a task failure.",
        next_step:
          "No task attempt was consumed and no replacement command was enqueued because the task is no longer running. Review the task state and worker connectivity.",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "review" }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), noActionEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "infrastructure",
              reason: "lease_expired",
              message: "Worker lease expired during implementation.",
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-recovery="no_action"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveTextContent("No automatic action");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("No task attempt was consumed");
    expect(nextStep).toHaveTextContent("claimed attempt was refunded");
    expect(nextStep).toHaveTextContent("separate infrastructure budget");
    expect(nextStep).toHaveTextContent("no replacement command was enqueued");
    expect(nextStep).toHaveTextContent("no longer running");
    expect(nextStep).toHaveTextContent("Review the task state");
    expect(nextStep).toHaveTextContent("worker or infrastructure health");
    expect(nextStep).not.toHaveTextContent("requeued automatically");
    expect(nextStep).not.toHaveTextContent("unblock");
  });

  it("keeps EN and CS no_action guidance aligned with the persisted refunded attempt outcome", () => {
    expect(catalogs.en["runs.failureNextStep.no_action"]).toContain(
      "No task attempt was consumed (the claimed attempt was refunded)",
    );
    expect(catalogs.en["runs.failureNextStep.no_action"]).toContain(
      "recorded on the separate infrastructure budget",
    );
    expect(catalogs.cs["runs.failureNextStep.no_action"]).toContain(
      "Nebyl spotřebován žádný pokus úkolu (nárokovaný pokus byl vrácen)",
    );
    expect(catalogs.cs["runs.failureNextStep.no_action"]).toContain(
      "zaznamenáno do samostatného infrastrukturního rozpočtu",
    );
  });

  it("infers no_action for a legacy recovery event without a replacement command", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "infrastructure",
      failure_reason: "lease_expired",
    };
    // Older persisted events may omit the explicit outcome and budget flag. Task status
    // "review" alone must not be mistaken for a scheduled merge retry when no replacement
    // command was enqueued.
    const legacyNoActionEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eba",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "run.infrastructure_failure",
        failure_class: "infrastructure",
        failure_reason: "lease_expired",
        infrastructure_budget_exhausted: false,
        task_status: "review",
        run_status: "failed",
        next_command_id: null,
        summary: "Worker lease was lost (connection lost), not a task failure.",
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "review" }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), legacyNoActionEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "infrastructure",
              reason: "lease_expired",
              message: "Worker lease expired during implementation.",
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-recovery="no_action"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveTextContent("No automatic action");
    expect(failure).not.toHaveTextContent("Merge retry scheduled");
    const nextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(nextStep).toHaveTextContent("No task attempt was consumed");
    expect(nextStep).toHaveTextContent("claimed attempt was refunded");
    expect(nextStep).toHaveTextContent("separate infrastructure budget");
    expect(nextStep).toHaveTextContent("no replacement command was enqueued");
    expect(nextStep).toHaveTextContent("no longer running");
    expect(nextStep).not.toHaveTextContent("requeued automatically");
    expect(nextStep).not.toHaveTextContent("unblock");
  });

  it("shows expired provider sign-in as a configuration failure with a reconnect action", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "configuration",
      failure_reason: "configuration_failed",
    };
    const message =
      "OpenCode agent failed: This ChatGPT sign-in has expired or was revoked. Connect again.";
    const authEvent: RunEventView = {
      ...makeRunEvents()[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ece",
      seq: 3,
      type: "run.event",
      payload: {
        event_type: "run.configuration_blocked",
        failure_class: "configuration",
        failure_reason: "configuration_failed",
        attention_reason: "provider_auth_required",
        provider_auth_required: true,
        attempt_refunded: true,
        next_step:
          "The OpenAI/ChatGPT provider sign-in has expired or was revoked. Reconnect it in OpenCode (Connect again), then resume the project loop and unblock the task.",
        message,
      },
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({
          status: "blocked",
          attempts_used: 0,
          infrastructure_attempts: 0,
          same_signature_streak: 0,
          needs_attention_reason: "provider_auth_required",
        }),
        feedback: makeFeedback({
          task_status: "blocked",
          attempts_used: 0,
          infrastructure_attempts: 0,
          same_signature_streak: 0,
          needs_attention_reason: "provider_auth_required",
          decisions: { items: [], has_more: false },
        }),
        runs: [failedRun],
        runEvents: [...makeRunEvents(), authEvent],
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "configuration",
              reason: "configuration_failed",
              message,
            },
          },
        }),
      },
    });
    await openTask(api, user);
    expect(document.querySelector("[data-task-attention-reason]")).toHaveTextContent("Provider sign-in expired");
    expect(document.querySelector("[data-task-attention-reason]")).toHaveAttribute("data-reason-code", "provider_auth_required");
    const taskNextStep = document.querySelector(
      "[data-task-attention-next-step]",
    ) as HTMLElement;
    expect(taskNextStep).toHaveTextContent("Connect again");
    expect(taskNextStep).toHaveTextContent("resume the project loop");
    expect(taskNextStep).toHaveTextContent("No task attempt was consumed");
    expect(taskNextStep).not.toHaveTextContent("Fix the project or task configuration");
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-failure="configuration"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(failure).toHaveTextContent("Configuration failure");
    const runNextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(runNextStep).toHaveTextContent("Connect again");
    expect(runNextStep).toHaveTextContent("No task attempt was consumed");
    expect(catalogs.en["task.attentionNextStep.provider_auth_required"]).toContain("Connect again");
    expect(catalogs.cs["task.attentionNextStep.provider_auth_required"]).toContain("Connect again");
  });

  it("uses the structured provider-auth diagnostic for Hub guidance without message text", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "configuration",
      failure_reason: "configuration_failed",
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "blocked" }),
        runs: [failedRun],
        runEvents: makeRunEvents(),
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "configuration",
              reason: "configuration_failed",
              message: "OpenCode agent failed: upstream request failed",
              provider_auth_required: true,
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-failure="configuration"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    const runNextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(runNextStep).toHaveTextContent("Connect again");
    expect(runNextStep).toHaveTextContent("No task attempt was consumed");
  });

  it("ignores freeform expired sign-in text without structured provider-auth diagnostics", async () => {
    const user = userEvent.setup();
    const baseDetail = makeRunDetail();
    const failedRun = {
      ...baseDetail.run,
      status: "failed" as const,
      failure_class: "configuration",
      failure_reason: "configuration_failed",
    };
    const api = createFakeHubApi({
      state: {
        task: makeTask({ status: "blocked", needs_attention_reason: "configuration_failed" }),
        runs: [failedRun],
        runEvents: makeRunEvents(),
        runDetail: makeRunDetail({
          run: failedRun,
          evidence: {
            ...baseDetail.evidence,
            failure: {
              class: "configuration",
              reason: "configuration_failed",
              message:
                "OpenCode agent failed: This ChatGPT sign-in has expired or was revoked. Connect again.",
              provider_auth_required: false,
            },
          },
        }),
      },
    });
    await openTask(api, user);
    const failure = await waitFor(() => {
      const node = document.querySelector(
        '[data-run-failure="configuration"]',
      ) as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    const runNextStep = failure.querySelector(
      '[data-run-failure-next-step="true"]',
    ) as HTMLElement;
    expect(runNextStep).toHaveTextContent("Fix the project or task configuration");
    expect(runNextStep).not.toHaveTextContent("Connect again");
  });

});
