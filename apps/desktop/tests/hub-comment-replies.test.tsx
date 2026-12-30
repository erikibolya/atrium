import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { queryKeys } from "../src/lib/events/reconcile";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { TaskComments } from "../src/modules/hub/TaskComments";
import type { CommentView } from "../src/modules/hub/types";
import { createFakeHubApi, makeSession, PROJECT_ID, TASK_ID } from "./p6_03_fakes";

const account = makeSession().account.id;
const parent: CommentView = {
  id: "a", project_id: PROJECT_ID, target_kind: "task", target_id: TASK_ID,
  author_account_id: "other", author_display_name: "Ana", body: "First", deleted: false,
  created_at: "2026-01-02T10:30:00Z", updated_at: "2026-01-02T10:30:00Z", revision: 1,
};
const own = { ...parent, id: "b", author_account_id: account, body: "Second" };
const button = (name: string) => screen.getByRole("button", { name });
const rowButton = (text: string, name: string) =>
  within(screen.getByText(text).closest("li")!).getByRole("button", { name });
const field = () => screen.getByLabelText("Reply to Ana");
const change = (element: HTMLElement, value: string) => fireEvent.change(element, { target: { value } });
const key = queryKeys.taskComments(TASK_ID);

async function setup() {
  const api = createFakeHubApi({ state: { comments: [parent, own] } });
  const client = new QueryClient();
  const user = userEvent.setup({ delay: null });
  const view = (currentAccountId = account, canComment = true) => (
    <QueryClientProvider client={client}>
      <HubI18nProvider locale="en">
        <TaskComments api={api} projectId={PROJECT_ID} taskId={TASK_ID}
          currentAccountId={currentAccountId} canComment={canComment} canModerate={false} />
      </HubI18nProvider>
    </QueryClientProvider>
  );
  const { rerender } = render(view());
  await screen.findByText("First");
  const reply = rowButton("First", "Reply");
  return { api, client, user, reply, switchTo: (id: string, allowed = true) => rerender(view(id, allowed)) };
}

it("persists the selected parent and preserves a separate top-level draft", async () => {
  const { api, client, user, reply } = await setup();
  change(screen.getByLabelText("Add a comment"), "original draft");
  await user.click(reply);
  expect(field()).toHaveFocus();
  expect(field()).toHaveValue("");
  change(field(), "  <b>reply</b>  ");
  expect(rowButton("Second", "Reply")).toBeDisabled();
  expect(rowButton("Second", "Edit")).toBeDisabled();
  await user.click(button("Post reply"));
  const item = (await screen.findByText("<b>reply</b>")).closest("li")!;
  expect(item.querySelector("b")).toBeNull();
  expect(within(item).getByRole("button", { name: "Reply to Ana" })).toBeVisible();
  expect(api.state.comments[0]).toMatchObject({ parent_id: "a", body: "<b>reply</b>" });
  expect(screen.getByLabelText("Add a comment")).toHaveValue("original draft");
  await user.click(button("Post comment"));
  await waitFor(() => expect(client.getQueryData(key)).toEqual(api.state.comments));
  expect(api.calls.filter(c => c.method === "createTaskComment").map(c => c.args)).toEqual([
    [TASK_ID, { parent_id: "a", body: "<b>reply</b>" }], [TASK_ID, { body: "original draft" }],
  ]);
});

it("never replaces an edit; explicit reply cancellation returns focus without moving text", async () => {
  const { user, reply } = await setup();
  await user.click(rowButton("Second", "Edit"));
  change(screen.getByLabelText("Edit comment"), "private");
  expect(reply).toBeDisabled();
  await user.click(button("Cancel"));
  await user.click(reply);
  change(field(), "draft");
  await user.click(button("Discard reply"));
  expect(reply).toHaveFocus();
  expect(screen.getByLabelText("Add a comment")).toHaveValue("");
});

it.each(["deleted", "missing", "edited"] as const)("retains unsent text but blocks a %s parent", async state => {
  const { user, api, client, reply } = await setup();
  await user.click(reply);
  change(field(), "draft");
  api.state.comments = state === "missing" ? [own] :
    [{ ...parent, deleted: state === "deleted", revision: 2, body: "changed" }, own];
  await act(async () => { await client.invalidateQueries({ queryKey: key }); });
  expect(await screen.findByRole("alert")).toHaveTextContent(/parent comment/i);
  expect(screen.getByDisplayValue("draft")).toBeVisible();
  expect(button("Post reply")).toBeDisabled();
  if (state === "deleted") expect(screen.queryByText("changed")).toBeNull();
  expect(api.calls.every(call => call.method === "listTaskComments")).toBe(true);
});

it("locks pending replies, retains failures and rejects another parent's receipt", async () => {
  const { user, api, client, reply } = await setup();
  let fail!: () => void;
  const request = vi.spyOn(api, "createTaskComment")
    .mockReturnValueOnce(new Promise((_, reject) => { fail = () => reject(new Error("offline")); }))
    .mockResolvedValueOnce({ ...own, id: "c", parent_id: "b", body: "wrong" });
  await user.click(reply);
  change(field(), "  draft  ");
  await user.click(button("Post reply"));
  expect(field()).toHaveAttribute("readonly");
  expect(button("Discard reply")).toBeDisabled();
  await act(async () => fail());
  expect(field()).toHaveValue("  draft  ");
  await user.click(button("Post reply"));
  expect(button("Post reply")).toBeDisabled();
  expect(screen.queryByText("wrong")).toBeNull();
  expect(field()).toHaveValue("  draft  ");
  expect(client.getQueryData(key)).toEqual([parent, own]);
  expect(request.mock.calls).toEqual(Array(2).fill([TASK_ID, { body: "draft", parent_id: "a" }]));
});

it("isolates pending replies after account changes and hides actions without permission", async () => {
  const { user, api, client, reply, switchTo } = await setup();
  let finish!: (row: CommentView) => void;
  vi.spyOn(api, "createTaskComment").mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
  await user.click(reply);
  change(field(), "old");
  await user.click(button("Post reply"));
  api.state.comments = [{ ...parent, body: "Next" }];
  switchTo("next");
  await screen.findByText("Next");
  await user.click(rowButton("Next", "Reply"));
  change(field(), "fresh");
  await act(async () => finish({ ...own, id: "c", parent_id: "a", body: "old" }));
  expect(field()).toHaveValue("fresh");
  expect(client.getQueryData(key)).toEqual(api.state.comments);
  switchTo("next", false);
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(screen.queryByRole("button", { name: "Reply" })).toBeNull();
});

it("does not revive a reply deleted before its create receipt arrives", async () => {
  const { user, api, client, reply } = await setup();
  let finish!: (row: CommentView) => void;
  vi.spyOn(api, "createTaskComment").mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
  await user.click(reply);
  change(field(), "late");
  await user.click(button("Post reply"));
  const receipt = { ...own, id: "c", parent_id: "a", body: "late" };
  const deleted = { ...receipt, revision: 2, deleted: true, body: undefined };
  await act(async () => { client.setQueryData(key, [deleted, parent, own]); });
  vi.spyOn(api, "listTaskComments").mockReturnValueOnce(new Promise(() => {}));
  await act(async () => finish(receipt));
  expect(client.getQueryData(key)).toEqual([deleted, parent, own]);
  expect(screen.queryByText("late")).toBeNull();
});

it("keeps a newer deletion when a pending edit returns", async () => {
  const { user, api, client } = await setup();
  let finish!: (row: CommentView) => void;
  vi.spyOn(api, "updateComment").mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
  await user.click(rowButton("Second", "Edit"));
  change(screen.getByLabelText("Edit comment"), "late edit");
  await user.click(button("Save"));
  const deleted = { ...own, revision: 3, deleted: true, body: undefined };
  await act(async () => { client.setQueryData(key, [parent, deleted]); });
  vi.spyOn(api, "listTaskComments").mockReturnValueOnce(new Promise(() => {}));
  await act(async () => finish({ ...own, revision: 2, body: "late edit" }));
  expect(client.getQueryData(key)).toEqual([parent, deleted]);
  expect(screen.queryByText("late edit")).toBeNull();
});

it("rejects an edit receipt that moves a reply to another thread", async () => {
  const { user, api, client } = await setup();
  const nested = { ...own, parent_id: parent.id };
  await act(async () => { client.setQueryData(key, [parent, nested]); });
  await screen.findByRole("button", { name: "Reply to Ana" });
  vi.spyOn(api, "updateComment").mockResolvedValueOnce({ ...own, revision: 2, body: "moved" });
  await user.click(rowButton("Second", "Edit"));
  change(screen.getByLabelText("Edit comment"), "draft");
  await user.click(button("Save"));
  expect(screen.getByRole("alert")).toBeVisible();
  expect(screen.getByLabelText("Edit comment")).toHaveValue("draft");
  expect(client.getQueryData(key)).toEqual([parent, nested]);
});
