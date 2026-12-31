import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";

import { queryKeys } from "../src/lib/events/reconcile";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { TaskComments } from "../src/modules/hub/TaskComments";
import type { CommentView } from "../src/modules/hub/types";
import { createFakeHubApi, PROJECT_ID, TASK_ID } from "./p6_03_fakes";

const initial = { projectId: PROJECT_ID, taskId: TASK_ID, currentAccountId: "owner" };

function rows(scope = initial, prefix = "Original"): CommentView[] {
  return ["A", "B"].map(id => ({
    id, project_id: scope.projectId, target_kind: "task", target_id: scope.taskId,
    author_account_id: scope.currentAccountId, author_display_name: "Author",
    body: `${prefix} ${id}`, deleted: false, revision: 1,
    created_at: "2026-12-16T10:00:00Z", updated_at: "2026-12-16T10:00:00Z",
  }));
}

async function setup() {
  const api = createFakeHubApi({ state: { comments: rows() } });
  const client = new QueryClient();
  const user = userEvent.setup({ delay: null });
  const view = (scope: typeof initial) => (
    <QueryClientProvider client={client}>
      <HubI18nProvider locale="en">
        <TaskComments api={api} {...scope} canComment canModerate={false} />
      </HubI18nProvider>
    </QueryClientProvider>
  );
  const { rerender } = render(view(initial));
  await screen.findByText("Original A");
  const edit = (body: string) => within(screen.getByText(body).closest("li")!)
    .getByRole("button", { name: "Edit" });
  await user.click(edit("Original A"));
  const field = screen.getByLabelText("Edit comment");
  fireEvent.change(field, { target: { value: "  Private draft  " } });
  const save = screen.getByRole("button", { name: "Save" });
  const cancel = screen.getByRole("button", { name: "Cancel" });
  return { api, client, user, edit, field, save, cancel, switchTo: (scope: typeof initial) => rerender(view(scope)) };
}

it("requires explicit cancellation before editing B and never submits the discarded draft", async () => {
  const { api, user, edit, cancel } = await setup();
  await user.click(edit("Original B"));
  expect(screen.getByLabelText("Edit comment")).toHaveValue("  Private draft  ");
  expect(edit("Original B")).toBeDisabled();
  await user.click(cancel);
  await user.click(edit("Original B"));
  expect(screen.getByLabelText("Edit comment")).toHaveValue("Original B");
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  await user.click(edit("Original A"));
  expect(screen.getByLabelText("Edit comment")).toHaveValue("Original A");
  expect(api.state.comments).toEqual(rows());
  expect(api.calls.map(call => call.method)).toEqual(["listTaskComments"]);
});

it("locks the submitted text, retains it on failure and saves only A on retry", async () => {
  const { api, user, edit, field, save, cancel } = await setup();
  let fail!: () => void;
  const pending = new Promise<CommentView>((_, reject) => { fail = () => reject(new Error("offline")); });
  const update = vi.spyOn(api, "updateComment").mockReturnValueOnce(pending);
  await user.click(save);
  expect(field).toHaveAttribute("readonly");
  await user.type(field, "extra");
  expect(field).toHaveValue("  Private draft  ");
  expect(cancel).toBeDisabled();
  expect(save).toBeDisabled();
  expect(edit("Original B")).toBeDisabled();
  expect(api.state.comments).toEqual(rows());
  await act(async () => fail());
  expect(screen.getByRole("alert")).toBeVisible();
  expect(field).toHaveValue("  Private draft  ");
  await user.click(save);
  expect(await screen.findByText("Private draft")).toBeVisible();
  expect(update.mock.calls).toEqual(Array(2).fill(["A", { body: "Private draft" }]));
  expect(api.state.comments).toEqual([
    expect.objectContaining({ id: "A", body: "Private draft", revision: 2 }), rows()[1],
  ]);
  expect(edit("Original B")).toBeEnabled();
});

it.each(["taskId", "projectId", "currentAccountId"] as const)(
  "isolates a fresh editor from a late save after changing %s", async key => {
    const { api, client, user, edit, save, switchTo } = await setup();
    let finish!: (row: CommentView) => void;
    const pending = new Promise<CommentView>(resolve => { finish = resolve; });
    const update = vi.spyOn(api, "updateComment").mockReturnValueOnce(pending);
    await user.click(save);
    const next = { ...initial, [key]: "other" };
    api.state.comments = rows(next, "Next");
    switchTo(next);
    expect(screen.queryByText("Original B")).toBeNull();
    await screen.findByText("Next A");
    expect(screen.queryByLabelText("Edit comment")).toBeNull();
    expect(screen.queryByDisplayValue("  Private draft  ")).toBeNull();
    const list = vi.spyOn(api, "listTaskComments");
    await user.click(edit("Next A"));
    const fresh = screen.getByLabelText("Edit comment");
    expect(fresh).toHaveValue("Next A");
    fireEvent.change(fresh, { target: { value: "New draft" } });
    await act(async () => finish({ ...rows()[0]!, body: "Private draft", revision: 2 }));
    expect(document.querySelector("[data-comment-notice]")).toBeNull();
    expect(screen.getByLabelText("Edit comment")).toHaveValue("New draft");
    expect(update.mock.calls).toEqual([["A", { body: "Private draft" }]]);
    expect(list).not.toHaveBeenCalled();
    expect(client.getQueryData(queryKeys.taskComments(next.taskId))).toEqual(rows(next, "Next"));
    expect(api.state.comments).toEqual(rows(next, "Next"));
  },
);
