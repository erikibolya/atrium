import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";
import { createFakeRuntime, createFakeSession } from "./helpers/fake-runtime";
import { settleWorkspaceImports } from "./helpers/workspace";

const CURRENT_PASSWORD = "old-passphrase-123";
const NEW_PASSWORD = "new-strong-password-123";

function jsonResponse(status: number, body: unknown): ApiResponse {
  return { status, body: JSON.stringify(body), content_type: "application/json" };
}

function baseApiHandler() {
  const session = createFakeSession({
    account: {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
      email: "owner@example.test",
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
  });
  return {
    session,
    handler: (request: ProxyRequest): ApiResponse => {
      const url = new URL(request.path, "http://localhost");
      if (request.method === "GET" && url.pathname === "/api/v1/projects") {
        return jsonResponse(200, { items: [], next_cursor: null, has_more: false });
      }
      if (request.method === "GET" && url.pathname === "/api/v1/auth/session") {
        return jsonResponse(200, session);
      }
      if (request.method === "GET" && url.pathname === "/api/v1/me/preferences") {
        return jsonResponse(200, {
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
        return jsonResponse(200, { unread_count: 0 });
      }
      if (request.method === "GET" && url.pathname === "/api/v1/me/notifications") {
        return jsonResponse(200, { items: [], next_cursor: null, has_more: false });
      }
      if (request.method === "POST" && url.pathname === "/api/v1/auth/change-password") {
        return jsonResponse(200, session);
      }
      return jsonResponse(404, {
        error: { code: "not_found", message: "Not found.", request_id: "r", retryable: false },
      });
    },
  };
}

async function openAccountTab(options: Parameters<typeof createFakeRuntime>[0] = {}) {
  const user = userEvent.setup({ delay: null });
  const base = baseApiHandler();
  const opts = options ?? {};
  const fake = createFakeRuntime({
    initialAuth: "authenticated",
    credentialKind: "session",
    apiHandler: base.handler,
    ...opts,
    ...(opts.session ? {} : { session: base.session }),
  });
  render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
  await settleWorkspaceImports();
  await screen.findByRole("navigation", { name: "Workspace modules" });
  await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
  await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
  const dialog = await screen.findByRole("dialog");
  await user.click(within(dialog).getByRole("tab", { name: "Account" }));
  return { user, fake, dialog, base };
}

describe("Settings Account tab", () => {
  it("shows signed-in identity and changes password through the proxy with cleared inputs", async () => {
    const { user, fake, dialog, base } = await openAccountTab();
    expect(within(dialog).getByText("owner@example.test")).toBeInTheDocument();
    expect(dialog.querySelector('[data-slot="account-email"]')).toHaveTextContent(
      "owner@example.test",
    );
    expect(dialog.querySelector('[data-slot="account-role"]')).toHaveTextContent("owner");
    expect(dialog.querySelector('[data-slot="account-credential"]')).toHaveTextContent(
      "Password session",
    );
    expect(within(dialog).getByText("Local server")).toBeInTheDocument();
    expect(within(dialog).getByText("http://127.0.0.1:8080")).toBeInTheDocument();

    const current = within(dialog).getByLabelText("Current password");
    const next = within(dialog).getByLabelText("New password");
    const confirm = within(dialog).getByLabelText("Confirm new password");
    expect(current).toHaveAttribute("type", "password");
    expect(next).toHaveAttribute("type", "password");
    expect(confirm).toHaveAttribute("type", "password");

    // Validation errors do not call the API and secrets are cleared.
    await user.type(current, CURRENT_PASSWORD);
    await user.type(next, "short");
    await user.type(confirm, "short");
    await user.click(within(dialog).getByRole("button", { name: "Update password" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      "New password must be at least 12 characters.",
    );
    expect(current).toHaveValue("");
    expect(next).toHaveValue("");
    expect(confirm).toHaveValue("");
    expect(fake.calls.api.some((call) => call.path === "/api/v1/auth/change-password")).toBe(false);

    await user.type(within(dialog).getByLabelText("Current password"), CURRENT_PASSWORD);
    await user.type(within(dialog).getByLabelText("New password"), NEW_PASSWORD);
    await user.type(within(dialog).getByLabelText("Confirm new password"), "different confirmation");
    await user.click(within(dialog).getByRole("button", { name: "Update password" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent("New passwords do not match.");

    // Server error mapping (wrong current password) keeps the user signed in.
    const originalHandler = fake.runtime.native.apiRequest;
    const failingHandler = base.handler;
    let failNext = true;
    fake.runtime.native.apiRequest = async (profileId, request) => {
      fake.calls.api.push(request);
      if (failNext && request.path === "/api/v1/auth/change-password") {
        failNext = false;
        return jsonResponse(401, {
          error: {
            code: "invalid_credentials",
            message: "Current password is incorrect.",
            request_id: "req-chg",
            retryable: false,
          },
        });
      }
      return failingHandler(request);
    };
    try {
      await user.type(within(dialog).getByLabelText("Current password"), CURRENT_PASSWORD);
      await user.type(within(dialog).getByLabelText("New password"), NEW_PASSWORD);
      await user.type(within(dialog).getByLabelText("Confirm new password"), NEW_PASSWORD);
      await user.click(within(dialog).getByRole("button", { name: "Update password" }));
      expect(await within(dialog).findByRole("alert")).toHaveTextContent(
        "Current password is incorrect.",
      );
      expect(screen.queryByRole("heading", { name: "Sign in to Atrium" })).not.toBeInTheDocument();
    } finally {
      fake.runtime.native.apiRequest = originalHandler;
    }

    await user.type(within(dialog).getByLabelText("Current password"), CURRENT_PASSWORD);
    await user.type(within(dialog).getByLabelText("New password"), NEW_PASSWORD);
    await user.type(within(dialog).getByLabelText("Confirm new password"), NEW_PASSWORD);
    await user.click(within(dialog).getByRole("button", { name: "Update password" }));
    await waitFor(() =>
      expect(dialog.querySelector('[data-slot="account-password-changed"]')).toHaveTextContent(
        "Password updated. Other sessions were signed out.",
      ),
    );
    const changeCall = fake.calls.api.find((call) => call.path === "/api/v1/auth/change-password");
    expect(changeCall).toMatchObject({
      method: "POST",
      body: {
        current_password: CURRENT_PASSWORD,
        new_password: NEW_PASSWORD,
      },
    });
    expect(within(dialog).getByLabelText("Current password")).toHaveValue("");
    expect(within(dialog).getByLabelText("New password")).toHaveValue("");
    expect(within(dialog).getByLabelText("Confirm new password")).toHaveValue("");
    expect(document.body.textContent ?? "").not.toContain(NEW_PASSWORD);
    expect(authSessionUnchanged()).toBe(true);
  });

  it("shows PAT credential kind, hides password change and signs out with token revocation", async () => {
    const { user, fake, dialog } = await openAccountTab({ credentialKind: "pat" });
    expect(dialog.querySelector('[data-slot="account-credential"]')).toHaveTextContent(
      "Personal access token",
    );
    expect(within(dialog).queryByLabelText("Current password")).not.toBeInTheDocument();
    expect(within(dialog).getByText(/requires a password session/i)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Sign out and revoke token" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
    await waitFor(() =>
      expect(fake.calls.logouts.at(-1)).toEqual({ profileId: "profile-test", revoke: true }),
    );
  });

  it("signs out from the Account tab without revoking the session", async () => {
    const { user, fake, dialog } = await openAccountTab();
    expect(
      within(dialog).queryByRole("button", { name: "Sign out and revoke token" }),
    ).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Sign out" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
    await waitFor(() =>
      expect(fake.calls.logouts.at(-1)).toEqual({ profileId: "profile-test", revoke: false }),
    );
  });
});

function authSessionUnchanged(): boolean {
  // The signed-in shell remains mounted after the successful password change (the modal dialog
  // marks the shell aria-hidden while open, so query the DOM instead of the accessibility tree).
  return document.querySelector('[data-slot="app-shell"]') !== null;
}
