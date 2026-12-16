import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import {
  createFakeApi,
  createPreferencesCache,
  forbiddenError,
  makeAdminSession,
  makeMemberSession,
  makePatSession,
  revokedError,
  type FakeOpsApi,
} from "./fakes";

vi.mock("../src/lib/theme", async () => {
  const actual = await vi.importActual<typeof import("../src/lib/theme")>("../src/lib/theme");
  return actual;
});

function renderApp(api: FakeOpsApi) {
  return render(<OpsApp api={api} preferencesCache={createPreferencesCache()} />);
}

describe("Ops auth gate", () => {
  it("shows login when unauthenticated and signs in with cookie session + CSRF", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      getSession: vi.fn().mockRejectedValue(revokedError()),
      login: vi.fn().mockResolvedValue(makeAdminSession()),
    });
    renderApp(api);
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium Ops" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Sign in/i })).toBeInTheDocument();
    await user.type(screen.getByLabelText("Email"), "owner@ops.test");
    await user.type(screen.getByLabelText("Password"), "TEST_PASSWORD_SECRET");
    await user.click(screen.getByRole("button", { name: "Sign in" }));
    expect(await screen.findByTestId("ops-shell")).toBeInTheDocument();
    await waitFor(() => {
      expect(api.credentials).toContainEqual({ csrfToken: "TEST_CSRF_TOKEN_VALUE" });
    });
    expect(await screen.findByText("atrium-server")).toBeInTheDocument();
    expect(api.calls.some((call) => call.method === "login")).toBe(true);
    // Password never lands in storage or logs.
    expect(document.body.innerHTML).not.toContain("TEST_PASSWORD_SECRET");
  });

  it("denies non-admin and agent-token sessions without fetching Ops data", async () => {
    const member = createFakeApi({
      getSession: vi.fn().mockResolvedValue(makeMemberSession()),
    });
    const { unmount } = renderApp(member);
    expect(await screen.findByRole("heading", { name: "Access denied" })).toBeInTheDocument();
    expect(screen.getByText(/No Ops data was loaded/i)).toBeInTheDocument();
    const opsFetches = member.calls.filter(
      (call) =>
        !["getSession", "logout"].includes(call.method) &&
        call.method !== "getPreferences",
    );
    expect(opsFetches).toHaveLength(0);
    expect(member.calls.some((call) => call.method === "getPreferences")).toBe(false);
    unmount();

    const agentSession = makeAdminSession({
      principal: {
        kind: "agent_token",
        scopes: ["worker:claim"],
        project_ids: [],
        read_only: false,
      },
      csrf_token: undefined,
    });
    const agent = createFakeApi({ getSession: vi.fn().mockResolvedValue(agentSession) });
    renderApp(agent);
    expect(await screen.findByTestId("ops-forbidden")).toBeInTheDocument();
    expect(
      agent.calls.filter((call) => call.method === "getOverview"),
    ).toHaveLength(0);
  });

  it("supports an in-memory read-only PAT without storing it in web storage", async () => {
    const user = userEvent.setup();
    localStorage.clear();
    sessionStorage.clear();
    const token = "atr_pat_TEST_memory_only_secret";
    let fake: FakeOpsApi;
    fake = createFakeApi({
      getSession: async () => {
        const latest = fake.credentials.at(-1);
        if (latest?.bearerToken === token) {
          return makePatSession({ readOnly: true, scopes: ["ops:read"] });
        }
        throw revokedError();
      },
    });
    renderApp(fake);
    await screen.findByRole("heading", { name: "Sign in to Atrium Ops" });
    await user.click(screen.getByRole("button", { name: /Use a read-only PAT/i }));
    await user.type(screen.getByLabelText(/Personal access token/i), token);
    await user.click(screen.getByRole("button", { name: "Use token" }));
    expect(await screen.findByTestId("ops-shell")).toBeInTheDocument();
    expect(await screen.findByText(/Read-only view/i)).toBeInTheDocument();
    expect(await screen.findByText("atrium-server")).toBeInTheDocument();
    expect(JSON.stringify({ ...localStorage })).not.toContain(token);
    expect(JSON.stringify({ ...sessionStorage })).not.toContain(token);
    expect(screen.getByText(/Read-only token mode/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Leave token mode/i }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium Ops" })).toBeInTheDocument();
    expect(fake.credentials.at(-1)).toEqual({});
  });

  it("rejects an invalid PAT with a safe error and clears credentials", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      getSession: vi.fn().mockRejectedValue(
        forbiddenError(),
      ),
    });
    renderApp(api);
    await screen.findByRole("heading", { name: "Sign in to Atrium Ops" });
    await user.click(screen.getByRole("button", { name: /Use a read-only PAT/i }));
    await user.type(screen.getByLabelText(/Personal access token/i), "atr_pat_TEST_bad");
    await user.click(screen.getByRole("button", { name: "Use token" }));
    expect(await screen.findByText("This token cannot access Atrium Ops.")).toBeInTheDocument();
    expect(api.credentials.at(-1)).toEqual({});
  });

  it("logs out with the session CSRF token and returns to login", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      logout: vi.fn().mockResolvedValue(undefined),
    });
    renderApp(api);
    await screen.findByTestId("ops-shell");
    await user.click(screen.getByRole("button", { name: "Sign out" }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium Ops" })).toBeInTheDocument();
    const logoutCall = api.calls.find((call) => call.method === "logout");
    expect(logoutCall?.args[0]).toBe("TEST_CSRF_TOKEN_VALUE");
    expect(api.credentials.at(-1)).toEqual({});
  });

  it("returns to login with an expired notice when a session is revoked mid-flight", async () => {
    const api = createFakeApi({
      getOverview: vi.fn().mockRejectedValue(revokedError()),
    });
    renderApp(api);
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium Ops" })).toBeInTheDocument();
    expect(screen.getByText(/session expired or was revoked/i)).toBeInTheDocument();
    expect(api.credentials.at(-1)).toEqual({});
  });

  it("shows a safe network notice when initial session lookup fails", async () => {
    const api = createFakeApi({
      getSession: vi.fn().mockRejectedValue(new TypeError("Failed to fetch")),
    });
    renderApp(api);
    await screen.findByRole("heading", { name: "Sign in to Atrium Ops" });
    expect(screen.getByText(/server is unreachable/i)).toBeInTheDocument();
  });
});
