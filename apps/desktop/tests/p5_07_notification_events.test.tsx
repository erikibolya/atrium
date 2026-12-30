import { QueryClient, QueryClientProvider, QueryObserver } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it, onTestFinished, vi } from "vitest";
import { RealtimeStreamClient } from "../src/lib/events/client";
import { createRealtimeQueryBridge, queryKeys } from "../src/lib/events/reconcile";
import { HubModule } from "../src/modules/hub";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { TaskComments } from "../src/modules/hub/TaskComments";
import type { CommentView } from "../src/modules/hub/types";
import { createFakeHubApi, PROJECT_ID, TASK_ID, TEAM_ID } from "./p6_03_fakes";

const time = "2026-12-30T12:00:00Z";
function connect(client: QueryClient) {
  const bridge = createRealtimeQueryBridge(client);
  let chunk!: (frame: string) => void;
  const stream = new RealtimeStreamClient({
    profileId: "test", streamKey: `project:${PROJECT_ID}`, path: `/api/v1/projects/${PROJECT_ID}/events`,
    snapshot: { fetch: async () => ({ snapshot: null, asOfSeq: 1 }), apply: () => {} },
    transport: { async open(_, handlers) {
      chunk = frame => handlers.onChunk(frame);
      return () => {};
    } },
    onEvent: event => bridge.apply(event),
  });
  stream.start();
  onTestFinished(() => stream.stop());
  return async (seq: number, type: string, resource: object, payload: object) => {
    await waitFor(() => expect(chunk).toBeTypeOf("function"));
    const event = {
      id: `event-${seq}`, seq, stream_id: `project:${PROJECT_ID}`, type, version: 1,
      project_id: PROJECT_ID, occurred_at: time, actor: { kind: "user", id: "another" },
      resource, payload,
    };
    await act(async () => chunk(`id: ${seq}\nevent: ${type}\ndata: ${JSON.stringify(event)}\n\n`));
  };
}

it("reconciles proof and STOP from REST without widening a team board or touching another project", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } });
  const api = createFakeHubApi();
  const send = connect(client);
  render(<HubModule api={api} queryClient={client} selectedProjectId={PROJECT_ID}
    preferencesCache={{ load: () => null, save: () => {}, clear: () => {} }} />);
  const title = "Add receipt PDF export";
  await screen.findByText(title);
  const filter = screen.getByRole("combobox", { name: "Team filter" });
  fireEvent.change(filter, { target: { value: TEAM_ID } });
  await screen.findByText(title);
  const other = [queryKeys.board("other"), queryKeys.needsAttention("other")];
  for (const key of other) client.setQueryData(key, {});
  const card = api.state.board.items.find(row => row.title === title)!;
  const before = api.calls.length;
  api.state.needsAttention = { count: 0, items: [] };
  await send(2, "proof.confirmed", { kind: "round", id: "round" }, {
    task_id: card.id, round_id: "round", actor_account_id: "another", acknowledgement_only: true,
  });
  const badge = () => document.querySelector("[data-board-tab='attention']");
  await waitFor(() => expect(badge()).toHaveAttribute("data-tab-count", "0"));
  expect(api.calls.slice(before).some(call => call.method === "getBoard")).toBe(true);
  expect(screen.getByText(title)).toBeVisible();
  for (const key of other) expect(client.getQueryState(key)?.isInvalidated).toBe(false);
  const resource = { kind: "task", id: card.id, revision: card.revision + 1 };
  await send(3, "task.status_changed", resource, { to_status: "cancelled" });
  client.setQueryData(queryKeys.needsAttention("other"), {});
  api.state.board.items = api.state.board.items.filter(row => row.id !== card.id);
  await send(4, "task.stop_requested", resource, {
    task_id: card.id, reason: "human_request", cancelled_command_count: 1, cancelled_run_count: 0,
  });
  await waitFor(() => expect(screen.queryByText(title)).toBeNull());
  expect(filter).toHaveValue(TEAM_ID);
  for (const call of api.calls.slice(before).filter(call => call.method === "getBoard")) {
    expect(call.args[1]).toMatchObject({ team_id: TEAM_ID });
  }
  for (const key of other) expect(client.getQueryState(key)?.isInvalidated).toBe(false);
});

it("handles STOP even when a status event already recorded the same task revision", async () => {
  const client = new QueryClient();
  const send = connect(client);
  const resource = { kind: "task", id: TASK_ID, revision: 5 };
  await send(2, "task.status_changed", resource, { to_status: "cancelled" });
  const keys = [[...queryKeys.board(PROJECT_ID), { team_id: TEAM_ID }],
    [...queryKeys.needsAttention(PROJECT_ID), "scope"], queryKeys.taskRuns(TASK_ID)];
  for (const key of keys) client.setQueryData(key, []);
  await send(3, "task.stop_requested", resource, {
    task_id: TASK_ID, reason: "human_request", cancelled_command_count: 1, cancelled_run_count: 0,
  });
  for (const key of keys) expect(client.getQueryState(key)?.isInvalidated).toBe(true);
});

it("discards initial board and attention responses that predate a confirmation", async () => {
  const client = new QueryClient();
  const send = connect(client);
  const keys = [[...queryKeys.board(PROJECT_ID), { team_id: TEAM_ID }, "scope"],
    [...queryKeys.needsAttention(PROJECT_ID), "scope"]];
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  for (const queryKey of keys) {
    const observer = new QueryObserver(client, {
      queryKey, queryFn: vi.fn(async () => "current").mockImplementationOnce(async () => {
        await pending;
        return "stale";
      }),
    });
    onTestFinished(observer.subscribe(() => {}));
  }
  await send(2, "proof.confirmed", { kind: "round", id: "round" }, {
    task_id: TASK_ID, round_id: "round", actor_account_id: "another", acknowledgement_only: true,
  });
  release();
  await waitFor(() => expect(client.isFetching()).toBe(0));
  for (const key of keys) expect(client.getQueryData(key)).toBe("current");
});

it("restarts the initial task thread GET on comment.created and ignores the late old page", async () => {
  const client = new QueryClient();
  const send = connect(client);
  const api = createFakeHubApi();
  let resolve!: (rows: CommentView[]) => void;
  const list = vi.spyOn(api, "listTaskComments").mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  render(<QueryClientProvider client={client}><HubI18nProvider locale="en">
    <TaskComments api={api} projectId={PROJECT_ID} taskId={TASK_ID}
      currentAccountId="me" canComment canModerate={false} />
  </HubI18nProvider></QueryClientProvider>);
  const target = { target_kind: "task", target_id: TASK_ID } as const;
  api.state.comments = [{
    ...target, id: "c", project_id: PROJECT_ID, author_account_id: "another", author_display_name: "Ana",
    body: "Remote reply", deleted: false, created_at: time, updated_at: time, revision: 1,
  }];
  const resource = { kind: "comment", id: "c", revision: 1 };
  await send(2, "comment.created", resource, { ...target, comment_id: "c", parent_id: null });
  expect(list).toHaveBeenCalledTimes(2);
  await screen.findByText("Remote reply");
  await act(async () => resolve([]));
  expect(client.getQueryData(queryKeys.taskComments(TASK_ID))).toEqual(api.state.comments);
  await send(3, "comment.created", { ...resource, id: "r" }, {
    ...target, target_kind: "round", comment_id: "r", parent_id: null,
  });
  expect(list).toHaveBeenCalledTimes(2);
  expect(screen.getByText("Remote reply")).toBeVisible();
});
