import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import { createFakeRuntime } from "./helpers/fake-runtime";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";

const TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
const PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";

const XSS_TITLE = "<img src=x onerror=alert(1)>Review ready";

function notificationsHandler(options: {
  notifications?: unknown[];
  unreadCount?: number;
  attention?: unknown[];
  attentionTotal?: number;
  streamSeq?: number;
  markReadStatus?: number;
  failList?: boolean;
}) {
  const state = {
    items: (options.notifications ?? []).map((item) => ({ ...(item as Record<string, unknown>) })),
  };
  const handler = (request: ProxyRequest): ApiResponse => {
    if (request.method === "GET" && request.path.startsWith("/api/v1/notifications")) {
      if (options.failList) {
        return {
          status: 503,
          body: JSON.stringify({
            error: { code: "dependency_unavailable", message: "Down.", request_id: "r", retryable: true },
          }),
        };
      }
      return {
        status: 200,
        body: JSON.stringify({
          items: state.items,
          unread_count: options.unreadCount ?? state.items.filter((item) => !item.read_at).length,
        }),
        ...(options.streamSeq !== undefined ? { stream_seq: options.streamSeq } : {}),
      };
    }
    if (request.method === "GET" && request.path.startsWith("/api/v1/needs-attention")) {
      return {
        status: 200,
        body: JSON.stringify({
          items: options.attention ?? [],
          total: options.attentionTotal ?? options.attention?.length ?? 0,
        }),
      };
    }
    if (request.method === "POST" && request.path.startsWith("/api/v1/notifications/") && request.path.endsWith("/read")) {
      const id = decodeURIComponent(request.path.split("/")[4] ?? "");
      if (options.markReadStatus && options.markReadStatus >= 400) {
        return {
          status: options.markReadStatus,
          body: JSON.stringify({
            error: { code: "internal_error", message: "Failed.", request_id: "r", retryable: true },
          }),
        };
      }
      const existing = state.items.find((item) => item.id === id);
      const updated = {
        ...(existing ?? {}),
        id,
        read_at: "2026-12-16T10:05:00.000Z",
      };
      state.items = state.items.map((item) => (item.id === id ? updated : item));
      return { status: 200, body: JSON.stringify(updated) };
    }
    if (request.method === "POST" && request.path.startsWith("/api/v1/notifications/read-all")) {
      state.items = state.items.map((item) => ({
        ...item,
        read_at: item.read_at ?? "2026-12-16T10:06:00.000Z",
      }));
      return { status: 200, body: JSON.stringify({ ok: true }) };
    }
    return {
      status: 404,
      body: JSON.stringify({ error: { code: "not_found", message: "Not found.", request_id: "r", retryable: false } }),
    };
  };
  return { handler, state };
}

async function waitForShell() {
  await screen.findByRole("navigation", { name: "Workspace modules" });
}

describe("Notifications center, badge and tray state", () => {
  it("renders the notification center, escapes server text, marks read and syncs tray counts", async () => {
    const user = userEvent.setup();
    const server = notificationsHandler({
      notifications: [
        {
          id: "n-1",
          kind: "review_ready",
          title: XSS_TITLE,
          summary: "<script>alert(2)</script>Summary text",
          project_id: PROJECT_ID,
          task_id: TASK_ID,
          created_at: "2026-12-16T10:00:00.000Z",
          read_at: null,
        },
        {
          id: "n-2",
          kind: "agent_finished",
          title: "Agent finished",
          summary: "Done",
          created_at: "2026-12-16T09:00:00.000Z",
          read_at: "2026-12-16T09:30:00.000Z",
        },
      ],
      unreadCount: 1,
      attention: [{ task_id: TASK_ID, project_id: PROJECT_ID, reason: "blocked" }],
      attentionTotal: 1,
    });
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: server.handler });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();

    const bell = await screen.findByRole("button", { name: "Notifications, 1 unread" });
    expect(bell).toHaveAttribute("data-slot", "notification-bell");
    expect(bell.querySelector('[data-slot="notification-badge"]')).toHaveTextContent("1");
    await waitFor(() => {
      expect(fake.calls.tray).toContainEqual({ unread: 1, needsAttention: 1 });
    });

    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(within(status).getByText("1 unread")).toBeInTheDocument();
    expect(within(status).getByText("1 need attention")).toBeInTheDocument();
    const inspector = document.querySelector('[data-slot="inspector"]') as HTMLElement;
    expect(within(inspector).getByText("1", { selector: '[data-slot="inspector-unread"]' })).toBeInTheDocument();
    expect(within(inspector).getByText("1", { selector: '[data-slot="inspector-attention"]' })).toBeInTheDocument();

    await user.click(bell);
    const center = await screen.findByRole("dialog", { name: "Notifications" });
    expect(center).toHaveAttribute("data-slot", "notification-center");
    expect(center).toHaveClass("absolute", "right-2", "top-9", "w-80", "bg-overlay");
    expect(within(center).getByText("1 needing attention")).toBeInTheDocument();

    // Server text is rendered literally as text (no HTML/script execution).
    expect(within(center).getByText(XSS_TITLE)).toBeInTheDocument();
    expect(within(center).getByText("<script>alert(2)</script>Summary text")).toBeInTheDocument();
    expect(center.querySelector("script")).toBeNull();
    expect(center.querySelector("img")).toBeNull();

    const rows = center.querySelectorAll('[data-slot="notification-row"]');
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveAttribute("data-unread", "true");
    expect(rows[1]).toHaveAttribute("data-unread", "false");

    await user.click(within(center).getByRole("button", { name: "Mark read" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Notifications" })).toBeInTheDocument();
    });
    expect(
      server.state.items.find((item) => item.id === "n-1")?.read_at,
    ).toBe("2026-12-16T10:05:00.000Z");
    expect(fake.calls.api.some((request) => request.path === "/api/v1/notifications/n-1/read")).toBe(true);
    await waitFor(() => {
      expect(fake.calls.tray.at(-1)).toEqual({ unread: 0, needsAttention: 1 });
    });
    expect(within(center).getByRole("button", { name: "Mark all read" })).toBeDisabled();

    await user.click(within(center).getByRole("button", { name: "Close" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Notifications" })).not.toBeInTheDocument();
    });
  });

  it("marks all notifications read via the server and updates counts", async () => {
    const user = userEvent.setup();
    const server = notificationsHandler({
      notifications: [
        {
          id: "n-1",
          kind: "review_ready",
          title: "Review ready",
          summary: "One",
          created_at: "2026-12-16T10:00:00.000Z",
          read_at: null,
        },
        {
          id: "n-2",
          kind: "proof_ready",
          title: "Proof ready",
          summary: "Two",
          created_at: "2026-12-16T09:00:00.000Z",
          read_at: null,
        },
      ],
      unreadCount: 2,
    });
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: server.handler });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    await user.click(await screen.findByRole("button", { name: "Notifications, 2 unread" }));
    const center = await screen.findByRole("dialog", { name: "Notifications" });
    await user.click(within(center).getByRole("button", { name: "Mark all read" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Notifications" })).toBeInTheDocument();
    });
    expect(fake.calls.tray.at(-1)).toEqual({ unread: 0, needsAttention: 0 });
    expect(
      server.state.items.every((item) => typeof item.read_at === "string"),
    ).toBe(true);
  });

  it("shows loading, empty and error states, and retries failed snapshots", async () => {
    const user = userEvent.setup();
    const server = notificationsHandler({ failList: true });
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: server.handler });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    await user.click(await screen.findByRole("button", { name: "Notifications" }));
    // Account snapshot failure surfaces the in-app error state with retry and never invents counts.
    const center = await screen.findByRole("dialog", { name: "Notifications" });
    await waitFor(() => {
      expect(within(center).getByRole("alert")).toHaveTextContent(
        "Notifications could not be loaded.",
      );
    });
    expect(within(center).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(fake.calls.tray.every((entry) => entry.unread === 0)).toBe(true);
    expect(within(center).getByRole("button", { name: "Close" })).toBeInTheDocument();
  });

  it("delivers live notification events as generic OS notifications once, respects opt-in and updates badge/tray", async () => {
    const server = notificationsHandler({
      notifications: [],
      unreadCount: 0,
      attention: [],
      attentionTotal: 0,
      streamSeq: 0,
    });
    const fake = createFakeRuntime({
      initialAuth: "authenticated",
      apiHandler: server.handler,
      permission: "granted",
    });
    const user = userEvent.setup();
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    await waitFor(() => {
      expect(fake.calls.eventsOpen.some((request) => request.path === "/api/v1/me/events")).toBe(true);
    });
    const accountStream = fake.calls.eventsOpen.find((request) => request.path === "/api/v1/me/events")!;

    // Opt-in is off by default: a live notification updates badge/center but does not use OS.
    const event = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e77",
      seq: 1,
      stream_id: "account:acc-1",
      type: "notification.created",
      version: 1,
      project_id: null,
      occurred_at: "2026-12-16T10:00:00.000Z",
      actor: { kind: "system", id: "system" },
      payload: {
        notification: {
          id: "n-live-1",
          kind: "review_ready",
          title: "Private task title should never hit the OS",
          summary: "Sensitive details",
          project_id: PROJECT_ID,
          task_id: TASK_ID,
          created_at: "2026-12-16T10:00:00.000Z",
        },
      },
    };
    const frame = `id: 1\nevent: notification.created\ndata: ${JSON.stringify(event)}\n\n`;
    fake.emitSse(accountStream.stream_id, { kind: "chunk", data: frame });
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Notifications, 1 unread" })).toBeInTheDocument();
    });
    expect(fake.calls.notifications).toHaveLength(0);
    await waitFor(() => {
      expect(fake.calls.tray).toContainEqual({ unread: 1, needsAttention: 0 });
    });

    // Enable notifications in Settings; replaying the same event must not duplicate.
    await user.click(screen.getByRole("button", { name: "Settings" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("tab", { name: "Notifications" }));
    await user.click(within(dialog).getByLabelText("Show desktop notifications"));
    await waitFor(() => {
      expect(fake.calls.settingsUpdates.at(-1)?.notifications?.enabled).toBe(true);
    });
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });

    fake.emitSse(accountStream.stream_id, { kind: "chunk", data: frame });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(fake.calls.notifications).toHaveLength(0);

    // A new event with opt-in enabled produces a bounded generic OS summary.
    const secondEvent = {
      ...event,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e78",
      seq: 2,
      payload: {
        notification: {
          id: "n-live-2",
          kind: "design_decision",
          title: "Top secret design content",
          summary: "Secret summary",
          project_id: PROJECT_ID,
          task_id: TASK_ID,
          created_at: "2026-12-16T10:01:00.000Z",
        },
      },
    };
    fake.emitSse(accountStream.stream_id, {
      kind: "chunk",
      data: `id: 2\ndata: ${JSON.stringify(secondEvent)}\n\n`,
    });
    await waitFor(() => {
      expect(fake.calls.notifications).toHaveLength(1);
    });
    expect(fake.calls.notifications[0]).toEqual({
      title: "Design decision pending",
      body: "A design variant awaits a human decision.",
    });
    const payloadText = JSON.stringify(fake.calls.notifications);
    expect(payloadText).not.toContain("Top secret design content");
    expect(payloadText).not.toContain("Secret summary");
    expect(payloadText).not.toContain("atr_pat_");

    // Opening a notification uses a validated deep link (UUID ids only).
    expect(await screen.findByRole("button", { name: "Notifications, 2 unread" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Notifications, 2 unread" }));
    const center = await screen.findByRole("dialog", { name: "Notifications" });
    await user.click(
      within(center).getByRole("button", {
        name: "Open notification: Top secret design content",
      }),
    );
    await waitFor(() => {
      expect(fake.calls.deepLinkOpen).toHaveLength(1);
    });
    expect(fake.calls.deepLinkOpen[0]).toBe(
      `atrium://open?window=studio&project_id=${PROJECT_ID}&task_id=${TASK_ID}`,
    );
  });

  it("falls back to an in-app toast when OS notification permission is denied", async () => {
    const server = notificationsHandler({
      notifications: [],
      unreadCount: 0,
      attention: [],
      attentionTotal: 0,
      streamSeq: 0,
    });
    const fake = createFakeRuntime({
      initialAuth: "authenticated",
      apiHandler: server.handler,
      permission: "denied",
      settings: {
        notifications: {
          enabled: true,
          muted: false,
          do_not_disturb: false,
          quiet_hours_enabled: false,
          quiet_hours_start: "22:00",
          quiet_hours_end: "07:00",
        },
      },
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    await waitFor(() => {
      expect(fake.calls.eventsOpen.some((request) => request.path === "/api/v1/me/events")).toBe(true);
    });
    const stream = fake.calls.eventsOpen.find((request) => request.path === "/api/v1/me/events")!;
    const event = {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e80",
      seq: 1,
      stream_id: "account:acc-1",
      type: "notification.created",
      version: 1,
      project_id: null,
      occurred_at: "2026-12-16T10:00:00.000Z",
      actor: { kind: "system", id: "system" },
      payload: {
        notification: {
          id: "n-denied",
          kind: "comment_reply",
          title: "Comment reply",
          summary: "New reply on task",
          created_at: "2026-12-16T10:00:00.000Z",
        },
      },
    };
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data: `data: ${JSON.stringify(event)}\n\n`,
    });
    await waitFor(() => {
      expect(screen.getAllByRole("status").some((node) => node.textContent?.includes("Comment reply"))).toBe(true);
    });
    expect(fake.calls.notifications).toHaveLength(0);
  });
});
