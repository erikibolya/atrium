import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import { catalogs as hubCatalogs, createHubI18n } from "../src/modules/hub/catalog";
import { translate } from "../src/lib/i18n";
import { createFakeRuntime } from "./helpers/fake-runtime";
import { settleWorkspaceImports } from "./helpers/workspace";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";

const P1 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const P2 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
const GOAL = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40";
const CHILD_BLOCKED = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e42";
const QUEUED_TASK = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
const DONE_TASK = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e45";
const REVIEW_TASK = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e46";
const P2_BLOCKED_TASK = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50";

interface AttentionFixture {
  task_id: string;
  title: string;
  kind: string;
  status: string;
  priority: number;
  reasons: string[];
  detail?: string;
}

interface BoardFixtureItem {
  id: string;
  title: string;
  kind: string;
  priority: number;
  status: string;
  tab: string;
  needs_attention: boolean;
  needs_attention_reason?: string;
  is_goal: boolean;
  child_count: number;
  open_child_count: number;
  closed_child_count: number;
  active_child_count: number;
  attention_child_count: number;
  expanded: boolean;
  children: Array<Record<string, unknown>>;
  revision: number;
  created_at: string;
  updated_at: string;
}

function makeProject(id: string, name: string, slug: string) {
  return {
    id,
    name,
    slug,
    description: `${name} work`,
    status: "active",
    default_branch: "dev",
    review_policy: "human_approval",
    settings: {},
    created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    revision: 1,
    created_at: "2026-12-16T09:00:00.000Z",
    updated_at: "2026-12-16T09:00:00.000Z",
  };
}

function makeTaskView(id: string, projectId: string, title: string, overrides: Record<string, unknown> = {}) {
  return {
    id,
    project_id: projectId,
    title,
    description: `${title} description`,
    kind: "implementation",
    status: "blocked",
    priority: 5,
    role_key: "programmer",
    acceptance_criteria: "Done.",
    retry_guidance: "Retry.",
    attempts_used: 1,
    max_attempts: 3,
    infrastructure_attempts: 0,
    same_signature_streak: 0,
    needs_attention_reason: "Needs a human.",
    revision: 2,
    created_at: "2026-12-16T09:00:00.000Z",
    updated_at: "2026-12-16T09:30:00.000Z",
    ...overrides,
  };
}

function makeBoardItem(overrides: Partial<BoardFixtureItem> & { id: string; title: string; tab: string }): BoardFixtureItem {
  return {
    kind: "implementation",
    priority: 0,
    status: overrides.tab === "done" ? "done" : overrides.tab === "in_progress" ? "running" : "ready",
    needs_attention: false,
    is_goal: false,
    child_count: 0,
    open_child_count: 0,
    closed_child_count: 0,
    active_child_count: 0,
    attention_child_count: 0,
    expanded: false,
    children: [],
    revision: 1,
    created_at: "2026-12-16T09:00:00.000Z",
    updated_at: "2026-12-16T09:30:00.000Z",
    ...overrides,
  } as BoardFixtureItem;
}

function p1BoardPageOne(): BoardFixtureItem[] {
  return [
    makeBoardItem({
      id: GOAL,
      title: "Ship checkout redesign",
      tab: "in_progress",
      priority: 10,
      status: "backlog",
      is_goal: true,
      child_count: 3,
      open_child_count: 2,
      closed_child_count: 1,
      active_child_count: 1,
      attention_child_count: 1,
      expanded: true,
      children: [
        {
          id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e41",
          parent_id: GOAL,
          title: "Wire checkout form",
          kind: "implementation",
          priority: 5,
          status: "running",
          needs_attention: false,
          revision: 2,
          created_at: "2026-12-16T09:00:00.000Z",
          updated_at: "2026-12-16T09:05:00.000Z",
        },
        {
          id: CHILD_BLOCKED,
          parent_id: GOAL,
          title: "Recover failed payment retries",
          kind: "implementation",
          priority: 0,
          status: "blocked",
          needs_attention: true,
          needs_attention_reason: "Retry budget exhausted.",
          revision: 3,
          created_at: "2026-12-16T09:01:00.000Z",
          updated_at: "2026-12-16T09:06:00.000Z",
        },
        {
          id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e43",
          parent_id: GOAL,
          title: "Document checkout API",
          kind: "audit",
          priority: 0,
          status: "done",
          needs_attention: false,
          revision: 2,
          created_at: "2026-12-16T09:02:00.000Z",
          updated_at: "2026-12-16T09:07:00.000Z",
        },
      ],
    }),
    makeBoardItem({
      id: QUEUED_TASK,
      title: "Add receipt PDF export",
      tab: "queued",
      priority: 3,
    }),
  ];
}

function p1BoardPageTwo(): BoardFixtureItem[] {
  return [
    makeBoardItem({
      id: DONE_TASK,
      title: "Initial checkout audit",
      tab: "done",
      kind: "audit",
    }),
    makeBoardItem({
      id: REVIEW_TASK,
      title: "Review payment copy",
      tab: "done",
      status: "review",
      priority: 7,
    }),
  ];
}

function p1Attention(): AttentionFixture[] {
  return [
    {
      task_id: CHILD_BLOCKED,
      title: "Recover failed payment retries",
      kind: "implementation",
      status: "blocked",
      priority: 4,
      reasons: ["blocked", "attempts_exhausted"],
      detail: "Retry budget exhausted.",
    },
    {
      task_id: QUEUED_TASK,
      title: "Add receipt PDF export",
      kind: "implementation",
      status: "ready",
      priority: 3,
      reasons: ["repeated_failure_signature"],
      detail: "Same review feedback repeated.",
    },
    {
      task_id: REVIEW_TASK,
      title: "Review payment copy",
      kind: "implementation",
      status: "review",
      priority: 7,
      reasons: ["awaiting_human_review", "proof_ready"],
      detail: "Awaiting human review.",
    },
  ];
}

function p2Attention(): AttentionFixture[] {
  return [
    {
      task_id: P2_BLOCKED_TASK,
      title: "Billing provider blocked",
      kind: "implementation",
      status: "blocked",
      priority: 6,
      reasons: ["blocked"],
      detail: "Payment provider rejected.",
    },
  ];
}

function ok(body: unknown) {
  return { status: 200, body: JSON.stringify(body) };
}

function createAttentionServer(options: { locale?: "en" | "cs"; failAttention?: boolean } = {}) {
  const state = {
    failAttention: options.failAttention ?? false,
    attentionByProject: {
      [P1]: p1Attention(),
      [P2]: p2Attention(),
    } as Record<string, AttentionFixture[]>,
  };
  const tasks: Record<string, ReturnType<typeof makeTaskView>> = {
    [CHILD_BLOCKED]: makeTaskView(CHILD_BLOCKED, P1, "Recover failed payment retries", {
      parent_id: GOAL,
      needs_attention_reason: "Retry budget exhausted.",
    }),
    [QUEUED_TASK]: makeTaskView(QUEUED_TASK, P1, "Add receipt PDF export", {
      status: "ready",
      needs_attention_reason: "Same review feedback repeated.",
    }),
    [REVIEW_TASK]: makeTaskView(REVIEW_TASK, P1, "Review payment copy", {
      status: "review",
      priority: 7,
      needs_attention_reason: "Awaiting human review.",
    }),
    [P2_BLOCKED_TASK]: makeTaskView(P2_BLOCKED_TASK, P2, "Billing provider blocked", {
      needs_attention_reason: "Payment provider rejected.",
    }),
  };
  const projects = [makeProject(P1, "Checkout Revamp", "checkout"), makeProject(P2, "Billing Portal", "billing")];

  const handler = (request: ProxyRequest): ApiResponse => {
    const url = new URL(request.path, "http://localhost");
    const pathname = url.pathname;
    if (request.method === "GET" && pathname === "/api/v1/projects") {
      const archived = url.searchParams.get("status") === "archived";
      return ok({ items: archived ? [] : projects, next_cursor: null, has_more: false });
    }
    if (request.method === "GET" && pathname === "/api/v1/auth/session") {
      return ok({
        account: {
          id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
          email: "erik@example.test",
          display_name: "Erik Bolya",
          global_role: "owner",
          status: "active",
          revision: 1,
        },
        principal: {
          kind: "session",
          account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
          global_role: "owner",
          scopes: [],
          project_ids: [],
          read_only: false,
        },
        available_projects: projects.map((project) => ({
          id: project.id,
          name: project.name,
          slug: project.slug,
          status: project.status,
          role: "manager",
        })),
        csrf_token: "csrf-test",
        server_time: "2026-12-16T10:00:00.000Z",
      });
    }
    if (request.method === "GET" && pathname === "/api/v1/me/preferences") {
      return ok({
        schema_version: 1,
        revision: 1,
        theme_id: "atrium-dark",
        density: "compact",
        locale: options.locale ?? "en",
        layout: {},
        custom_themes: [],
      });
    }
    if (request.method === "GET" && pathname === "/api/v1/me/notifications/unread-count") {
      return ok({ unread_count: 0 });
    }
    if (request.method === "GET" && pathname === "/api/v1/me/notifications") {
      return ok({ items: [], next_cursor: null, has_more: false });
    }
    const attentionMatch = pathname.match(/^\/api\/v1\/projects\/([^/]+)\/needs-attention$/);
    if (request.method === "GET" && attentionMatch) {
      const projectId = decodeURIComponent(attentionMatch[1]!);
      if (state.failAttention) {
        return {
          status: 503,
          body: JSON.stringify({
            error: {
              code: "dependency_unavailable",
              message: "Attention projection unavailable.",
              request_id: "req-attention",
              retryable: true,
            },
          }),
        };
      }
      const items = state.attentionByProject[projectId] ?? [];
      return ok({
        project_id: projectId,
        generated_at: "2026-12-16T10:00:00.000Z",
        total: items.length,
        counts: [{ reason: "blocked", count: items.length }],
        items,
        truncated: false,
      });
    }
    const boardMatch = pathname.match(/^\/api\/v1\/projects\/([^/]+)\/board$/);
    if (request.method === "GET" && boardMatch) {
      const projectId = decodeURIComponent(boardMatch[1]!);
      const cursor = url.searchParams.get("cursor");
      if (projectId === P2) {
        return ok({
          project_id: projectId,
          revision: 3,
          as_of_seq: 3,
          server_time: "2026-12-16T10:00:00.000Z",
          counts: { queued: 0, in_progress: 1, failed: 0, done: 0, cancelled: 0, total: 1 },
          total_count: 1,
          items: [
            makeBoardItem({
              id: P2_BLOCKED_TASK,
              title: "Billing provider blocked",
              tab: "in_progress",
              status: "blocked",
              needs_attention: true,
              needs_attention_reason: "Payment provider rejected.",
              priority: 6,
            }),
          ],
          has_more: false,
        });
      }
      const secondPage = cursor === "page-2";
      const items = secondPage ? p1BoardPageTwo() : p1BoardPageOne();
      return ok({
        project_id: projectId,
        revision: 2,
        as_of_seq: 2,
        server_time: "2026-12-16T10:00:00.000Z",
        counts: { queued: 1, in_progress: 1, failed: 0, done: 2, cancelled: 0, total: 4 },
        total_count: 4,
        items,
        has_more: !secondPage,
        ...(secondPage ? {} : { next_cursor: "page-2" }),
      });
    }
    const taskMatch = pathname.match(/^\/api\/v1\/tasks\/([^/]+)$/);
    if (request.method === "GET" && taskMatch) {
      const taskId = decodeURIComponent(taskMatch[1]!);
      const task = tasks[taskId];
      if (!task) {
        return {
          status: 404,
          body: JSON.stringify({ error: { code: "not_found", message: "Task not found." } }),
        };
      }
      return ok(task);
    }
    const feedbackMatch = pathname.match(/^\/api\/v1\/tasks\/([^/]+)\/feedback$/);
    if (request.method === "GET" && feedbackMatch) {
      const taskId = decodeURIComponent(feedbackMatch[1]!);
      const task = tasks[taskId];
      return ok({
        task_id: taskId,
        project_id: task?.project_id ?? P1,
        task_status: task?.status ?? "blocked",
        task_revision: task?.revision ?? 1,
        retry_guidance: task?.retry_guidance,
        last_feedback_signature: "sig-test",
        same_signature_streak: 2,
        attempts_used: task?.attempts_used ?? 1,
        max_attempts: task?.max_attempts ?? 3,
        infrastructure_attempts: 0,
        max_infrastructure_attempts: 5,
        decisions: { items: [], has_more: false },
      });
    }
    const runsMatch = pathname.match(/^\/api\/v1\/tasks\/([^/]+)\/runs$/);
    if (request.method === "GET" && runsMatch) {
      return ok({ items: [], has_more: false });
    }
    const commentsMatch = pathname.match(/^\/api\/v1\/tasks\/([^/]+)\/comments$/);
    if (request.method === "GET" && commentsMatch) {
      return ok({ items: [], has_more: false });
    }
    return {
      status: 404,
      body: JSON.stringify({
        error: { code: "not_found", message: "Not found.", request_id: "r", retryable: false },
      }),
    };
  };
  return { handler, state, tasks };
}

async function waitForShell(locale: "en" | "cs" = "en") {
  await settleWorkspaceImports();
  await screen.findByRole("navigation", {
    name: locale === "cs" ? "Moduly pracovního prostoru" : "Workspace modules",
  });
}

function projectStream(fake: ReturnType<typeof createFakeRuntime>, projectId: string) {
  return fake.calls.eventsOpen.find(
    (request) => request.path === `/api/v1/projects/${projectId}/events`,
  );
}

describe("Board needs-attention reconciliation", () => {
  it("reconciles the status bar count, attention tab badge/list and warns on ordinary cards", async () => {
    const user = userEvent.setup();
    const server = createAttentionServer();
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: server.handler });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();

    const status = await screen.findByRole("contentinfo", { name: "Status bar" });
    await waitFor(() => {
      expect(within(status).getByText("3 need attention")).toBeInTheDocument();
    });

    const attentionTab = screen.getByRole("tab", { name: /Needs attention: 3/ });
    expect(attentionTab).toHaveAttribute("data-board-tab", "attention");
    expect(attentionTab).toHaveAttribute("data-tab-count", "3");
    expect(within(attentionTab).getByText("3")).toBeInTheDocument();

    // Ordinary queued card gets an unmistakable warning marker and reason from the shared
    // project-scoped projection even though the board snapshot did not mark the card itself.
    const card = await screen.findByText("Add receipt PDF export");
    const queuedCard = card.closest("[data-board-card]") as HTMLElement;
    expect(queuedCard).toHaveAttribute("data-needs-attention", "true");
    expect(queuedCard).toHaveClass("border-warning-border");
    expect(
      within(queuedCard).getByText("Needs attention", { selector: "[data-board-attention='true']" }),
    ).toBeInTheDocument();
    expect(within(queuedCard).getByText("Reason: Same review feedback repeated.")).toBeInTheDocument();
    expect(queuedCard.querySelector("[data-board-attention='true'] svg")).not.toBeNull();

    // Attention view lists exactly the three server-reported items across different tabs/pages
    // and goal children, excluding non-attention cards.
    await user.click(attentionTab);
    const list = await screen.findByRole("list", { name: "Tasks needing attention" });
    const rows = list.querySelectorAll("[data-board-attention-item]");
    expect(rows).toHaveLength(3);
    expect(list).toHaveAttribute("data-board-attention-rendered", "3");
    expect(within(list).getByText("Recover failed payment retries")).toBeInTheDocument();
    expect(within(list).getByText("Add receipt PDF export")).toBeInTheDocument();
    expect(within(list).getByText("Review payment copy")).toBeInTheDocument();
    expect(within(list).queryByText("Ship checkout redesign")).not.toBeInTheDocument();
    expect(within(list).queryByText("Initial checkout audit")).not.toBeInTheDocument();

    // Each entry renders a warning indicator, status and reason/detail.
    const reviewRow = list.querySelector(
      `[data-board-attention-item="${REVIEW_TASK}"]`,
    ) as HTMLElement;
    expect(reviewRow).toHaveClass("border-warning-border");
    expect(within(reviewRow).getByText("Review")).toBeInTheDocument();
    expect(within(reviewRow).getByText("Reason: Awaiting human review.")).toBeInTheDocument();
    expect(within(reviewRow).getByText(/Awaiting human review, Proof ready/)).toBeInTheDocument();
    expect(reviewRow.querySelector("[data-board-attention-warning='true']")).not.toBeNull();
    expect(
      within(reviewRow).getByText("Needs attention", { selector: "[data-board-attention-badge='true']" }),
    ).toBeInTheDocument();

    const blockedRow = list.querySelector(
      `[data-board-attention-item="${CHILD_BLOCKED}"]`,
    ) as HTMLElement;
    expect(within(blockedRow).getByText("Blocked")).toBeInTheDocument();
    expect(within(blockedRow).getByText(/Blocked, Attempts exhausted/)).toBeInTheDocument();
    expect(within(blockedRow).getByText("Reason: Retry budget exhausted.")).toBeInTheDocument();

    // Selecting an item on another board tab/page opens task detail for that task.
    await user.click(
      within(list).getByRole("button", { name: "Open task Review payment copy" }),
    );
    const detail = await screen.findByRole("region", { name: "Overview" });
    expect(
      within(detail).getByRole("heading", { name: "Review payment copy" }),
    ).toBeInTheDocument();
    expect(
      fake.calls.api.some(
        (request) => request.method === "GET" && request.path === `/api/v1/tasks/${REVIEW_TASK}`,
      ),
    ).toBe(true);
  });

  it("switches projects without stale counts and clears attention on live refresh", async () => {
    const user = userEvent.setup();
    const server = createAttentionServer();
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: server.handler });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();

    const status = await screen.findByRole("contentinfo", { name: "Status bar" });
    await waitFor(() => expect(within(status).getByText("3 need attention")).toBeInTheDocument());
    const switcher = await screen.findByRole("button", {
      name: "Switch project (current: Checkout Revamp)",
    });
    await user.click(switcher);
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));

    await waitFor(() => expect(within(status).getByText("1 need attention")).toBeInTheDocument());
    const attentionTab = await screen.findByRole("tab", { name: /Needs attention: 1/ });
    expect(attentionTab).toHaveAttribute("data-tab-count", "1");
    await user.click(attentionTab);
    const list = await screen.findByRole("list", { name: "Tasks needing attention" });
    expect(list.querySelectorAll("[data-board-attention-item]")).toHaveLength(1);
    expect(within(list).getByText("Billing provider blocked")).toBeInTheDocument();
    expect(within(list).queryByText("Review payment copy")).not.toBeInTheDocument();

    // Wait for the project stream, clear attention on the server and emit a task mutation event.
    await waitFor(() => expect(projectStream(fake, P2)).toBeDefined());
    const stream = projectStream(fake, P2)!;
    server.state.attentionByProject[P2] = [];
    const event = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f71",
      seq: 9,
      stream_id: `project:${P2}`,
      type: "task.updated",
      version: 1,
      project_id: P2,
      occurred_at: "2026-12-16T10:05:00.000Z",
      actor: { kind: "system", id: "system" },
      resource: { kind: "task", id: P2_BLOCKED_TASK, revision: 5 },
      payload: { needs_attention: false },
    };
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data: `id: 9\nevent: task.updated\ndata: ${JSON.stringify(event)}\n\n`,
    });

    await waitFor(() => expect(within(status).getByText("0 need attention")).toBeInTheDocument());
    const clearedTab = screen.getByRole("tab", { name: /Needs attention: 0/ });
    expect(clearedTab).toHaveAttribute("data-tab-count", "0");
    expect(await screen.findByText("No tasks need attention.")).toBeInTheDocument();
    expect(screen.queryByText("Billing provider blocked")).not.toBeInTheDocument();
  });

  it("shows loading and error states without stale counts and retries the projection", async () => {
    const user = userEvent.setup();
    const server = createAttentionServer({ failAttention: true });
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: server.handler });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();

    const status = await screen.findByRole("contentinfo", { name: "Status bar" });
    await waitFor(() => expect(within(status).getByText("0 need attention")).toBeInTheDocument());
    const attentionTab = await screen.findByRole("tab", { name: /Needs attention: 0/ });
    expect(attentionTab).toHaveAttribute("data-tab-count", "0");
    await user.click(attentionTab);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Could not load attention items.");
    expect(screen.queryByRole("list", { name: "Tasks needing attention" })).not.toBeInTheDocument();
    await waitFor(() => expect(within(status).getByText("0 need attention")).toBeInTheDocument());

    const reads = () => fake.calls.api.filter(request =>
      request.method === "GET" && request.path.split("?")[0] === `/api/v1/projects/${P1}/needs-attention`,
    ).length;
    const failedReads = reads();
    server.state.failAttention = false;
    await user.click(within(alert).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(within(status).getByText("3 need attention")).toBeInTheDocument());
    expect(await screen.findByRole("list", { name: "Tasks needing attention" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /Needs attention: 3/ })).toHaveAttribute(
      "data-tab-count",
      "3",
    );
    expect(reads() - failedReads).toBe(1);
  });

  it("covers EN/CS board attention labels, empty states and count variants", async () => {
    const en = createHubI18n("en");
    const cs = createHubI18n("cs");
    expect(en.t("board.tab.attention")).toBe("Needs attention");
    expect(cs.t("board.tab.attention")).toBe("Vyžaduje pozornost");
    expect(en.t("board.attention.loading")).toBe("Loading attention items…");
    expect(cs.t("board.attention.loading")).toBe("Načítání položek vyžadujících pozornost…");
    expect(en.t("board.attention.empty")).toBe("No tasks need attention.");
    expect(cs.t("board.attention.empty")).toBe("Žádné úkoly nevyžadují pozornost.");
    expect(en.t("board.attention.error")).toBe("Could not load attention items.");
    expect(cs.t("board.attention.reason.attempts_exhausted")).toBe("Vyčerpány pokusy");
    expect(en.t("board.attention.countOne")).toContain("1");
    expect(cs.t("board.attention.countFew", { count: 3 })).toContain("3");
    expect(translate("en", "shell.status.attentionTitle", { count: 2 })).toBe(
      "Needs attention: 2",
    );
    expect(translate("cs", "shell.status.attentionTitle", { count: 2 })).toBe(
      "Vyžaduje pozornost: 2",
    );
    expect(translate("cs", "shell.attention.empty")).toBe("Žádné úkoly nevyžadují pozornost.");
    for (const key of Object.keys(hubCatalogs.en) as Array<keyof typeof hubCatalogs.en>) {
      expect(hubCatalogs.cs[key], `cs:${key}`).toBeTruthy();
    }

    const server = createAttentionServer({ locale: "cs" });
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: server.handler });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} locale="cs" />);
    await waitForShell("cs");
    const attentionTab = await screen.findByRole("tab", { name: /Vyžaduje pozornost: 3/ });
    await userEvent.setup().click(attentionTab);
    expect(await screen.findByRole("list", { name: "Úkoly vyžadující pozornost" })).toBeInTheDocument();
    expect(screen.getByText("3 úkoly vyžadují pozornost")).toBeInTheDocument();
    expect(screen.getByText("Důvody: Blokováno, Vyčerpány pokusy")).toBeInTheDocument();
  });
});
