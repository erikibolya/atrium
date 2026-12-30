import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import {
  createFakeApi,
  createPreferencesCache,
  fixtureAccounts,
  fixtureAgentTokens,
  fixtureAuditEvents,
  fixturePats,
  fixtureSessions,
  makePatSession,
  networkError,
} from "./fakes";

function renderAccess(
  api: ReturnType<typeof createFakeApi>,
  initialView: "access" | "audit" = "access",
  renderAction?: Parameters<typeof OpsApp>[0]["renderAction"],
) {
  return render(
    <OpsApp
      api={api}
      initialView={initialView}
      preferencesCache={createPreferencesCache()}
      {...(renderAction ? { renderAction } : {})}
    />,
  );
}

describe("Ops access metadata views", () => {
  it("wraps the six access tabs and keeps long results scrollable in the active panel", async () => {
    renderAccess(createFakeApi());
    const list = await screen.findByRole("tablist", { name: "Access metadata sections" });
    expect(within(list).getAllByRole("tab")).toHaveLength(6);
    expect(list).toHaveClass("h-auto", "flex-wrap");
    expect(screen.getByRole("tabpanel", { name: "Accounts" })).toHaveClass("overflow-auto");
  });

  it("keeps the rail in sync with keyboard tab changes and lets Audit reopen its events", async () => {
    const user = userEvent.setup();
    renderAccess(createFakeApi(), "audit");
    const audit = await screen.findByRole("tab", { name: "Audit events", selected: true });
    const rail = within(screen.getByRole("navigation", { name: "Ops sections" }));
    const auditButton = rail.getByRole("button", { name: "Audit" });
    await user.click(audit);
    await user.keyboard("{ArrowLeft}");
    await waitFor(() => expect(screen.getByRole("tab", { name: "Sessions", selected: true })).toHaveFocus());
    expect(screen.getByTestId("access-sessions")).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Tokens & sessions" })).toHaveAttribute("aria-current", "page");
    await user.click(auditButton);
    expect(await screen.findByText("token.revoked")).toBeInTheDocument();
    expect(auditButton).toHaveAttribute("aria-current", "page");
    expect(audit).toHaveAttribute("aria-selected", "true");
    await user.click(audit);
    await user.keyboard("{Home}");
    await waitFor(() => expect(screen.getByRole("tab", { name: "Accounts", selected: true })).toHaveFocus());
    await user.keyboard("{End}");
    await waitFor(() => expect(audit).toHaveFocus());
    expect(auditButton).toHaveAttribute("aria-current", "page");
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    expect(await screen.findByText("token.revoked")).toBeInTheDocument();
    expect(audit).toHaveAttribute("aria-selected", "true");
  });

  it("renders accounts, filters, pagination and never shows secret fields", async () => {
    const user = userEvent.setup();
    const secondPage = fixtureAccounts();
    secondPage[0] = {
      ...secondPage[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
      email: "second@ops.test",
      display_name: "Second",
    };
    const listAccounts = vi.fn(async (query: { cursor?: string; q?: string; global_role?: string; status?: string }) =>
      query.cursor
        ? { items: secondPage, has_more: false }
        : { items: fixtureAccounts(), has_more: true, next_cursor: "accounts-cursor-2" },
    );
    const api = createFakeApi({ listAccounts });
    renderAccess(api);
    const tabPanel = await screen.findByTestId("access-accounts");
    expect(await within(tabPanel).findByText("owner@ops.test")).toBeInTheDocument();
    expect(within(tabPanel).getAllByText("Owner").length).toBeGreaterThan(0);
    expect(document.body.innerHTML).not.toContain("TEST_PASSWORD_HASH_SECRET");
    expect(document.body.innerHTML).not.toContain("$argon2id$");

    await user.type(within(tabPanel).getByLabelText("Search accounts"), "owner");
    await waitFor(() => {
      expect(
        listAccounts.mock.calls.some(([query]) => query.q === "owner"),
      ).toBe(true);
    });
    await user.selectOptions(within(tabPanel).getByLabelText("Global role"), "admin");
    await waitFor(() => {
      expect(
        listAccounts.mock.calls.some(
          ([query]) => query.q === "owner" && query.global_role === "admin",
        ),
      ).toBe(true);
    });
    await user.selectOptions(within(tabPanel).getByLabelText("Status"), "active");
    await waitFor(() => {
      expect(
        listAccounts.mock.calls.some(
          ([query]) =>
            query.q === "owner" && query.global_role === "admin" && query.status === "active",
        ),
      ).toBe(true);
    });

    // Reset filters so pagination uses the first page shape.
    await user.clear(within(tabPanel).getByLabelText("Search accounts"));
    await user.selectOptions(within(tabPanel).getByLabelText("Global role"), "");
    await user.selectOptions(within(tabPanel).getByLabelText("Status"), "");
    const moreButton = await within(tabPanel).findByRole("button", { name: "Load more" });
    await user.click(moreButton);
    expect(await within(tabPanel).findByText("second@ops.test")).toBeInTheDocument();
    expect(
      listAccounts.mock.calls.some(([query]) => query.cursor === "accounts-cursor-2"),
    ).toBe(true);
  });

  it("renders PAT and agent token metadata with action slots and no hashes/plaintext", async () => {
    const user = userEvent.setup();
    const api = createFakeApi();
    renderAccess(api, "access", ({ target, canMutate }) => (
      <button type="button" data-testid="slot-button">
        {target.kind}:{canMutate ? "mutate" : "readonly"}
      </button>
    ));
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Personal tokens" }));
    const patPanel = await screen.findByTestId("access-pats");
    expect(await within(patPanel).findByText("ops read token")).toBeInTheDocument();
    expect(within(patPanel).getByText("atr_pat_TESTprfx")).toBeInTheDocument();
    expect(within(patPanel).getAllByText("Read-only").length).toBeGreaterThan(0);
    expect(within(patPanel).getAllByText("Active").length).toBeGreaterThan(0);
    expect(within(patPanel).getByText("P702 Project")).toBeInTheDocument();
    expect(within(patPanel).getByText("ops:read")).toBeInTheDocument();
    expect(document.body.innerHTML).not.toContain("TEST_TOKEN_HASH_SECRET_PAT");
    expect(document.body.innerHTML).not.toContain("atr_pat_TEST_PLAINTEXT_SECRET");
    expect(within(patPanel).getByTestId("slot-button")).toHaveTextContent("pat:mutate");

    await user.selectOptions(within(patPanel).getByLabelText("Token state"), "revoked");
    await waitFor(() => {
      expect(api.calls.some((call) => call.method === "listPats" && (call.args[0] as { status?: string }).status === "revoked")).toBe(true);
    });

    await user.click(screen.getByRole("tab", { name: "Agent tokens" }));
    const agentPanel = await screen.findByTestId("access-agent-tokens");
    expect(await within(agentPanel).findByText("worker token")).toBeInTheDocument();
    expect(within(agentPanel).getByText("atr_agt_TESTprfx")).toBeInTheDocument();
    expect(within(agentPanel).getByText("worker:claim")).toBeInTheDocument();
    expect(within(agentPanel).getByText("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10")).toBeInTheDocument();
    expect(document.body.innerHTML).not.toContain("TEST_TOKEN_HASH_SECRET_AGENT");
    expect(document.body.innerHTML).not.toContain("atr_agt_TEST_PLAINTEXT_SECRET");
    expect(within(agentPanel).getByTestId("slot-button")).toHaveTextContent("agent_token:mutate");
  });

  it("renders read-only PAT mode action slots as non-mutating", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({ getSession: vi.fn().mockResolvedValue(makePatSession()) });
    renderAccess(api, "access", ({ target, canMutate }) => (
      <button type="button" data-testid="slot-button">
        {target.kind}:{canMutate ? "mutate" : "readonly"}
      </button>
    ));
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Personal tokens" }));
    const patPanel = await screen.findByTestId("access-pats");
    expect(await within(patPanel).findByTestId("slot-button")).toHaveTextContent(
      "pat:readonly",
    );
    expect(screen.getByText(/Read-only view/i)).toBeInTheDocument();
  });

  it("renders sessions with current marker and redacted client metadata", async () => {
    const user = userEvent.setup();
    const api = createFakeApi();
    renderAccess(api);
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Sessions" }));
    const panel = await screen.findByTestId("access-sessions");
    expect(await within(panel).findByText("This session")).toBeInTheDocument();
    expect(within(panel).getByText("127.0.0.1")).toBeInTheDocument();
    expect(within(panel).getByText("AtriumOpsTest/1.0 [REDACTED]")).toBeInTheDocument();
    expect(within(panel).getByText("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e80")).toBeInTheDocument();
    expect(document.body.innerHTML).not.toContain("TEST_SESSION_TOKEN_HASH_SECRET");
    expect(document.body.innerHTML).not.toContain("TEST_CSRF_TOKEN_HASH_SECRET");
    await user.selectOptions(within(panel).getByLabelText("Session state"), "revoked");
    await waitFor(() => {
      expect(
        api.calls.some(
          (call) =>
            call.method === "listSessions" &&
            (call.args[0] as { status?: string }).status === "revoked",
        ),
      ).toBe(true);
    });
  });

  it("renders audit events, filters, expandable metadata and nav audit entry", async () => {
    const user = userEvent.setup();
    const api = createFakeApi();
    renderAccess(api, "audit");
    const panel = await screen.findByTestId("access-audit");
    expect(await within(panel).findByText("token.revoked")).toBeInTheDocument();
    expect(within(panel).getAllByText("Success").length).toBeGreaterThan(0);
    expect(within(panel).getByText("token:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70")).toBeInTheDocument();
    expect(within(panel).queryByText("This session")).toBeNull();
    expect(document.body.innerHTML).not.toContain("TEST_AUDIT_SECRET");
    expect(document.body.innerHTML).not.toContain("token_hash");

    await user.click(within(panel).getByRole("button", { name: /Toggle audit details/i }));
    const detailRow = await within(panel).findByTestId(
      "audit-detail-0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e90",
    );
    expect(detailRow.querySelector("pre")?.textContent).toContain('"detail": "[REDACTED]"');
    expect(detailRow.querySelector("pre")?.textContent).toContain("atr_pat_TESTprfx");

    await user.type(within(panel).getByLabelText("Action"), "auth.login");
    await user.selectOptions(within(panel).getByLabelText("Outcome"), "denied");
    await waitFor(() => {
      const call = api.calls
        .filter((item) => item.method === "listAuditEvents")
        .at(-1);
      expect(call?.args[0]).toMatchObject({ action: "auth.login", outcome: "denied" });
    });
    expect(
      api.calls.some((call) => call.method === "listAuditEvents" && (call.args[0] as { outcome?: string }).outcome === "denied"),
    ).toBe(true);
  });

  it("shows empty and error states in access tabs", async () => {
    const user = userEvent.setup();
    const listPats = vi
      .fn()
      .mockRejectedValueOnce(networkError())
      .mockResolvedValueOnce({ items: [], has_more: false });
    const api = createFakeApi({
      listPats,
      listAccounts: vi.fn().mockResolvedValue({ items: [], has_more: false }),
    });
    renderAccess(api);
    expect(await screen.findByText("No accounts match these filters.")).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Personal tokens" }));
    const panel = await screen.findByTestId("access-pats");
    expect(await within(panel).findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    await user.click(within(panel).getByRole("button", { name: "Retry" }));
    expect(await within(panel).findByText("No tokens match these filters.")).toBeInTheDocument();
    expect(listPats).toHaveBeenCalledTimes(2);
  });

  it("fixtures contain expected safe and unsafe marker fields for leak assertions", () => {
    expect(JSON.stringify(fixturePats())).toContain("TEST_TOKEN_HASH_SECRET_PAT");
    expect(JSON.stringify(fixtureAgentTokens())).toContain("TEST_TOKEN_HASH_SECRET_AGENT");
    expect(JSON.stringify(fixtureSessions())).toContain("TEST_SESSION_TOKEN_HASH_SECRET");
    expect(JSON.stringify(fixtureAuditEvents())).toContain("TEST_AUDIT_SECRET");
  });
});
