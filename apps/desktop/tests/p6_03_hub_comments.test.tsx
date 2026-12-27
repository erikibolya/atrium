import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient } from "@tanstack/react-query";

import { HubModule, createFetchTransport, createHubApi } from "../src/modules/hub";
import { queryKeys } from "../src/lib/events/reconcile";
import { HubApiError } from "../src/modules/hub/types";
import type { CommentView, AccountPreferencesView, PreferencesCache } from "../src/modules/hub/types";
import { createFakeHubApi, makeSession, PROJECT_ID, TASK_ID } from "./p6_03_fakes";

const OWN_ACCOUNT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99";
const OTHER_ACCOUNT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e98";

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

function makeComment(overrides: Partial<CommentView> = {}): CommentView {
  return {
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9c01",
    project_id: PROJECT_ID,
    target_kind: "task",
    target_id: TASK_ID,
    author_account_id: OWN_ACCOUNT_ID,
    author_display_name: "Erik Tester",
    body: "Please keep the receipt totals aligned.",
    deleted: false,
    created_at: "2026-12-16T10:00:00.000Z",
    updated_at: "2026-12-16T10:00:00.000Z",
    revision: 1,
    ...overrides,
  };
}

async function openTask(
  api: ReturnType<typeof createFakeHubApi>,
  user: ReturnType<typeof userEvent.setup>,
  queryClient?: QueryClient,
): Promise<HTMLElement> {
  render(<HubModule api={api} queryClient={queryClient} preferencesCache={memoryCache()} />);
  await screen.findByText("Add receipt PDF export");
  await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
  await screen.findByRole("region", { name: "Overview" });
  const panel = document.querySelector('[data-hub-comments="true"]') as HTMLElement;
  expect(panel).not.toBeNull();
  return panel;
}

describe("Hub comments API routes", () => {
  it("uses the exact task comment, edit and delete endpoints", async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    const comment = makeComment({ body: "Existing comment" });
    const created = makeComment({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9c02", body: "New comment" });
    const updated = makeComment({ body: "Edited comment", edited_at: "2026-12-16T11:00:00.000Z", revision: 2 });
    const deleted = makeComment({ body: undefined, deleted: true, revision: 3 });
    const fetchImpl = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? "GET";
      const body = init?.body ? JSON.parse(String(init.body)) : undefined;
      calls.push({ url, method, body });
      if (method === "GET" && url.includes("/api/v1/tasks/")) {
        return new Response(JSON.stringify({ items: [comment], has_more: false }), { status: 200 });
      }
      if (method === "POST") {
        return new Response(JSON.stringify(created), { status: 200 });
      }
      if (method === "PATCH") {
        return new Response(JSON.stringify(updated), { status: 200 });
      }
      return new Response(JSON.stringify(deleted), { status: 200 });
    });
    const api = createHubApi(
      createFetchTransport({
        baseUrl: "https://atrium.example.test",
        fetchImpl: fetchImpl as unknown as typeof fetch,
        headers: async () => ({ "X-CSRF-Token": "csrf-token" }),
      }),
    );

    const list = await api.listTaskComments(TASK_ID);
    expect(list.map((item) => item.id)).toEqual([comment.id]);
    expect(calls[0]).toMatchObject({
      method: "GET",
      url: `https://atrium.example.test/api/v1/tasks/${TASK_ID}/comments?limit=50`,
    });

    const newComment = await api.createTaskComment(TASK_ID, { body: "New comment" });
    expect(newComment.body).toBe("New comment");
    expect(calls[1]).toMatchObject({
      method: "POST",
      url: `https://atrium.example.test/api/v1/tasks/${TASK_ID}/comments`,
      body: { body: "New comment" },
    });

    await api.createTaskComment(TASK_ID, { body: "Reply", parent_id: comment.id });
    expect(calls[2]?.body).toEqual({ body: "Reply", parent_id: comment.id });

    const edited = await api.updateComment(comment.id, { body: "Edited comment" });
    expect(edited.edited_at).toBeDefined();
    expect(calls[3]).toMatchObject({
      method: "PATCH",
      url: `https://atrium.example.test/api/v1/comments/${comment.id}`,
      body: { body: "Edited comment" },
    });

    const removed = await api.deleteComment(comment.id);
    expect(removed.deleted).toBe(true);
    expect(removed.body).toBeUndefined();
    expect(calls[4]).toMatchObject({
      method: "DELETE",
      url: `https://atrium.example.test/api/v1/comments/${comment.id}`,
    });
  });
});

describe("Hub task comments panel", () => {
  it("does not restore a discarded thread when an old post finally returns", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi();
    const client = new QueryClient();
    const panel = within(await openTask(api, user, client));
    await panel.findByText("No comments yet.");
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    const send = api.createTaskComment;
    api.createTaskComment = async (...args) => { await pending; return send(...args); };
    await user.type(panel.getByLabelText("Add a comment"), "Pending text");
    await user.click(panel.getByRole("button", { name: "Post comment" }));
    await act(async () => { client.removeQueries({ queryKey: queryKeys.task(TASK_ID) }); });
    await waitFor(() => expect(screen.queryByRole("region", { name: "Comments" })).toBeNull());
    const key = queryKeys.taskComments(TASK_ID);
    client.removeQueries({ queryKey: key });
    await act(async () => { finish(); });
    expect(api.state.comments[0]?.body).toBe("Pending text");
    expect(client.getQueryData(key)).toBeUndefined();
  });

  it("does not insert another target's reply and keeps the text available", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi();
    const client = new QueryClient();
    const panel = within(await openTask(api, user, client));
    await panel.findByText("No comments yet.");
    api.createTaskComment = async () => makeComment({ target_kind: "run", body: "Wrong target" });
    await user.type(panel.getByLabelText("Add a comment"), "My draft");
    await user.click(panel.getByRole("button", { name: "Post comment" }));
    expect(await panel.findByRole("alert")).toBeVisible();
    expect(panel.getByLabelText("Add a comment")).toHaveValue("My draft");
    expect(client.getQueryData(queryKeys.taskComments(TASK_ID))).toEqual([]);
    expect(panel.queryByText("Wrong target")).toBeNull();
  });

  it.each(["post", "edit", "delete"] as const)("prevents another %s after losing comment rights", async action => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { comments: [makeComment({ body: "Original" })] } });
    const panel = within(await openTask(api, user));
    await panel.findByText("Original");
    let attempts = 0;
    const fail = async () => {
      attempts++;
      throw new HubApiError(403, { code: "forbidden" });
    };
    api.createTaskComment = api.updateComment = api.deleteComment = fail;
    if (action !== "post") await user.click(panel.getByRole("button", { name: action === "edit" ? "Edit" : "Delete" }));
    const field = action === "delete" ? null : panel.getByLabelText(action === "post" ? "Add a comment" : "Edit comment");
    if (field) {
      await user.clear(field);
      await user.type(field, "Unsent draft");
    }
    const area = action === "delete" ? within(await screen.findByRole("dialog")) : panel;
    const submit = area.getByRole("button", {
      name: action === "post" ? "Post comment" : action === "edit" ? "Save" : "Delete comment",
    });
    await user.click(submit);
    expect(await area.findByRole("alert")).toBeVisible();
    if (field) expect(field).toHaveValue("Unsent draft");
    expect(submit).toBeDisabled();
    await user.click(submit);
    expect(attempts).toBe(1);
    expect(api.state.comments[0]?.body).toBe("Original");
  });

  it("renders comments as plain bounded text with deleted tombstones and hides actions for members on others' comments", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        comments: [
          makeComment({
            id: "c-own",
            body: "Own comment <b>not markup</b>",
          }),
          makeComment({
            id: "c-other",
            author_account_id: OTHER_ACCOUNT_ID,
            author_display_name: "Reviewer",
            body: "<script>alert(1)</script> literal script text",
            edited_at: "2026-12-16T10:05:00.000Z",
          }),
          makeComment({
            id: "c-deleted",
            author_account_id: OTHER_ACCOUNT_ID,
            author_display_name: "Reviewer",
            body: undefined,
            deleted: true,
          }),
        ],
      },
    });
    const panel = await openTask(api, user);
    await waitFor(() => expect(panel.querySelector('[data-comment-id="c-own"]')).not.toBeNull());

    expect(within(panel).getByRole("heading", { name: "Comments" })).toBeInTheDocument();
    const own = panel.querySelector('[data-comment-id="c-own"]') as HTMLElement;
    expect(own.textContent).toContain("Own comment <b>not markup</b>");
    expect(own.querySelector("b")).toBeNull();
    expect(within(own).getByRole("button", { name: "Edit" })).toBeInTheDocument();
    expect(within(own).getByRole("button", { name: "Delete" })).toBeInTheDocument();

    const other = panel.querySelector('[data-comment-id="c-other"]') as HTMLElement;
    expect(other.textContent).toContain("<script>alert(1)</script> literal script text");
    expect(other.querySelector("script")).toBeNull();
    expect(within(other).getByText("(edited)")).toBeInTheDocument();
    expect(within(other).queryByRole("button", { name: "Edit" })).not.toBeInTheDocument();
    expect(within(other).queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();

    const deleted = panel.querySelector('[data-comment-id="c-deleted"]') as HTMLElement;
    expect(deleted).toHaveAttribute("data-comment-deleted", "true");
    expect(within(deleted).getAllByText("Comment deleted").length).toBeGreaterThan(0);
    expect(within(deleted).queryByRole("button", { name: "Edit" })).not.toBeInTheDocument();
    expect(within(deleted).queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();

    // Untrusted comment text never injects HTML or script elements into the document.
    expect(document.querySelector("script")).toBeNull();
    expect(document.querySelector("b")).toBeNull();
  });

  it("validates, posts a plain-text comment and clears required/too-long states", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi();
    const panel = await openTask(api, user);
    await within(panel).findByText("No comments yet.");

    const textarea = within(panel).getByLabelText("Add a comment");
    await user.click(within(panel).getByRole("button", { name: "Post comment" }));
    expect(within(panel).getByRole("alert")).toHaveTextContent("Comment text is required.");
    expect(api.calls.some((call) => call.method === "createTaskComment")).toBe(false);

    fireEvent.change(textarea, { target: { value: "x".repeat(4001) } });
    await user.click(within(panel).getByRole("button", { name: "Post comment" }));
    expect(within(panel).getByRole("alert")).toHaveTextContent(
      "Comments are limited to 4000 characters.",
    );
    expect(api.calls.some((call) => call.method === "createTaskComment")).toBe(false);

    fireEvent.change(textarea, { target: { value: "  New comment <i>literal</i>  " } });
    await user.click(within(panel).getByRole("button", { name: "Post comment" }));
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "createTaskComment")?.args).toEqual([
        TASK_ID,
        { body: "New comment <i>literal</i>" },
      ]),
    );
    expect(await within(panel).findByText("Comment posted")).toBeInTheDocument();
    expect(within(panel).getByText("New comment <i>literal</i>")).toBeInTheDocument();
    expect(panel.querySelector("i")).toBeNull();
    expect(textarea).toHaveValue("");
    expect(within(panel).getByText("Erik Tester")).toBeInTheDocument();
  });

  it("edits and deletes an own comment with typed confirm and server-backed updates", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: { comments: [makeComment({ id: "c-own", body: "Original body" })] },
    });
    const panel = await openTask(api, user);
    await waitFor(() => expect(panel.querySelector('[data-comment-id="c-own"]')).not.toBeNull());
    const own = panel.querySelector('[data-comment-id="c-own"]') as HTMLElement;

    await user.click(within(own).getByRole("button", { name: "Edit" }));
    const editor = within(own).getByLabelText("Edit comment");
    expect(editor).toHaveValue("Original body");
    await user.clear(editor);
    await user.type(editor, "Updated body <b>x</b>");
    await user.click(within(own).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "updateComment")?.args).toEqual([
        "c-own",
        { body: "Updated body <b>x</b>" },
      ]),
    );
    expect(await within(own).findByText("Updated body <b>x</b>")).toBeInTheDocument();
    expect(within(own).getByText("(edited)")).toBeInTheDocument();
    expect(own.querySelector("b")).toBeNull();
    expect(await within(panel).findByText("Comment updated")).toBeInTheDocument();

    await user.click(within(own).getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Delete this comment?")).toBeInTheDocument();
    expect(within(dialog).getByText(/replaced by a deleted marker/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Delete comment" }));
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "deleteComment")?.args).toEqual(["c-own"]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const tombstone = panel.querySelector('[data-comment-id="c-own"]') as HTMLElement;
    expect(tombstone).toHaveAttribute("data-comment-deleted", "true");
    expect(within(tombstone).getAllByText("Comment deleted").length).toBeGreaterThan(0);
    expect(within(tombstone).queryByText("Updated body <b>x</b>")).not.toBeInTheDocument();
    expect(await within(panel).findByText("Comment deleted", { selector: '[role="status"]' })).toBeInTheDocument();
  });

  it("lets project managers moderate other authors' comments", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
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
        comments: [
          makeComment({
            id: "c-other",
            author_account_id: OTHER_ACCOUNT_ID,
            author_display_name: "Reviewer",
            body: "Moderation target",
          }),
        ],
      },
    });
    const panel = await openTask(api, user);
    await waitFor(() => expect(panel.querySelector('[data-comment-id="c-other"]')).not.toBeNull());
    const other = panel.querySelector('[data-comment-id="c-other"]') as HTMLElement;
    expect(within(other).queryByRole("button", { name: "Edit" })).not.toBeInTheDocument();
    await user.click(within(other).getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Delete comment" }));
    await waitFor(() =>
      expect(api.calls.find((call) => call.method === "deleteComment")?.args).toEqual(["c-other"]),
    );
  });

  it("hides the composer and comment actions for read-only viewers", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: makeSession({
          available_projects: [
            {
              id: PROJECT_ID,
              name: "Checkout Revamp",
              slug: "checkout-revamp",
              status: "active",
              role: "viewer",
            },
          ],
        }),
        comments: [
          makeComment({
            id: "c-own",
            body: "Visible to viewer",
          }),
        ],
      },
    });
    const panel = await openTask(api, user);
    await waitFor(() => expect(panel.querySelector('[data-comment-id="c-own"]')).not.toBeNull());
    expect(within(panel).getByText("Visible to viewer")).toBeInTheDocument();
    expect(within(panel).queryByLabelText("Add a comment")).not.toBeInTheDocument();
    expect(within(panel).getByText("Read-only access cannot post comments.")).toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "Edit" })).not.toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();
  });
});
