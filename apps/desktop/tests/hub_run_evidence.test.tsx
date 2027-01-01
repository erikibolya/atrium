import { QueryClient } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { RealtimeQueryBridge, queryKeys } from "../src/lib/events/reconcile";
import { HubModule } from "../src/modules/hub";
import { HubApiError, type RunEventView, type RunPage } from "../src/modules/hub/types";
import {
  PROJECT_ID, RUN_ID, TASK_ID, createFakeHubApi, makeRun, makeRunDetail, makeRunEvents, makeTask,
} from "./p6_03_fakes";

function systemEvent(seq: number, eventType: string): RunEventView {
  return {
    ...makeRunEvents()[0]!, id: `event-${seq}`, seq, type: "run.event",
    actor: { kind: "system", id: "system" },
    payload: { event_type: eventType, task_id: TASK_ID, run_id: RUN_ID },
  };
}

function setup() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const bridge = new RealtimeQueryBridge(client);
  const user = userEvent.setup({ delay: null });
  const run = makeRun({ status: "running", finished_at: undefined });
  const retry = systemEvent(3, "merge.lease_lost");
  Object.assign(retry.payload, { outcome: "merge_retry", failure_class: "infrastructure", failure_reason: "lease_expired" });
  const api = createFakeHubApi({ state: {
    task: makeTask({ status: "review", infrastructure_attempts: 1 }),
    runs: [run], runDetail: makeRunDetail({ run }), runEvents: [...makeRunEvents(), retry],
  } });
  api.state.runDetail.evidence.review!.awaiting_human = false;
  const mount = () => render(<HubModule api={api} queryClient={client}
    preferencesCache={{ load: () => null, save: () => {}, clear: () => {} }} />);
  const open = async (surface: "Runs" | "Overview") => {
    mount();
    const task = await screen.findByRole("button", { name: /Add receipt PDF export/ });
    if (surface === "Runs") {
      await user.click(screen.getByRole("tab", { name: /Runs/ }));
      await user.click(await screen.findByRole("button", { name: /Attempt 2/ }));
    } else await user.click(task);
    const panel = await screen.findByRole("region", { name: surface });
    await within(panel).findByText("Implemented deterministic receipt export.");
    return panel;
  };
  const publish = async (held: boolean) => {
    const seq = held ? 4 : 5;
    const event = systemEvent(seq, held ? "merge.evidence_unverified" : "merge.evidence_verified");
    const current = { ...run, revision: seq, merge_evidence_held_at: held ? event.occurred_at : undefined };
    api.state.runs = [current];
    api.state.runDetail.run = current;
    api.state.runEvents.unshift(event);
    await act(async () => {
      bridge.apply({ ...event, stream_id: `project:${PROJECT_ID}`, resource: { kind: "run", id: RUN_ID, revision: seq } });
    });
  };
  return { client, user, api, open, publish, mount, bridge };
}

describe("Hub run evidence", () => {
  it.each(["Overview", "Runs"] as const)("shows cancelled lease loss without recovery events in %s", async surface => {
    const { api, open } = setup();
    const run = makeRun({ status: "cancelled", verify_exit_code: 1, verify_output: "Assertion failed." });
    api.state.runs = [run];
    api.state.runDetail.run = run;
    api.state.task.status = "ready";
    api.state.runEvents = [];
    api.state.runDetail.evidence.review = undefined;
    api.state.runDetail.evidence.reviewer_summary = undefined;
    api.state.runDetail.evidence.verify = {
      command: run.verify_command, exit_code: 1, output: "Assertion failed.", passed: false,
    };
    api.state.runDetail.evidence.failure = {
      class: "infrastructure", reason: "lease_lost", message: "Command was cancelled because the lease was lost.",
    };
    const panel = await open(surface);
    const notice = panel.querySelector("[data-run-failure]");
    expect(notice).toHaveAttribute("data-run-failure", "infrastructure");
    expect(notice).toHaveAttribute("data-run-failure-reason", "lease_lost");
    expect(notice).toHaveTextContent("Command was cancelled because the lease was lost.");
    expect(notice).not.toHaveTextContent(/merge retry|verify_failed|target branch/i);
  });

  it.each(["reconnect", "decision"] as const)(
    "keeps a stop draft but waits for fresh history as well as detail after %s", async change => {
      const { api, bridge, open, user, client } = setup();
      const panel = await open("Overview");
      await user.click(await within(panel).findByRole("button", { name: "Stop run" }));
      const dialog = within(await screen.findByRole("dialog"));
      await user.type(dialog.getByLabelText("Stop reason"), "Confirm the current state");
      const submit = dialog.getByRole("button", { name: "Stop run" });
      expect(submit).toBeEnabled();
      const history = api.listRunEvents;
      let finish!: () => void;
      const pending = new Promise<void>(resolve => { finish = resolve; });
      api.listRunEvents = async () => {
        await pending;
        throw new HubApiError(403, { code: "forbidden" });
      };
      const detailReads = api.calls.filter(c => c.method === "getRunDetail").length;
      await act(async () => {
        if (change === "reconnect") bridge.resyncProject(PROJECT_ID);
        else bridge.apply({ ...systemEvent(4, "unused"), stream_id: `project:${PROJECT_ID}`, type: "review.decision",
          resource: { kind: "review_decision", id: "decision", revision: 1 }, payload: { task_id: TASK_ID, run_id: RUN_ID } });
      });
      await waitFor(() => expect(api.calls.filter(c => c.method === "getRunDetail").length).toBeGreaterThan(detailReads));
      await waitFor(() => expect(client.getQueryState(queryKeys.runEvidence(RUN_ID))?.fetchStatus).toBe("idle"));
      expect(client.isFetching({ queryKey: queryKeys.runEvents(RUN_ID) })).toBe(1);
      await waitFor(() => expect(submit).toBeDisabled());
      expect(panel.querySelector("[data-run-summary]")).toBeNull();
      expect(panel.querySelector("[data-run-recovery]")).toBeNull();
      await act(async () => { finish(); });
      await waitFor(() => expect(client.getQueryState(queryKeys.runEvents(RUN_ID))?.status).toBe("error"));
      expect(submit).toBeDisabled();
      expect(dialog.getByLabelText("Stop reason")).toHaveValue("Confirm the current state");
      await user.click(submit);
      expect(api.calls.some(c => c.method === "cancelRun")).toBe(false);
      api.listRunEvents = history;
      await user.click(dialog.getByRole("button", { name: "Cancel" }));
      expect(await within(panel).findByText("Implemented deterministic receipt export.")).toBeVisible();
    },
  );

  it.each(["id", "seq"] as const)("rejects duplicate event %s before confirming a run action", async field => {
    const { api, user, mount } = setup();
    const [first, second] = makeRunEvents();
    api.state.runEvents = [first!, { ...second!, [field]: first![field] }];
    mount();
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not verify the server response");
    expect(screen.queryByRole("button", { name: "Stop run" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancel task" })).toBeNull();
    expect(document.querySelector("[data-run-events]")).toBeNull();
  });

  it("does not restore an already queued proposal from a stale Approvals refresh", async () => {
    const { api, user, mount, bridge } = setup();
    const row = makeTask({ status: "backlog", pending_approver_id: "owner", title: "Budget review request" });
    api.listProjectTasks = async () => [row];
    mount();
    await user.click(await screen.findByRole("tab", { name: "Approvals" }));
    const board = within(screen.getByRole("region", { name: "Board" }));
    expect(await board.findByText(row.title)).toBeVisible();
    await act(async () => {
      bridge.apply({ ...systemEvent(4, "unused"), type: "task.status_changed", stream_id: `project:${PROJECT_ID}`,
        resource: { kind: "task", id: row.id, revision: row.revision + 1 }, payload: { to_status: "ready" } });
    });
    expect(await board.findByRole("alert")).toHaveTextContent("Could not verify the server response");
    expect(board.queryByText(row.title)).toBeNull();
    api.listProjectTasks = async () => [];
    await user.click(board.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(board.queryByRole("alert")).toBeNull());
    expect(board.queryByText(row.title)).toBeNull();
  });

  it("withholds split and changed dependencies until the project task list is verified", async () => {
    const { api, open, user, client } = setup();
    const panel = await open("Overview");
    const get = api.listProjectTasks;
    await user.click(await within(panel).findByRole("button", { name: "Edit task" }));
    const dialog = within(await screen.findByRole("dialog"));
    const option = dialog.getByRole("checkbox");
    await user.click(option);
    await user.type(dialog.getByLabelText("Title"), " update");
    const original = api.state.task;
    const key = queryKeys.projectTasks(PROJECT_ID);
    api.listProjectTasks = async () => { throw new HubApiError(502, { code: "invalid_server_response" }); };
    await act(async () => { await client.refetchQueries({ queryKey: key }); });
    expect(await dialog.findByRole("alert")).toHaveTextContent("Could not verify the server response");
    expect(dialog.queryByRole("checkbox")).toBeNull();
    expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled();
    expect(dialog.getByLabelText("Title")).toHaveValue(`${original.title} update`);
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    expect(within(panel).queryByRole("button", { name: "Split task" })).toBeNull();
    expect(api.state.task).toEqual(original);
    expect(api.calls.some(c => c.method === "updateTask")).toBe(false);
    api.listProjectTasks = get;
    await user.click(await within(panel).findByRole("button", { name: "Retry" }));
    expect(await within(panel).findByRole("button", { name: "Split task" })).toBeEnabled();
  });

  it.each([
    ["Overview", "project_archived", "lease_expired"],
    ["Runs", "merge_not_allowed", "lease_lost"],
    ["Overview", "verify_existing_changed", "lease_lost"],
    ["Runs", "budget_blocked", "timeout"],
    ["Overview", "missing_history", "lease_expired"],
    ["Runs", "old_retry_only", "lease_lost"],
  ] as const)("shows the branch check for a failed merge in %s (%s)", async (surface, outcome, reason) => {
    const { api, open } = setup();
    const run = { ...api.state.runs[0]!, status: "failed" as const, failure_class: "infrastructure", failure_reason: reason };
    api.state.runs = [run];
    api.state.runDetail.run = run;
    api.state.task.status = "blocked";
    const failure = { class: "infrastructure", reason, merge_reconciliation_required: true };
    api.state.runDetail.evidence.failure = failure;
    if (outcome === "missing_history") api.state.runEvents = [];
    else if (outcome !== "old_retry_only") {
      const event = systemEvent(4, "merge.failed");
      Object.assign(event.payload, { outcome, task_status: "blocked", run_status: "failed",
        failure_class: "infrastructure", failure_reason: reason,
        attention_reason: outcome === "budget_blocked" ? "infrastructure_exhausted" : "merge_reconciliation_required",
        infrastructure_budget_exhausted: outcome === "budget_blocked" });
      api.state.runEvents.unshift(event);
    }
    const panel = await open(surface);
    const notice = panel.querySelector("[data-run-failure]");
    expect(notice).toHaveTextContent("Check the target branch for the approved commit");
    expect(notice).toHaveTextContent("Record the result");
    expect(notice).not.toHaveTextContent(/refunded|automatically|Merge retry scheduled/i);
    expect(notice).toHaveAttribute("data-run-recovery", outcome === "budget_blocked" ? "budget_blocked" : "no_action");
  });

  it("explains a prohibited merge that was never started without asking for Git evidence", async () => {
    const { api, open } = setup();
    const run = { ...api.state.runs[0]!, status: "failed" as const,
      failure_class: "configuration", failure_reason: "configuration_failed" };
    api.state.runs = [run];
    api.state.runDetail.run = run;
    api.state.runDetail.evidence.failure = { class: "configuration", reason: "configuration_failed" };
    const event = systemEvent(4, "merge.failed");
    Object.assign(event.payload, { outcome: "merge_not_allowed", task_status: "blocked", run_status: "failed",
      failure_class: "configuration", failure_reason: "configuration_failed", attention_reason: "merge_not_allowed" });
    api.state.runEvents = [event];
    const panel = await open("Runs");
    const notice = panel.querySelector("[data-run-failure]");
    expect(notice).toHaveTextContent("No worker started the merge");
    expect(notice).not.toHaveTextContent(/target branch|refunded|automatically/i);
  });

  it.each(["Overview", "Runs"] as const)("replaces the scheduled retry until the original merge can resume in %s", async surface => {
    const { api, open, publish } = setup();
    const panel = await open(surface);
    await waitFor(() => expect(panel.querySelector('[data-run-recovery="merge_retry"]')).toBeVisible());
    await publish(true);
    const hold = await within(panel).findByText("Merge retry on hold");
    expect(hold.closest('[role="status"]')).toHaveTextContent("Check the target branch in Git");
    expect(hold.closest('[role="status"]')).toHaveTextContent("original inputs");
    expect(panel.querySelector("[data-run-failure]")).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Stop run" })).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Cancel task" })).toBeNull();
    await publish(false);
    await waitFor(() => expect(hold).not.toBeInTheDocument());
    expect(panel.querySelector("[data-run-recovery]")).toBeNull();
    expect(within(panel).getByText("Implemented deterministic receipt export.")).toBeVisible();
    expect(api.state.runs).toHaveLength(1);
    expect(api.calls.some(c => ["submitReview", "queueTask", "cancelRun"].includes(c.method))).toBe(false);
  });

  it("uses the stored merge hold on first load, with no event history", async () => {
    const { api, open } = setup();
    api.state.runEvents = [];
    const held = { ...api.state.runs[0]!, merge_evidence_held_at: "2026-12-15T12:06:00.000Z" };
    api.state.runs = [held];
    api.state.runDetail.run = held;
    const panel = await open("Overview");
    expect(within(panel).getByText("Merge retry on hold")).toBeVisible();
    expect(within(panel).queryByRole("button", { name: "Stop run" })).toBeNull();
  });

  it("refreshes the selected run and hides stale evidence when access has been revoked", async () => {
    const { user, api, open } = setup();
    const panel = await open("Runs");
    const summary = within(panel).getByText("Implemented deterministic receipt export.");
    api.getRunDetail = async () => { throw new HubApiError(403, { code: "forbidden", message: "Denied" }); };
    await user.click(within(panel).getByRole("button", { name: "Refresh" }));
    await waitFor(() => expect(summary).not.toBeInTheDocument());
    expect(await within(panel).findByRole("alert")).toBeVisible();
    expect(panel.querySelector("[data-run-events]")).toBeNull();
  });

  it("excludes a deleted task from later paged run snapshots and refetches only surviving runs", async () => {
    const { api, open, bridge, client } = setup();
    const panel = await open("Runs");
    const other = makeRun({ id: "survivor", task_id: "unrelated-task", status: "succeeded" });
    api.state.runs.push(other);
    const reads = api.calls.filter(c => c.method === "getRunDetail").length;
    await act(async () => {
      bridge.apply({ ...systemEvent(4, "unused"), stream_id: `project:${PROJECT_ID}`, type: "task.permanently_deleted",
        resource: { kind: "task", id: TASK_ID, revision: 9 }, payload: { task_id: TASK_ID } });
      await client.refetchQueries({ queryKey: queryKeys.projectRuns(PROJECT_ID) });
    });
    await waitFor(() => expect(panel.querySelector('[data-run-id="survivor"]')).toBeVisible());
    expect(panel.querySelector(`[data-run-id="${RUN_ID}"]`)).toBeNull();
    expect(panel.querySelector("[data-run-summary]")).toBeNull();
    expect(api.calls.filter(c => c.method === "getRunDetail")).toHaveLength(reads);
    expect(client.getQueryData(queryKeys.runEvidence(RUN_ID))).toBeUndefined();
  });

  it("removes a deleted run while a refresh is outstanding, even if the late reply contains it", async () => {
    const { user, api, open, bridge, client } = setup();
    const panel = await open("Runs");
    const stale = structuredClone(api.state.runDetail);
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    api.getRunDetail = async () => { await pending; return stale; };
    api.listProjectRuns = async () => {
      const items = structuredClone(api.state.runs);
      await pending;
      return { items, has_more: false };
    };
    await user.click(within(panel).getByRole("button", { name: "Refresh" }));
    api.state.runs = [];
    await act(async () => {
      bridge.apply({ ...systemEvent(4, "unused"), stream_id: `project:${PROJECT_ID}`, type: "task.deleted",
        resource: { kind: "task", id: TASK_ID, revision: 9 }, payload: { task_id: TASK_ID } });
    });
    await waitFor(() => expect(panel.querySelector("[data-run-summary]")).toBeNull());
    expect(panel.querySelector("[data-run-id]")).toBeNull();
    await act(async () => { finish(); });
    expect(await within(panel).findByText("No runs match the filters.")).toBeVisible();
    expect(client.getQueryData(queryKeys.runEvidence(RUN_ID))).toBeUndefined();
    expect(client.getQueryData(queryKeys.runEvents(RUN_ID))).toBeUndefined();
  });

  it("does not reinstate the previous scheduled retry on an old REST response after the hold", async () => {
    const { client, api, open, publish } = setup();
    const panel = await open("Overview");
    const stale = structuredClone(api.state.runDetail);
    await publish(true);
    await within(panel).findByText("Merge retry on hold");
    api.getRunDetail = async () => stale;
    await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.runEvidence(RUN_ID) }); });
    await waitFor(() => expect(panel.querySelector("[data-run-recovery]")).toBeNull());
    expect(within(panel).getByText("Merge retry on hold")).toBeVisible();
    expect(client.getQueryData(queryKeys.runEvidence(RUN_ID))).toMatchObject({ run: { revision: 4 } });
  });

  it("restarts the first pending evidence request on a merge hold and ignores the earlier result", async () => {
    const { api, mount, user, publish } = setup();
    const stale = structuredClone(api.state.runDetail);
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    let requests = 0;
    api.getRunDetail = async () => {
      if (++requests > 1) return structuredClone(api.state.runDetail);
      await pending;
      return stale;
    };
    mount();
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await waitFor(() => expect(requests).toBe(1));
    await publish(true);
    await act(async () => { finish(); });
    const panel = await screen.findByRole("region", { name: "Overview" });
    expect(await within(panel).findByText("Merge retry on hold")).toBeVisible();
    expect(panel.querySelector("[data-run-recovery]")).toBeNull();
    expect(requests).toBeGreaterThan(1);
  });

  it("keeps Stop run available while a worker progress message refreshes the same run", async () => {
    const { api, open, bridge, client, user } = setup();
    api.state.runEvents = makeRunEvents();
    const panel = await open("Overview");
    const stop = await within(panel).findByRole("button", { name: "Stop run" });
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    api.getRunDetail = async () => { await pending; return structuredClone(api.state.runDetail); };
    api.listRunEvents = async () => { await pending; return structuredClone(api.state.runEvents); };
    await act(async () => {
      bridge.apply({ ...systemEvent(10, "agent.progress"), stream_id: `project:${PROJECT_ID}`,
        actor: { kind: "worker", id: "worker" }, resource: { kind: "run", id: RUN_ID, revision: 3 } });
    });
    await waitFor(() => expect(client.isFetching({ queryKey: queryKeys.runEvents(RUN_ID) })).toBe(1));
    await user.click(stop);
    expect(await screen.findByRole("dialog")).toHaveTextContent("Stop run");
    await act(async () => { finish(); });
    expect(screen.getByRole("dialog")).toHaveTextContent("Stop run");
    expect(api.calls.some(c => c.method === "cancelRun")).toBe(false);
  });

  it("requires a complete run at the revision announced by the server even when both GETs lag", async () => {
    const { user, api, open, publish } = setup();
    const panel = await open("Overview");
    const current = api.getRunDetail;
    const runs = api.listTaskRuns;
    const stale = structuredClone(api.state.runDetail);
    api.getRunDetail = async () => stale;
    api.listTaskRuns = async () => [stale.run];
    await publish(true);
    const error = await within(panel).findByRole("alert");
    expect(panel.querySelector("[data-run-recovery]")).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Stop run" })).toBeNull();
    api.getRunDetail = current;
    api.listTaskRuns = runs;
    await user.click(within(error).getByRole("button", { name: "Retry" }));
    expect(await within(panel).findByText("Merge retry on hold")).toBeVisible();
    expect(within(panel).queryByRole("button", { name: "Cancel task" })).toBeNull();
  });

  it("does not mistake another project's run list for a task with no runs", async () => {
    const { api, open, client } = setup();
    const panel = await open("Overview");
    api.listTaskRuns = async () => [makeRun({ project_id: "another-project" })];
    await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.taskRuns(TASK_ID) }); });
    expect(await screen.findByRole("alert")).toBeVisible();
    expect(panel.querySelector("[data-run-summary]")).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancel task" })).toBeNull();
  });

  it.each(["attachment", "deployment", "decision", "comment"] as const)(
    "refuses a different task's %s on refresh and removes private text", async source => {
      const { api, client, open } = setup();
      const initial = "Original task detail";
      const other = "Different task private detail";
      const file = { ...api.state.runDetail.evidence.artifacts[0]!, filename: initial };
      const summary = await api.getTaskDeployments(TASK_ID);
      summary.checkout_sync_needs_attention = true;
      summary.checkout_sync_message = initial;
      const decision = api.state.feedback.decisions.items[0]!;
      const comment = {
        id: "comment", project_id: PROJECT_ID, target_kind: "task" as const, target_id: TASK_ID,
        author_display_name: "Viewer", body: initial, deleted: false, revision: 1,
        created_at: "2026-12-15T12:06:00.000Z", updated_at: "2026-12-15T12:06:00.000Z",
      };
      if (source === "attachment") api.listProjectArtifacts = async () => ({ items: [{ ...file }], has_more: false });
      if (source === "deployment") api.getTaskDeployments = async () => ({ ...summary });
      if (source === "decision") decision.feedback = initial;
      if (source === "comment") api.state.comments = [comment];
      const panel = await open("Overview");
      await within(panel).findByText(/Original task detail/);
      Object.assign(file, { project_id: "another-project", filename: other });
      Object.assign(summary, { task_id: "another-task", checkout_sync_message: other });
      Object.assign(decision, { task_id: "another-task", feedback: other });
      Object.assign(comment, { target_id: "another-task", body: other });
      const key = source === "attachment" ? queryKeys.taskArtifacts(PROJECT_ID, TASK_ID) :
        source === "comment" ? queryKeys.taskComments(TASK_ID) :
        source === "deployment" ? queryKeys.taskDeployments(TASK_ID) : queryKeys.taskFeedback(TASK_ID);
      await act(async () => { await client.invalidateQueries({ queryKey: key }); });
      await waitFor(() => expect(client.getQueryState(key)?.status).toBe("error"));
      expect(await screen.findByRole("alert")).toBeVisible();
      expect(screen.queryByText(/Original task detail|Different task private detail/)).toBeNull();
      expect(JSON.stringify(client.getQueryData(key))).not.toContain(other);
      if (source === "decision") expect(screen.queryByRole("button", { name: "Split task" })).toBeNull();
    },
  );

  it("discards a deployment badge for another project after refreshing the board", async () => {
    const { api, client, mount } = setup();
    const summary = await api.getTaskDeployments(TASK_ID);
    summary.checkout_sync_needs_attention = true;
    summary.checkout_sync_message = "Original checkout";
    api.state.taskDeployments[TASK_ID] = summary;
    mount();
    await screen.findByTitle("Original checkout");
    Object.assign(summary, { project_id: "other", checkout_sync_message: "Another project's checkout" });
    const key = queryKeys.taskDeployments(TASK_ID);
    await act(async () => { await client.invalidateQueries({ queryKey: key }); });
    await waitFor(() => expect(client.getQueryState(key)?.status).toBe("error"));
    await waitFor(() => expect(screen.queryByTitle("Original checkout")).toBeNull());
    expect(screen.queryByTitle("Another project's checkout")).toBeNull();
    expect(JSON.stringify(client.getQueryData(key))).not.toContain("Another project's checkout");
  });

  it("refuses an approval response that includes another project's submissions", async () => {
    const { api, mount, user } = setup();
    api.listProjectTasks = async () => [makeTask({
      project_id: "elsewhere", status: "backlog", pending_approver_id: "owner", title: "Other project proposal",
    })];
    mount();
    await user.click(await screen.findByRole("tab", { name: "Approvals" }));
    const board = within(screen.getByRole("region", { name: "Board" }));
    expect(await board.findByRole("alert")).toBeVisible();
    expect(board.queryByText("Other project proposal")).toBeNull();
  });

  it("withdraws duplicate approvals instead of listing a submission twice", async () => {
    const { api, mount, user } = setup();
    const row = makeTask({ pending_approver_id: "owner", title: "Repeated proposal" });
    api.listProjectTasks = async () => [row, { ...row }];
    mount();
    await user.click(await screen.findByRole("tab", { name: "Approvals" }));
    const board = within(screen.getByRole("region", { name: "Board" }));
    expect(await board.findByRole("alert")).toBeVisible();
    expect(board.queryAllByText(row.title)).toHaveLength(0);
  });

  it("rejects duplicated run entries before opening evidence or a confirmation", async () => {
    const { api, mount, user } = setup();
    const run = makeRun();
    api.listTaskRuns = async () => [run, { ...run }];
    mount();
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not verify the server response");
    expect(screen.queryByRole("button", { name: "Stop run" })).toBeNull();
    expect(api.calls.some(c => c.method === "getRunDetail")).toBe(false);
  });

  it.each(["wrong project", "revoked access", "invalid snapshot"])(
    "removes the previous board after a refresh with %s and recovers on retry", async failure => {
      const { api, mount, client, user } = setup();
      const get = api.getBoard;
      mount();
      await screen.findByRole("button", { name: /Add receipt PDF export/ });
      api.getBoard = async (...args) => {
        if (failure === "wrong project") {
          const other = await get(...args);
          return { ...other, project_id: "elsewhere", items: other.items.map(item => ({ ...item, title: "Other project card" })) };
        }
        throw failure === "revoked access" ? new HubApiError(403, { code: "forbidden" }) :
          new HubApiError(502, { code: "invalid_server_response" });
      };
      await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.board(PROJECT_ID) }); });
      const board = within(screen.getByRole("region", { name: "Board" }));
      const alert = await board.findByRole("alert");
      expect(board.queryByRole("button", { name: /Add receipt PDF export|Other project card/ })).toBeNull();
      expect(JSON.stringify(client.getQueriesData({ queryKey: queryKeys.board(PROJECT_ID) }))).not.toContain("Other project card");
      api.getBoard = get;
      await user.click(within(alert).getByRole("button", { name: "Retry" }));
      expect(await board.findByRole("button", { name: /Add receipt PDF export/ })).toBeVisible();
    },
  );

  it.each(["wrong project", "revoked access"])(
    "keeps every previous page hidden across filter changes after %s on a cursor", async failure => {
      const { api, mount, client, user } = setup();
      const get = api.getBoard;
      const first = await get(PROJECT_ID, { tab: "queued" });
      const original = first.items.find(card => card.id === TASK_ID)!;
      let finish!: () => void;
      const pending = new Promise<void>(resolve => { finish = resolve; });
      let filterRequested = false;
      api.getBoard = async (id, query) => {
        if (query.q) {
          filterRequested = true;
          await pending;
          return { ...first, items: [{ ...original, title: "Verified replacement" }] };
        }
        if (query.cursor === "third") {
          if (failure === "revoked access") throw new HubApiError(403, { code: "forbidden" });
          return { ...first, project_id: "other", items: [{ ...original, id: "foreign", title: "Other project" }] };
        }
        if (query.cursor) return {
          ...first, items: [{ ...original, id: "second", title: "Private second page" }],
          has_more: true, next_cursor: "third",
        };
        return { ...await get(id, query), has_more: true, next_cursor: "second" };
      };
      mount();
      const board = within(await screen.findByRole("region", { name: "Board" }));
      await user.click(await board.findByRole("button", { name: "Load more" }));
      expect(await board.findByText("Private second page")).toBeVisible();
      await user.click(board.getByRole("button", { name: "Load more" }));
      expect(await board.findByRole("alert")).toBeVisible();
      const old = /Add receipt PDF export|Private second page|Other project/;
      expect(board.queryByRole("button", { name: old })).toBeNull();
      await user.type(board.getByLabelText("Search tasks"), "x");
      await waitFor(() => expect(filterRequested).toBe(true));
      expect(board.queryByRole("button", { name: old })).toBeNull();
      expect(JSON.stringify(client.getQueriesData({ queryKey: queryKeys.board(PROJECT_ID) }))).not.toMatch(old);
      await act(async () => { finish(); });
      expect(await board.findByText("Verified replacement")).toBeVisible();
      expect(board.queryByRole("button", { name: old })).toBeNull();
    },
  );

  it("keeps an edit open if the response acknowledges another task", async () => {
    const { api, open, client, user } = setup();
    const panel = await open("Overview");
    await user.click(within(panel).getByRole("button", { name: "Edit task" }));
    const dialog = within(await screen.findByRole("dialog"));
    const title = dialog.getByLabelText("Title");
    await user.clear(title);
    await user.type(title, "Review the private layout");
    api.updateTask = async () => makeTask({ id: "another-task", title: "Another project's reply", revision: 5 });
    await user.click(dialog.getByRole("button", { name: "Save" }));
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled();
    expect(title).toHaveValue("Review the private layout");
    expect(screen.queryByText("Another project's reply")).toBeNull();
    expect(client.getQueryData(queryKeys.task(TASK_ID))).toEqual(api.state.task);
  });

  it.each([
    ["Stop run", "Stop run", "Stop reason", "run"],
    ["Stop run", "Stop run", "Stop reason", "stop task"],
    ["Approve", "Submit decision", "Review feedback", "decision"],
    ["Approve", "Submit decision", "Review feedback", "reviewer"],
    ["Approve", "Submit decision", "Review feedback", "verdict"],
    ["Split task", "Split task", "Child titles", "child"],
  ] as const)("does not announce %s if the server acknowledges a different %s (%s: %s)", async (button, confirm, label, mismatch) => {
    const { user, api, open, client } = setup();
    if (button === "Approve") {
      api.state.runs = [makeRun()];
      api.state.runDetail = makeRunDetail();
    }
    const panel = await open("Overview");
    const current = api.state.task;
    api.cancelRun = async () => ({ run: makeRun({
      status: "cancelled", id: mismatch === "run" ? "another" : RUN_ID,
      task_id: mismatch === "stop task" ? "another" : TASK_ID,
    }) });
    api.submitReview = async () => ({
      decision: {
        ...api.state.feedback.decisions.items[0]!, source: "human",
        actor_account_id: mismatch === "reviewer" ? "another" : api.state.session.account.id,
        run_id: mismatch === "decision" ? "another" : RUN_ID, task_id: TASK_ID,
        verdict: mismatch === "verdict" ? "reject" : "approve",
      },
      task_status: "done", run_status: "succeeded",
    });
    api.splitTask = async () => ({
      parent: { ...current, revision: current.revision + 1 }, parent_derived_status: "backlog",
      children: [{ key: "first", task: makeTask({ id: "other-child", parent_id: "other-parent" }) }],
    });
    await user.click(await within(panel).findByRole("button", { name: button }));
    const dialog = within(await screen.findByRole("dialog"));
    const field = dialog.getByLabelText(label);
    await user.type(field, "Only this request");
    const submit = dialog.getByRole("button", { name: confirm });
    expect(submit).toBeEnabled();
    await user.click(submit);
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(field).toHaveValue("Only this request");
    expect(submit).toBeDisabled();
    expect(client.getQueryData(queryKeys.task(TASK_ID))).toEqual(current);
  });

  it("holds the open review form as soon as a decision arrives, before its detail refresh returns", async () => {
    const { api, open, user, bridge } = setup();
    const waiting = makeRun();
    api.state.runs = [waiting];
    api.state.runDetail = makeRunDetail({ run: waiting });
    const panel = await open("Overview");
    await user.click(await within(panel).findByRole("button", { name: "Approve" }));
    const dialog = within(await screen.findByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Submit decision" });
    await user.type(dialog.getByLabelText("Review feedback"), "Based on the original evidence");
    expect(submit).toBeEnabled();
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    api.state.runDetail.evidence.review!.awaiting_human = false;
    api.getRunDetail = async () => { await pending; return structuredClone(api.state.runDetail); };
    await act(async () => {
      bridge.apply({ ...systemEvent(4, "unused"), stream_id: `project:${PROJECT_ID}`, type: "review.decision",
        resource: { kind: "review_decision", id: "decision", revision: 1 }, payload: { task_id: TASK_ID, run_id: RUN_ID } });
    });
    await waitFor(() => expect(submit).toBeDisabled());
    await act(async () => { finish(); });
    await waitFor(() => expect(submit).toBeDisabled());
    expect(dialog.getByLabelText("Review feedback")).toHaveValue("Based on the original evidence");
    await user.click(submit);
    expect(api.calls.some(c => c.method === "submitReview")).toBe(false);
  });

  it.each([
    ["Stop run", "Stop run", "Stop reason", "cancelRun", 403],
    ["Cancel task", "Cancel task", null, "cancelTask", 404],
    ["Approve", "Submit decision", "Review feedback", "submitReview", 401],
    ["Split task", "Split task", "Child titles", "splitTask", 403],
    ["Unblock task", "Unblock task", "Unblock reason", "unblockTask", 403],
  ] as const)("keeps %s disabled after the server denies the action", async (button, confirm, label, method, status) => {
    const { user, api, open } = setup();
    if (method === "submitReview") {
      api.state.runs = [makeRun()];
      api.state.runDetail = makeRunDetail();
    }
    if (method === "unblockTask") api.state.task = makeTask({ status: "blocked", needs_attention_reason: "configuration_failure" });
    const panel = await open("Overview");
    let attempts = 0;
    api[method] = async () => {
      attempts++;
      throw new HubApiError(status, { code: status === 401 ? "session_expired" : status === 404 ? "not_found" : "forbidden" });
    };
    await user.click(await within(panel).findByRole("button", { name: button }));
    const dialog = within(await screen.findByRole("dialog"));
    if (label) await user.type(dialog.getByLabelText(label), "Check the latest receipt");
    const submit = dialog.getByRole("button", { name: confirm });
    expect(submit).toBeEnabled();
    await user.click(submit);
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(submit).toBeDisabled();
    if (label) expect(dialog.getByLabelText(label)).toHaveValue("Check the latest receipt");
    await user.click(submit);
    expect(attempts).toBe(1);
  });

  it("does not accept stale snapshots if a merge hold arrives before the first detail", async () => {
    const { api, mount, user, publish } = setup();
    const stale = structuredClone(api.state.runDetail);
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    let requests = 0;
    api.getRunDetail = async () => {
      if (++requests === 1) await pending;
      return stale;
    };
    mount();
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await waitFor(() => expect(requests).toBe(1));
    api.listTaskRuns = async () => [stale.run];
    await publish(true);
    await act(async () => { finish(); });
    const panel = await screen.findByRole("region", { name: "Overview" });
    expect(await within(panel).findByRole("alert")).toBeVisible();
    expect(panel.querySelector("[data-run-summary]")).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Stop run" })).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Cancel task" })).toBeNull();
    api.getRunDetail = async () => structuredClone(api.state.runDetail);
    await user.click(within(panel).getByRole("button", { name: "Retry" }));
    expect(await within(panel).findByText("Merge retry on hold")).toBeVisible();
  });

  it("hides destructive actions and offers a retry if refreshing run evidence fails", async () => {
    const { api, open, client, user } = setup();
    const panel = await open("Overview");
    const get = api.getRunDetail;
    api.getRunDetail = async () => { throw new HubApiError(403, { code: "forbidden" }); };
    await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.runEvidence(RUN_ID) }); });
    const error = await within(panel).findByRole("alert");
    expect(within(panel).queryByRole("button", { name: "Cancel task" })).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Stop run" })).toBeNull();
    expect(panel.querySelector("[data-run-summary]")).toBeNull();
    api.getRunDetail = get;
    await user.click(within(error).getByRole("button", { name: "Retry" }));
    expect(await within(panel).findByText("Implemented deterministic receipt export.")).toBeVisible();
    expect(within(panel).getByRole("button", { name: "Cancel task" })).toBeVisible();
  });

  it("rejects foreign artifacts in a matching evidence response", async () => {
    const { api, open, client } = setup();
    const panel = await open("Runs");
    const artifact = api.state.runDetail.evidence.artifacts[0]!;
    artifact.project_id = "another-project";
    artifact.filename = "foreign.txt";
    await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.runEvidence(RUN_ID) }); });
    await waitFor(() => expect(panel.querySelector("[data-run-summary]")).toBeNull());
    expect(within(panel).queryByText("foreign.txt")).toBeNull();
    expect(within(panel).getByRole("alert")).toBeVisible();
  });

  it("drops a previous filter's delayed page and selection after applying a new run filter", async () => {
    const { user, api, open } = setup();
    let finish!: (page: RunPage) => void;
    const more = new Promise<RunPage>(resolve => { finish = resolve; });
    api.listProjectRuns = async (_project, options) => {
      if (options?.cursor) return more;
      if (options?.status) return { items: [], has_more: false };
      return { items: api.state.runs, has_more: true, next_cursor: "old-filter" };
    };
    const panel = await open("Runs");
    await user.click(within(panel).getByRole("button", { name: "Load more runs" }));
    await user.selectOptions(within(panel).getByLabelText("Status"), "failed");
    await user.click(within(panel).getByRole("button", { name: "Apply filters" }));
    await within(panel).findByText("No runs match the filters.");
    await act(async () => { finish({ items: [makeRun({ id: "old", attempt_number: 9 })], has_more: false }); });
    expect(within(panel).queryByRole("button", { name: /Attempt 9/ })).toBeNull();
    expect(panel.querySelector("[data-run-summary]")).toBeNull();
    expect(within(panel).getByText("No runs match the filters.")).toBeVisible();
  });

  it("rejects a run detail attached to a different project even if the run ID matches", async () => {
    const { api, user, open, client } = setup();
    const panel = await open("Overview");
    const summary = within(panel).getByText("Implemented deterministic receipt export.");
    api.state.runDetail.run.project_id = "another-project";
    await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.runEvidence(RUN_ID) }); });
    await waitFor(() => expect(summary).not.toBeInTheDocument());
    expect(within(panel).queryByRole("button", { name: "Stop run" })).toBeNull();
    expect(within(panel).getByRole("alert")).toBeVisible();
    await user.click(within(panel).getByRole("button", { name: /Back to board/ }));
    expect(await screen.findByText("Add receipt PDF export")).toBeVisible();
  });
});
