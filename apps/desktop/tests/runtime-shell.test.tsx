import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { BUILT_IN_THEMES, getBuiltInTheme } from "@atrium/tokens";

import { makeBrief } from "./p8_01_brief_fakes";
import { AGENT_ID, TASK_ID, makeAgent, makeModelAvailabilityPause, makeRole, makeRun, makeTask, makeTeam } from "./p6_03_fakes";
import { makeStudy, makeRound, makeVariant, makeSecondVariant } from "./p6_04_fakes";
import { App } from "../src/app/App";
import { createFakeRuntime, createFakeSession } from "./helpers/fake-runtime";
// Transform the deferred modules during collection. The real auth, deferred
// view effects and navigation still run, without holding act open across I/O.
import "../src/app/runtime/runtime-shell";
import "../src/app/runtime/brief-view";
import "../src/app/runtime/studio-view";
import type { ProxyRequest } from "../src/lib/runtime/types";

const PROJECTS = [
  { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10", name: "Checkout Revamp", slug: "checkout", status: "active" },
  { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11", name: "Billing Portal", slug: "billing", status: "active" },
];

afterEach(() => {
  window.localStorage.clear();
});

const ARCHIVED_PROJECT = {
  id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e12",
  name: "Legacy Portal",
  slug: "legacy",
  status: "archived",
};

const LONG_PROJECTS = [
  ...PROJECTS,
  { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e13", name: "Mobile Checkout", slug: "mobile-checkout", status: "active" },
  { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e14", name: "Warehouse Ops", slug: "warehouse", status: "active" },
  { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e15", name: "Docs Site", slug: "docs", status: "active" },
  { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e16", name: "Notifications", slug: "notify", status: "active" },
  ARCHIVED_PROJECT,
];

function shellSession(options: {
  role?: "manager" | "viewer";
  globalRole?: "owner" | "member";
  readOnly?: boolean;
  scopes?: string[];
}) {
  const base = createFakeSession();
  return {
    ...base,
    account: { ...base.account, global_role: options.globalRole ?? "owner" },
    principal: {
      ...base.principal,
      read_only: options.readOnly ?? false,
      project_ids: PROJECTS.map(project => project.id),
      ...(options.scopes ? { scopes: options.scopes } : {}),
    },
    available_projects: PROJECTS.map((project) => ({
      ...project,
      role: options.role ?? "manager",
    })),
  };
}

function apiForProjects(extra?: (request: ProxyRequest) => ReturnType<typeof ok> | undefined) {
  return (request: ProxyRequest) => {
    const custom = extra?.(request);
    if (custom) return custom;
    const url = new URL(request.path, "http://localhost");
    if (request.method === "GET" && url.pathname === "/api/v1/projects") {
      const status = url.searchParams.get("status");
      return {
        status: 200,
        body: JSON.stringify({
          items: status === "archived" ? [] : PROJECTS,
          next_cursor: null,
          has_more: false,
        }),
      };
    }
    if (request.method === "GET" && url.pathname === "/api/v1/auth/session") {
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
        available_projects: PROJECTS.map((project) => ({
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
    if (request.method === "GET" && url.pathname === "/api/v1/me/preferences") {
      return ok({
        schema_version: 1,
        revision: 1,
        theme_id: "atrium-dark",
        density: "compact",
        locale: "en",
        layout: {},
        custom_themes: [],
      });
    }
    if (request.method === "GET" && url.pathname === "/api/v1/me/notifications/unread-count") {
      return ok({ unread_count: 0 });
    }
    if (request.method === "GET" && url.pathname === "/api/v1/me/notifications") {
      return ok({ items: [], next_cursor: null, has_more: false });
    }
    if (request.method === "GET" && /^\/api\/v1\/projects\/[^/]+\/needs-attention$/.test(url.pathname)) {
      return ok({
        project_id: url.pathname.split("/")[4] ?? PROJECTS[0]!.id,
        generated_at: "2026-12-16T10:00:00.000Z",
        total: 0,
        counts: [],
        items: [],
        truncated: false,
      });
    }
    if (request.method === "GET" && /^\/api\/v1\/projects\/[^/]+\/runs$/.test(url.pathname)) {
      return ok({ items: [], has_more: false });
    }
    if (request.method === "GET" && url.pathname.startsWith("/api/v1/projects/") && url.pathname.endsWith("/board")) {
      return {
        status: 200,
        body: JSON.stringify({
          project_id: url.pathname.split("/")[4], revision: 1, as_of_seq: 0,
          counts: { backlog: 0, queued: 0, in_progress: 0, failed: 0, done: 0, cancelled: 0, total: 0 },
          total_count: 0, items: [], has_more: false,
        }),
        stream_seq: 0,
      };
    }
    return {
      status: 404,
      body: JSON.stringify({ error: { code: "not_found", message: "Not found.", request_id: "r", retryable: false } }),
    };
  };
}

function ok(body: unknown, streamSeq?: number) {
  return {
    status: 200,
    body: JSON.stringify(body),
    ...(streamSeq !== undefined ? { stream_seq: streamSeq } : {}),
  };
}

async function renderAuthenticated(
  options: Parameters<typeof createFakeRuntime>[0] = {},
  appProps: { initialLabel?: "hub" | "studio" | "capture" | "brief"; locale?: "en" | "cs" } = {},
) {
  const fake = createFakeRuntime({ initialAuth: "authenticated", ...options });
  const result = render(
    <App
      runtime={fake.runtime}
      initialSettings={fake.state.settings}
      initialLabel={appProps.initialLabel}
      locale={appProps.locale}
    />,
  );
  await screen.findByRole("navigation", { name: /Workspace modules|Moduly pracovního prostoru/ });
  return { fake, ...result };
}

describe("Runtime desktop shell (auth-gated Tauri shell)", () => {
  it.each([
    ["Send to Aria", "intake"],
    ["Save to backlog", "tasks"],
  ] as const)("checks a lost %s submission through the native proxy", async (name, route) => {
    const user = userEvent.setup({ delay: null });
    const project_id = PROJECTS[0]!.id;
    const path = `/api/v1/projects/${project_id}/${route}`;
    const title = "Check receipts";
    const task = makeTask({ project_id, title, status: route === "tasks" ? "backlog" : "ready", role_key: "orchestrator" });
    const writes: ProxyRequest[] = [];
    const session = shellSession({ scopes: ["project:read", "task:read", "task:write", "task:queue", "events:read"] });
    await renderAuthenticated({ session, apiHandler: apiForProjects(request => {
      if (request.method !== "POST" || !request.path.startsWith(path)) return;
      writes.push(structuredClone(request));
      if (request.path === path) throw new TypeError("Connection lost");
      if (request.path === `${path}/replay`) {
        return route === "tasks" ? ok(task) : { ...ok({ task, artifacts: [] }), status: 201 };
      }
    }) });

    await user.click(await screen.findByRole("button", { name: "New task" }));
    const dialog = within(await screen.findByRole("dialog", { name: "New task" }));
    await user.type(dialog.getByLabelText("Message"), title);
    await user.click(dialog.getByRole("button", { name }));
    const check = await dialog.findByRole("button", { name: "Check submission" });
    expect(dialog.getByLabelText("Message")).toBeDisabled();
    expect(writes).toHaveLength(1);
    expect(screen.queryByText("Task created")).toBeNull();
    await user.click(check);
    expect(await screen.findByText("Task created")).toBeVisible();
    expect(screen.queryByRole("dialog", { name: "New task" })).toBeNull();
    const body = route === "tasks"
      ? { title, description: title, kind: "implementation", role_key: "orchestrator" }
      : { message: title };
    expect(writes.map(r => r.path)).toEqual([path, `${path}/replay`]);
    expect(writes[0]!.body).toEqual(body);
    expect(JSON.stringify(writes[1]!.body)).toBe(JSON.stringify(writes[0]!.body));
    expect(writes[0]!.idempotency_key).toMatch(/\S/);
    expect(writes[1]!.idempotency_key).toBe(writes[0]!.idempotency_key);
  });

  it("updates the permissions of an open shell dialog from the account stream without changing projects", async () => {
    const user = userEvent.setup({ delay: null });
    const manager = shellSession({ role: "manager", globalRole: "member" });
    const viewer = shellSession({ role: "viewer", globalRole: "member" });
    let access = manager;
    const { fake } = await renderAuthenticated({
      session: manager, credentialKind: "session",
      apiHandler: apiForProjects(request => {
        if (request.path === "/api/v1/auth/session") {
          return ok({ ...access, principal: { ...access.principal, kind: "session" } });
        }
      }),
    }, { initialLabel: "brief" });
    await user.click(await screen.findByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    await user.click(await screen.findByRole("menuitem", { name: "Project settings..." }));
    const settings = within(await screen.findByRole("dialog", { name: "Project settings" }));
    const name = settings.getByLabelText("Project name");
    await user.type(name, " draft");
    const save = settings.getByRole("button", { name: "Save project" });
    expect(save).toBeEnabled();
    await waitFor(() => expect(fake.calls.eventsOpen.some(req => req.path === "/api/v1/me/events")).toBe(true));
    access = viewer;
    const projectId = PROJECTS[0]!.id;
    const change = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eee", seq: 9, version: 1,
      type: "membership.updated", stream_id: `project:${projectId}`, project_id: projectId,
      occurred_at: "2026-12-16T10:00:00.000Z", actor: { kind: "system", id: "system" },
      payload: { account_id: manager.account.id, role: "viewer" },
    };
    act(() => fake.emitSse("/api/v1/me/events", { kind: "chunk", data: `id: 9\ndata: ${JSON.stringify(change)}\n\n` }));
    await waitFor(() => expect(save).toBeDisabled());
    expect(name).toHaveValue("Checkout Revamp draft");
    await user.click(settings.getByText("Close", { selector: "button" }));
    await user.click(await screen.findByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    expect(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" })).toBeVisible();
    expect(screen.queryByRole("menuitem", { name: "Project settings..." })).toBeNull();
    expect(fake.calls.api.some(req => req.method === "PATCH")).toBe(false);
  });

  it("drops revoked project notifications and attention from an open center even when refresh fails", async () => {
    const user = userEvent.setup({ delay: null });
    const manager = shellSession({ role: "manager", globalRole: "member" });
    let lost = false;
    const {fake} = await renderAuthenticated({
      session: manager, credentialKind: "session",
      apiHandler: apiForProjects(request => {
        const url = new URL(request.path, "http://localhost");
        if (url.pathname === "/api/v1/auth/session") {
          return ok({ ...manager, principal: { ...manager.principal, kind: "session" },
            available_projects: lost ? manager.available_projects.slice(1) : manager.available_projects });
        }
        if (url.pathname === "/api/v1/me/notifications") {
          if (lost) return { status: 503, body: JSON.stringify({error:{code:"dependency_unavailable"}}) };
          return ok({items: [{id:"n1",account_id: manager.account.id,project_id:PROJECTS[0]!.id,
            title:"Private notification",summary:"Hidden project",kind:"system",created_at:"2026-12-16T10:00:00.000Z"}],has_more:false});
        }
        if (url.pathname === "/api/v1/me/notifications/unread-count") return ok({unread_count: 1});
        if (lost && url.pathname === "/api/v1/projects" && !url.searchParams.has("status")) {
          return ok({ items: PROJECTS.slice(1), has_more: false });
        }
      }),
    }, { initialLabel: "brief" });
    await user.click(await screen.findByRole("button", {name:"Notifications, 1 unread"}));
    expect(await screen.findByText("Private notification")).toBeVisible();
    const path = `/api/v1/projects/${PROJECTS[0]!.id}/events`;
    await waitFor(() => expect(fake.calls.eventsOpen.some(req => req.path === path)).toBe(true));
    lost = true;
    act(() => fake.emitSse(path, { kind: "closed", status: 200 }));
    await waitFor(() => expect(document.querySelector("[data-brief-project-id]")).toHaveAttribute("data-brief-project-id", PROJECTS[1]!.id));
    expect(screen.queryByText("Private notification")).toBeNull();
    expect(fake.calls.tray.at(-1)).toEqual({unread: 0, needsAttention: 0});
    expect(fake.calls.logouts).toHaveLength(0);
  });

  it("keeps the selected project's attention and access when another grant is revoked during a refresh", async () => {
    const user = userEvent.setup({ delay: null });
    const manager = shellSession({ globalRole: "member", scopes: ["project:read", "project:write", "events:read"] });
    const [selected, other] = [PROJECTS[0]!, PROJECTS[1]!];
    const notices = [selected, other].map(({ id, name }) => ({
      id: `notice-${id}`, project_id: id, title: `${name} alert`, kind: "system",
      created_at: "2026-12-16T10:00:00.000Z",
    }));
    let response: "initial" | "late" | "revoked" | "reconnected" = "initial";
    let reply!: (result: ReturnType<typeof ok>) => void;
    const pending = new Promise<ReturnType<typeof ok>>(resolve => { reply = resolve; });
    const page = (items: typeof notices) => ok({ items, has_more: false }, 22);
    const base = apiForProjects();
    const { fake } = await renderAuthenticated({
      session: manager, credentialKind: "pat",
      apiHandler: request => {
        const url = new URL(request.path, "http://localhost");
        const lost = response === "revoked" || response === "reconnected";
        if (url.pathname === "/api/v1/auth/session") {
          return ok(lost ? {
            ...manager, available_projects: manager.available_projects.slice(0, 1),
            principal: { ...manager.principal, project_ids: [selected.id] },
          } : manager);
        }
        if (url.pathname === "/api/v1/projects" && !url.searchParams.has("status") && lost) {
          return ok({ items: [selected], has_more: false });
        }
        if (url.pathname.endsWith("/needs-attention")) return ok({ project_id: selected.id, items: [], total: 3 });
        if (url.pathname === "/api/v1/me/notifications/unread-count") return ok({ unread_count: lost ? 1 : 2 });
        if (url.pathname === "/api/v1/me/notifications") {
          if (response === "late") return pending;
          if (response === "revoked") return { ...ok({ error: { code: "dependency_unavailable" } }), status: 503 };
          return page(lost ? notices.slice(0, 1) : notices);
        }
        return base(request);
      },
    }, { initialLabel: "brief" });
    await user.click(await screen.findByRole("button", { name: "Notifications, 2 unread" }));
    expect(await screen.findByText("Billing Portal alert")).toBeVisible();
    await waitFor(() => expect(fake.calls.tray.at(-1)).toEqual({ unread: 2, needsAttention: 3 }));
    const path = "/api/v1/me/events";
    const account = fake.calls.eventsOpen.find(request => request.path === path)!;
    expect(account.last_event_id).toBe(22);
    response = "late";
    const event = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eee", seq: 23, version: 1,
      type: "notification.created", stream_id: `account:${manager.account.id}`, project_id: null,
      occurred_at: "2026-12-16T10:00:00.000Z", actor: { kind: "system", id: "system" },
      payload: { notification_id: "new", project_id: other.id, kind: "system" },
    };
    act(() => fake.emitSse(account.stream_id, { kind: "chunk", data: `id: 23\ndata: ${JSON.stringify(event)}\n\n` }));
    await waitFor(() => expect(fake.calls.api.filter(req => req.path.startsWith("/api/v1/me/notifications?"))).toHaveLength(2));
    // The reconnect timer can fire while we inspect the failed refresh. Hold
    // acceptance of the account stream until the notification endpoint is back.
    let acceptStream!: () => void;
    const connected = new Promise<void>(resolve => { acceptStream = resolve; });
    const open = fake.bridge.eventsOpen;
    vi.spyOn(fake.bridge, "eventsOpen").mockImplementation(async (request, handler, owner) => {
      const close = await open(request, handler, owner);
      if (request.path === path) await connected;
      return close;
    });
    response = "revoked";
    act(() => fake.emitSse(account.stream_id, { kind: "closed", status: 200 }));
    const center = within(screen.getByRole("dialog", { name: "Notifications" }));
    expect(await center.findByRole("button", { name: "Retry" })).toBeVisible();
    expect(center.queryByText("Billing Portal alert")).toBeNull();
    expect(fake.calls.tray.at(-1)).toEqual({ unread: 0, needsAttention: 3 });
    await waitFor(() => expect(fake.calls.eventsOpen.filter(req => req.path === path).at(-1)?.last_event_id).toBe(23));
    response = "reconnected";
    await act(async () => acceptStream());
    expect(await center.findByText("Checkout Revamp alert")).toBeVisible();
    await act(async () => { reply(page(notices)); await pending; });
    expect(center.queryByText("Billing Portal alert")).toBeNull();
    expect(document.querySelector('[data-slot="needs-attention-summary"]')).toHaveTextContent("3");
    expect(fake.calls.tray.at(-1)).toEqual({ unread: 1, needsAttention: 3 });
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    expect(await screen.findByRole("menuitem", { name: "Project settings..." })).toBeEnabled();
    expect(screen.queryByRole("menuitemradio", { name: other.name })).toBeNull();
    expect(fake.calls.logouts).toHaveLength(0);
  });

  it("keeps account event counts out of the selected project's attention badge", async () => {
    const user = userEvent.setup({ delay: null });
    const { fake } = await renderAuthenticated({
      apiHandler: apiForProjects(request => {
        if (request.path.endsWith("/needs-attention")) return ok({ project_id: PROJECTS[0]!.id, items: [], total: 4 });
      }),
    }, { initialLabel: "brief" });
    await waitFor(() => expect(fake.calls.tray.at(-1)).toEqual({ unread: 0, needsAttention: 4 }));
    const other = PROJECTS[1]!.id;
    const message = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eee", seq: 23, version: 1,
      type: "notification.created", stream_id: "account:test", project_id: null,
      occurred_at: "2026-12-16T10:00:00.000Z", actor: { kind: "system", id: "system" },
      payload: { project_id: other, needs_attention_count: 7, notification: {
        id: "billing-alert", project_id: other, kind: "system", title: "Billing Portal alert",
        created_at: "2026-12-16T10:00:00.000Z",
      } },
    };
    act(() => fake.emitSse("/api/v1/me/events", { kind: "chunk", data: `id: 23\ndata: ${JSON.stringify(message)}\n\n` }));
    await user.click(await screen.findByRole("button", { name: "Notifications, 1 unread" }));
    expect(within(screen.getByRole("dialog", { name: "Notifications" })).getByText("Billing Portal alert")).toBeVisible();
    expect(document.querySelector('[data-slot="needs-attention-summary"]')).toHaveTextContent("4");
    expect(fake.calls.tray.at(-1)).toEqual({ unread: 1, needsAttention: 4 });
    expect(fake.calls.tray.some(tray => tray.needsAttention === 7)).toBe(false);
  });

  it("reconciles an inaccessible project after the stream closes without a final event", async () => {
    const user = userEvent.setup({ delay: null });
    const manager = shellSession({ role: "manager", globalRole: "member" });
    let lost = false;
    const {fake} = await renderAuthenticated({
      session: manager, credentialKind: "session",
      apiHandler: apiForProjects(request => {
        const url = new URL(request.path, "http://localhost");
        if (url.pathname === "/api/v1/auth/session") {
          return ok({ ...manager, principal: { ...manager.principal, kind: "session" },
            available_projects: lost ? manager.available_projects.slice(1) : manager.available_projects });
        }
        if (lost && url.pathname === "/api/v1/projects" && !url.searchParams.has("status")) {
          return ok({ items: PROJECTS.slice(1), has_more: false });
        }
      }),
    }, { initialLabel: "brief" });
    await user.click(await screen.findByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    await user.click(await screen.findByRole("menuitem", { name: "Project settings..." }));
    await user.type(await screen.findByLabelText("Project name"), " private draft");
    const projectPath = `/api/v1/projects/${PROJECTS[0]!.id}/events`;
    await waitFor(() => expect(fake.calls.eventsOpen.some(req => req.path === projectPath)).toBe(true));
    lost = true;
    act(() => fake.emitSse(projectPath, { kind: "closed", status: 200 }));
    expect(await screen.findByRole("button", { name: /Switch project .*Billing Portal/ })).toBeVisible();
    expect(screen.queryByRole("dialog", { name: "Project settings" })).toBeNull();
    expect(document.body.textContent).not.toContain("private draft");
    expect(document.querySelector("[data-brief-project-id]")).toHaveAttribute("data-brief-project-id", PROJECTS[1]!.id);
    await user.click(screen.getByRole("button", { name: /Switch project .*Billing Portal/ }));
    expect(screen.queryByRole("menuitemradio", { name: "Checkout Revamp" })).toBeNull();
    expect(fake.calls.logouts).toHaveLength(0);
  });

  it("retries the archive from Brief without losing the active project", async () => {
    const user = userEvent.setup();
    let failed = true;
    await renderAuthenticated({apiHandler: apiForProjects(request => {
      if (!request.path.includes("status=archived")) return;
      return failed ? {...ok({error:{code:"offline",message:"Offline"}}),status:503}
        : ok({items:[ARCHIVED_PROJECT],has_more:false});
    })}, {initialLabel:"brief"});
    const warning = await screen.findByText("Could not load archived projects.");
    const selected = await screen.findByRole("button", {name:/Switch project .*Checkout Revamp/});
    failed = false;
    await user.click(within(warning).getByRole("button",{name:"Retry"}));
    await waitFor(() => expect(screen.queryByText("Could not load archived projects.")).toBeNull());
    await user.click(selected);
    expect(await screen.findByText(/Archived · 1/)).toBeVisible();
  });
  it("renders title bar, activity rail, status bar and server projects with token classes and no inspector", async () => {
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });

    const shell = document.querySelector('[data-slot="app-shell"]') as HTMLElement;
    expect(shell).toHaveClass("bg-window", "text-primary", "relative");
    // Both the title bar and the Hub project controls must be mounted.
    expect(await screen.findByRole("heading", { name: "Checkout Revamp" })).toBeVisible();
    const banner = screen.getByRole("banner");
    // The packaged window uses native Windows decorations; the in-app toolbar must not add a
    // second drag region or duplicate minimize/maximize/close controls.
    expect(banner).not.toHaveAttribute("data-tauri-drag-region");
    expect(within(banner).getByText("Atrium")).toHaveClass("text-primary", "font-semibold");
    const brandMark = document.querySelector('[data-slot="brand-mark"]');
    expect(brandMark).toHaveClass("bg-brand", "text-on-brand");
    expect(screen.getByRole("button", { name: "Open command palette" })).toBeInTheDocument();
    const right = banner.querySelector('[data-slot="titlebar-right"]') as HTMLElement;
    expect(within(right).getAllByRole("button")).toHaveLength(1);
    const bell = within(right).getByRole("button", { name: "Notifications" });
    expect(bell).toHaveAttribute("aria-haspopup", "dialog");
    expect(bell).toHaveAttribute("aria-expanded", "false");
    expect(within(right).queryByRole("button", { name: /^Theme:/ })).not.toBeInTheDocument();
    expect(within(right).queryByRole("button", { name: "Settings" })).not.toBeInTheDocument();
    expect(within(right).queryByLabelText("Atrium Teal accent")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Theme:/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Settings" })).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Atrium Teal accent")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Minimize window" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Maximize window" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Close window" })).not.toBeInTheDocument();

    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute("aria-current", "page");
    for (const label of ["Design", "Capture", "Brief", "Ops"]) {
      expect(within(rail).getByRole("button", { name: label })).toBeInTheDocument();
    }
    expect(screen.getByRole("button", { name: "Account: Erik Bolya" })).toBeInTheDocument();

    expect(document.querySelector('[data-slot="inspector"]')).toBeNull();
    expect(screen.queryByText("Toggle inspector")).not.toBeInTheDocument();

    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(within(status).getByText("No active run")).toBeInTheDocument();
    expect(within(status).getByText(`v${(await import("../package.json")).version}`)).toBeInTheDocument();
    expect(within(status).getByText("100%")).toBeInTheDocument();
    expect(within(status).getByText("0 unread")).toBeInTheDocument();
    expect(within(status).getByText("0 need attention")).toBeInTheDocument();
    await waitFor(() => {
      expect(within(status).getByText("Live updates")).toBeInTheDocument();
    });
    expect(
      status.querySelector('[data-connection-state="live"]'),
    ).not.toBeNull();

    // Projects come from the server snapshot via the Rust proxy, not mock data.
    const projectSwitcher = await screen.findByRole("button", {
      name: "Switch project (current: Checkout Revamp)",
    });
    expect(projectSwitcher).toBeInTheDocument();
    expect(
      within(banner).getByRole("button", {
        name: "Switch project (current: Checkout Revamp)",
      }),
    ).toBeInTheDocument();
    expect(within(banner).queryByRole("button", { name: /^New project/ })).not.toBeInTheDocument();
    expect(
      fake.calls.api.some((request) => request.path.startsWith("/api/v1/projects?limit=200")),
    ).toBe(true);
    expect(fake.calls.eventsOpen.some((request) => request.path === "/api/v1/me/events")).toBe(true);
  });

  it("shows the selected project's active runs in the status bar and updates live", async () => {
    const taskId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
    const projectId = PROJECTS[0]!.id;
    let runs: Array<Record<string, unknown>> = [
      {
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70",
        task_id: taskId,
        project_id: projectId,
        attempt_number: 1,
        status: "running",
        created_at: "2026-12-16T10:00:00.000Z",
        updated_at: "2026-12-16T10:00:00.000Z",
        revision: 1,
      },
    ];
    const { fake } = await renderAuthenticated({
      apiHandler: apiForProjects((request) => {
        const url = new URL(request.path, "http://localhost");
        if (
          request.method === "GET" &&
          /^\/api\/v1\/projects\/[^/]+\/runs$/.test(url.pathname)
        ) {
          return ok({ items: runs, has_more: false });
        }
        return undefined;
      }),
    });
    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    await waitFor(() => expect(within(status).getByText("1 active run")).toBeInTheDocument());
    expect(within(status).getByText("Task 0193b7a2 · Running")).toBeInTheDocument();
    expect(within(status).queryByText("No active run")).not.toBeInTheDocument();
    const activeRun = status.querySelector('[data-slot="status-active-run"]') as HTMLElement;
    expect(activeRun).toHaveAttribute("data-run-status", "running");
    expect(activeRun).toHaveAttribute("data-task-id", taskId);

    await waitFor(() =>
      expect(
        fake.calls.eventsOpen.some((request) =>
          request.path.includes(`/projects/${projectId}/events`),
        ),
      ).toBe(true),
    );
    const stream = fake.calls.eventsOpen.find((request) =>
      request.path.includes(`/projects/${projectId}/events`),
    )!;
    const nextRunId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71";
    runs = [
      {
        ...runs[0],
        id: nextRunId,
        status: "waiting_for_approval",
        revision: 2,
      },
    ];
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data: `id: 1\nevent: run.status_changed\ndata: ${JSON.stringify({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01",
        seq: 1,
        stream_id: `project:${projectId}`,
        type: "run.status_changed",
        version: 1,
        project_id: projectId,
        occurred_at: "2026-12-16T10:05:00.000Z",
        actor: { kind: "worker", id: "wsl-worker-1" },
        resource: { kind: "run", id: nextRunId, revision: 2 },
        payload: { from_status: "running", to_status: "waiting_for_approval" },
      })}\n\n`,
    });
    await waitFor(() =>
      expect(
        within(status).getByText("Task 0193b7a2 · Waiting for approval"),
      ).toBeInTheDocument(),
    );
    expect(
      status.querySelector('[data-slot="status-active-run"]'),
    ).toHaveAttribute("data-run-id", nextRunId);
    expect(
      status.querySelector('[data-slot="status-active-run"]'),
    ).toHaveAttribute("data-run-status", "waiting_for_approval");

    runs = [];
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data: `id: 2\nevent: run.status_changed\ndata: ${JSON.stringify({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f02",
        seq: 2,
        stream_id: `project:${projectId}`,
        type: "run.status_changed",
        version: 1,
        project_id: projectId,
        occurred_at: "2026-12-16T10:06:00.000Z",
        actor: { kind: "worker", id: "wsl-worker-1" },
        resource: { kind: "run", id: nextRunId, revision: 3 },
        payload: { from_status: "waiting_for_approval", to_status: "succeeded" },
      })}\n\n`,
    });
    await waitFor(() => expect(within(status).getByText("No active run")).toBeInTheDocument());
  });

  it.each(["cursor reset", "connection closed"] as const)(
    "refreshes the status bar and team roster after %s without another run event", async change => {
      const project_id = PROJECTS[0]!.id;
      const projectPath = `/api/v1/projects/${project_id}`;
      const run = makeRun({ project_id, agent_id: AGENT_ID, agent_model: "local/old" });
      let recovered = false;
      const { fake } = await renderAuthenticated({ apiHandler: apiForProjects(request => {
        const path = new URL(request.path, "http://localhost").pathname;
        const list = (items: unknown[]) => ok({ project_id, items, has_more: false });
        if (path === `/api/v1/tasks/${TASK_ID}`) return ok(makeTask({ project_id }));
        if (path === `${projectPath}/board`) return ok({
          project_id, revision: 1, as_of_seq: recovered ? 29 : 11, items: [], has_more: false,
          counts: { queued: 0, in_progress: 0, failed: 0, done: 0, cancelled: 0, total: 0 }, total_count: 0,
        }, recovered ? 29 : 11);
        if (path === `${projectPath}/runs`) return list(recovered ? [] : [run]);
        if (path === `${projectPath}/teams`) return list([makeTeam({ project_id })]);
        if (path === `${projectPath}/roles`) return list([makeRole({ project_id })]);
        if (path === `${projectPath}/agents`) return list([makeAgent({ project_id, name: recovered ? "New builder" : "Old builder" })]);
        if (path === `${projectPath}/model-availability`) {
          return list(recovered ? [] : [makeModelAvailabilityPause({ project_id, worker_name: "Old host" })]);
        }
      }) });
      const status = screen.getByRole("contentinfo", { name: "Status bar" });
      const roster = await screen.findByRole("complementary", { name: "Team roster" });
      expect(await within(status).findByText("1 active run")).toBeVisible();
      expect(await within(roster).findByText("Old builder")).toBeVisible();
      expect(roster).toHaveTextContent("Old host");
      expect(roster.querySelector("[data-agent-current-run]")).toHaveAttribute("data-agent-current-run", run.id);
      const opens = () => fake.calls.eventsOpen.filter(req => req.path.includes(`${projectPath}/events`));
      await waitFor(() => expect(opens()).toHaveLength(1));
      recovered = true;
      const stream = opens()[0]!.stream_id;
      act(() => fake.emitSse(stream, change === "connection closed" ? { kind: "closed", status: 200 } : {
        kind: "chunk", data: `id: 20\ndata: ${JSON.stringify({
          id: "reset", type: "stream.reset", version: 1, seq: 20, project_id, stream_id: `project:${project_id}`,
          occurred_at: "2026-12-16T10:06:00.000Z", actor: { kind: "system", id: "system" },
          payload: { reason: "cursor_expired", snapshot_required: true },
        })}\n\n`,
      }));
      await waitFor(() => expect(opens()).toHaveLength(2), { timeout: 5000 });
      expect(await within(status).findByText("No active run")).toBeVisible();
      expect(await within(roster).findByText("New builder")).toBeVisible();
      expect(roster).not.toHaveTextContent(/Old builder|Old host|local\/old/);
      expect(roster.querySelector("[data-agent-current-run]")).toBeNull();
    },
  );

  it.each(["denied", "foreign", "foreign next page", "bad cursor", "terminal", "malformed"] as const)(
    "removes stale status details and distinguishes unknown from idle after %s", async problem => {
      const projectId = PROJECTS[0]!.id;
      const run = { id: "current", project_id: projectId, task_id: "private-task", status: "running", revision: 1 };
      let failed = false;
      const { fake } = await renderAuthenticated({ apiHandler: apiForProjects(request => {
        const url = new URL(request.path, "http://localhost");
        if (url.pathname !== `/api/v1/projects/${projectId}/runs`) return;
        if (!failed) return ok({ items: [run], has_more: false });
        if (problem === "denied") return { status: 403, body: JSON.stringify({ error: { code: "forbidden" } }) };
        if (problem === "malformed") return ok({ items: [{ ...run, task_id: "" }], has_more: false });
        if (problem === "terminal") return ok({ items: [{ ...run, status: "succeeded" }], has_more: false });
        if (problem === "bad cursor" || (problem === "foreign next page" && !url.searchParams.has("cursor"))) {
          return ok({ items: [run], has_more: true, next_cursor: "another" });
        }
        return ok({ items: [{ ...run, task_id: "foreign-task", project_id: "another" }], has_more: false });
      }) });
      const status = screen.getByRole("contentinfo", { name: "Status bar" });
      expect(await within(status).findByText("Task private- · Running")).toBeVisible();
      const path = `/api/v1/projects/${projectId}/events`;
      await waitFor(() => expect(fake.calls.eventsOpen.some(req => req.path.includes(path))).toBe(true));
      const stream = fake.calls.eventsOpen.find(req => req.path.includes(path))!;
      failed = true;
      act(() => fake.emitSse(stream.stream_id, { kind: "chunk", data: `id: 4\ndata: ${JSON.stringify({
        id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f04", seq: 4, type: "run.status_changed",
        project_id: projectId, stream_id: `project:${projectId}`, version: 1,
        occurred_at: "2026-12-16T10:06:00.000Z", actor: { kind: "system", id: "system" },
        resource: { kind: "run", id: run.id, revision: 2 },
        payload: { task_id: run.task_id, to_status: "waiting_for_approval" },
      })}\n\n` }));
      expect(await within(status).findByText("Run status unavailable")).toBeVisible();
      expect(status.querySelector("[data-task-id]")).toBeNull();
      expect(status).not.toHaveTextContent(/private-|foreign-|No active run|1 active run/);
    },
  );

  it("counts the complete active run list across cursors and keeps a suspended review in history", async () => {
    const projectId = PROJECTS[0]!.id;
    const run = { id: "current", project_id: projectId, task_id: "first-task", status: "running", revision: 1 };
    await renderAuthenticated({ apiHandler: apiForProjects(request => {
      const url = new URL(request.path, "http://localhost");
      if (url.pathname !== `/api/v1/projects/${projectId}/runs`) return;
      if (!url.searchParams.has("cursor")) return ok({ items: [run], has_more: true, next_cursor: "page2" });
      return ok({ items: [{ ...run, id: "older", task_id: "second-task", status: "waiting_for_approval",
        agent_released_at: "2026-12-16T10:05:00Z" }], has_more: false });
    }) });
    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(await within(status).findByText("2 active runs")).toBeVisible();
    expect(status.querySelector("[data-run-id]")).toHaveAttribute("data-task-id", "first-task");
  });

  it("shows loading, empty and error states for the Hub project snapshot", async () => {
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" });
    fake.calls.api.length = 0;
    // Switching project opens its project stream and requests that project's board snapshot.
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Switch project (current: Checkout Revamp)" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    await waitFor(() => {
      expect(
        fake.calls.eventsOpen.some((request) =>
          request.path.includes(`/projects/${PROJECTS[1]!.id}/events`),
        ),
      ).toBe(true);
    });
    expect(
      fake.calls.api.some((request) => request.path.endsWith(`/${PROJECTS[1]!.id}/board`)),
    ).toBe(true);
    expect(
      await screen.findByRole("button", { name: "Switch project (current: Billing Portal)" }),
    ).toBeInTheDocument();
  });

  it("syncs project selection across the shell titlebar switcher, Hub header and project SSE stream", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    expect(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText("Switch project")).not.toBeInTheDocument();
    await waitFor(() => {
      expect(fake.calls.eventsOpen.some((request) =>
        request.path.includes(`/projects/${PROJECTS[0]!.id}/events`),
      )).toBe(true);
    });
    const oldStream = fake.calls.eventsOpen.find((request) =>
      request.path.includes(`/projects/${PROJECTS[0]!.id}/events`),
    )!;

    await user.click(screen.getByRole("button", { name: "Switch project (current: Checkout Revamp)" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    expect(
      await screen.findByRole("button", { name: "Switch project (current: Billing Portal)" }),
    ).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Billing Portal" })).toBeInTheDocument();
    expect(await screen.findByRole("tab", { name: "Backlog: 0" })).toBeVisible();
    await waitFor(() => {
      expect(fake.calls.eventsOpen.some((request) =>
        request.path.includes(`/projects/${PROJECTS[1]!.id}/events`),
      )).toBe(true);
      expect(fake.calls.eventsCloses).toContain(oldStream.stream_id);
    });
    expect(
      fake.calls.api.some((request) =>
        request.path.endsWith(`/${PROJECTS[1]!.id}/board`),
      ),
    ).toBe(true);
  });

  it("opens the project settings dialog from the shell project menu", async () => {
    const user = userEvent.setup();
    await renderAuthenticated({ apiHandler: apiForProjects(), credentialKind: "session" });
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Project settings..." }));
    const dialog = await screen.findByRole("dialog", { name: "Project settings" });
    expect(within(dialog).getByLabelText("Project name")).toHaveValue("Checkout Revamp");
    await user.keyboard("{Escape}");
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Project settings" })).not.toBeInTheDocument(),
    );
  });

  it("searches long project lists, marks the active project and shows live/archived status", async () => {
    const user = userEvent.setup();
    const listProjects = (request: ProxyRequest) => {
      const url = new URL(request.path, "http://localhost");
      if (request.method === "GET" && url.pathname === "/api/v1/projects") {
        return {
          status: 200,
          body: JSON.stringify({
            items: url.searchParams.get("status") === "archived" ? [] : LONG_PROJECTS,
            next_cursor: null,
            has_more: false,
          }),
        };
      }
      return undefined;
    };
    await renderAuthenticated(
      { apiHandler: apiForProjects(listProjects), credentialKind: "session" },
      { initialLabel: "brief" },
    );
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );

    const search = await screen.findByRole("searchbox", { name: "Search projects" });
    const activeItem = await screen.findByRole("menuitemradio", { name: "Checkout Revamp" });
    expect(activeItem).toHaveAttribute("aria-checked", "true");
    expect(activeItem).toHaveAttribute("data-active", "true");
    expect(within(activeItem).getByText("Active")).toBeInTheDocument();
    expect(within(activeItem).getByText("Live")).toBeInTheDocument();
    const billingItem = screen.getByRole("menuitemradio", { name: "Billing Portal" });
    expect(billingItem).toHaveAttribute("aria-checked", "false");
    expect(billingItem).toHaveAttribute("data-active", "false");
    expect(within(billingItem).queryByText("Active")).not.toBeInTheDocument();
    expect(within(billingItem).getByText("Live")).toBeInTheDocument();
    expect(screen.queryByRole("menuitemradio", { name: "Legacy Portal" })).toBeNull();
    await user.click(screen.getByRole("menuitem", { name: /Archived/ }));
    const archivedItem = screen.getByRole("menuitemradio", { name: "Legacy Portal" });
    expect(archivedItem).toHaveAttribute("data-project-status", "archived");
    expect(within(archivedItem).getByText("Archived")).toBeInTheDocument();

    await user.type(search, "warehouse");
    expect(screen.getByRole("menuitemradio", { name: "Warehouse Ops" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitemradio", { name: "Checkout Revamp" })).not.toBeInTheDocument();
    await user.clear(search);
    await user.type(search, "missing-project");
    expect(await screen.findByText("No matching projects.")).toBeInTheDocument();

    await user.clear(search);
    await user.type(search, "billing");
    await user.click(screen.getByRole("menuitemradio", { name: "Billing Portal" }));
    expect(
      await screen.findByRole("button", { name: "Switch project (current: Billing Portal)" }),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Switch project (current: Billing Portal)" }),
    );
    const nextActive = await screen.findByRole("menuitemradio", { name: "Billing Portal" });
    expect(nextActive).toHaveAttribute("aria-checked", "true");
    expect(nextActive).toHaveAttribute("data-active", "true");
    expect(within(nextActive).getByText("Active")).toBeInTheDocument();
  });

  it("localizes the shared project switcher and create dialog into Czech", async () => {
    const user = userEvent.setup();
    const listProjects = (request: ProxyRequest) => {
      const url = new URL(request.path, "http://localhost");
      if (request.method === "GET" && url.pathname === "/api/v1/projects") {
        return {
          status: 200,
          body: JSON.stringify({
            items: url.searchParams.get("status") === "archived" ? [] : LONG_PROJECTS,
            next_cursor: null,
            has_more: false,
          }),
        };
      }
      return undefined;
    };
    await renderAuthenticated(
      { apiHandler: apiForProjects(listProjects), credentialKind: "session" },
      { initialLabel: "brief", locale: "cs" },
    );
    await user.click(
      await screen.findByRole("button", { name: "Přepnout projekt (aktuální: Checkout Revamp)" }),
    );
    expect(await screen.findByRole("searchbox", { name: "Hledat projekty" })).toBeInTheDocument();
    const activeItem = await screen.findByRole("menuitemradio", { name: "Checkout Revamp" });
    expect(within(activeItem).getByText("Aktuální")).toBeInTheDocument();
    expect(within(activeItem).getByText("Aktivní")).toBeInTheDocument();
    await user.click(screen.getByRole("menuitem", { name: /Archivováno/ }));
    expect(
      within(screen.getByRole("menuitemradio", { name: "Legacy Portal" })).getByText(
        "Archivováno",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Nastavení projektu..." })).toBeInTheDocument();
    await user.click(screen.getByRole("menuitem", { name: "Nový projekt..." }));
    const dialog = await screen.findByRole("dialog", { name: "Vytvořit projekt" });
    expect(within(dialog).getByLabelText("Název projektu")).toBeInTheDocument();
  });

  it("hides the project filter for short lists", async () => {
    const user = userEvent.setup();
    await renderAuthenticated(
      { apiHandler: apiForProjects(), credentialKind: "session" },
      { initialLabel: "brief" },
    );
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    expect(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(screen.queryByRole("searchbox", { name: "Search projects" })).not.toBeInTheDocument();
  });

  it("gates project actions by shell permissions", async () => {
    const user = userEvent.setup();
    const first = await renderAuthenticated(
      {
        apiHandler: apiForProjects(),
        credentialKind: "session",
        session: shellSession({ role: "manager", globalRole: "owner" }),
      },
      { initialLabel: "brief" },
    );
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    expect(await screen.findByRole("menuitem", { name: "Project settings..." })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "New project..." })).toBeInTheDocument();
    expect(document.querySelector('[data-slot="project-actions-separator"]')).not.toBeNull();
    first.unmount();

    const viewer = await renderAuthenticated(
      {
        apiHandler: apiForProjects(),
        credentialKind: "session",
        session: shellSession({ role: "viewer", globalRole: "member" }),
      },
      { initialLabel: "brief" },
    );
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    expect(await screen.findByRole("menuitem", { name: "New project..." })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Project settings..." })).not.toBeInTheDocument();
    viewer.unmount();

    await renderAuthenticated(
      {
        apiHandler: apiForProjects(),
        credentialKind: "session",
        session: shellSession({ role: "manager", globalRole: "member", readOnly: true }),
      },
      { initialLabel: "brief" },
    );
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    expect(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Project settings..." })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "New project..." })).not.toBeInTheDocument();
    expect(document.querySelector('[data-slot="project-actions-separator"]')).toBeNull();
  });

  it("creates a project from the shell project menu and selects it", async () => {
    const user = userEvent.setup();
    let createdBody: Record<string, unknown> | null = null;
    const createdProject = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
      name: "New Ops",
      slug: "new-ops",
      status: "active",
      description: "",
      default_branch: "dev",
      review_policy: "human_approval",
      settings: {},
      created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
      revision: 1,
      created_at: "2026-12-16T10:00:00.000Z",
      updated_at: "2026-12-16T10:00:00.000Z",
    };
    const createHandler = (request: ProxyRequest) => {
      const url = new URL(request.path, "http://localhost");
      if (request.method === "POST" && url.pathname === "/api/v1/projects") {
        createdBody =
          request.body && typeof request.body === "object"
            ? (request.body as Record<string, unknown>)
            : JSON.parse(String(request.body ?? "{}"));
        return ok(createdProject);
      }
      if (request.method === "GET" && url.pathname === "/api/v1/projects") {
        return {
          status: 200,
          body: JSON.stringify({
            items:
              url.searchParams.get("status") === "archived"
                ? []
                : createdBody
                  ? [createdProject, ...PROJECTS]
                  : PROJECTS,
            next_cursor: null,
            has_more: false,
          }),
        };
      }
      return undefined;
    };
    await renderAuthenticated(
      { apiHandler: apiForProjects(createHandler), credentialKind: "session" },
      { initialLabel: "brief" },
    );
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "New project..." }));
    const dialog = await screen.findByRole("dialog", { name: "Create project" });
    const createButton = within(dialog).getByRole("button", { name: "Create project" });
    expect(createButton).toBeDisabled();
    await user.type(within(dialog).getByLabelText("Project name"), "New Ops");
    await user.type(within(dialog).getByLabelText("Slug (optional)"), "new-ops");
    await user.click(createButton);
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Create project" })).not.toBeInTheDocument(),
    );
    expect(createdBody).toMatchObject({
      name: "New Ops",
      slug: "new-ops",
      default_branch: "dev",
      review_policy: "human_approval",
    });
    expect(
      await screen.findByRole("button", { name: "Switch project (current: New Ops)" }),
    ).toBeInTheDocument();
  });

  it("keeps the Brief project context in sync with the shell project dropdown", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() }, { initialLabel: "brief" });
    const briefModule = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
    await waitFor(() => {
      expect(briefModule).toHaveAttribute("data-brief-project-id", PROJECTS[0]!.id);
      expect(fake.calls.api.some(r => r.path.includes(`/projects/${PROJECTS[0]!.id}/briefs`))).toBe(true);
    });
    await user.click(
      await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    await waitFor(() => {
      expect(briefModule).toHaveAttribute("data-brief-project-id", PROJECTS[1]!.id);
      expect(fake.calls.api.some(r => r.path.includes(`/projects/${PROJECTS[1]!.id}/briefs`))).toBe(true);
    });
    expect(screen.getByRole("button", { name: /Switch project .*Billing Portal/ })).toBeVisible();
  });

  it("protects a dismissed Studio draft during shell navigation and update preparation", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({
      session: shellSession({ role: "manager", scopes: ["project:read", "design:read", "design:write"] }),
      apiHandler: apiForProjects(request => {
        if (request.method === "GET" && request.path.split("?")[0]?.endsWith("/design/studies")) {
          return ok({ items: [], has_more: false });
        }
      }),
    }, { initialLabel: "studio" });
    const toolbar = await screen.findByRole("toolbar", { name: "Design studies" });
    await user.click(within(toolbar).getByRole("button", { name: "New study" }));
    await user.type(await screen.findByLabelText("Study title"), "Draft checkout");
    await user.keyboard("{Escape}");
    expect(screen.queryByLabelText("Switch project")).toBeNull();
    const switcher = screen.getByRole("button", { name: "Switch project (current: Checkout Revamp)" });
    await user.click(switcher);
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    const confirm = await screen.findByRole("dialog", { name: "Discard unsaved changes?" });
    await user.click(within(confirm).getByRole("button", { name: "Keep editing" }));
    expect(switcher).toHaveAccessibleName("Switch project (current: Checkout Revamp)");
    expect(document.querySelector('[data-update-pending="true"]')).not.toBeNull();
    await user.click(within(toolbar).getByRole("button", { name: "New study" }));
    expect(await screen.findByLabelText("Study title")).toHaveValue("Draft checkout");
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(document.querySelector('[data-update-pending="true"]')).toBeNull();
    await user.click(switcher);
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    expect(await screen.findByRole("button", { name: "Switch project (current: Billing Portal)" })).toBeVisible();
    await waitFor(() => expect(fake.calls.api.some(r =>
      r.path.includes(`/projects/${PROJECTS[1]!.id}/design/studies`))).toBe(true));
    expect(fake.calls.api.filter(r => r.method === "POST" && r.path.endsWith("/design/studies"))).toHaveLength(0);
  });

  it("keeps the active Brief step when a previous step finishes creating a study", async () => {
    const user = userEvent.setup();
    const project_id = PROJECTS[0]!.id;
    const brief = makeBrief({ project_id, graph: { nodes: [], edges: [] }, workspace: {
      steps: [{ id: "first", title: "First" }, { id: "payment", title: "Payment" }],
    } });
    const study = makeStudy({ project_id });
    const base = `/api/v1/projects/${project_id}`;
    const briefPath = `${base}/briefs/${brief.id}`;
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    const fallback = apiForProjects();
    const {fake} = await renderAuthenticated({
      session: shellSession({ role: "manager", scopes: ["project:read", "design:read", "design:write"] }),
      apiHandler: async request => {
        const path = request.path.split("?")[0]!;
        if (request.method === "POST" && path === `${briefPath}/design-studies`) {
          await pending;
          return ok({ study, brief_link: {
            project_id, brief_id: brief.id, study_id: study.id, brief_revision: brief.revision,
            node_id: "payment", screen: "steps", target_available: true, broken: false,
          } });
        }
        if (path === briefPath) return ok(brief);
        if (path.startsWith(`${briefPath}/`)) return ok({ items: [], has_more: false });
        return fallback(request);
      },
    }, { initialLabel: "brief" });
    await screen.findByRole("button", {name: /Switch project .*Checkout Revamp/});
    fake.emit("atrium://deep-link", { window: "brief", project_id, brief_id: brief.id,
      brief_revision: brief.revision, node_id: "payment", screen: "steps" });
    await user.click(await screen.findByRole("button", { name: "Create design study" }));
    await waitFor(() => expect(fake.calls.api.filter(r => r.method === "POST" && r.path.endsWith("/design-studies"))).toHaveLength(1));
    await user.click(document.querySelector('[data-brief-step-id="first"]')!);
    await act(async () => { finish(); await pending; });
    expect(document.querySelector('[data-brief-step-editor="first"]')).toBeVisible();
    expect(fake.calls.api.some(r => r.path.includes(`/design/studies/${study.id}`))).toBe(false);
    expect(screen.getByRole("button", {name: "Create design study"})).toBeEnabled();
  });

  it("creates a study from Brief and returns through its persisted link without submitting a review or merge", async () => {
    const user = userEvent.setup();
    const project_id = PROJECTS[0]!.id;
    const brief = makeBrief({project_id, graph: { nodes: [], edges: [] }, workspace: {
      steps: [{id: "first", title: "First"}, {id: "payment", title: "Payment"}],
    }});
    const study = makeStudy({project_id});
    const variant = makeSecondVariant();
    const base = `/api/v1/projects/${project_id}`;
    const briefPath = `${base}/briefs/${brief.id}`;
    const studyPath = `${base}/design/studies/${study.id}`;
    let saved: Record<string, unknown> | undefined;
    const keys: (string | undefined)[] = [];
    const {fake} = await renderAuthenticated({session: shellSession({role: "manager", scopes: ["project:read", "design:read", "design:write"]}), apiHandler: apiForProjects(request => {
      const path = request.path.split("?")[0]!;
      if (request.method === "POST" && path === `${briefPath}/design-studies`) {
        keys.push(request.idempotency_key);
        if (keys.length === 1) return { ...ok({ error: { code: "offline", message: "Offline" } }), status: 503 };
        const body = typeof request.body === "string" ? JSON.parse(request.body) : request.body;
        saved = {...body, project_id, brief_id: brief.id, study_id: study.id, variant_id: variant.id,
          target_state: "available", target_available: true, broken: false, node_title: "Payment"};
        return ok({ study, brief_link: saved });
      }
      if (request.method !== "GET") return;
      if (path === briefPath) return ok(brief);
      if (path === studyPath) return ok(study);
      if (path === `${studyPath}/brief-link`) return ok(saved);
      if (path === `${studyPath}/rounds`) return ok({items: [makeRound()], has_more: false});
      if (path === `${studyPath}/variants`) return ok({items: [makeVariant(), variant], has_more: false});
      if (path === `${studyPath}/decision-handoff`) return;
      if (path.startsWith(`${studyPath}/`) || path.startsWith(`${briefPath}/`)) return ok({items: [], has_more: false});
    })}, {initialLabel: "brief"});
    await screen.findByRole("button", {name: /Switch project .*Checkout Revamp/});
    fake.emit("atrium://deep-link", {window: "brief", project_id, brief_id: brief.id,
      brief_revision: brief.revision, node_id: "payment", screen: "steps"});
    const findCreateStudy = () => waitFor(() => {
      const editor = document.querySelector<HTMLElement>('[data-brief-step-editor="payment"]');
      if (!editor) throw new Error("Waiting for the Payment step editor");
      const create = within(editor).getByRole("button", { name: "Create design study" });
      expect(create).toBeEnabled();
      return create;
    });
    await user.click(await findCreateStudy());
    await waitFor(() => expect(keys).toEqual([expect.any(String)]));
    await user.click(await findCreateStudy());
    const back = await screen.findByRole("link", {name: "Back to Brief step: Payment"});
    expect(keys).toEqual([keys[0], keys[0]]);
    expect(saved).toMatchObject({brief_revision: brief.revision, node_id: "payment", screen: "steps",
      state: {selected_node_ids: ["payment"], selected_sketch_id: null}});
    expect(back.getAttribute("href")).toContain(`variant_id=${variant.id}`);
    await user.click(back);
    const open = await screen.findByRole("link", {name: "Open design study"});
    expect(open.closest('[data-brief-step-editor="payment"]')).toBeVisible();
    await user.click(open);
    await screen.findByRole("link", {name: "Back to Brief step: Payment"});
    expect(document.querySelector(`[data-variant-id="${variant.id}"]`)).toHaveAttribute("data-variant-selected", "true");
    expect(fake.calls.api.filter(r => r.method !== "GET" && r.path.startsWith(base))).toEqual([
      expect.objectContaining({method: "POST", path: `${briefPath}/design-studies`, idempotency_key: keys[0]}),
      expect.objectContaining({method: "POST", path: `${briefPath}/design-studies`, idempotency_key: keys[0]}),
    ]);
  });

  it("drops a Brief URL for an unavailable project before loading project resources", async () => {
    const foreign = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f99";
    const briefId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f98";
    const previousUrl = window.location.href;
    window.history.replaceState({}, "", `?window=brief&project_id=${foreign}&brief_id=${briefId}&node_id=task`);
    try {
      const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() }, { initialLabel: "brief" });
      await screen.findByRole("button", {name: "Switch project (current: Checkout Revamp)"});
      expect(await screen.findByRole("heading", {name: "Project contents"})).toBeVisible();
      expect(fake.calls.api.filter(r => r.path.includes(foreign) || r.path.includes(briefId))).toEqual([]);
    } finally {
      window.history.replaceState({}, "", previousUrl);
    }
  });

  it("opens a Brief URL for the second available project and clears the target on project switch", async () => {
    const user = userEvent.setup();
    const secondProjectId = PROJECTS[1]!.id;
    const briefId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99";
    const brief = {
      id: briefId,
      project_id: secondProjectId,
      title: "Billing brief",
      description: "Billing flow",
      schema_version: 1,
      revision: 1,
      status: "draft",
      graph: {
        nodes: [
          {
            id: "task",
            kind: "task",
            title: "Billing task",
            text: "Do billing work",
            x: 0.4,
            y: 0.5,
            acceptance_criteria: [],
            dependencies: [],
          },
        ],
        edges: [],
      },
      sketches: [],
      created_at: "2026-12-15T10:00:00.000Z",
      updated_at: "2026-12-15T10:05:00.000Z",
    };
    const originalUrl = `${window.location.pathname}${window.location.search}${window.location.hash}`;
    window.history.replaceState(
      {},
      "",
      `/?window=brief&project_id=${secondProjectId}&brief_id=${briefId}&brief_revision=1&node_id=task&screen=brief_editor&selected_node_ids=task,missing&selected_sketch_id=bad%20id`,
    );
    try {
      const { fake } = await renderAuthenticated(
        {
          apiHandler: apiForProjects((request) => {
            const url = new URL(request.path, "http://localhost");
            if (request.method === "GET" && /^\/api\/v1\/projects\/[^/]+\/briefs$/.test(url.pathname)) {
              const projectId = url.pathname.split("/")[4];
              return ok({
                items: projectId === secondProjectId ? [brief] : [],
                next_cursor: null,
                has_more: false,
              });
            }
            if (
              request.method === "GET" &&
              url.pathname === `/api/v1/projects/${secondProjectId}/briefs/${briefId}`
            ) {
              return ok(brief);
            }
            if (
              request.method === "GET" &&
              /^\/api\/v1\/projects\/[^/]+\/briefs\/[^/]+\/(revisions|links|reviews)$/.test(
                url.pathname,
              )
            ) {
              return ok({ items: [], next_cursor: null, has_more: false });
            }
            return undefined;
          }),
        },
        { initialLabel: "brief" },
      );

      expect(
        await screen.findByRole("button", {
          name: "Switch project (current: Billing Portal)",
        }),
      ).toBeInTheDocument();
      const canvas = await screen.findByLabelText("Brief graph canvas");
      await waitFor(() =>
        expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute(
          "data-selected",
          "true",
        ),
      );
      expect(
        fake.calls.api.some(
          (request) =>
            request.path === `/api/v1/projects/${secondProjectId}/briefs/${briefId}`,
        ),
      ).toBe(true);
      expect(
        fake.calls.api.some(
          (request) =>
            request.path ===
            `/api/v1/projects/${PROJECTS[0]!.id}/briefs/${briefId}`,
        ),
      ).toBe(false);

      await user.click(
        screen.getByRole("button", { name: "Switch project (current: Billing Portal)" }),
      );
      await user.click(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" }));
      expect(await screen.findByRole("heading", { name: "Project contents" })).toBeInTheDocument();
      expect(screen.queryByLabelText("Brief graph canvas")).toBeNull();
      expect(screen.queryByText("The linked Brief is no longer available.")).toBeNull();
    } finally {
      window.history.replaceState({}, "", originalUrl);
    }
  });

  it("reopens the exact persisted Brief selection through the native deep-link event path", async () => {
    const secondProjectId = PROJECTS[1]!.id;
    const briefId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e98";
    const studyId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e97";
    const variantId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e96";
    const brief = {
      id: briefId,
      project_id: secondProjectId,
      title: "Billing brief",
      description: "Billing flow",
      schema_version: 1,
      revision: 1,
      status: "draft",
      graph: {
        nodes: [
          {
            id: "task",
            kind: "task",
            title: "Billing task",
            text: "Do billing work",
            x: 0.4,
            y: 0.5,
            acceptance_criteria: [],
            dependencies: [],
          },
          {
            id: "sk",
            kind: "sketch",
            title: "Billing sketch",
            text: "",
            x: 0.6,
            y: 0.4,
            acceptance_criteria: [],
            dependencies: [],
            sketch_id: "sketch-1",
          },
          {
            id: "goal",
            kind: "goal",
            title: "Billing goal",
            text: "Goal",
            x: 0.2,
            y: 0.2,
            acceptance_criteria: [],
            dependencies: [],
          },
        ],
        edges: [],
      },
      sketches: [
        {
          id: "sketch-1",
          title: "Billing screen",
          canvas_width: 640,
          canvas_height: 480,
          shapes: [],
        },
      ],
      created_at: "2026-12-15T10:00:00.000Z",
      updated_at: "2026-12-15T10:05:00.000Z",
    };
    const { fake } = await renderAuthenticated(
      {
        apiHandler: apiForProjects((request) => {
          const url = new URL(request.path, "http://localhost");
          if (request.method === "GET" && /^\/api\/v1\/projects\/[^/]+\/briefs$/.test(url.pathname)) {
            const projectId = url.pathname.split("/")[4];
            return ok({
              items: projectId === secondProjectId ? [brief] : [],
              next_cursor: null,
              has_more: false,
            });
          }
          if (
            request.method === "GET" &&
            url.pathname === `/api/v1/projects/${secondProjectId}/briefs/${briefId}`
          ) {
            return ok(brief);
          }
          if (
            request.method === "GET" &&
            /^\/api\/v1\/projects\/[^/]+\/briefs\/[^/]+\/(revisions|links|reviews)$/.test(
              url.pathname,
            )
          ) {
            return ok({ items: [], next_cursor: null, has_more: false });
          }
          return undefined;
        }),
      },
      { initialLabel: "brief" },
    );
    await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" });
    fake.emit("atrium://deep-link", {
      window: "brief",
      project_id: secondProjectId,
      brief_id: briefId,
      brief_revision: 1,
      node_id: "task",
      screen: "brief_editor",
      study_id: studyId,
      variant_id: variantId,
      selected_node_ids: ["task", "sk"],
      selected_sketch_id: "sketch-1",
    });
    expect(
      await screen.findByRole("button", { name: "Switch project (current: Billing Portal)" }),
    ).toBeInTheDocument();
    const canvas = await screen.findByLabelText("Brief graph canvas");
    await waitFor(() => {
      expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute("data-selected", "true");
      expect(canvas.querySelector('[data-node-id="sk"]')).toHaveAttribute("data-selected", "true");
      expect(canvas.querySelector('[data-node-id="goal"]')).toHaveAttribute("data-selected", "false");
    });
    expect(screen.getByText("2 selected")).toBeInTheDocument();
    const editor = document.querySelector('[data-brief-workspace-view="editor"]');
    expect(editor).toHaveAttribute("data-brief-screen", "brief_editor");
    expect(editor).toHaveAttribute("data-brief-linked-study", studyId);
    expect(editor).toHaveAttribute("data-brief-linked-variant", variantId);
    expect(fake.calls.windowOpen).toEqual([]);

    // A sketch-only persisted selection (also accepted by the contracts) resolves the sketch node
    // without retaining the previous node selection.
    fake.emit("atrium://deep-link", {
      window: "brief",
      project_id: secondProjectId,
      brief_id: briefId,
      brief_revision: 1,
      node_id: "task",
      screen: "brief_editor",
      study_id: studyId,
      variant_id: variantId,
      selected_sketch_id: "sketch-1",
    });
    await waitFor(() => {
      const current = screen.getByLabelText("Brief graph canvas");
      expect(current.querySelector('[data-node-id="sk"]')).toHaveAttribute("data-selected", "true");
      expect(current.querySelector('[data-node-id="task"]')).toHaveAttribute("data-selected", "false");
      expect(current.querySelector('[data-node-id="goal"]')).toHaveAttribute("data-selected", "false");
    });
    expect(screen.getByText("1 selected")).toBeInTheDocument();
  });

  it("switches modules in the current window from the activity rail without opening windows", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    await user.click(within(rail).getByRole("button", { name: "Design" }));
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Design");
    expect(fake.calls.windowOpen).toEqual([]);
    await user.click(within(rail).getByRole("button", { name: "Capture" }));
    expect(within(rail).getByRole("button", { name: "Capture" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Capture");
    expect(fake.calls.windowOpen).toEqual([]);
    await user.click(within(rail).getByRole("button", { name: "Brief" }));
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Brief");
    expect(fake.calls.windowOpen).toEqual([]);
    await user.click(within(rail).getByRole("button", { name: "Ops" }));
    expect(fake.calls.externalOpen).toEqual([`http://127.0.0.1:8080/ops?project_id=${PROJECTS[0]!.id}`]);
    expect(document.documentElement).toHaveAttribute("data-density", "compact");
    const toast = document.querySelector('[data-slot="toast"]') as HTMLElement;
    expect(toast).toHaveTextContent("Atrium Ops");
    expect(fake.calls.windowOpen).toEqual([]);

    expect(screen.queryByRole("button", { name: "Minimize window" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Maximize window" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Close window" })).not.toBeInTheDocument();
    expect(fake.calls.windowControl).toEqual([]);
  });

  it("expands the activity rail with labels, persists across remount and collapses back to icons", async () => {
    const user = userEvent.setup();
    const first = await renderAuthenticated({ apiHandler: apiForProjects() });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(rail).toHaveClass("w-11");
    const expand = screen.getByRole("button", { name: "Expand activity rail" });
    expect(expand).toHaveAttribute("aria-expanded", "false");
    const controls = expand.getAttribute("aria-controls");
    expect(controls).toBeTruthy();
    expect(document.getElementById(controls!)).toBeInTheDocument();
    expect(within(rail).queryByText("Design")).not.toBeInTheDocument();

    await user.click(expand);
    expect(rail).toHaveClass("w-44");
    expect(within(rail).getByText("Design")).toBeInTheDocument();
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveTextContent("Design");
    const collapse = screen.getByRole("button", { name: "Collapse activity rail" });
    expect(collapse).toHaveAttribute("aria-expanded", "true");
    expect(collapse).toHaveAttribute("aria-controls", controls);
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBe("true");

    first.unmount();
    await renderAuthenticated({ apiHandler: apiForProjects() });
    const railAfterRemount = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(railAfterRemount).toHaveClass("w-44");
    expect(within(railAfterRemount).getByText("Design")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Collapse activity rail" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );

    await user.click(screen.getByRole("button", { name: "Collapse activity rail" }));
    expect(railAfterRemount).toHaveClass("w-11");
    expect(within(railAfterRemount).queryByText("Design")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Expand activity rail" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBe("false");
  });

  it("detaches a module only from the explicit rail control or palette action", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(
      screen.queryByRole("button", { name: "Detach Design to a new window" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Expand activity rail" }));
    const detachDesign = within(rail).getByRole("button", {
      name: "Detach Design to a new window",
    });
    const designButton = within(rail).getByRole("button", { name: "Design" });
    expect(designButton.contains(detachDesign)).toBe(false);
    await user.click(detachDesign);
    expect(fake.calls.windowOpen).toEqual(["studio"]);
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium");

    await user.click(designButton);
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(fake.calls.windowOpen).toEqual(["studio"]);

    await user.click(within(rail).getByRole("button", { name: "Hub" }));
    await user.keyboard("{Control>}k{/Control}");
    const palette = await screen.findByRole("dialog");
    await user.type(
      within(palette).getByPlaceholderText("Type a command or search..."),
      "detach",
    );
    const detachPaletteItem = await within(palette).findByText(
      "Detach Atrium Capture to a new window",
    );
    await user.click(
      detachPaletteItem.closest('[data-slot="command-palette-item"]') as HTMLElement,
    );
    await waitFor(() => {
      expect(fake.calls.windowOpen).toEqual(["studio", "capture"]);
    });
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("starts on the routed window label and switches back to Hub in the current window", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated(
      { apiHandler: apiForProjects() },
      { initialLabel: "studio" },
    );
    expect(document.title).toBe("Atrium Design");
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    // P6-05 wires the real Studio module here; the P6-01 placeholder is gone.
    expect(document.querySelector('[data-studio-module="studio"]')).not.toBeNull();
    expect(screen.queryByText("window: studio")).not.toBeInTheDocument();
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute("aria-current", "page");
    await user.click(within(rail).getByRole("button", { name: "Hub" }));
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium");
    expect(fake.calls.windowOpen).not.toContain("hub");
  });

  it("switches themes, persists the preference and pushes validated colours to native windows", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    const dark = getBuiltInTheme("atrium-dark")!;
    await waitFor(() => {
      expect(
        fake.calls.windowTheme.some(
          (request) =>
            request.appearance === "dark" &&
            request.background === dark.tokens.surfaces["bg-window"],
        ),
      ).toBe(true);
    });
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");

    const light = getBuiltInTheme("atrium-light")!;
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const settings = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(within(settings).getByRole("button", { name: "Theme: Atrium Dark" }));
    await user.click(await screen.findByRole("menuitemradio", { name: /Atrium Light/ }));
    await waitFor(() => {
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-light");
    });
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
      light.tokens.brand.brand,
    );
    expect(fake.calls.settingsUpdates).toContainEqual({ theme_preference: "atrium-light" });
    await waitFor(() => {
      expect(fake.calls.windowTheme.at(-1)).toMatchObject({
        appearance: "light",
        background: light.tokens.surfaces["bg-window"],
        theme_id: "atrium-light",
      });
    });
    expect(
      within(settings).getByRole("button", { name: "Theme: Atrium Light" }),
    ).toBeInTheDocument();
    await user.click(within(settings).getByText("Close"));
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Settings" })).not.toBeInTheDocument();
    });

    // Command palette switches built-in themes too.
    await user.keyboard("{Control>}k{/Control}");
    expect(await screen.findByRole("dialog")).toHaveAttribute("data-slot", "command-palette");
    await user.type(screen.getByPlaceholderText("Type a command or search..."), "Brand");
    await user.keyboard("{ArrowDown}{Enter}");
    const brand = getBuiltInTheme("atrium-brand")!;
    await waitFor(() => {
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-brand");
    });
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
      brand.tokens.brand.brand,
    );
  });

  it("opens Settings with tabs, updates language/notifications/autostart/profiles and closes with Esc", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-slot", "settings-dialog");
    expect(within(dialog).getByRole("heading", { name: "Settings" })).toBeInTheDocument();
    expect(within(dialog).getByRole("tab", { name: "General" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(within(dialog).getByText(/non-secret settings/)).toBeInTheDocument();

    // Autostart toggle (default off).
    const autostart = within(dialog).getByLabelText("Start Atrium when I sign in");
    expect(autostart).not.toBeChecked();
    await user.click(autostart);
    await waitFor(() => {
      expect(fake.calls.settingsUpdates).toContainEqual({ autostart: true });
    });

    // Notifications tab: opt-in is off by default; enabling persists prefs and shows permission.
    await user.click(within(dialog).getByRole("tab", { name: "Notifications" }));
    expect(within(dialog).getByText("OS permission: granted")).toBeInTheDocument();
    const optIn = within(dialog).getByLabelText("Show desktop notifications");
    expect(optIn).not.toBeChecked();
    await user.click(optIn);
    await waitFor(() => {
      const last = fake.calls.settingsUpdates.at(-1);
      expect(last?.notifications?.enabled).toBe(true);
    });
    await user.click(within(dialog).getByLabelText("Do not disturb"));
    await waitFor(() => {
      const last = fake.calls.settingsUpdates.at(-1);
      expect(last?.notifications?.do_not_disturb).toBe(true);
    });
    await user.click(within(dialog).getByLabelText("Quiet hours"));
    await waitFor(() => {
      expect(within(dialog).getByLabelText("Start (HH:MM)")).toBeInTheDocument();
    });

    // Profiles tab: list existing profile and add a new one.
    await user.click(within(dialog).getByRole("tab", { name: "Profiles" }));
    expect(within(dialog).getByText("Credential backend: os_keyring")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Profile name"), "Work");
    await user.type(within(dialog).getByLabelText("Server URL"), "https://work.example.test");
    await user.click(within(dialog).getByRole("button", { name: "Save profile" }));
    await waitFor(() => {
      expect(fake.state.profiles.some((profile) => profile.name === "Work")).toBe(true);
    });

    // Language switch persists and re-renders the UI in Czech (layout tolerates Czech labels).
    await user.click(within(dialog).getByRole("tab", { name: "Profiles" }));
    await user.click(within(dialog).getByRole("tab", { name: "General" }));
    const language = within(dialog).getByLabelText("Language");
    await user.selectOptions(language, "cs");
    await waitFor(() => {
      expect(within(dialog).getByRole("heading", { name: "Nastavení" })).toBeInTheDocument();
    });
    expect(fake.calls.settingsUpdates).toContainEqual({ locale: "cs" });

    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("renders the shell in Czech when locale is cs", async () => {
    const user = userEvent.setup();
    await renderAuthenticated(
      { apiHandler: apiForProjects(), settings: { locale: "cs" } },
      { locale: "cs" },
    );
    expect(document.title).toBe("Atrium");
    expect(screen.getByRole("navigation", { name: "Moduly pracovního prostoru" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Otevřít paletu příkazů" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nastavení" })).not.toBeInTheDocument();
    expect(document.querySelector('[data-slot="theme-picker-trigger"]')).toBeNull();
    expect(document.querySelector('[aria-label="Akcent Atrium Teal"]')).toBeNull();
    const titlebarRight = document.querySelector('[data-slot="titlebar-right"]') as HTMLElement;
    expect(within(titlebarRight).getAllByRole("button")).toHaveLength(1);
    const bell = within(titlebarRight).getByRole("button", { name: "Oznámení" });
    expect(bell).toHaveAttribute("aria-haspopup", "dialog");
    expect(bell).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByRole("button", { name: "Rozbalit postranní panel" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Rozbalit postranní panel" }));
    expect(screen.getByRole("button", { name: "Sbalit postranní panel" })).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Odpojit Design do nového okna" }),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole("button", { name: "Přepnout projekt (aktuální: Checkout Revamp)" }),
    ).toBeInTheDocument();
    const status = screen.getByRole("contentinfo", { name: "Stavový řádek" });
    await waitFor(() => {
      expect(within(status).getByText("Živé aktualizace")).toBeInTheDocument();
    });
    expect(within(status).getByText("0 nepřečtených")).toBeInTheDocument();
    expect(within(status).getByText("100 %")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Účet: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Nastavení" }));
    const dialog = await screen.findByRole("dialog", { name: "Nastavení" });
    expect(within(dialog).getByRole("button", { name: "Motiv: Atrium Dark" })).toBeInTheDocument();
  });

  it("handles keyboard shortcuts, command palette, deep links and update checks", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    await user.keyboard("{Control>}2{/Control}");
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Design");
    expect(fake.calls.windowOpen).toEqual([]);
    await user.keyboard("{Control>}3{/Control}");
    expect(within(rail).getByRole("button", { name: "Capture" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await user.keyboard("{Control>}4{/Control}");
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await user.keyboard("{Control>}1{/Control}");
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute(
      "aria-current",
      "page",
    );

    await user.keyboard("{Control>}k{/Control}");
    const palette = await screen.findByRole("dialog");
    expect(within(palette).getByPlaceholderText("Type a command or search...")).toBeInTheDocument();
    expect(within(palette).queryByText("Toggle inspector")).not.toBeInTheDocument();
    expect(document.querySelector('[data-slot="inspector"]')).toBeNull();
    await user.type(within(palette).getByPlaceholderText("Type a command or search..."), "Design");
    await user.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => {
      expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
        "aria-current",
        "page",
      );
    });
    expect(document.title).toBe("Atrium Design");
    expect(fake.calls.windowOpen).toEqual([]);

    // Direct deep-link event navigates and surfaces a bounded toast (ids only).
    fake.emit("atrium://deep-link", {
      window: "hub",
      task_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
    });
    const statusText = () =>
      screen
        .getAllByRole("status")
        .map((node) => node.textContent ?? "")
        .join(" ");
    await waitFor(() => {
      expect(statusText()).toContain("Opened from link");
    });
    expect(statusText()).toContain("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01");

    // Malicious deep-link payloads are ignored (no navigation, no crash, no token handling).
    const beforeMalicious = fake.calls.windowOpen.length;
    fake.emit("atrium://deep-link", { window: "javascript:alert(1)", task_id: "../../etc" });
    fake.emit("atrium://check-updates", null);
    expect(fake.calls.windowOpen.length).toBe(beforeMalicious);
    const updates = await screen.findByRole("dialog", { name: "Check for updates" });
    expect(await within(updates).findByText(/This build has no signed update channel/)).toBeVisible();
    expect(within(updates).queryByRole("button", { name: /install/i })).toBeNull();
    expect(updates).not.toHaveTextContent("P6-07");
  });

  it("checks from Settings, shows signed notes as text and installs only the confirmed offer", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() });
    const checked = {
      configured: true, current_version: "0.1.3", channel: "dev", status: "update_available",
      offer: { id: "pinned-by-rust", version: "0.1.4", notes: "New previews <b>safe</b>", size_bytes: 5555555 },
    };
    const check = vi.fn(async () => checked);
    const install = vi.fn(async () => { throw { code: "update_hash_mismatch", message: "private details" }; });
    fake.bridge.updaterCheck = check;
    fake.bridge.updaterInstall = install;
    const profiles = structuredClone(fake.state.profiles);
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const settings = await screen.findByRole("dialog", { name: "Settings" });
    expect(check).not.toHaveBeenCalled();
    await user.click(within(settings).getByRole("button", { name: "Check for updates" }));
    const dialog = await screen.findByRole("dialog", { name: "Check for updates" });
    expect(await within(dialog).findByText("New previews <b>safe</b>")).toBeVisible();
    expect(dialog).toHaveTextContent("0.1.3");
    expect(dialog).toHaveTextContent("0.1.4");
    expect(dialog).toHaveTextContent("Development");
    expect(dialog.querySelector("b")).toBeNull();
    expect(install).not.toHaveBeenCalled();
    await user.keyboard("{Escape}");
    expect(install).not.toHaveBeenCalled();
    await user.click(within(settings).getByRole("button", { name: "Check for updates" }));
    const installButton = await screen.findByRole("button", { name: "Install and restart" });
    expect(installButton).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: /saved my work/i }));
    await user.click(installButton);
    expect(install).toHaveBeenCalledExactlyOnceWith("pinned-by-rust");
    const error = await screen.findByRole("alert");
    expect(error).toHaveTextContent("update_hash_mismatch");
    expect(error).not.toHaveTextContent("private details");
    expect(screen.queryByRole("button", { name: "Install and restart" })).toBeNull();
    expect(fake.state.profiles).toEqual(profiles);
    expect(fake.calls.logouts).toHaveLength(0);
    expect(fake.calls.externalOpen).toHaveLength(0);
  });

  it("checks updates once from the Czech tray even when signed out and ignores a closed check", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "signed_out", settings: { locale: "cs" } });
    const current = {
      configured: true, current_version: "0.1.3", channel: "stable", status: "updater_current", offer: null,
    };
    let finish!: (value: typeof current) => void;
    const check = vi.fn(async () => current).mockImplementationOnce(
      () => new Promise<typeof current>((resolve) => { finish = resolve; }),
    );
    fake.bridge.updaterCheck = check;
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} initialLabel="hub" locale="cs" />);
    act(() => {
      fake.emit("atrium://check-updates", null);
      fake.emit("atrium://check-updates", null);
    });
    const dialog = await screen.findByRole("dialog", { name: "Zkontrolovat aktualizace" });
    expect(within(dialog).getByText("Hledám aktualizace…")).toBeVisible();
    expect(check).toHaveBeenCalledTimes(1);
    await user.keyboard("{Escape}");
    await act(async () => finish(current));
    expect(screen.queryByRole("dialog")).toBeNull();
    act(() => fake.emit("atrium://check-updates", null));
    expect(await screen.findByText("Používáte nejnovější verzi.")).toBeVisible();
    expect(check).toHaveBeenCalledTimes(2);
  });

  it("does not start a second tray check in another WebView", async () => {
    const { fake } = await renderAuthenticated({ apiHandler: apiForProjects() }, { initialLabel: "brief" });
    const check = vi.fn();
    fake.bridge.updaterCheck = check;
    act(() => fake.emit("atrium://check-updates", null));
    expect(check).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog", { name: "Check for updates" })).toBeNull();
  });

  it("switches profiles from the account menu and shows profile switching", async () => {
    const user = userEvent.setup();
    const { fake } = await renderAuthenticated({
      apiHandler: apiForProjects(),
      profiles: [
        { id: "profile-a", name: "Alpha", server_url: "http://127.0.0.1:8080" },
        { id: "profile-b", name: "Beta", server_url: "https://beta.example.test" },
      ],
      activeProfileId: "profile-a",
    });
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    const menu = await screen.findByRole("menu");
    await user.click(within(menu).getByRole("menuitemradio", { name: "Beta" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Account: Erik Bolya" })).toBeInTheDocument();
    });
    expect(fake.state.activeProfileId).toBe("profile-b");
  });

  it("exposes all built-in themes through the Settings theme picker and shows accessible focus classes", async () => {
    const user = userEvent.setup();
    await renderAuthenticated({ apiHandler: apiForProjects() });
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    const trigger = within(dialog).getByRole("button", { name: /^Theme:/ });
    expect(trigger.className).toContain("focus-visible:ring-focus-ring");
    await user.click(trigger);
    const items = await screen.findAllByRole("menuitemradio");
    expect(items.length).toBeGreaterThanOrEqual(BUILT_IN_THEMES.length + 1);
  });
});
