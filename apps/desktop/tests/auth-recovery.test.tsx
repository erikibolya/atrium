import { describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import { AtriumApiError } from "../src/lib/api/errors";
import { createTauriNativeBridge, type TauriDeps } from "../src/lib/runtime/tauri";
import { createFakeRuntime } from "./helpers/fake-runtime";

const RESET_TOKEN = "reset-token-0123456789abcdef";
const INVITE_TOKEN = "invite-token-0123456789abcdef";
const NEW_PASSWORD = "a long replacement passphrase";

describe("desktop auth recovery flows", () => {
  it("requests a password reset, shows a generic accepted state and clears errors on navigation", async () => {
    const user = userEvent.setup({ delay: null });
    const fake = createFakeRuntime({ initialAuth: "signed_out" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });

    await user.click(screen.getByRole("button", { name: "Forgot password?" }));
    expect(screen.getByRole("heading", { name: "Reset your password" })).toBeInTheDocument();
    expect(screen.getByLabelText("Email")).toBeInTheDocument();
    expect(screen.queryByLabelText("Personal access token")).not.toBeInTheDocument();

    // Invalid email is rejected before calling the bridge and never echoed.
    await user.type(screen.getByLabelText("Email"), "not-an-email");
    await user.click(screen.getByRole("button", { name: "Send reset request" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Enter a valid email address.");
    expect(fake.calls.passwordResetRequests).toHaveLength(0);

    await user.clear(screen.getByLabelText("Email"));
    await user.type(screen.getByLabelText("Email"), "owner@example.test");
    await user.click(screen.getByRole("button", { name: "Send reset request" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "If an account exists for that email, a password reset token has been issued.",
    );
    expect(fake.calls.passwordResetRequests).toEqual([
      { profileId: "profile-test", email: "owner@example.test" },
    ]);
    // Enumeration-safe success state never displays an account-specific token.
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(document.body.textContent ?? "").not.toContain(RESET_TOKEN);

    // Rate limit errors are localized and do not leak the email address.
    await user.clear(screen.getByLabelText("Email"));
    await user.type(screen.getByLabelText("Email"), "ratelimit@example.test");
    await user.click(screen.getByRole("button", { name: "Send reset request" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Too many attempts. Wait a moment and try again.");
    expect(alert.textContent).not.toContain("ratelimit@example.test");

    await user.click(screen.getByRole("button", { name: "I have a reset token" }));
    expect(screen.getByRole("heading", { name: "Choose a new password" })).toBeInTheDocument();
    expect(screen.getByLabelText("Reset token")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Back to sign in" })).toBeInTheDocument();
  });

  it("resets the password with a token, clears secrets and returns to sign in", async () => {
    const user = userEvent.setup({ delay: null });
    const fake = createFakeRuntime({ initialAuth: "signed_out" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });

    await user.click(screen.getByRole("button", { name: "I have a reset token" }));
    expect(screen.getByRole("heading", { name: "Choose a new password" })).toBeInTheDocument();

    // Mismatched confirmation is rejected client-side and secrets are cleared.
    await user.type(screen.getByLabelText("Reset token"), RESET_TOKEN);
    await user.type(screen.getByLabelText("New password"), NEW_PASSWORD);
    await user.type(screen.getByLabelText("Confirm new password"), "different passphrase here");
    await user.click(screen.getByRole("button", { name: "Reset password" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Passwords do not match.");
    expect(fake.calls.passwordResetCompletions).toHaveLength(0);
    expect(screen.getByLabelText("Reset token")).toHaveValue("");
    expect(screen.getByLabelText("New password")).toHaveValue("");
    expect(screen.getByLabelText("Confirm new password")).toHaveValue("");

    // Short password is rejected client-side.
    await user.type(screen.getByLabelText("Reset token"), RESET_TOKEN);
    await user.type(screen.getByLabelText("New password"), "short-pass");
    await user.type(screen.getByLabelText("Confirm new password"), "short-pass");
    await user.click(screen.getByRole("button", { name: "Reset password" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Password must be at least 12 characters.",
    );
    expect(fake.calls.passwordResetCompletions).toHaveLength(0);

    // Server validation error is localized and clears token/password inputs.
    await user.type(screen.getByLabelText("Reset token"), "invalid-reset-token");
    await user.type(screen.getByLabelText("New password"), NEW_PASSWORD);
    await user.type(screen.getByLabelText("Confirm new password"), NEW_PASSWORD);
    await user.click(screen.getByRole("button", { name: "Reset password" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The token or password is invalid.",
    );
    expect(screen.getByLabelText("Reset token")).toHaveValue("");
    expect(screen.getByLabelText("New password")).toHaveValue("");
    expect(document.body.textContent ?? "").not.toContain("invalid-reset-token");

    // Successful reset returns to sign in with a success status and no secrets in the DOM.
    await user.type(screen.getByLabelText("Reset token"), RESET_TOKEN);
    await user.type(screen.getByLabelText("New password"), NEW_PASSWORD);
    await user.type(screen.getByLabelText("Confirm new password"), NEW_PASSWORD);
    await user.click(screen.getByRole("button", { name: "Reset password" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(
      "Password updated. All sessions were signed out.",
    );
    expect(screen.getByRole("tab", { name: "Email and password" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(fake.calls.passwordResetCompletions.at(-1)).toEqual({
      profileId: "profile-test",
      tokenLength: RESET_TOKEN.length,
      passwordLength: NEW_PASSWORD.length,
    });
    expect(fake.calls.passwordResetCompletions).toHaveLength(2);
    expect(JSON.stringify(fake.calls.passwordResetCompletions)).not.toContain(RESET_TOKEN);
    expect(JSON.stringify(fake.calls.passwordResetCompletions)).not.toContain(NEW_PASSWORD);
    expect(document.body.textContent ?? "").not.toContain(RESET_TOKEN);
    expect(document.body.textContent ?? "").not.toContain(NEW_PASSWORD);
    expect(window.localStorage.length).toBe(0);
  }, 15000);

  it("accepts an invite, shows the created account email and prefills sign-in", async () => {
    const user = userEvent.setup({ delay: null });
    const fake = createFakeRuntime({
      initialAuth: "signed_out",
      inviteAccountEmail: "new.member@example.test",
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });

    await user.click(screen.getByRole("button", { name: "Accept invite" }));
    expect(screen.getByRole("heading", { name: "Accept your invite" })).toBeInTheDocument();

    // Display-name validation.
    await user.type(screen.getByLabelText("Invite token"), INVITE_TOKEN);
    await user.type(screen.getByLabelText("New password"), NEW_PASSWORD);
    await user.type(screen.getByLabelText("Confirm new password"), NEW_PASSWORD);
    await user.click(screen.getByRole("button", { name: "Create account" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Enter a display name.");
    expect(fake.calls.inviteAccepts).toHaveLength(0);

    // Server conflict is localized and secrets are cleared.
    await user.type(screen.getByLabelText("Invite token"), INVITE_TOKEN);
    await user.type(screen.getByLabelText("Display name"), "existing user");
    await user.type(screen.getByLabelText("New password"), NEW_PASSWORD);
    await user.type(screen.getByLabelText("Confirm new password"), NEW_PASSWORD);
    await user.click(screen.getByRole("button", { name: "Create account" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "An account with this email already exists.",
    );
    expect(screen.getByLabelText("Invite token")).toHaveValue("");
    expect(screen.getByLabelText("New password")).toHaveValue("");
    expect(screen.getByLabelText("Confirm new password")).toHaveValue("");

    await user.type(screen.getByLabelText("Invite token"), INVITE_TOKEN);
    await user.clear(screen.getByLabelText("Display name"));
    await user.type(screen.getByLabelText("Display name"), "New Member");
    await user.type(screen.getByLabelText("New password"), NEW_PASSWORD);
    await user.type(screen.getByLabelText("Confirm new password"), NEW_PASSWORD);
    await user.click(screen.getByRole("button", { name: "Create account" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(
      "Account created for new.member@example.test. Sign in with your new password.",
    );
    expect(screen.getByLabelText("Email")).toHaveValue("new.member@example.test");
    expect(fake.calls.inviteAccepts.at(-1)).toEqual({
      profileId: "profile-test",
      tokenLength: INVITE_TOKEN.length,
      displayName: "New Member",
      passwordLength: NEW_PASSWORD.length,
    });
    expect(fake.calls.inviteAccepts).toHaveLength(2);
    expect(document.body.textContent ?? "").not.toContain(INVITE_TOKEN);
    expect(document.body.textContent ?? "").not.toContain(NEW_PASSWORD);
    expect(window.localStorage.length).toBe(0);
  }, 15000);

  it("saves a new server profile before running a recovery request", async () => {
    const user = userEvent.setup({ delay: null });
    const fake = createFakeRuntime({ initialAuth: "unconfigured" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });

    await user.click(screen.getByRole("button", { name: "Forgot password?" }));
    await user.type(screen.getByLabelText("Profile name"), "Recovery server");
    await user.type(screen.getByLabelText("Server URL"), "https://recovery.example.test");
    await user.type(screen.getByLabelText("Email"), "owner@example.test");
    await user.click(screen.getByRole("button", { name: "Send reset request" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "If an account exists for that email, a password reset token has been issued.",
    );
    expect(fake.state.profiles).toHaveLength(1);
    expect(fake.state.profiles[0]).toMatchObject({
      name: "Recovery server",
      server_url: "https://recovery.example.test",
    });
    expect(fake.calls.passwordResetRequests).toEqual([
      { profileId: fake.state.profiles[0]!.id, email: "owner@example.test" },
    ]);
  });

  it("prefills the reset token from a deep-link query parameter", async () => {
    window.history.replaceState({}, "", "/?reset_token=deep-reset-token-123");
    try {
      const fake = createFakeRuntime({ initialAuth: "signed_out" });
      render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
      expect(await screen.findByRole("heading", { name: "Choose a new password" })).toBeInTheDocument();
      expect(screen.getByLabelText("Reset token")).toHaveValue("deep-reset-token-123");
      cleanup();
    } finally {
      window.history.replaceState({}, "", "/");
    }
  });

  it("maps unauthenticated recovery methods to dedicated Tauri commands", async () => {
    const calls: Array<{ command: string; args: Record<string, unknown> | undefined }> = [];
    const deps: TauriDeps = {
      invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args });
        if (command === "auth_password_forgot") return { accepted: true };
        if (command === "auth_password_reset") return { ok: true };
        if (command === "auth_invite_accept") {
          return {
            account: {
              id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
              email: "invited@example.test",
              display_name: "Invitee",
            },
          };
        }
        return undefined;
      }),
      listen: vi.fn(async () => () => undefined),
      createChannel: <T,>() => ({ onmessage: null }) as never,
    };
    const bridge = createTauriNativeBridge(deps);
    const serverUrl = "https://recovery.example.test";
    await bridge.authRequestPasswordReset("profile-1", "owner@example.test", serverUrl);
    await bridge.authResetPassword("profile-1", RESET_TOKEN, NEW_PASSWORD, serverUrl);
    await bridge.authAcceptInvite("profile-1", INVITE_TOKEN, "Invitee", NEW_PASSWORD, serverUrl);

    expect(calls[0]).toEqual({
      command: "auth_password_forgot",
      args: { profileId: "profile-1", serverUrl, email: "owner@example.test" },
    });
    expect(calls[1]).toEqual({
      command: "auth_password_reset",
      args: { profileId: "profile-1", serverUrl, token: RESET_TOKEN, newPassword: NEW_PASSWORD },
    });
    expect(calls[2]).toEqual({
      command: "auth_invite_accept",
      args: {
        profileId: "profile-1",
        serverUrl,
        token: INVITE_TOKEN,
        displayName: "Invitee",
        password: NEW_PASSWORD,
      },
    });
    // Tokens/passwords are only in command args for their dedicated recovery command.
    for (const call of calls) {
      expect(call.args?.profileId).toBe("profile-1");
      expect(String(call.command)).toMatch(/^auth_(password_forgot|password_reset|invite_accept)$/);
    }

    const failing = createTauriNativeBridge({
      ...deps,
      invoke: vi.fn(async () => {
        throw {
          code: "validation_failed",
          message: "Request validation failed.",
          status: 422,
          retryable: false,
        };
      }),
    });
    const rejected = failing.authResetPassword("profile-1", "bad-token", NEW_PASSWORD, serverUrl);
    await expect(rejected).rejects.toBeInstanceOf(AtriumApiError);
    await expect(
      failing.authResetPassword("profile-1", "bad-token", NEW_PASSWORD, serverUrl),
    ).rejects.toMatchObject({ code: "validation_failed", status: 422 });
  });
});
