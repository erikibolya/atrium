import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { settleWorkspaceImports } from "./helpers/workspace";
import { BUILT_IN_THEMES } from "@atrium/tokens";

import { App } from "../src/app/App";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";
import { createFakeRuntime, createFakeSession } from "./helpers/fake-runtime";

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
      return jsonResponse(404, {
        error: { code: "not_found", message: "Not found.", request_id: "r", retryable: false },
      });
    },
  };
}

async function openSettings() {
  const user = userEvent.setup({ delay: null });
  const base = baseApiHandler();
  const fake = createFakeRuntime({
    initialAuth: "authenticated",
    credentialKind: "session",
    apiHandler: base.handler,
    session: base.session,
  });
  render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
  await settleWorkspaceImports();
  await screen.findByRole("navigation", { name: "Workspace modules" });
  await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
  await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Settings" });
  return { user, fake, dialog, base };
}

describe("Settings theme picker", () => {
  it("renders the theme menu above the Settings dialog and persists every selection", async () => {
    const { user, fake, dialog } = await openSettings();

    await user.click(within(dialog).getByRole("button", { name: "Theme: Atrium Dark" }));
    const menu = await screen.findByRole("menu");
    const menuContent = menu.closest('[data-slot="dropdown-menu-content"]') as HTMLElement;
    const overlay = document.querySelector('[data-slot="dialog-overlay"]') as HTMLElement;
    expect(dialog).toHaveClass("z-[var(--atrium-z-modal)]");
    expect(overlay).toHaveClass("z-[var(--atrium-z-modal)]");
    expect(menuContent).toHaveClass("z-[var(--atrium-z-modal)]", "pointer-events-auto");
    expect(menuContent).not.toHaveClass("z-[var(--atrium-z-dropdown)]");
    expect(dialog.contains(menuContent)).toBe(false);
    expect(document.body.contains(menuContent)).toBe(true);
    // The portalled menu is mounted after the backdrop and dialog at the same modal layer, so it
    // paints above both instead of behind them at the base dropdown layer.
    expect(
      overlay.compareDocumentPosition(menuContent) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      dialog.compareDocumentPosition(menuContent) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();

    expect(within(menu).getByRole("menuitemradio", { name: /System/ })).toBeInTheDocument();
    for (const theme of BUILT_IN_THEMES) {
      expect(
        within(menu).getByRole("menuitemradio", { name: new RegExp(theme.name) }),
      ).toBeInTheDocument();
    }

    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();

    const order = [...BUILT_IN_THEMES.slice(1), BUILT_IN_THEMES[0]!];
    for (const theme of order) {
      await user.click(within(dialog).getByRole("button", { name: /^Theme:/ }));
      const openMenu = await screen.findByRole("menu");
      await user.click(
        within(openMenu).getByRole("menuitemradio", { name: new RegExp(theme.name) }),
      );
      await waitFor(() => {
        expect(screen.queryByRole("menu")).not.toBeInTheDocument();
      });
      await waitFor(() => {
        expect(document.documentElement.dataset.atriumTheme).toBe(theme.id);
      });
      expect(fake.calls.settingsUpdates).toContainEqual({ theme_preference: theme.id });
      expect(fake.state.settings.theme_preference).toBe(theme.id);
      expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();
      expect(
        within(dialog).getByRole("button", { name: `Theme: ${theme.name}` }),
      ).toBeInTheDocument();
    }

    // System-follow is also selectable and persists like any concrete theme.
    await user.click(within(dialog).getByRole("button", { name: /^Theme:/ }));
    const systemMenu = await screen.findByRole("menu");
    await user.click(
      within(systemMenu).getByRole("menuitemradio", { name: /System/ }),
    );
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
    await waitFor(() => {
      expect(fake.state.settings.theme_preference).toBe("system");
    });
    expect(fake.calls.settingsUpdates).toContainEqual({ theme_preference: "system" });
    expect(within(dialog).getByRole("button", { name: /^Theme: System/ })).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();

    // Close and reopen Settings: the persisted preference is read back from settings.
    await user.click(
      within(dialog).getAllByRole("button", { name: "Close" }).at(-1)!,
    );
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Settings" })).not.toBeInTheDocument();
    });
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const reopened = await screen.findByRole("dialog", { name: "Settings" });
    expect(
      within(reopened).getByRole("button", { name: /^Theme: System/ }),
    ).toBeInTheDocument();

    // Keyboard selection applies/persists and leaves Settings open.
    const trigger = within(reopened).getByRole("button", { name: /^Theme:/ });
    trigger.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    const updatesBeforeKeyboard = fake.calls.settingsUpdates.length;
    await user.keyboard("{ArrowDown}");
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
    await waitFor(() => {
      expect(fake.calls.settingsUpdates.length).toBeGreaterThan(updatesBeforeKeyboard);
    });
    const keyboardSelection = fake.state.settings.theme_preference;
    expect(keyboardSelection).not.toBe("system");
    expect(BUILT_IN_THEMES.some((theme) => theme.id === keyboardSelection)).toBe(true);
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();

    // Keyboard dismissal keeps the dialog open.
    trigger.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();
  });
});
