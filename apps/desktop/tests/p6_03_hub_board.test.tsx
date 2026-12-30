import { describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import type { AccountPreferencesView, BoardSnapshotView, PreferencesCache } from "../src/modules/hub/types";
import {
  createFakeHubApi,
  loadBoardFixture,
  makePreferences,
  makeProject,
  makeSession,
  makeTask,
  PROJECT_ID,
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

describe("Hub module board projection (contract board_snapshot fixture)", () => {
  it("counts Unicode characters in trimmed searches and keeps valid priority filters applied", async () => {
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const search = screen.getByLabelText("Search tasks");
    const atLimit = "📋".repeat(200);
    fireEvent.change(screen.getByLabelText("Priority"), { target: { value: "10" } });
    fireEvent.change(search, { target: { value: ` ${atLimit} ` } });
    expect(api.calls.filter(c => c.method === "getBoard").at(-1)?.args[1]).toMatchObject({ q: atLimit, priority: 10 });
    fireEvent.change(search, { target: { value: `${atLimit}x` } });
    expect(search).toHaveAccessibleDescription(/Search ignored.*200/);
    expect(search).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("button", { name: "Clear filters (1)" })).toBeVisible();
    expect(await screen.findByRole("tab", { name: "In progress: 1" })).toBeVisible();
    for (const call of api.calls.filter(c => c.method === "getBoard")) {
      expect(call.args[1]).not.toMatchObject({ q: `${atLimit}x` });
    }
  });

  it.each([
    ["en", "Priority", "Priority ignored", "Clear filters"],
    ["cs", "Priorita", "Filtr priority se nepoužil", "Vymazat filtry"],
  ] as const)("explains invalid priorities without sending them to the board (%s)", async (locale, label, hint, clear) => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({ state: { preferences: makePreferences({ locale }) } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const priority = await screen.findByLabelText(label);
    for (const value of ["2147483648", "-2147483649", "2.5"]) {
      fireEvent.change(priority, { target: { value } });
      expect(priority).toHaveAttribute("aria-invalid", "true");
      expect(priority).toHaveAccessibleDescription(new RegExp(hint));
      expect(screen.getByText(new RegExp(hint))).toHaveClass("text-danger");
      expect(screen.getByText("Add receipt PDF export")).toBeVisible();
    }
    for (const call of api.calls.filter(c => c.method === "getBoard")) {
      expect(call.args[1]).not.toHaveProperty("priority");
    }
    await user.click(screen.getByRole("button", { name: clear }));
    expect(priority).toHaveValue("");
    expect(screen.queryByText(new RegExp(hint))).toBeNull();
    for (const value of [-2147483648, 0, 2147483647]) {
      fireEvent.change(priority, { target: { value: String(value) } });
      expect(priority).not.toHaveAttribute("aria-invalid", "true");
      expect(api.calls.filter(c => c.method === "getBoard").at(-1)?.args[1]).toMatchObject({ priority: value });
    }
  });

  it("places each tab's summary before empty results, including filtered approvals and attention", async () => {
    const user = userEvent.setup({ delay: null });
    const submitted = makeTask({ status: "backlog", pending_approver_id: "owner", title: "Check wording" });
    const api = createFakeHubApi({ state: {
      projectTasks: [submitted],
      needsAttention: { count: 1, items: [
        { task_id: submitted.id, title: "Review wording", reasons: ["blocked"], priority: 2 },
      ] },
    } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    const board = await screen.findByRole("region", { name: "Board" });
    await user.click(await screen.findByRole("tab", { name: "Approvals" }));
    await screen.findByText("Check wording");
    const search = screen.getByLabelText("Search tasks");
    await user.type(search, "absent");
    for (const tab of ["approvals", "attention", "done", "failed", "in_progress", "backlog", "queued"]) {
      await user.click(board.querySelector<HTMLElement>(`[data-board-tab="${tab}"]`)!);
      const empty = await within(board).findByText("No matching tasks.");
      const summary = board.querySelector(`[data-board-summary="${tab}"]`);
      expect(summary).toBeVisible();
      expect(summary!.compareDocumentPosition(empty) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      expect(board.querySelector("[data-board-shown]")).toHaveAttribute("data-board-shown", "0");
    }
    await user.click(screen.getByRole("tab", { name: /^Needs attention/ }));
    await user.clear(search);
    expect(await screen.findByText("Review wording")).toBeVisible();
    await user.type(screen.getByLabelText("Priority"), "9");
    expect(await screen.findByText("No matching tasks.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Clear filters (1)" }));
    expect(await screen.findByText("Review wording")).toBeVisible();
    expect(api.state.projectTasks).toEqual([submitted]);
  });

  it("returns from a task to the same tab, search and priority without leaking filters to another project", async () => {
    const user = userEvent.setup({ delay: null });
    const board = loadBoardFixture();
    const card = board.items.find(item => item.tab === "queued")!;
    board.items = [{ ...card, tab: "failed", status: "blocked", priority: 12 }];
    const otherId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e91";
    const api = createFakeHubApi({ state: {
      board, projects: [makeProject(), makeProject({ id: otherId, name: "Another site" })],
    } });
    const cache = memoryCache();
    const view = (project: string) => <HubModule api={api} preferencesCache={cache}
      selectedProjectId={project} onSelectProject={() => {}} />;
    const page = render(view(PROJECT_ID));
    await user.click(await screen.findByRole("tab", { name: "Blocked: 1" }));
    await user.type(screen.getByLabelText("Search tasks"), "receipt");
    await user.type(screen.getByLabelText("Priority"), "12");
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await user.click(await screen.findByRole("button", { name: "Back to board" }));
    expect(await screen.findByLabelText("Search tasks")).toHaveValue("receipt");
    expect(screen.getByLabelText("Priority")).toHaveValue("12");
    expect(await screen.findByRole("tab", { name: "Blocked: 1" })).toHaveAttribute("aria-selected", "true");
    expect(await screen.findByText("Add receipt PDF export")).toBeVisible();
    const search = screen.getByLabelText("Search tasks");
    const priority = screen.getByLabelText("Priority");
    expect(search).toHaveClass("border-brand");
    expect(priority).toHaveClass("border-brand");
    expect(screen.getByRole("button", { name: "Clear filters (2)" })).toBeVisible();
    await user.click(priority);
    await user.keyboard("{Escape}");
    expect(priority).toHaveFocus();
    expect(priority).toHaveValue("");
    expect(search).toHaveValue("receipt");
    await user.type(priority, "12");
    await user.click(search);
    fireEvent.keyDown(search, { key: "Escape", isComposing: true });
    expect(search).toHaveValue("receipt");
    await user.keyboard("{Escape}");
    expect(search).toHaveValue("");
    expect(priority).toHaveValue("12");
    await user.type(search, "receipt");
    await user.click(screen.getByRole("button", { name: "Clear filters (2)" }));
    expect(search).toHaveFocus();
    expect(search).toHaveValue("");
    expect(priority).toHaveValue("");
    expect(await screen.findByRole("tab", { name: "Blocked: 1" })).toHaveAttribute("aria-selected", "true");
    await user.type(search, "receipt");
    await user.type(priority, "12");
    page.rerender(view(otherId));
    await waitFor(() => expect(screen.getByLabelText("Search tasks")).toHaveValue(""));
    expect(screen.getByLabelText("Priority")).toHaveValue("");
    expect(screen.getByRole("tab", { name: /^Queued/ })).toHaveAttribute("aria-selected", "true");
    expect(api.calls.some(c => c.method === "getBoard" && c.args[0] === otherId &&
      (c.args[1] as { q: string }).q === "receipt")).toBe(false);
  });

  it.each([
    ["en", "New task", "Save to backlog", "Queued", "Search tasks", "Queue task", "Back to board"],
    ["cs", "Nový úkol", "Uložit bez spuštění", "Fronta", "Hledat úkoly", "Zařadit úkol", "Zpět na tabuli"],
  ] as const)("saves a backlog task across reload and queues only on request (%s)",
    async (locale, create, save, queued, search, queue, back) => {
      const user = userEvent.setup();
      const api = createFakeHubApi({ state: { preferences: makePreferences({ locale }) } });
      const mount = () => render(<HubModule api={api} preferencesCache={memoryCache()} />);
      const first = mount();
      const title = "Unscheduled idea";
      await user.click(await screen.findByRole("button", { name: create }));
      await user.type(await screen.findByTestId("hub-new-task-message"), `${title}{Enter}Pending details`);
      await user.click(screen.getByRole("button", { name: save }));
      expect(await screen.findByText(title)).toBeVisible();
      const backlog = screen.getByRole("tab", { name: "Backlog: 1" });
      expect(backlog).toHaveAttribute("aria-selected", "true");
      const tabs = Array.from(document.querySelectorAll("[data-board-tab]"));
      expect(tabs.slice(0, 2).map((tab) => tab.getAttribute("data-board-tab"))).toEqual(["backlog", "queued"]);
      expect(api.calls.filter((c) => c.method === "queueTask" || c.method === "createIntake")).toHaveLength(0);
      first.unmount();
      mount();
      await user.click(await screen.findByRole("tab", { name: `${queued}: 1` }));
      expect(await screen.findByText("Add receipt PDF export")).toBeVisible();
      expect(screen.queryByText(title)).toBeNull();
      await user.click(screen.getByRole("tab", { name: "Backlog: 1" }));
      expect(await screen.findByText(title)).toBeVisible();
      const input = screen.getByLabelText(search);
      await user.type(input, "unrelated");
      await screen.findByRole("tab", { name: "Backlog: 0" });
      expect(screen.queryByText(title)).toBeNull();
      await user.clear(input);
      await user.click(await screen.findByRole("button", { name: new RegExp(title) }));
      await user.click(await screen.findByRole("button", { name: queue }));
      await waitFor(() => expect(api.state.board.items.find((item) => item.title === title)?.status).toBe("ready"));
      await user.click(screen.getByRole("button", { name: back }));
      await user.click(await screen.findByRole("tab", { name: `${queued}: 2` }));
      expect(await screen.findByText(title)).toBeVisible();
      expect(screen.getByRole("tab", { name: "Backlog: 0" })).toHaveAttribute("data-tab-count", "0");
      expect(api.calls.filter((c) => c.method === "queueTask")).toHaveLength(1);
    });

  it.each([
    ["en", /^Blocked: 1$/, /^Needs attention/],
    ["cs", /^Blokované: 1$/, /^Vyžaduje pozornost/],
  ] as const)("shows blocked work separately from automatic retries and approvals (%s)", async (locale, label, attention) => {
    const user = userEvent.setup();
    const board = loadBoardFixture();
    const card = board.items.find((item) => item.tab === "queued")!;
    board.items = [
      { ...card, status: "ready", title: "Retry after verification", needs_attention: false },
      { ...card, id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f45", title: "Missing input",
        tab: "failed", status: "blocked", needs_attention: true, needs_attention_reason: "blocked" },
      { ...card, id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f46", title: "Waiting for approval",
        tab: "in_progress", status: "review", needs_attention: true, needs_attention_reason: "awaiting_human_review" },
    ];
    const api = createFakeHubApi({ state: { board, preferences: makePreferences({ locale, revision: 1 }) } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    expect(await screen.findByText("Retry after verification")).toBeVisible();
    const tab = await screen.findByRole("tab", { name: label });
    expect(within(tab).getByText(locale === "cs" ? "Blokované" : "Blocked")).toBeVisible();
    expect(tab).toHaveAttribute("data-tab-count", "1");
    expect(tab).toHaveAttribute("data-board-tab", "failed");
    await user.click(tab);
    expect(await screen.findByText("Missing input")).toBeVisible();
    expect(tab).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByText("Retry after verification")).not.toBeInTheDocument();
    expect(screen.queryByText("Waiting for approval")).not.toBeInTheDocument();
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(1);
    const inbox = screen.getByRole("tab", { name: attention });
    expect(inbox).toHaveAttribute("data-tab-count", "2");
    await user.click(inbox);
    expect(await screen.findByText("Waiting for approval")).toBeVisible();
    expect(screen.getByText("Missing input")).toBeVisible();
  });

  it.each([
    ["en", "Waiting for 2 tasks", "Waiting for 1 task", /^In progress/],
    ["cs", "Čeká na 2 úkoly", "Čeká na 1 úkol", /^Probíhá/],
  ] as const)("explains pending work on queued cards and nested tasks without raising an alert (%s)", async (locale, rootWait, childWait, tab) => {
    const user = userEvent.setup({ delay: null });
    const board = loadBoardFixture();
    const task = board.items.find(item => item.tab === "queued")!;
    const goal = board.items.find(item => item.is_goal)!;
    const child = goal.children[0]!;
    Object.assign(task, { status: "ready", pending_dependency_count: 2 });
    Object.assign(child, { status: "ready", pending_dependency_count: 1 });
    const api = createFakeHubApi({ state: { board, preferences: makePreferences({ locale, revision: 1 }) } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    expect(await screen.findByText(rootWait)).toBeVisible();
    expect(screen.getByText(rootWait).closest("[data-board-card]")).toHaveAttribute("data-tab", "queued");
    expect(screen.queryByRole("alert")).toBeNull();
    await user.click(screen.getByRole("tab", { name: tab }));
    expect((await screen.findByText(childWait)).closest("[data-board-child]")).toHaveAttribute("data-board-child", child.id);
    expect(api.state.board.items.find(item => item.id === task.id)?.status).toBe("ready");
    expect(api.calls.some(call => call.method === "listProjectTasks")).toBe(false);
  });

  it("opens a child directly and returns to the expanded goal and its summary", async () => {
    const user = userEvent.setup({ delay: null });
    const board = loadBoardFixture();
    const goal = board.items.find(item => item.is_goal)!;
    const child = goal.children[0]!;
    const api = createFakeHubApi({ state: {
      board, task: makeTask({ id: child.id, title: child.title, parent_id: goal.id }),
    } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("tab", { name: /^In progress: 1/ }));
    await user.click(await screen.findByRole("button", { name: /Collapse children/ }));
    await user.click(await screen.findByRole("button", { name: /Expand children/ }));
    const open = await screen.findByRole("button", { name: `Open task ${child.title}` });
    await user.click(open);
    expect(await screen.findByRole("heading", { name: child.title })).toBeVisible();
    expect(api.state.task.parent_id).toBe(goal.id);
    await user.click(screen.getByRole("button", { name: "Back to board" }));
    expect(await screen.findByRole("button", { name: `Open task ${child.title}` })).toBeVisible();
    const summary = document.querySelector('[data-board-summary="in_progress"]')!;
    const list = document.querySelector('[data-board-list="in_progress"]')!;
    expect(summary.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(summary).toHaveTextContent("1 of 1 shown");
    const request = api.calls.filter(c => c.method === "getBoard").at(-1);
    expect(request?.args[1]).toMatchObject({ tab: "in_progress", expanded: [goal.id] });
  });

  it("renders tab counts from the server snapshot equal to top-level cards and nests goal children", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);

    const board = await screen.findByRole("region", { name: "Board" });
    await waitFor(() => expect(within(board).getByText("Add receipt PDF export")).toBeInTheDocument());

    // Queued tab: count badge = rendered top-level cards.
    const queuedTab = screen.getByRole("tab", { name: /^Queued/ });
    expect(queuedTab).toHaveAttribute("data-tab-count", "1");
    expect(queuedTab).toHaveTextContent("1");
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(1);
    expect(document.querySelector('[data-board-card="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44"]')).not.toBeNull();

    // In progress: goal is a single top-level card (server placement); children are nested.
    await user.click(screen.getByRole("tab", { name: /^In progress/ }));
    const inProgressTab = screen.getByRole("tab", { name: /^In progress/ });
    expect(inProgressTab).toHaveAttribute("data-tab-count", "1");
    await waitFor(() => expect(screen.getByText("Ship checkout redesign")).toBeInTheDocument());
    const topCards = document.querySelectorAll("[data-board-card]");
    expect(topCards).toHaveLength(1);
    expect(inProgressTab).toHaveTextContent("1");
    const goalCard = topCards[0] as HTMLElement;
    expect(goalCard.getAttribute("data-tab")).toBe("in_progress");
    expect(goalCard.getAttribute("data-goal")).toBe("true");
    // Children never own board tabs/top-level cards.
    const childNodes = document.querySelectorAll("[data-board-child]");
    expect(childNodes).toHaveLength(3);
    childNodes.forEach((child) => {
      expect(child.closest("[data-board-card]")).toBe(goalCard);
      expect(child.hasAttribute("data-board-card")).toBe(false);
      expect(child.getAttribute("data-tab")).toBeNull();
    });
    expect(within(goalCard).getByText("Wire checkout form")).toBeInTheDocument();
    expect(within(goalCard).getByText("Recover failed payment retries")).toBeInTheDocument();
    expect(within(goalCard).getByText("Document checkout API")).toBeInTheDocument();
    // Needs-attention badges: attention child count on goal and reason on blocked child.
    expect(within(goalCard).getByText("1 child needs attention")).toBeInTheDocument();
    const blockedChild = goalCard.querySelector(
      '[data-board-child="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e42"]',
    ) as HTMLElement;
    expect(within(blockedChild).getByText("Needs attention")).toBeInTheDocument();
    expect(within(blockedChild).getByText(/Retry budget exhausted\./)).toBeInTheDocument();

    // Collapse hides children via server refetch and keeps one top-level card.
    await user.click(within(goalCard).getByRole("button", { name: /Collapse children/ }));
    await waitFor(() => expect(document.querySelectorAll("[data-board-child]")).toHaveLength(0));
    expect(screen.queryByText("Wire checkout form")).not.toBeInTheDocument();
    const expandButton = within(document.querySelector("[data-board-card]") as HTMLElement).getByRole(
      "button",
      { name: /Expand children/ },
    );
    expect(expandButton).toHaveAttribute("aria-expanded", "false");
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(1);
    const lastBoardCall = api.calls.filter((call) => call.method === "getBoard").at(-1);
    expect((lastBoardCall?.args[1] as { expanded?: string[] }).expanded ?? []).toEqual([]);

    // Keyboard activation (focus + Enter) expands again.
    expandButton.focus();
    expect(expandButton).toHaveFocus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(document.querySelectorAll("[data-board-child]")).toHaveLength(3));
    expect(screen.getByText("Wire checkout form")).toBeInTheDocument();
    const expandedCard = document.querySelector("[data-board-card]") as HTMLElement;
    expect(within(expandedCard).getByRole("button", { name: /Collapse children/ })).toHaveAttribute(
      "aria-expanded",
      "true",
    );

    // Blocked tab has zero cards and the empty state; done tab shows its single card.
    await user.click(screen.getByRole("tab", { name: /^Blocked/ }));
    await waitFor(() => expect(screen.getByText("No tasks in this tab.")).toBeInTheDocument());
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(0);
    expect(screen.getByRole("tab", { name: /^Blocked/ })).toHaveAttribute("data-tab-count", "0");
    await user.click(screen.getByRole("tab", { name: /^Done/ }));
    await waitFor(() => expect(screen.getByText("Initial checkout audit")).toBeInTheDocument());
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(1);
    expect(screen.getByRole("tab", { name: /^Done/ })).toHaveAttribute("data-tab-count", "1");
  });

  it("forwards search and priority filters, supports the / shortcut, and focuses controls", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const search = screen.getByLabelText("Search tasks");
    expect(search).toHaveClass("focus-visible:ring-focus-ring");

    // Pressing "/" focuses the search input.
    fireEvent.keyDown(document.body, { key: "/" });
    expect(search).toHaveFocus();

    await user.type(search, "receipt");
    await waitFor(() => {
      expect(screen.getByText("Add receipt PDF export")).toBeInTheDocument();
      expect(screen.queryByText("Ship checkout redesign")).not.toBeInTheDocument();
    });
    const lastSearchCall = api.calls.filter((call) => call.method === "getBoard").at(-1);
    expect(lastSearchCall?.args[1]).toMatchObject({ q: "receipt", tab: "queued" });
    // Counts come from the filtered snapshot: only queued card remains.
    expect(screen.getByRole("tab", { name: /^Done/ })).toHaveAttribute("data-tab-count", "0");

    await user.click(screen.getByRole("button", { name: "Clear search" }));
    expect(search).toHaveValue("");
    expect(search).toHaveFocus();

    // Priority exact filter: fixture goal has priority 10.
    await user.type(screen.getByLabelText("Priority"), "10");
    await waitFor(() =>
      expect(screen.getByRole("tab", { name: /^In progress/ })).toHaveAttribute("data-tab-count", "1"),
    );
    await user.click(screen.getByRole("tab", { name: /^In progress/ }));
    await waitFor(() => expect(screen.getByText("Ship checkout redesign")).toBeInTheDocument());
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(1);
    expect(
      (api.calls.filter((call) => call.method === "getBoard").at(-1)?.args[1] as { priority?: number })
        .priority,
    ).toBe(10);

    await user.click(screen.getByRole("tab", { name: /^Queued/ }));
    await waitFor(() => expect(screen.getByText("No matching tasks.")).toBeInTheDocument());
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(0);
  });

  it("ignores an old backlog page when a search has replaced its snapshot", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    const base = api.getBoard.bind(api);
    const item = api.state.board.items.find(row => row.status === "ready")!;
    const saved = { ...item, title: "Backlog item", status: "backlog" as const, tab: "backlog" as const };
    api.state.board.items = [saved];
    let complete!: (page: BoardSnapshotView) => void;
    const page = new Promise<BoardSnapshotView>(resolve => { complete = resolve; });
    api.getBoard = async (project, query) => {
      if (query.cursor) return page;
      const current = await base(project, query);
      if (query.q) return current;
      return {
        ...current,
        counts: { ...current.counts, backlog: 2, total: 2 },
        total_count: 2,
        has_more: query.tab === "backlog",
        next_cursor: query.tab === "backlog" ? "more-saved" : undefined,
      };
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("tab", { name: "Backlog: 2" }));
    await user.click(await screen.findByRole("button", { name: "Load more" }));
    await user.type(screen.getByLabelText("Search tasks"), "other");
    await screen.findByRole("tab", { name: "Backlog: 0" });
    await act(async () => {
      complete({
        ...api.state.board, has_more: false, items: [{ ...saved, title: "Stale page" }],
      });
      await page;
    });
    expect(screen.queryByText("Stale page")).toBeNull();
    expect(screen.getByText("No matching tasks.")).toBeVisible();
    expect(screen.getByText("0 of 0 shown")).toBeVisible();
  });

  it("keeps the board usable when the shell has only cached snapshot metadata", async () => {
    const api = createFakeHubApi();
    const user = userEvent.setup();
    api.getBoard = async project => ({ project_id: project, revision: 1, as_of_seq: 0 } as BoardSnapshotView);
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    expect(await screen.findByText("0 of 0 shown")).toBeVisible();
    expect(screen.queryByRole("tab", { name: /^Backlog/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "New task" }));
    await user.type(await screen.findByTestId("hub-new-task-message"), "Saved through the old view");
    await user.click(screen.getByRole("button", { name: "Save to backlog" }));
    await waitFor(() => expect(screen.queryByTestId("hub-new-task-message")).toBeNull());
    expect(screen.getByRole("tab", { name: "Queued: 0" })).toHaveAttribute("aria-selected", "true");
    expect(api.state.board.items.find(row => row.title === "Saved through the old view")?.status).toBe("backlog");
  });

  it("waits for the server to advertise separate counts before offering Backlog", async () => {
    const api = createFakeHubApi();
    const fixture = loadBoardFixture();
    const saved = fixture.items.find(item => item.tab === "queued")!;
    let resolveBoard!: (page: BoardSnapshotView) => void;
    const pending = new Promise<BoardSnapshotView>(resolve => { resolveBoard = resolve; });
    const requests: string[] = [];
    api.getBoard = async (_id, query) => {
      requests.push(query.tab ?? "");
      return pending;
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByRole("region", { name: "Board" });
    expect(screen.queryByRole("tab", { name: /^Backlog/ })).toBeNull();
    await act(async () => {
      resolveBoard({
        ...fixture,
        counts: { queued: 1, in_progress: 0, failed: 0, done: 0, cancelled: 0, total: 1 },
        total_count: 1, has_more: false, items: [{ ...saved, status: "backlog", title: "Waiting for admission" }],
      });
      await pending;
    });
    expect(await screen.findByText("Waiting for admission")).toBeVisible();
    expect(screen.getByText(/^Open a task to queue it/)).toBeVisible();
    expect(screen.queryByRole("tab", { name: /^Backlog/ })).toBeNull();
    expect(requests).toEqual(["queued"]);
  });

  it("loads cursor pages and appends cards while keeping server counts", async () => {
    const user = userEvent.setup();
    const fixture = loadBoardFixture();
    const queued = fixture.items.find((item) => item.tab === "queued")!;
    const done = fixture.items.find((item) => item.tab === "done")!;
    const api = createFakeHubApi();
    const pageTwoItem = { ...done, id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f44", title: "Second queued page task", tab: "queued" as const };
    api.getBoard = async (_projectId, query) => {
      api.calls.push({ method: "getBoard", args: [_projectId, query] });
      const counts = { queued: 2, in_progress: 0, failed: 0, done: 0, cancelled: 0, total: 2 };
      if (query.cursor === "page-2") {
        return {
          ...fixture,
          counts,
          total_count: 2,
          items: [pageTwoItem],
          has_more: false,
        } satisfies BoardSnapshotView;
      }
      return {
        ...fixture,
        counts,
        total_count: 2,
        items: [queued],
        has_more: true,
        next_cursor: "page-2",
      } satisfies BoardSnapshotView;
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    // This fixture has the old combined counts. Do not send unsupported tab requests.
    expect(screen.queryByRole("tab", { name: /^Backlog/ })).toBeNull();
    expect(screen.getByRole("tab", { name: /^Queued/ })).toHaveAttribute("data-tab-count", "2");
    expect(screen.getByText("1 of 2 shown")).toBeInTheDocument();
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Load more" }));
    await waitFor(() => expect(screen.getByText("Second queued page task")).toBeInTheDocument());
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(2);
    expect(screen.getByText("2 of 2 shown")).toBeInTheDocument();
    const cursorCall = api.calls.filter((call) => call.method === "getBoard").at(-1);
    expect((cursorCall?.args[1] as { cursor?: string }).cursor).toBe("page-2");
  });

  it("identifies same-name projects by slug in the heading across active and archived selections", async () => {
    const active = makeProject();
    const archived = makeProject({ id: "legacy", slug: "checkout-legacy", status: "archived" });
    const api = createFakeHubApi({ state: { projects: [archived, active] } });
    const cache = memoryCache();
    const hub = (id: string) => (
      <HubModule api={api} preferencesCache={cache} selectedProjectId={id} />
    );
    const view = render(hub(active.id));
    expect(await screen.findByRole("heading", { level: 1 })).toHaveTextContent(active.slug);
    await screen.findByRole("region", { name: "Board" });
    view.rerender(hub(archived.id));
    await screen.findByText("Archived project is read-only.");
    const heading = screen.getByRole("heading", { level: 1 });
    expect(heading).toHaveTextContent(archived.name);
    expect(heading).toHaveTextContent(archived.slug);
    expect(heading).not.toHaveTextContent(active.slug);
  });

  it("switches projects, marks archived projects read-only, and opens task detail from a card", async () => {
    const user = userEvent.setup();
    const archived = makeProject({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
      name: "Legacy Archive",
      slug: "legacy-archive",
      status: "archived",
      archived_at: "2026-12-01T10:00:00.000Z",
      revision: 5,
    });
    const api = createFakeHubApi({
      state: {
        session: makeSession({
          available_projects: [
            { id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout-revamp", status: "active", role: "member" },
            { id: archived.id, name: archived.name, slug: archived.slug, status: "archived", role: "member" },
          ],
        }),
        projects: [makeProject(), archived],
        task: makeTask(),
      },
    });
    const view = render(
      <HubModule
        api={api}
        preferencesCache={memoryCache()}
        selectedProjectId={PROJECT_ID}
        onSelectProject={() => undefined}
      />,
    );
    await screen.findByText("Add receipt PDF export");
    expect(screen.getByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(screen.queryByLabelText("Switch project")).not.toBeInTheDocument();

    // Open task detail from board card.
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const detail = await screen.findByRole("region", { name: "Overview" });
    expect(within(detail).getByRole("heading", { name: "Add receipt PDF export" })).toBeInTheDocument();
    expect(api.calls.some((call) => call.method === "getTask" && call.args[0] === "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44")).toBe(true);

    // Controlled selection must also work without a parent forcing a remount.
    const archivedTask = makeTask({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e80",
      project_id: archived.id,
      title: "Archived receipt export",
      status: "ready",
    });
    const template = api.state.board.items.find(item => item.id === api.state.task.id)!;
    api.state.board = {
      ...api.state.board, project_id: archived.id,
      items: [{ ...template, id: archivedTask.id, title: archivedTask.title, status: archivedTask.status, tab: "queued" }],
    };
    api.state.task = archivedTask;
    api.state.feedback = { ...api.state.feedback, task_id: archivedTask.id, project_id: archived.id,
      decisions: { items: [], has_more: false } };
    api.state.runs = [];
    api.state.projectTasks = [archivedTask];
    view.rerender(
      <HubModule
        api={api}
        preferencesCache={memoryCache()}
        selectedProjectId={archived.id}
        onSelectProject={() => undefined}
      />,
    );
    expect(screen.queryByRole("region", { name: "Overview" })).not.toBeInTheDocument();
    expect(await screen.findByText("Archived project is read-only.")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Legacy Archive" })).toBeInTheDocument();
    await screen.findByRole("region", { name: "Board" });
    expect(api.calls.filter((call) => call.method === "getBoard").at(-1)?.args[0]).toBe(archived.id);
    expect(screen.getAllByText("Archived").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Archive project" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "New team" })).not.toBeInTheDocument();
    expect(screen.getByRole("complementary", { name: "Team roster" })).toHaveAttribute(
      "data-roster-readonly",
      "true",
    );
    await user.click(await screen.findByRole("button", { name: /Archived receipt export/ }));
    const overview = await screen.findByRole("region", { name: "Overview" });
    expect(within(overview).getByRole("heading", { name: archivedTask.title })).toBeVisible();
    expect(screen.queryByText("Add receipt PDF export")).not.toBeInTheDocument();
    expect(screen.queryByText("Implemented deterministic receipt export.")).not.toBeInTheDocument();
    expect(screen.queryByText("Add a test for the footer overlap.")).not.toBeInTheDocument();
    expect(within(overview).queryByRole("alert")).toBeNull();
    expect(api.calls.filter(c => c.method === "getTask").at(-1)?.args).toEqual([archivedTask.id]);
    expect(screen.queryByRole("button", { name: "Queue task" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancel task" })).not.toBeInTheDocument();
  });

  it("shows offline and revoked states and recovers on retry", async () => {
    const user = userEvent.setup();
    const offlineApi = createFakeHubApi();
    offlineApi.sessionError = Object.assign(new Error("network down"), { name: "TypeError" });
    // Use HubApiError-like network error created by the api module.
    const { HubApiError } = await import("../src/modules/hub/types");
    offlineApi.sessionError = new HubApiError(0, { code: "network_error", message: "offline" });
    const { unmount } = render(<HubModule api={offlineApi} preferencesCache={memoryCache()} />);
    const offline = await screen.findByText("Offline", { selector: "h2" });
    expect(offline).toBeInTheDocument();
    expect(screen.getByText(/The Atrium server is unreachable/)).toBeInTheDocument();
    unmount();

    const revokedApi = createFakeHubApi();
    revokedApi.sessionError = new HubApiError(401, {
      code: "session_expired",
      message: "Session expired or invalid.",
    });
    render(<HubModule api={revokedApi} preferencesCache={memoryCache()} />);
    expect(await screen.findByText("Access revoked")).toBeInTheDocument();
    expect(
      screen.getByText("Your session or token is no longer valid. Sign in again to continue."),
    ).toBeInTheDocument();
    expect(document.querySelector('[data-hub-state="revoked"]')).not.toBeNull();
    // Retry re-resolves the session and recovers the Hub.
    revokedApi.sessionError = null;
    await user.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(screen.getByText("Add receipt PDF export")).toBeInTheDocument());
  });
});
