import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { CommentThread } from "../src";

const scope = { projectId: "p", targetKind: "round", targetId: "r" } as const;
const parent = {
  id: "p1", project_id: "p", target_kind: "round", target_id: "r",
  author_display_name: "Ana", created_at: "2026-01-02T10:30:00Z",
  body: "<img src=x>\n**text**", deleted: false,
};
const child = { ...parent, id: "c1", parent_id: parent.id, body: "Answer", author_display_name: "Tom" };

it("links a reply to its exact parent by keyboard and renders localized plain text", async () => {
  const user = userEvent.setup();
  const onReply = vi.fn();
  render(<CommentThread {...scope} locale="cs" comments={[child, parent]} onReply={onReply} />);
  const list = screen.getByRole("list");
  expect(list).toHaveAttribute("lang", "cs");
  const item = screen.getByText("Answer").closest("li")!;
  expect(item).toHaveClass("ms-4");
  expect(item.querySelector("time")).toHaveAttribute("datetime", parent.created_at);
  expect(list.querySelector("img")).toBeNull();
  const body = screen.getByText(/<img/);
  expect(body).toHaveClass("whitespace-pre-wrap", "text-primary");
  await user.tab();
  expect(within(item).getByRole("button", { name: /Odpověď na.*Ana/ })).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(body.closest("li")).toHaveFocus();
  await user.tab();
  await user.keyboard("{Enter}");
  expect(onReply.mock.calls[0]?.[0]).toEqual(parent);
});

it("omits foreign rows, deleted content and actions while keeping orphaned replies readable", () => {
  const renderActions = vi.fn(() => <span>Action</span>);
  const comments = [
    { ...parent, deleted: true, body: "private deleted" }, child,
    { ...child, id: "orphan", parent_id: "other", body: "Visible" },
    { ...parent, id: "other", project_id: "foreign", body: "private project" },
    { ...parent, id: "x", target_kind: "task", body: "private kind" },
    { ...parent, id: "y", target_id: "different", body: "private target" },
  ];
  render(<CommentThread {...scope} comments={comments} renderActions={renderActions} onReply={vi.fn()} />);
  expect(screen.getAllByRole("listitem")).toHaveLength(3);
  expect(document.body).not.toHaveTextContent("private");
  expect(screen.getByText("Comment deleted").closest("li")!.querySelector("button")).toBeNull();
  expect(screen.getByText("Reply to a deleted comment")).toBeVisible();
  expect(screen.getByText("Parent comment unavailable")).toBeVisible();
  expect(renderActions).toHaveBeenCalledTimes(2);
});

it("shows loading, failure and empty states without stale text and supports read-only lists", () => {
  const props = { ...scope, comments: [parent] };
  const { rerender } = render(<CommentThread {...props} state="loading" />);
  expect(screen.getByRole("status")).toHaveTextContent("Loading");
  expect(screen.queryByText(/<img/)).toBeNull();
  rerender(<CommentThread {...props} state="error" locale="cs" />);
  expect(screen.getByRole("alert")).toHaveTextContent("nepodařilo");
  expect(screen.queryByText(/<img/)).toBeNull();
  rerender(<CommentThread {...props} comments={[]} />);
  expect(screen.getByText("No comments yet.")).toBeVisible();
  rerender(<CommentThread {...props} />);
  expect(screen.queryByRole("button")).toBeNull();
  const onReply = vi.fn();
  rerender(<CommentThread {...props} onReply={onReply} replyDisabled />);
  fireEvent.click(screen.getByRole("button", { name: "Reply" }));
  expect(onReply).not.toHaveBeenCalled();
});
