import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import type { CreateAgentTokenRequest, CreateTokenRequest } from "../src/lib/types";
import {
  createFakeApi,
  createPreferencesCache,
  fixtureAgentTokenCreateResponse,
  fixtureAgentTokens,
  fixturePats,
  fixturePatCreateResponse,
  makePatSession,
  networkError,
} from "./fakes";

function renderAccess(api: ReturnType<typeof createFakeApi>) {
  return render(
    <OpsApp api={api} initialView="access" preferencesCache={createPreferencesCache()} />,
  );
}

describe("P7-04 token parity: PAT and agent-token actions", () => {
  it("creates, rotates and self-revokes an own PAT with safe one-time token display", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const createPat = vi.fn(async (_input: CreateTokenRequest) => fixturePatCreateResponse());
    const rotatePat = vi.fn(async () =>
      fixturePatCreateResponse("atr_pat_TEST_ROTATED_PAT_SECRET"),
    );
    const revokeOwnPat = vi.fn(async () => ({
      pat: { ...fixturePatCreateResponse().pat, revoked_at: "2026-12-16T00:00:00.000Z" },
    }));
    const listPats = vi.fn(async () => ({ items: fixturePats(), has_more: false }));
    const api = createFakeApi({ listPats, createPat, rotatePat, revokeOwnPat });
    renderAccess(api);
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Personal tokens" }));
    const panel = await screen.findByTestId("access-pats");
    await within(panel).findByText("ops read token");

    await user.click(within(panel).getByRole("button", { name: "Create PAT" }));
    const dialog = await screen.findByTestId("create-pat-dialog");
    expect(within(dialog).getByLabelText("Scopes")).toHaveValue("ops:read");
    expect(within(dialog).getByLabelText("Read-only token")).toBeChecked();
    await user.type(within(dialog).getByLabelText("Name"), "ci token");
    await user.clear(within(dialog).getByLabelText("Scopes"));
    await user.type(within(dialog).getByLabelText("Scopes"), "ops:read, ops:action");
    await user.type(
      within(dialog).getByLabelText("Project IDs"),
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20, 0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21",
    );
    await user.click(within(dialog).getByLabelText("Read-only token"));
    await user.type(
      within(dialog).getByLabelText("Expires at (UTC, optional)"),
      "2027-01-01T00:00:00Z",
    );
    await user.click(within(dialog).getByRole("button", { name: "Create PAT" }));

    await waitFor(() => expect(createPat).toHaveBeenCalledTimes(1));
    expect(createPat.mock.calls[0]?.[0]).toEqual({
      name: "ci token",
      scopes: ["ops:read", "ops:action"],
      project_ids: [
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21",
      ],
      read_only: false,
      expires_at: "2027-01-01T00:00:00.000Z",
    });
    const oneTime = await screen.findByTestId("one-time-secret-dialog");
    expect(within(oneTime).getByTestId("one-time-token")).toHaveTextContent(
      "atr_pat_TEST_ONE_TIME_PAT_SECRET",
    );
    await user.click(within(oneTime).getByTestId("copy-one-time-token"));
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith("atr_pat_TEST_ONE_TIME_PAT_SECRET"),
    );
    expect(localStorage.length).toBe(0);
    await user.click(within(oneTime).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("one-time-secret-dialog")).toBeNull());
    expect(document.body.innerHTML).not.toContain("atr_pat_TEST_ONE_TIME_PAT_SECRET");

    const patRow = () =>
      panel.querySelector<HTMLElement>(
        'tr[data-token-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70"]',
      )!;
    await within(patRow()).findByText("ops read token");
    await user.click(within(patRow()).getByRole("button", { name: "Rotate" }));
    await waitFor(() => expect(rotatePat).toHaveBeenCalledWith("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70"));
    const rotated = await screen.findByTestId("one-time-secret-dialog");
    expect(within(rotated).getByTestId("one-time-token")).toHaveTextContent(
      "atr_pat_TEST_ROTATED_PAT_SECRET",
    );
    await user.click(within(rotated).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("one-time-secret-dialog")).toBeNull());
    expect(document.body.innerHTML).not.toContain("atr_pat_TEST_ROTATED_PAT_SECRET");

    await within(patRow()).findByText("ops read token");
    await user.click(within(patRow()).getByRole("button", { name: "Revoke own PAT" }));
    await waitFor(() =>
      expect(revokeOwnPat).toHaveBeenCalledWith("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70"),
    );
    expect(localStorage.length).toBe(0);
  });

  it("creates, rotates and directly revokes agent tokens and shows worker-bound visibility", async () => {
    const user = userEvent.setup();
    const createAgentToken = vi.fn(async (_input: CreateAgentTokenRequest) =>
      fixtureAgentTokenCreateResponse(),
    );
    const rotateAgentToken = vi.fn(async () =>
      fixtureAgentTokenCreateResponse(
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e12",
        "atr_agt_TEST_ROTATED_AGENT_SECRET",
      ),
    );
    const revokeAgentTokenAdmin = vi.fn(async () => ({
      agent_token: { ...fixtureAgentTokenCreateResponse().agent_token, revoked_at: "2026-12-16T00:00:00.000Z" },
    }));
    const rows = fixtureAgentTokens();
    rows.push({
      ...rows[0]!,
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e72",
      name: "unbound token",
      worker_id: undefined,
    });
    const listAgentTokens = vi.fn(async () => ({ items: rows, has_more: false }));
    const api = createFakeApi({
      listAgentTokens,
      createAgentToken,
      rotateAgentToken,
      revokeAgentTokenAdmin,
    });
    renderAccess(api);
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Agent tokens" }));
    const panel = await screen.findByTestId("access-agent-tokens");
    await within(panel).findByText("worker token");
    expect(within(panel).getByText("Worker-bound")).toBeInTheDocument();
    expect(within(panel).getByText("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10")).toBeInTheDocument();
    expect(within(panel).getByText("Unbound")).toBeInTheDocument();
    expect(document.body.innerHTML).not.toContain("TEST_TOKEN_HASH_SECRET_AGENT");

    await user.click(within(panel).getByRole("button", { name: "Create agent token" }));
    const dialog = await screen.findByTestId("create-agent-token-dialog");
    expect(within(dialog).getByLabelText("Scopes")).toHaveValue("worker:*");
    await user.type(within(dialog).getByLabelText("Name"), "worker-2 token");
    await user.clear(within(dialog).getByLabelText("Scopes"));
    await user.type(within(dialog).getByLabelText("Scopes"), "worker:claim, worker:update");
    await user.type(
      within(dialog).getByLabelText("Project IDs"),
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
    );
    await user.type(
      within(dialog).getByLabelText("Worker ID (optional)"),
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e12",
    );
    await user.click(within(dialog).getByRole("button", { name: "Create agent token" }));
    await waitFor(() => expect(createAgentToken).toHaveBeenCalledTimes(1));
    expect(createAgentToken.mock.calls[0]?.[0]).toEqual({
      name: "worker-2 token",
      scopes: ["worker:claim", "worker:update"],
      project_ids: ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20"],
      worker_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e12",
    });
    const oneTime = await screen.findByTestId("one-time-secret-dialog");
    expect(within(oneTime).getByTestId("one-time-token")).toHaveTextContent(
      "atr_agt_TEST_ONE_TIME_AGENT_SECRET",
    );
    expect(localStorage.length).toBe(0);
    await user.click(within(oneTime).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("one-time-secret-dialog")).toBeNull());
    expect(document.body.innerHTML).not.toContain("atr_agt_TEST_ONE_TIME_AGENT_SECRET");

    const agentRow = () =>
      panel.querySelector<HTMLElement>(
        'tr[data-token-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71"]',
      )!;
    await within(agentRow()).findByText("worker token");
    await user.click(within(agentRow()).getByRole("button", { name: "Rotate" }));
    await waitFor(() =>
      expect(rotateAgentToken).toHaveBeenCalledWith("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71"),
    );
    const rotated = await screen.findByTestId("one-time-secret-dialog");
    expect(within(rotated).getByTestId("one-time-token")).toHaveTextContent(
      "atr_agt_TEST_ROTATED_AGENT_SECRET",
    );
    await user.click(within(rotated).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("one-time-secret-dialog")).toBeNull());

    await within(agentRow()).findByText("worker token");
    await user.click(within(agentRow()).getByRole("button", { name: "Revoke" }));
    await waitFor(() =>
      expect(revokeAgentTokenAdmin).toHaveBeenCalledWith("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71"),
    );
  });

  it("disables token mutations for read-only PATs and only offers own PAT rotation", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      getSession: vi.fn().mockResolvedValue(makePatSession({ readOnly: true, scopes: ["ops:admin"] })),
    });
    const firstView = renderAccess(api);
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Personal tokens" }));
    const pats = await screen.findByTestId("access-pats");
    await within(pats).findByText("ops read token");
    expect(within(pats).getByRole("button", { name: "Create PAT" })).toBeDisabled();
    const patRow = pats.querySelector<HTMLElement>(
      'tr[data-token-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70"]',
    )!;
    expect(within(patRow).getByRole("button", { name: "Rotate" })).toBeDisabled();
    expect(within(patRow).getByRole("button", { name: "Revoke own PAT" })).toBeDisabled();

    await user.click(screen.getByRole("tab", { name: "Agent tokens" }));
    const agents = await screen.findByTestId("access-agent-tokens");
    await within(agents).findByText("worker token");
    expect(within(agents).getByRole("button", { name: "Create agent token" })).toBeDisabled();
    const agentRow = agents.querySelector<HTMLElement>(
      'tr[data-token-id="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71"]',
    )!;
    expect(within(agentRow).getByRole("button", { name: "Rotate" })).toBeDisabled();
    expect(within(agentRow).getByRole("button", { name: "Revoke" })).toBeDisabled();
    firstView.unmount();

    const otherPats = fixturePats();
    otherPats[0] = { ...otherPats[0]!, account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e98" };
    const ownerApi = createFakeApi({
      listPats: vi.fn().mockResolvedValue({ items: otherPats, has_more: false }),
    });
    render(
      <OpsApp
        api={ownerApi}
        initialView="access"
        preferencesCache={createPreferencesCache()}
      />,
    );
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Personal tokens" }));
    const otherPanel = await screen.findByTestId("access-pats");
    await within(otherPanel).findByText("ops read token");
    expect(within(otherPanel).queryByRole("button", { name: "Rotate" })).toBeNull();
    expect(within(otherPanel).queryByRole("button", { name: "Revoke own PAT" })).toBeNull();
  });

  it("shows localized errors for token creation failures", async () => {
    const user = userEvent.setup();
    const createAgentToken = vi.fn(async (_input: CreateAgentTokenRequest) => {
      throw networkError();
    });
    const api = createFakeApi({ createAgentToken });
    renderAccess(api);
    await screen.findByTestId("access-accounts");
    await user.click(screen.getByRole("tab", { name: "Agent tokens" }));
    const panel = await screen.findByTestId("access-agent-tokens");
    await within(panel).findByText("worker token");
    await user.click(within(panel).getByRole("button", { name: "Create agent token" }));
    const dialog = await screen.findByTestId("create-agent-token-dialog");
    await user.type(within(dialog).getByLabelText("Name"), "bad token");
    await user.type(
      within(dialog).getByLabelText("Project IDs"),
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
    );
    await user.click(within(dialog).getByRole("button", { name: "Create agent token" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    expect(screen.getByTestId("create-agent-token-dialog")).toBeInTheDocument();
  });
});
