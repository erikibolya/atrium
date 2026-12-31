import { describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import { createFakeRuntime } from "./helpers/fake-runtime";
import { settleWorkspaceImports } from "./helpers/workspace";
import { makeRuntimeServer } from "./p6_05_runtime_fakes";

const PAT = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

async function waitForShell() {
  await settleWorkspaceImports();
  await screen.findByRole("navigation", { name: /Workspace modules|Moduly pracovního prostoru/ });
}

describe("Atrium Desktop auth flow (login / PAT / password / profiles)", () => {
  it("creates a server profile, verifies PAT login, renders the shell and keeps secrets out of DOM/storage/settings", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "unconfigured" });
    const { container } = render(
      <App runtime={fake.runtime} initialSettings={fake.state.settings} />,
    );
    expect(screen.getByRole("status")).toHaveTextContent("Loading Atrium");
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();

    const loginCard = document.querySelector('[data-slot="login-screen"]') as HTMLElement;
    expect(loginCard).toHaveClass("max-w-md", "bg-panel", "border-subtle");
    expect(screen.getByText(/Credentials stay in the operating system keyring/)).toBeInTheDocument();

    await user.type(screen.getByLabelText("Profile name"), "Home server");
    await user.type(screen.getByLabelText("Server URL"), "http://127.0.0.1:8080/");
    await user.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText("Server reachable")).toBeInTheDocument();

    const patInput = screen.getByLabelText("Personal access token");
    expect(patInput).toHaveAttribute("type", "password");
    expect(patInput).toHaveAttribute("autocomplete", "off");
    await user.type(patInput, PAT);
    expect(patInput).toHaveValue(PAT);

    await user.click(screen.getByRole("button", { name: "Sign in with token" }));
    await waitForShell();

    expect(screen.getByRole("button", { name: "Account: Erik Bolya" })).toBeInTheDocument();
    expect(fake.calls.logins).toHaveLength(1);
    expect(fake.calls.logins[0]).toMatchObject({ kind: "pat", tokenLength: PAT.length });
    expect(fake.state.profiles[0]).toMatchObject({
      name: "Home server",
      server_url: "http://127.0.0.1:8080",
    });
    expect(fake.state.credentials.has(fake.state.profiles[0]!.id)).toBe(true);

    // Token is never present in rendered DOM, localStorage, settings or recorded calls.
    expect(container.ownerDocument.body.textContent ?? "").not.toContain(PAT);
    expect(JSON.stringify(fake.calls.settingsUpdates)).not.toContain(PAT);
    expect(JSON.stringify(fake.state.settings)).not.toContain(PAT);
    expect(JSON.stringify(fake.calls.logins)).not.toContain(PAT);
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
  });

  it("rejects invalid PAT input before calling login and clears the token field", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "signed_out" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });

    const patInput = screen.getByLabelText("Personal access token");
    await user.type(patInput, "atr_agt_TEST_0123456789abcdefghijklmnop");
    await user.click(screen.getByRole("button", { name: "Sign in with token" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveClass("border-danger-border", "bg-danger-bg", "text-danger");
    expect(alert).toHaveTextContent("Personal access tokens start with atr_pat_ and contain no spaces.");
    expect(alert.textContent).not.toContain("atr_agt_");
    expect(patInput).toHaveValue("");
    expect(fake.calls.logins).toHaveLength(0);

    await user.type(patInput, "not-a-token");
    await user.click(screen.getByRole("button", { name: "Sign in with token" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Personal access tokens start with atr_pat_ and contain no spaces.",
    );
    expect(fake.calls.logins).toHaveLength(0);
  });

  it("shows typed login errors without echoing the rejected token and clears the input", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "signed_out" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });

    const rejected = "atr_pat_TEST_invalid_0123456789abcdef";
    const patInput = screen.getByLabelText("Personal access token");
    await user.type(patInput, rejected);
    await user.click(screen.getByRole("button", { name: "Sign in with token" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("The personal access token was rejected.");
    expect(alert.textContent).not.toContain("invalid");
    expect(patInput).toHaveValue("");
    expect(document.body.textContent ?? "").not.toContain(rejected);
    expect(screen.getByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
  });

  it("supports email/password session login without exposing cookies to the WebView", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "signed_out" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });

    await user.click(screen.getByRole("tab", { name: "Email and password" }));
    expect(screen.getByRole("tab", { name: "Email and password" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await user.type(screen.getByLabelText("Email"), "erik@example.test");
    await user.type(screen.getByLabelText("Password"), "correct horse");
    await user.click(screen.getByRole("button", { name: "Sign in" }));
    await waitForShell();
    expect(fake.calls.logins[0]).toMatchObject({ kind: "password" });
    expect(document.body.textContent ?? "").not.toContain("correct horse");
    expect(window.localStorage.length).toBe(0);

    // Invalid credentials show a localized typed error and clear the password field.
    cleanup();
    const fake2 = createFakeRuntime({ initialAuth: "signed_out" });
    const view = render(<App runtime={fake2.runtime} initialSettings={fake2.state.settings} />);
    await view.findByRole("heading", { name: "Sign in to Atrium" });
    const user2 = userEvent.setup();
    await user2.click(view.getByRole("tab", { name: "Email and password" }));
    await user2.type(view.getByLabelText("Email"), "erik@example.test");
    await user2.type(view.getByLabelText("Password"), "wrong");
    await user2.click(view.getByRole("button", { name: "Sign in" }));
    expect(await view.findByRole("alert")).toHaveTextContent("Invalid email or password.");
    expect(view.getByLabelText("Password")).toHaveValue("");
  });

  it("shows the offline screen with retry and sign-out instead of forcing a login", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "offline" });
    const logout = vi.spyOn(fake.bridge, "authLogout");
    const status = fake.bridge.authStatus.bind(fake.bridge);
    vi.spyOn(fake.bridge, "authStatus").mockImplementation(async id => {
      const current = await status(id);
      return current.status === "offline" ? { ...current, logout_ticket: "offline-at-start" } : current;
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Cannot reach the server");
    expect(alert).toHaveTextContent("Local server");
    expect(alert).toHaveClass("border-warning-border", "bg-panel");
    expect(screen.queryByLabelText("Personal access token")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("Cannot reach the server")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Sign out" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("You are signed out.");
    expect(fake.calls.logouts).toHaveLength(1);
    expect(logout.mock.calls[0]?.[3]).toBe("offline-at-start");
  });

  it("reports a failed keyring removal without claiming sign-out", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "offline" });
    vi.spyOn(fake.bridge, "authLogout").mockRejectedValueOnce({ code: "keyring_unavailable" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await user.click(await screen.findByRole("button", { name: "Sign out" }));
    expect(screen.queryByText("You are signed out.")).toBeNull();
    expect(await screen.findByRole("alert")).toHaveTextContent("Sign-out failed");
    expect(screen.getByRole("button", { name: "Retry" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Sign out" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeVisible();
  });

  it("does not offer to forget a credential before the keyring can identify it", async () => {
    const fake = createFakeRuntime({ initialAuth: "keyring_unavailable" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("keyring is unavailable");
    expect(screen.queryByRole("button", { name: "Sign out" })).toBeNull();
    expect(screen.getByRole("button", { name: "Retry" })).toBeVisible();
    expect(fake.calls.logouts).toHaveLength(0);
  });

  it.each([false, true])("warns when local sign-out succeeds without a confirmed revocation (event: %s)", async event => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "authenticated" });
    vi.spyOn(fake.bridge, "authLogout").mockImplementationOnce(async () => {
      fake.state.credentials.clear();
      if (event) fake.emit("atrium://auth-changed", {
        profile_id: "profile-test", status: "signed_out", reason: "revocation_unconfirmed",
      });
      return {
        profile: fake.state.profiles[0]!, keyring: "os_keyring", status: "signed_out",
        error: { code: "revocation_unconfirmed", message: "Unconfirmed", retryable: false, status: null },
      };
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Sign out and revoke token" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeVisible();
    expect(screen.getByRole("status")).toHaveTextContent("Signed out on this device");
    expect(screen.getByRole("status")).toHaveTextContent("could not confirm revocation");
    expect(screen.queryByRole("navigation", { name: "Workspace modules" })).toBeNull();
    expect(fake.state.credentials.size).toBe(0);
  });

  it.each(["profile", "credential"] as const)("rechecks a changed %s between startup reads", async change => {
    const fake = createFakeRuntime({ initialAuth: "authenticated", apiHandler: makeRuntimeServer().handler, profiles: [
      { id: "profile-a", name: "Alpha", server_url: "https://a.example.test" },
      { id: "profile-b", name: "Beta", server_url: "https://b.example.test" },
    ] });
    const status = fake.bridge.authStatus.bind(fake.bridge);
    const requests = vi.spyOn(fake.bridge, "apiRequest");
    const checks = vi.spyOn(fake.bridge, "authStatus").mockImplementationOnce(async () => {
      fake.state.activeProfileId = "profile-b";
      if (change === "profile") return status();
      return {
        profile: fake.state.profiles[0]!, keyring: "os_keyring", status: "offline",
        error: { code: "account_changed", message: "Switched", retryable: false, status: null },
      };
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    expect(checks).toHaveBeenCalledTimes(2);
    await waitFor(() => expect(fake.calls.eventsOpen.length).toBeGreaterThan(0));
    expect(fake.calls.eventsOpen.every(entry => entry.profile_id === "profile-b")).toBe(true);
    expect(requests.mock.calls.every(([id, , owner]) => id === "profile-b" && owner?.profileId === id)).toBe(true);
  });

  it("uses a bounded retry for conflicting origins and never mounts a mixed workspace", async () => {
    const fake = createFakeRuntime({ initialAuth: "authenticated" });
    const current = await fake.bridge.authStatus();
    const checks = vi.spyOn(fake.bridge, "authStatus").mockResolvedValue({
      ...current, profile: { ...current.profile!, server_url: "https://other.example.test" },
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("The account or server changed.");
    expect(screen.queryByRole("button", { name: "Sign out" })).toBeNull();
    expect(checks).toHaveBeenCalledTimes(2);
    expect(fake.calls.eventsOpen).toHaveLength(0);
    expect(fake.calls.api).toHaveLength(0);
    checks.mockRestore();
    await userEvent.setup().click(screen.getByRole("button", { name: "Retry" }));
    await waitForShell();
  });

  it("clears caches, streams, notifications and tray badge on sign-out and revocation events", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({
      initialAuth: "authenticated",
      apiHandler: (request) => {
        if (request.path.startsWith("/api/v1/me/notifications/unread-count")) {
          return { status: 200, body: JSON.stringify({ unread_count: 1 }) };
        }
        if (request.path.startsWith("/api/v1/me/notifications")) {
          return {
            status: 200,
            body: JSON.stringify({
              items: [
                {
                  id: "n-1",
                  kind: "review_ready",
                  title: "Review ready",
                  summary: "Task awaiting review",
                  created_at: "2026-12-16T10:00:00.000Z",
                },
              ],
              next_cursor: null,
              has_more: false,
            }),
          };
        }
        return { status: 404, body: JSON.stringify({ error: { code: "not_found", message: "Not found." } }) };
      },
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    await waitFor(() => {
      expect(fake.calls.tray.some((entry) => entry.unread === 1)).toBe(true);
    });

    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Sign out" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
    expect(fake.calls.logouts.at(-1)).toEqual({ profileId: "profile-test", revoke: false });
    expect(fake.calls.eventsCloseAll).toBeGreaterThanOrEqual(1);
    expect(fake.calls.tray.at(-1)).toEqual({ unread: 0, needsAttention: 0 });

    // Sign back in and simulate a server-side revocation event.
    await user.type(screen.getByLabelText("Personal access token"), PAT);
    await user.click(screen.getByRole("button", { name: "Sign in with token" }));
    await waitForShell();
    fake.state.credentials.clear();
    fake.emit("atrium://auth-revoked", { profile_id: "profile-test" });
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(
      "Your session or token was revoked. Sign in again to continue.",
    );
    expect(fake.calls.tray.at(-1)).toEqual({ unread: 0, needsAttention: 0 });
  });

  it("signs out and revokes the PAT from the account menu", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "authenticated" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await waitForShell();
    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    const menu = await screen.findByRole("menu");
    await user.click(within(menu).getByRole("menuitem", { name: "Sign out and revoke token" }));
    await screen.findByRole("heading", { name: "Sign in to Atrium" });
    expect(fake.calls.logouts.at(-1)).toEqual({ profileId: "profile-test", revoke: true });
  });

  it("lets the user pick another server profile on the login screen", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({
      initialAuth: "signed_out",
      profiles: [
        { id: "profile-a", name: "Alpha", server_url: "http://127.0.0.1:8080" },
        { id: "profile-b", name: "Beta", server_url: "https://beta.example.test" },
      ],
      activeProfileId: "profile-a",
    });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await screen.findByRole("heading", { name: "Sign in to Atrium" });
    const select = screen.getByLabelText("Server profile");
    expect(select).toHaveValue("profile-a");
    expect(screen.getByText("http://127.0.0.1:8080")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Personal access token"), PAT);
    await user.selectOptions(select, "profile-b");
    expect(screen.getByLabelText("Personal access token")).toHaveValue("");
    expect(screen.getByText("https://beta.example.test")).toBeInTheDocument();
    const login = vi.spyOn(fake.bridge, "authLoginPat");
    await user.type(screen.getByLabelText("Personal access token"), PAT);
    await user.click(screen.getByRole("button", { name: "Sign in with token" }));
    await waitForShell();
    expect(fake.calls.logins[0]!.profileId).toBe("profile-b");
    expect(login.mock.calls[0]?.[2]).toBe("https://beta.example.test");
  });

  it("clears credentials when another window changes the selected server URL", async () => {
    const user = userEvent.setup();
    const fake = createFakeRuntime({ initialAuth: "signed_out" });
    render(<App runtime={fake.runtime} initialSettings={fake.state.settings} />);
    await user.click(await screen.findByRole("tab", { name: "Email and password" }));
    await user.type(screen.getByLabelText("Email"), "account@example.test");
    await user.type(screen.getByLabelText("Password"), "fixture");
    fake.state.profiles[0] = { ...fake.state.profiles[0]!, server_url: "https://new.example.test" };
    await act(async () => fake.emit("atrium://profiles-changed", await fake.bridge.profilesList()));
    expect(await screen.findByText("https://new.example.test")).toBeVisible();
    expect(screen.getByLabelText("Password")).toHaveValue("");
    await user.click(screen.getByRole("button", { name: "Sign in" }));
    expect(fake.calls.logins).toHaveLength(0);
  });
});
