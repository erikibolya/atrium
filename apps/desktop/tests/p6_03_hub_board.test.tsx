import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import type { AccountPreferencesView, BoardSnapshotView, PreferencesCache } from "../src/modules/hub/types";
import {
  createFakeHubApi,
  loadBoardFixture,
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
    expect(within(goalCard).getByText("1 children need attention")).toBeInTheDocument();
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

    // Failed tab has zero cards and the empty state; done tab shows its single card.
    await user.click(screen.getByRole("tab", { name: /^Failed/ }));
    await waitFor(() => expect(screen.getByText("No tasks in this tab.")).toBeInTheDocument());
    expect(document.querySelectorAll("[data-board-card]")).toHaveLength(0);
    expect(screen.getByRole("tab", { name: /^Failed/ })).toHaveAttribute("data-tab-count", "0");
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
    await waitFor(() => expect(screen.getByText("Add receipt PDF export")).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("region", { name: "Overview" });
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
