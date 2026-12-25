import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import {
  CAPTURE_PAIRING_SCOPES,
  PAIRING_CATALOGS,
  PairingClientError,
  PairingConnection,
  captureStatusLabel,
  type PairingClient,
  type PairingTokenMeta,
} from "../src/modules/capture/connection";
import { CAPTURE_STATUS_IDS } from "../src/modules/capture/connection/status";
import type { CaptureProjectOption } from "../src/modules/capture/types";

const PROJECT_A = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
const PROJECT_B = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11";
const EXISTING_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e90";
const CREATED_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e91";
const PAT = `atr_pat_${"C".repeat(43)}`;
const NOW = "2026-12-16T10:00:00.000Z";

const PROJECTS: CaptureProjectOption[] = [
  { id: PROJECT_A, name: "Checkout Revamp", slug: "checkout" },
  { id: PROJECT_B, name: "Billing Portal", slug: "billing", archived: true },
];

function meta(overrides: Partial<PairingTokenMeta> = {}): PairingTokenMeta {
  return {
    id: EXISTING_ID,
    name: "Atrium Capture on Old Laptop",
    token_prefix: "atr_pat_OLDOLDOLD",
    scopes: [...CAPTURE_PAIRING_SCOPES],
    project_ids: [PROJECT_A],
    read_only: false,
    created_at: NOW,
    last_used_at: null,
    revoked_at: null,
    ...overrides,
  };
}

interface FakeClient extends PairingClient {
  calls: {
    create: Parameters<PairingClient["createToken"]>[0][];
    list: number;
    revoke: string[];
  };
  setCreateError(error: unknown): void;
  setListError(error: unknown): void;
  setRevokeError(error: unknown): void;
  tokens: PairingTokenMeta[];
}

function makeFakeClient(initialTokens: PairingTokenMeta[] = [meta()]): FakeClient {
  const calls: FakeClient["calls"] = { create: [], list: 0, revoke: [] };
  let createError: unknown = null;
  let listError: unknown = null;
  let revokeError: unknown = null;
  const client: FakeClient = {
    calls,
    tokens: initialTokens.map((token) => ({ ...token })),
    setCreateError(error) {
      createError = error;
    },
    setListError(error) {
      listError = error;
    },
    setRevokeError(error) {
      revokeError = error;
    },
    async createToken(input) {
      calls.create.push(JSON.parse(JSON.stringify(input)) as typeof input);
      if (createError) throw createError;
      const created = meta({
        id: CREATED_ID,
        name: input.name?.trim() || "Atrium Capture on Desktop",
        token_prefix: "atr_pat_CCCCCCCC",
        scopes: [...CAPTURE_PAIRING_SCOPES],
        project_ids: [...input.projectIds],
      });
      client.tokens = [created, ...client.tokens];
      return { token: PAT, pat: created };
    },
    async listTokens() {
      calls.list += 1;
      if (listError) throw listError;
      return client.tokens.map((token) => ({ ...token }));
    },
    async revokeToken(tokenId) {
      calls.revoke.push(tokenId);
      if (revokeError) throw revokeError;
      const existing = client.tokens.find((token) => token.id === tokenId) ?? meta({ id: tokenId });
      client.tokens = client.tokens.filter((token) => token.id !== tokenId);
      return { ...existing, revoked_at: NOW };
    },
  };
  return client;
}

describe("P6-05 desktop pairing connection UI", () => {
  it("shows the wizard, creates a project-scoped token once, copies it and clears it on close", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    const consoleSpies = (["log", "debug", "info", "warn", "error"] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation(() => undefined),
    );
    const client = makeFakeClient();
    const { unmount } = render(
      <PairingConnection
        locale="en"
        serverUrl="https://atrium.example.test"
        profileName="Work"
        projects={PROJECTS}
        activeProjectId={PROJECT_A}
        client={client}
      />,
    );

    const trigger = screen.getByRole("button", { name: "Connect extension" });
    expect(trigger).toHaveAttribute("aria-haspopup", "dialog");
    await user.click(trigger);
    const dialog = await screen.findByRole("dialog", { name: "Connect Atrium Capture extension" });
    expect(dialog).toHaveClass("max-w-2xl");
    expect(within(dialog).getByTestId("pairing-server-url")).toHaveTextContent(
      "https://atrium.example.test",
    );
    for (const scope of CAPTURE_PAIRING_SCOPES) {
      expect(within(dialog).getAllByText(scope).length).toBeGreaterThan(0);
    }
    const dialogText = dialog.textContent ?? "";
    expect(dialogText).not.toContain("ops:admin");
    expect(dialogText).not.toContain("token:manage");
    expect(dialogText).not.toContain("audit:read");
    expect(dialogText).not.toContain("worker:");
    // Only visible projects are offered; current project is preselected.
    expect(within(dialog).getByLabelText(/Checkout Revamp/)).toBeChecked();
    expect(within(dialog).getByLabelText(/Billing Portal/)).not.toBeChecked();
    expect(within(dialog).queryByText(/Hidden Project/)).not.toBeInTheDocument();
    // Shared draft/upload status vocabulary is visible with semantic badges.
    for (const status of CAPTURE_STATUS_IDS) {
      expect(within(dialog).getAllByText(captureStatusLabel("en", status)).length).toBeGreaterThan(0);
    }
    // Existing capture token metadata is listed without token material.
    await waitFor(() => {
      expect(within(dialog).getByTestId(`pairing-token-${EXISTING_ID}`)).toBeInTheDocument();
    });
    expect(dialogText).not.toContain(PAT);
    expect(document.body.textContent ?? "").not.toContain(PAT);

    await user.click(within(dialog).getByTestId("pairing-create"));
    const createCall = client.calls.create[0]!;
    expect(createCall.projectIds).toEqual([PROJECT_A]);
    expect(createCall.scopes).toEqual([...CAPTURE_PAIRING_SCOPES]);
    expect(createCall.name).toBe("Atrium Capture on Work");
    expect(createCall.visibleProjects.map((project) => project.id)).toEqual([PROJECT_A, PROJECT_B]);

    const once = await within(dialog).findByTestId("pairing-token-once");
    expect(once).toHaveClass("border-warning-border", "bg-warning-bg");
    expect(within(dialog).getByText("Copy this token now — it is shown only once")).toBeInTheDocument();
    const tokenInput = within(dialog).getByLabelText(
      "One-time extension token",
    ) as HTMLInputElement;
    expect(tokenInput).toHaveValue(PAT);
    expect(tokenInput).toHaveAttribute("readonly");
    expect(tokenInput).toHaveClass("font-mono");

    await user.click(within(dialog).getByRole("button", { name: "Copy token" }));
    expect(writeText).toHaveBeenCalledWith(PAT);
    expect(await within(dialog).findByText("Token copied to the clipboard.")).toBeInTheDocument();
    // Token never enters browser storage or console output.
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
    expect(JSON.stringify(window.localStorage)).not.toContain(PAT);
    for (const spy of consoleSpies) {
      expect(JSON.stringify(spy.mock.calls)).not.toContain(PAT);
      spy.mockRestore();
    }

    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(document.body.textContent ?? "").not.toContain(PAT);

    // Reopening never shows the one-time token again; it lists metadata only.
    await user.click(trigger);
    const reopened = await screen.findByRole("dialog", { name: "Connect Atrium Capture extension" });
    await waitFor(() => {
      expect(within(reopened).getByTestId(`pairing-token-${CREATED_ID}`)).toBeInTheDocument();
    });
    expect(reopened.textContent ?? "").not.toContain(PAT);
    expect(within(reopened).queryByTestId("pairing-token-value")).not.toBeInTheDocument();
    unmount();
  });

  it("supports selecting projects, custom names, typed create errors and token revocation", async () => {
    const user = userEvent.setup();
    const client = makeFakeClient();
    render(
      <PairingConnection
        locale="en"
        serverUrl="https://atrium.example.test"
        profileName="Work"
        projects={PROJECTS}
        activeProjectId={null}
        client={client}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Connect extension" }));
    const dialog = await screen.findByRole("dialog");
    // No active project and multiple projects -> require explicit selection.
    expect(within(dialog).getByTestId("pairing-create")).toBeDisabled();
    await user.click(within(dialog).getByLabelText(/Checkout Revamp/));
    await user.click(within(dialog).getByLabelText(/Billing Portal/));
    const nameInput = within(dialog).getByLabelText("Token name");
    await user.clear(nameInput);
    await user.type(nameInput, "Atrium Capture on Test Device");
    await user.click(within(dialog).getByTestId("pairing-create"));
    expect(client.calls.create[0]?.projectIds).toEqual([PROJECT_A, PROJECT_B]);
    expect(client.calls.create[0]?.name).toBe("Atrium Capture on Test Device");

    // Typed error from the client is localized, shows no token and keeps the dialog usable.
    const tokenOnce = await within(dialog).findByTestId("pairing-token-once");
    expect(tokenOnce).toBeInTheDocument();
    client.setCreateError(
      new PairingClientError({
        code: "insufficient_scope",
        message: "Token lacks the required scope.",
        status: 403,
      }),
    );
    await user.click(within(dialog).getByRole("button", { name: "Hide token" }));
    await user.click(within(dialog).getByTestId("pairing-create"));
    const error = await within(dialog).findByTestId("pairing-create-error");
    expect(error).toHaveAttribute("role", "alert");
    expect(error).toHaveTextContent("You do not have permission to create a token with these scopes.");
    expect(within(dialog).queryByTestId("pairing-token-value")).not.toBeInTheDocument();

    // Revoke an existing token with explicit inline confirmation.
    const row = await within(dialog).findByTestId(`pairing-token-${EXISTING_ID}`);
    await user.click(within(row).getByRole("button", { name: /Revoke token/ }));
    expect(within(row).getByRole("alertdialog")).toBeInTheDocument();
    expect(within(row).getByText(/The extension using this token/)).toBeInTheDocument();
    await user.click(within(row).getByRole("button", { name: "Cancel" }));
    expect(within(row).queryByRole("alertdialog")).not.toBeInTheDocument();
    await user.click(within(row).getByRole("button", { name: /Revoke token/ }));
    await user.click(within(row).getByTestId("pairing-revoke-confirm"));
    expect(client.calls.revoke).toEqual([EXISTING_ID]);
    await waitFor(() => {
      expect(within(dialog).queryByTestId(`pairing-token-${EXISTING_ID}`)).not.toBeInTheDocument();
    });
    expect(within(dialog).getByTestId("pairing-revoked-notice")).toHaveTextContent(
      "Token revoked.",
    );
  });

  it("revokes a newly shown token, clears it and handles list/retry errors", async () => {
    const user = userEvent.setup();
    const client = makeFakeClient([]);
    client.setListError(new PairingClientError({ code: "network_error", message: "offline" }));
    render(
      <PairingConnection
        locale="en"
        serverUrl="https://atrium.example.test"
        profileName="Work"
        projects={PROJECTS}
        activeProjectId={PROJECT_A}
        client={client}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Connect extension" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText("Capture tokens could not be loaded.")).toBeInTheDocument();
    client.setListError(null);
    await user.click(within(dialog).getAllByRole("button", { name: "Retry" })[0]!);
    await waitFor(() => {
      expect(within(dialog).getByText("No active capture tokens for this account yet.")).toBeInTheDocument();
    });
    await user.click(within(dialog).getByTestId("pairing-create"));
    await within(dialog).findByTestId("pairing-token-once");
    await user.click(within(dialog).getAllByRole("button", { name: /Revoke token/ })[0]!);
    await user.click(within(dialog).getByTestId("pairing-revoke-confirm"));
    expect(client.calls.revoke).toEqual([CREATED_ID]);
    await waitFor(() => {
      expect(within(dialog).queryByTestId("pairing-token-value")).not.toBeInTheDocument();
    });
    expect(document.body.textContent ?? "").not.toContain(PAT);
  });

  it("localizes EN/CS, clears the token on Escape and keeps catalog keys aligned", async () => {
    const user = userEvent.setup();
    const client = makeFakeClient([]);
    render(
      <PairingConnection
        locale="cs"
        serverUrl="https://atrium.example.test"
        profileName="Práce"
        projects={PROJECTS}
        activeProjectId={PROJECT_A}
        client={client}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Připojit rozšíření" }));
    const dialog = await screen.findByRole("dialog", {
      name: "Připojit rozšíření Atrium Capture",
    });
    expect(within(dialog).getByText(/Vytvořte osobní přístupový token/)).toBeInTheDocument();
    expect(within(dialog).getByTestId("pairing-create")).toHaveTextContent(
      "Vytvořit token připojení",
    );
    expect(within(dialog).getAllByText("Místní koncept").length).toBeGreaterThan(0);
    await user.click(within(dialog).getByTestId("pairing-create"));
    await within(dialog).findByTestId("pairing-token-once");
    expect(within(dialog).getByTestId("pairing-token-value")).toHaveValue(PAT);
    expect(document.body.textContent ?? "").not.toContain(PAT);
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(document.querySelector('[data-testid="pairing-token-value"]')).toBeNull();
    expect(document.body.textContent ?? "").not.toContain(PAT);

    const enKeys = Object.keys(PAIRING_CATALOGS.en).sort();
    const csKeys = Object.keys(PAIRING_CATALOGS.cs).sort();
    expect(csKeys).toEqual(enKeys);
    const placeholders = (value: string) =>
      [...value.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
    for (const key of enKeys as Array<keyof typeof PAIRING_CATALOGS.en>) {
      expect(PAIRING_CATALOGS.en[key].trim()).not.toBe("");
      expect(PAIRING_CATALOGS.cs[key].trim()).not.toBe("");
      expect(placeholders(PAIRING_CATALOGS.cs[key])).toEqual(
        placeholders(PAIRING_CATALOGS.en[key]),
      );
    }
    expect(PAIRING_CATALOGS.cs["pairing.open"]).not.toBe(PAIRING_CATALOGS.en["pairing.open"]);
    expect(captureStatusLabel("en", "failed")).not.toBe(captureStatusLabel("cs", "failed"));
  });
});
