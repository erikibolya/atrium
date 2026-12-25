import { describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import { createFakeRuntime } from "./helpers/fake-runtime";

const PAT = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

async function waitForShell() {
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
    await user.selectOptions(select, "profile-b");
    expect(screen.getByText("https://beta.example.test")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Personal access token"), PAT);
    await user.click(screen.getByRole("button", { name: "Sign in with token" }));
    await waitForShell();
    expect(fake.calls.logins[0]!.profileId).toBe("profile-b");
  });
});
