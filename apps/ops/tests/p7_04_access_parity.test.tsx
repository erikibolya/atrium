import { describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import { renderOpsApp } from "./render-ops-app";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import { OpsApiError } from "../src/lib/api";
import type { CreateAccountRequest, OpsAdminAccountView } from "../src/lib/types";
import {
  NOW,
  OWNER_ACCOUNT_ID,
  createFakeApi,
  createPreferencesCache,
  fixtureAccounts,
  fixtureInviteCreated,
  fixtureInvites,
  fixturePasswordResetCreated,
  fixturePasswordResets,
  makePatSession,
  networkError,
} from "./fakes";

const MEMBER_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02";

function renderAccess(api: ReturnType<typeof createFakeApi>) {
  return renderOpsApp(
    <OpsApp api={api} initialView="access" preferencesCache={createPreferencesCache()} />,
  );
}

function memberAccount(status: "active" | "disabled" = "active"): OpsAdminAccountView {
  return {
    id: MEMBER_ID,
    email: "member@ops.test",
    display_name: "Member",
    global_role: "member",
    status,
    created_at: "2026-12-15T11:00:00.000Z",
    updated_at: "2026-12-15T11:00:00.000Z",
  };
}

describe("P7-04 access parity: accounts, resets and invites", () => {
  it("creates an account from the form and refreshes the account list", async () => {
    const user = userEvent.setup();
    const createAccount = vi.fn(async (input: CreateAccountRequest) => ({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
      email: input.email,
      display_name: input.display_name,
      global_role: "admin" as const,
      status: "active" as const,
      revision: 1,
      created_at: NOW,
      updated_at: NOW,
    }));
    const api = createFakeApi({ createAccount });
    await renderAccess(api);
    const panel = await screen.findByTestId("access-accounts");
    await within(panel).findByText("owner@ops.test");

    await user.click(within(panel).getByRole("button", { name: "Create account" }));
    const dialog = await screen.findByTestId("create-account-dialog");
    await user.type(within(dialog).getByLabelText("Email"), "new@ops.test");
    await user.type(within(dialog).getByLabelText("Display name"), "New Admin");
    await user.type(within(dialog).getByLabelText("Initial password"), "T3st-Passw0rd!");
    await user.selectOptions(within(dialog).getByLabelText("Global role"), "admin");
    await user.click(within(dialog).getByRole("button", { name: "Create account" }));

    await waitFor(() => expect(createAccount).toHaveBeenCalledTimes(1));
    expect(createAccount.mock.calls[0]?.[0]).toEqual({
      email: "new@ops.test",
      display_name: "New Admin",
      password: "T3st-Passw0rd!",
      global_role: "admin",
    });
    await waitFor(() => expect(screen.queryByTestId("create-account-dialog")).toBeNull());
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "listAccounts").length,
      ).toBeGreaterThan(1),
    );
    expect(localStorage.length).toBe(0);
  });

  it("edits account fields with changed-only PATCH, deactivates/reactivates and locks self disable", async () => {
    const user = userEvent.setup();
    let current = memberAccount("active");
    const updateAccount = vi.fn(
      async (
        accountId: string,
        patch: { display_name?: string; global_role?: string; status?: "active" | "disabled" },
      ) => {
        if (accountId === MEMBER_ID) {
          current = {
            ...current,
            ...(patch.display_name ? { display_name: patch.display_name } : {}),
            ...(patch.global_role ? { global_role: patch.global_role as "member" } : {}),
            ...(patch.status ? { status: patch.status } : {}),
          };
        }
        return {
          id: accountId,
          email: current.email,
          display_name: current.display_name,
          global_role: current.global_role,
          status: current.status,
          revision: 1,
          created_at: current.created_at,
          updated_at: NOW,
        };
      },
    );
    const listAccounts = vi.fn(async () => ({
      items: [...fixtureAccounts(), { ...current }],
      has_more: false,
    }));
    const api = createFakeApi({ updateAccount, listAccounts });
    await renderAccess(api);
    const panel = await screen.findByTestId("access-accounts");
    await within(panel).findByText("member@ops.test");

    const ownerRow = panel.querySelector<HTMLElement>(
      `tr[data-account-id="${OWNER_ACCOUNT_ID}"]`,
    );
    expect(ownerRow).not.toBeNull();
    const ownerDeactivate = within(ownerRow!).getByRole("button", { name: "Deactivate" });
    expect(ownerDeactivate).toBeDisabled();
    expect(ownerDeactivate).toHaveAttribute("title", "You cannot disable your own account.");

    const memberRow = panel.querySelector<HTMLElement>(`tr[data-account-id="${MEMBER_ID}"]`);
    expect(memberRow).not.toBeNull();
    await user.click(within(memberRow!).getByRole("button", { name: "Edit" }));
    let dialog = await screen.findByTestId("edit-account-dialog");
    const nameInput = within(dialog).getByLabelText("Display name");
    expect(nameInput).toHaveValue("Member");
    await user.clear(nameInput);
    await user.type(nameInput, "Renamed Member");
    await user.selectOptions(within(dialog).getByLabelText("Global role"), "admin");
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(updateAccount).toHaveBeenCalledTimes(1));
    expect(updateAccount.mock.calls[0]).toEqual([
      MEMBER_ID,
      { display_name: "Renamed Member", global_role: "admin" },
    ]);
    await waitFor(() => expect(screen.queryByTestId("edit-account-dialog")).toBeNull());

    await within(panel).findByText("Renamed Member");
    const updatedRow = panel.querySelector<HTMLElement>(`tr[data-account-id="${MEMBER_ID}"]`)!;
    await user.click(within(updatedRow).getByRole("button", { name: "Deactivate" }));
    await waitFor(() =>
      expect(updateAccount).toHaveBeenLastCalledWith(MEMBER_ID, { status: "disabled" }),
    );
    await waitFor(() =>
      expect(within(updatedRow).getByRole("button", { name: "Reactivate" })).toBeInTheDocument(),
    );
    await user.click(within(updatedRow).getByRole("button", { name: "Reactivate" }));
    await waitFor(() =>
      expect(updateAccount).toHaveBeenLastCalledWith(MEMBER_ID, { status: "active" }),
    );
  });

  it("shows account action errors and keeps the create dialog open for retry", async () => {
    const user = userEvent.setup();
    const createAccount = vi.fn().mockRejectedValueOnce(networkError());
    const api = createFakeApi({ createAccount });
    await renderAccess(api);
    const panel = await screen.findByTestId("access-accounts");
    await within(panel).findByText("owner@ops.test");
    await user.click(within(panel).getByRole("button", { name: "Create account" }));
    const dialog = await screen.findByTestId("create-account-dialog");
    await user.type(within(dialog).getByLabelText("Email"), "new@ops.test");
    await user.type(within(dialog).getByLabelText("Display name"), "New");
    await user.type(within(dialog).getByLabelText("Initial password"), "T3st-Passw0rd!");
    await user.click(within(dialog).getByRole("button", { name: "Create account" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    expect(screen.getByTestId("create-account-dialog")).toBeInTheDocument();
  });

  it("lists/generates/revokes password resets with one-time token only in dialog state", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const listPasswordResets = vi.fn(async (_accountId: string, _query?: unknown) => ({
      items: fixturePasswordResets(),
      has_more: false,
    }));
    const createPasswordReset = vi.fn(async (accountId: string) =>
      fixturePasswordResetCreated(accountId),
    );
    const revokePasswordReset = vi.fn(async (_accountId: string, resetId: string) => ({
      ...fixturePasswordResets()[0]!,
      id: resetId,
      status: "revoked" as const,
      revoked_at: NOW,
    }));
    const api = createFakeApi({
      listAccounts: vi.fn().mockResolvedValue({
        items: [...fixtureAccounts(), memberAccount()],
        has_more: false,
      }),
      listPasswordResets,
      createPasswordReset,
      revokePasswordReset,
    });
    await renderAccess(api);
    const panel = await screen.findByTestId("access-accounts");
    const memberRow = (await within(panel).findByText("member@ops.test")).closest("tr")!;
    await user.click(within(memberRow).getByRole("button", { name: "Password reset" }));
    const dialog = await screen.findByTestId("password-reset-dialog");
    await waitFor(() => expect(listPasswordResets).toHaveBeenCalled());
    expect(listPasswordResets.mock.calls[0]?.[0]).toBe(MEMBER_ID);
    expect((await within(dialog).findAllByText("Pending")).length).toBeGreaterThan(0);
    expect(within(dialog).getAllByText("Used").length).toBeGreaterThan(0);
    expect(document.body.innerHTML).not.toContain("TEST_RESET_HASH_SECRET");
    expect(document.body.innerHTML).not.toContain("atr_rst_TEST_ONE_TIME_RESET_SECRET");

    await user.click(within(dialog).getByRole("button", { name: "Generate password reset" }));
    await waitFor(() => expect(createPasswordReset).toHaveBeenCalledTimes(1));
    expect(createPasswordReset.mock.calls[0]).toEqual([MEMBER_ID]);
    const token = await within(dialog).findByTestId("password-reset-token");
    expect(token).toHaveTextContent("atr_rst_TEST_ONE_TIME_RESET_SECRET");
    expect(within(dialog).getByTestId("password-reset-url")).toHaveTextContent(
      "https://atrium.test/reset/atr_rst_TEST_ONE_TIME_RESET_SECRET",
    );
    await user.click(within(dialog).getByTestId("copy-password-reset-token"));
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith("atr_rst_TEST_ONE_TIME_RESET_SECRET"),
    );
    expect(localStorage.length).toBe(0);

    const pendingRow = dialog.querySelector<HTMLElement>(
      'tr[data-reset-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f20"]',
    )!;
    await user.click(within(pendingRow).getByRole("button", { name: "Revoke reset" }));
    await waitFor(() =>
      expect(revokePasswordReset).toHaveBeenCalledWith(
        MEMBER_ID,
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f20",
      ),
    );

    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("password-reset-dialog")).toBeNull());
    expect(document.body.innerHTML).not.toContain("atr_rst_TEST_ONE_TIME_RESET_SECRET");
    expect(document.body.innerHTML).not.toContain("TEST_RESET_HASH_SECRET");
  });

  it("lists/creates/revokes invites with copyable one-time token and status/expiry display", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const listInvites = vi.fn(async () => ({ items: fixtureInvites(), has_more: false }));
    const createInvite = vi.fn(async (input: { email: string; global_role?: string }) =>
      fixtureInviteCreated(input.email, (input.global_role as "member") ?? "member"),
    );
    const revokeInvite = vi.fn(async (inviteId: string) => ({
      ...fixtureInvites()[0]!,
      id: inviteId,
      status: "revoked" as const,
      revoked_at: NOW,
    }));
    const api = createFakeApi({ listInvites, createInvite, revokeInvite });
    await renderAccess(api);
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Invites" }));
    const panel = await screen.findByTestId("access-invites");
    expect(await within(panel).findByText("invitee@ops.test")).toBeInTheDocument();
    expect(within(panel).getAllByText("Pending").length).toBeGreaterThan(0);
    expect(within(panel).getAllByText("Accepted").length).toBeGreaterThan(0);
    expect(within(panel).getAllByText(/Dec 22, 2026/).length).toBeGreaterThan(0);
    expect(document.body.innerHTML).not.toContain("TEST_INVITE_TOKEN_HASH_SECRET");
    expect(document.body.innerHTML).not.toContain("atr_inv_TEST_ONE_TIME_INVITE_SECRET");

    const acceptedRow = panel.querySelector<HTMLElement>(
      'tr[data-invite-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f11"]',
    )!;
    expect(within(acceptedRow).getByRole("button", { name: "Revoke" })).toBeDisabled();

    await user.click(within(panel).getByRole("button", { name: "Create invite" }));
    let dialog = await screen.findByTestId("create-invite-dialog");
    await user.type(within(dialog).getByLabelText("Invite email"), "new-invite@ops.test");
    await user.selectOptions(within(dialog).getByLabelText("Invited role"), "admin");
    await user.type(within(dialog).getByLabelText("Expires in days (optional)"), "7");
    await user.click(within(dialog).getByRole("button", { name: "Create invite" }));
    await waitFor(() => expect(createInvite).toHaveBeenCalledTimes(1));
    expect(createInvite.mock.calls[0]?.[0]).toEqual({
      email: "new-invite@ops.test",
      global_role: "admin",
      expires_in_ms: 7 * 86_400_000,
    });
    const createdDialog = await screen.findByTestId("invite-created-dialog");
    expect(within(createdDialog).getByTestId("invite-token")).toHaveTextContent(
      "atr_inv_TEST_ONE_TIME_INVITE_SECRET",
    );
    expect(within(createdDialog).getByTestId("invite-accept-url")).toHaveTextContent(
      "https://atrium.test/invite/atr_inv_TEST_ONE_TIME_INVITE_SECRET",
    );
    await user.click(within(createdDialog).getByTestId("copy-invite-token"));
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith("atr_inv_TEST_ONE_TIME_INVITE_SECRET"),
    );
    await user.click(within(createdDialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("invite-created-dialog")).toBeNull());
    expect(document.body.innerHTML).not.toContain("atr_inv_TEST_ONE_TIME_INVITE_SECRET");
    expect(localStorage.length).toBe(0);

    const pendingRow = panel.querySelector<HTMLElement>(
      'tr[data-invite-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f10"]',
    )!;
    await user.click(within(pendingRow).getByRole("button", { name: "Revoke" }));
    await waitFor(() =>
      expect(revokeInvite).toHaveBeenCalledWith("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f10"),
    );
  });

  it("gates account and invite mutations for read-only PATs and hides invites without ops:admin", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      getSession: vi.fn().mockResolvedValue(makePatSession({ readOnly: true, scopes: ["ops:read"] })),
    });
    const firstView = await renderAccess(api);
    const accounts = await screen.findByTestId("access-accounts");
    await within(accounts).findByText("owner@ops.test");
    expect(within(accounts).getByRole("button", { name: "Create account" })).toBeDisabled();
    expect(within(accounts).getByRole("button", { name: "Edit" })).toBeDisabled();
    expect(within(accounts).getByRole("button", { name: "Password reset" })).toBeDisabled();
    await user.click(screen.getByRole("tab", { name: "Invites" }));
    expect(await screen.findByTestId("access-invites-locked")).toHaveTextContent(
      /lacks permission/i,
    );
    expect(api.calls.some((call) => call.method === "listInvites")).toBe(false);
    firstView.unmount();

    const opsAdminReadOnly = createFakeApi({
      getSession: vi
        .fn()
        .mockResolvedValue(makePatSession({ readOnly: true, scopes: ["ops:admin"] })),
    });
    await renderOpsApp(
      <OpsApp
        api={opsAdminReadOnly}
        initialView="access"
        preferencesCache={createPreferencesCache()}
      />,
    );
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Invites" }));
    const invites = await screen.findByTestId("access-invites");
    await within(invites).findByText("invitee@ops.test");
    expect(within(invites).getByRole("button", { name: "Create invite" })).toBeDisabled();
    const rows = within(invites).getAllByRole("button", { name: "Revoke" });
    expect(rows.length).toBeGreaterThan(0);
    for (const button of rows) expect(button).toBeDisabled();
  });

  it("shows server error for invite creation without exposing forms or tokens", async () => {
    const user = userEvent.setup();
    const createInvite = vi
      .fn()
      .mockRejectedValueOnce(
        new OpsApiError(409, {
          code: "conflict",
          message: "An account with this email already exists.",
          request_id: "req-invite-conflict",
        }),
      );
    const api = createFakeApi({ createInvite });
    await renderAccess(api);
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Invites" }));
    const panel = await screen.findByTestId("access-invites");
    await within(panel).findByText("invitee@ops.test");
    await user.click(within(panel).getByRole("button", { name: "Create invite" }));
    const dialog = await screen.findByTestId("create-invite-dialog");
    await user.type(within(dialog).getByLabelText("Invite email"), "taken@ops.test");
    await user.click(within(dialog).getByRole("button", { name: "Create invite" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(/conflict/i);
    expect(alert).toHaveTextContent("Request ID: req-invite-conflict");
  });
});
