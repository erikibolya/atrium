import * as React from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import { ModuleErrorBoundary } from "../src/app/runtime/module-error-boundary";
import { CAPTURE_PAIRING_SCOPES } from "../src/modules/capture/connection";
import {
  RUNTIME_CREATED_TOKEN,
  RUNTIME_PROJECT_ID,
  RUNTIME_PROJECT_ID_2,
  RUNTIME_TOKEN_ID,
  createRuntimeForTest,
  failedCaptureDraft,
  makeRuntimeServer,
  type RuntimeTokenMeta,
} from "./p6_05_runtime_fakes";

async function renderWindow(options: {
  initialLabel: "hub" | "studio" | "capture" | "brief";
  locale?: "en" | "cs";
  withCaptureInvoke?: boolean;
  captureDraft?: ReturnType<typeof failedCaptureDraft> | null;
  tokens?: RuntimeTokenMeta[];
}) {
  const server = makeRuntimeServer({
    preferencesLocale: options.locale,
    tokens: options.tokens,
  });
  const { fake, runtime, commands } = createRuntimeForTest({
    server,
    locale: options.locale,
    withCaptureInvoke: options.withCaptureInvoke,
    captureDraft: options.captureDraft,
  });
  const result = render(
    <App
      runtime={runtime}
      initialSettings={fake.state.settings}
      initialLabel={options.initialLabel}
      locale={options.locale}
    />,
  );
  await screen.findByRole("navigation", {
    name: /Workspace modules|Moduly pracovního prostoru/,
  });
  return { fake, runtime, server, commands, ...result };
}

afterEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("P6-05 runtime shell module wiring", () => {
  it("keeps Brief graph edits on cancelled project and shortcut navigation", async () => {
    const user = userEvent.setup();
    await renderWindow({ initialLabel: "brief" });
    await within(screen.getByRole("contentinfo", { name: "Status bar" })).findByText("Live updates");
    await screen.findByRole("button", { name: "Open brief: Checkout brief" });
    // The list refreshes during connection setup; click the currently mounted row.
    fireEvent.click(screen.getByRole("button", { name: "Open brief: Checkout brief" }));
    await user.click(await screen.findByRole("button", { name: "Add node" }));
    await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    expect(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ })).toBeVisible();
    await user.keyboard("{Control>}2{/Control}");
    await user.keyboard("{Escape}");
    expect(screen.getByLabelText("Brief graph canvas").querySelectorAll("[data-node-id]")).toHaveLength(4);
    const storedDraft = () => Object.keys(localStorage).some(key => key.startsWith("atrium.brief.draft.v1:"));
    await waitFor(() => expect(storedDraft()).toBe(true));
    await user.keyboard("{Control>}2{/Control}");
    await user.click(await screen.findByRole("button", { name: "Discard changes" }));
    expect(await screen.findByRole("heading", { name: "Atrium Design" })).toBeVisible();
    expect(storedDraft()).toBe(false);
  });

  it("guards Capture edits until saved, then allows rail navigation", async () => {
    const user = userEvent.setup();
    const { commands } = await renderWindow({
      initialLabel: "capture", withCaptureInvoke: true, captureDraft: failedCaptureDraft(),
    });
    await user.click(await screen.findByRole("button", { name: /Restore.*Display 1/ }));
    await user.type(await screen.findByLabelText("Summary"), " edited");
    const design = screen.getByRole("button", { name: "Design" });
    await user.click(design);
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    expect(screen.getByDisplayValue(/edited/)).toBeVisible();
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(JSON.stringify(commands.find(c => c.command === "capture_draft_save")?.args)).toContain("edited");
    await user.click(design);
    expect(await screen.findByRole("heading", { name: "Atrium Design" })).toBeVisible();
  });

  it("keeps Studio and shell project selection in sync in both directions", async () => {
    const user = userEvent.setup();
    const { server } = await renderWindow({ initialLabel: "studio" });
    await screen.findByText("No design studies yet.");
    await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    const select = () => document.getElementById("studio-project-switcher")!;
    expect(select()).toHaveValue(RUNTIME_PROJECT_ID_2);
    await waitFor(() => expect(server.requestIds.some(id =>
      id.includes(`/projects/${RUNTIME_PROJECT_ID_2}/design/studies`))).toBe(true));
    await user.selectOptions(select(), RUNTIME_PROJECT_ID);
    expect(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ })).toBeVisible();
  });

  it("discards Capture edits only after confirming a project switch", async () => {
    const user = userEvent.setup();
    const original = failedCaptureDraft();
    const { commands } = await renderWindow({
      initialLabel: "capture", withCaptureInvoke: true, captureDraft: original,
    });
    await screen.findByRole("button", { name: /Switch project .*Checkout Revamp/ });
    await user.click(await screen.findByRole("button", { name: /Restore.*Display 1/ }));
    await user.type(await screen.findByLabelText("Summary"), " unsaved");
    const switchProject = async () => {
      await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
      await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    };
    await switchProject();
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    expect(screen.getByDisplayValue(/unsaved/)).toBeVisible();
    await waitFor(() => expect(commands.some(c => c.command === "capture_draft_save")).toBe(true));
    const copy = commands.find(c => c.command === "capture_draft_save")!.args!.draft as typeof original;
    expect(copy.draft_id).not.toBe(original.draft_id);
    expect(copy.upload_state).toBe("local");
    expect(copy.summary).toContain("unsaved");
    expect(commands.some(c => c.command === "capture_draft_delete")).toBe(false);
    await switchProject();
    await user.click(await screen.findByRole("button", { name: "Discard changes" }));
    expect(screen.getByRole("button", { name: /Switch project .*Billing Portal/ })).toBeVisible();
    expect(screen.queryByDisplayValue(/unsaved/)).toBeNull();
    await waitFor(() => expect(commands).toContainEqual({
      command: "capture_draft_delete", args: { draftId: copy.draft_id },
    }));
    for (const command of commands.filter(c => c.command === "capture_draft_save")) {
      expect(command.args?.draft).toMatchObject({ draft_id: copy.draft_id, upload_state: "local" });
    }
  });

  it("uses the routed Studio project on startup without pinning later selection", async () => {
    const user = userEvent.setup();
    const previousUrl = window.location.href;
    window.history.replaceState(null, "", `?project_id=${RUNTIME_PROJECT_ID_2}`);
    try {
      const { server } = await renderWindow({ initialLabel: "studio" });
      await screen.findByText("No design studies yet.");
      expect(server.requestIds.filter(id => id.includes("/design/studies"))).toEqual([
        expect.stringContaining(`/projects/${RUNTIME_PROJECT_ID_2}/design/studies`),
      ]);
      await user.click(screen.getByRole("button", { name: /Switch project .*Billing Portal/ }));
      await user.click(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" }));
      expect(document.getElementById("studio-project-switcher")).toHaveValue(RUNTIME_PROJECT_ID);
    } finally {
      window.history.replaceState(null, "", previousUrl);
    }
  });

  it("reports failed Ops launches without claiming the browser opened", async () => {
    const user = userEvent.setup();
    const { runtime } = await renderWindow({ initialLabel: "studio" });
    vi.spyOn(runtime.native, "externalOpen").mockRejectedValueOnce(new Error("unavailable"));
    await user.click(screen.getByRole("button", { name: "Ops" }));
    expect(await screen.findByText("Could not open Atrium Ops.")).toBeVisible();
    expect(screen.queryByText(/opened in your system browser/)).toBeNull();
  });

  it("mounts HubModule in the Hub window and navigates to Design/Capture/Brief via rail, palette and shortcuts", async () => {
    const user = userEvent.setup();
    const { fake, server } = await renderWindow({ initialLabel: "hub" });

    await waitFor(() => {
      expect(document.querySelector('[data-hub-module="hub"]')).not.toBeNull();
    });
    await waitFor(() => {
      expect(server.requestIds).toContain("GET /api/v1/me/preferences");
      expect(server.requestIds).toContain("GET /api/v1/auth/session");
    });
    expect(await screen.findByRole("tab", { name: "Board" })).toBeInTheDocument();
    expect(await screen.findByText("No tasks in this tab.")).toBeInTheDocument();
    await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" });
    expect(await screen.findByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(screen.getByRole("complementary", { name: "Team roster" })).toBeInTheDocument();
    expect(
      server.requestIds.some((entry) =>
        entry.startsWith(`GET /api/v1/projects/${RUNTIME_PROJECT_ID}/board`),
      ),
    ).toBe(true);
    // Old P6-01 runtime placeholder copy is gone.
    expect(
      screen.queryByText(/The full board, task detail and review surfaces are delivered/),
    ).not.toBeInTheDocument();

    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(screen.queryByRole("button", { name: "Open Atrium Design" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Open Atrium Capture" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Open Atrium Brief" })).not.toBeInTheDocument();

    await user.click(within(rail).getByRole("button", { name: "Design" }));
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Design");
    expect(document.querySelector('[data-studio-module="studio"]')).not.toBeNull();
    expect(fake.calls.windowOpen).toEqual([]);
    await user.click(within(rail).getByRole("button", { name: "Capture" }));
    expect(within(rail).getByRole("button", { name: "Capture" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Capture");
    expect(document.querySelector('[data-testid="capture-module"]')).not.toBeNull();
    expect(fake.calls.windowOpen).toEqual([]);
    await user.click(within(rail).getByRole("button", { name: "Brief" }));
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Brief");
    expect(document.querySelector('[data-brief-module="brief"]')).not.toBeNull();
    expect(fake.calls.windowOpen).toEqual([]);

    await user.keyboard("{Control>}2{/Control}");
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Design");
    await user.keyboard("{Control>}3{/Control}");
    expect(within(rail).getByRole("button", { name: "Capture" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await user.keyboard("{Control>}4{/Control}");
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(fake.calls.windowOpen).toEqual([]);

    // Command palette switches modules in the current window too.
    await user.keyboard("{Control>}k{/Control}");
    const palette = await screen.findByRole("dialog");
    await user.type(
      within(palette).getByPlaceholderText("Type a command or search..."),
      "Design",
    );
    await user.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => {
      expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
        "aria-current",
        "page",
      );
    });
    expect(document.title).toBe("Atrium Design");
    expect(fake.calls.windowOpen).toEqual([]);

    // Deep link to Brief opens the Brief window from Hub.
    fake.emit("atrium://deep-link", { window: "brief" });
    await waitFor(() => {
      expect(fake.calls.windowOpen).toEqual(["brief"]);
    });
    // Malicious deep-link payloads stay ignored.
    const openedBefore = fake.calls.windowOpen.length;
    fake.emit("atrium://deep-link", { window: "file:///etc/passwd" });
    expect(fake.calls.windowOpen.length).toBe(openedBefore);
  });

  it("propagates the shell Czech locale into HubModule tabs", async () => {
    await renderWindow({ initialLabel: "hub", locale: "cs" });
    expect(await screen.findByRole("tab", { name: "Tabule" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Znalosti" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Metriky" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Motiv" })).toBeInTheDocument();
  });

  it("mounts StudioModule (Atrium Design) with preloaded session/projects, route state and Czech locale", async () => {
    const english = await renderWindow({ initialLabel: "studio" });
    expect(document.title).toBe("Atrium Design");
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(document.querySelector('[data-studio-module="studio"]')).not.toBeNull();
    expect(screen.queryByText("window: studio")).not.toBeInTheDocument();
    await waitFor(() => {
      expect(screen.getByRole("option", { name: "Checkout Revamp" })).toBeInTheDocument();
    });
    expect(await screen.findByText("No design studies yet.")).toBeInTheDocument();
    expect(
      english.server.requestIds.some((entry) =>
        entry.includes(`/projects/${RUNTIME_PROJECT_ID}/design/studies`),
      ),
    ).toBe(true);

    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    english.unmount();

    const czech = await renderWindow({ initialLabel: "studio", locale: "cs" });
    expect(await screen.findByText("Zatím žádné designové studie.")).toBeInTheDocument();
    expect(document.querySelector('[data-studio-module="studio"]')).toHaveAttribute(
      "data-studio-locale",
      "cs",
    );
    expect(document.title).toBe("Atrium Design");
    void czech;
  });

  it("mounts CaptureModule with P5-05 Rust commands, visible draft/queue status and the pairing wizard", async () => {
    const user = userEvent.setup();
    const consoleSpies = (["log", "debug", "info", "warn", "error"] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation(() => undefined),
    );
    const draft = failedCaptureDraft();
    const { server, commands } = await renderWindow({
      initialLabel: "capture",
      withCaptureInvoke: true,
      captureDraft: draft,
    });
    expect(document.title).toBe("Atrium Capture");
    expect(screen.getByRole("heading", { name: "Atrium Capture" })).toBeInTheDocument();
    expect(document.querySelector('[data-testid="capture-module"]')).not.toBeNull();
    expect(screen.queryByText("window: capture")).not.toBeInTheDocument();

    await waitFor(() => {
      expect(commands.map((entry) => entry.command)).toEqual(
        expect.arrayContaining([
          "capture_capabilities",
          "capture_draft_list",
          "capture_draft_load",
        ]),
      );
    });
    expect(await screen.findByTestId("capture-header-drafts")).toHaveTextContent("1 drafts");
    expect(screen.getByTestId("capture-header-queue")).toHaveTextContent("0 queued · 1 failed");
    const draftItem = await waitFor(() => {
      const item = document.querySelector('[data-upload-state="failed"]');
      expect(item).not.toBeNull();
      return item as HTMLElement;
    });
    expect(draftItem).toHaveTextContent("Display 1");
    expect(draftItem).toHaveTextContent("Upload failed");
    expect(screen.getByRole("status", { name: "Capture connection status" })).toHaveAttribute(
      "data-connection-state",
      "online",
    );

    // Pairing wizard opens from the Capture header connectionSlot and calls the P5-01 token API.
    const trigger = screen.getByRole("button", { name: "Connect extension" });
    await user.click(trigger);
    const dialog = await screen.findByRole("dialog", {
      name: "Connect Atrium Capture extension",
    });
    expect(within(dialog).getByTestId("pairing-server-url")).toHaveTextContent(
      "http://127.0.0.1:8080",
    );
    expect(within(dialog).getByLabelText(/Checkout Revamp/)).toBeChecked();
    await user.click(within(dialog).getByTestId("pairing-create"));
    const tokenInput = (await within(dialog).findByLabelText(
      "One-time extension token",
    )) as HTMLInputElement;
    expect(tokenInput.value).toBe(RUNTIME_CREATED_TOKEN);
    expect(server.state.createRequests).toHaveLength(1);
    const body = server.state.createRequests[0]!;
    expect(body).toEqual({
      name: "Atrium Capture on Local server",
      scopes: [...CAPTURE_PAIRING_SCOPES],
      project_ids: [RUNTIME_PROJECT_ID],
      read_only: false,
    });
    const scopes = body.scopes as string[];
    expect(scopes).not.toContain("ops:admin");
    expect(scopes).not.toContain("token:manage");
    expect(scopes).not.toContain("audit:read");
    expect(scopes.every((scope) => !scope.includes("*"))).toBe(true);
    expect(JSON.stringify(server.state.createRequests[0])).not.toContain(RUNTIME_CREATED_TOKEN);
    expect(server.state.tokens.some((token) => token.id !== RUNTIME_TOKEN_ID)).toBe(true);
    expect(JSON.stringify(server.state.tokens)).not.toContain(RUNTIME_CREATED_TOKEN);
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
    for (const spy of consoleSpies) {
      expect(JSON.stringify(spy.mock.calls)).not.toContain(RUNTIME_CREATED_TOKEN);
      spy.mockRestore();
    }

    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(document.body.textContent ?? "").not.toContain(RUNTIME_CREATED_TOKEN);
  });

  it("falls back safely in a non-Tauri runtime without capture invoke", async () => {
    await renderWindow({ initialLabel: "capture" });
    expect(screen.getByRole("heading", { name: "Atrium Capture" })).toBeInTheDocument();
    expect(
      await screen.findByText("Screen capture is unavailable on this build."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Connect extension" })).toBeInTheDocument();
    expect(document.querySelector('[data-testid="capture-drafts-empty"]')).not.toBeNull();
  });

  it("mounts BriefModule in the Brief window with auth/project context, locale and deep links", async () => {
    const user = userEvent.setup();
    const english = await renderWindow({ initialLabel: "brief" });
    const { fake } = english;
    expect(document.title).toBe("Atrium Brief");
    expect(screen.getByRole("heading", { name: "Atrium Brief" })).toBeInTheDocument();
    expect(document.querySelector('[data-brief-module="brief"]')).not.toBeNull();
    expect(screen.queryByText("window: brief")).not.toBeInTheDocument();
    expect(screen.queryByText(/Shell scaffold for brief/)).not.toBeInTheDocument();
    // The shell shares one auto-selected project with Hub, Capture and Brief.
    await waitFor(() => {
      const briefModule = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
      expect(within(briefModule).getAllByText(/Checkout Revamp/).length).toBeGreaterThan(0);
    });
    expect(screen.queryByText("Select a project in the shell to author briefs.")).not.toBeInTheDocument();
    expect(screen.queryByText("Brief authoring arrives in P8-01")).not.toBeInTheDocument();
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(within(status).getByText(`v${(await import("../package.json")).version}`)).toBeInTheDocument();
    await waitFor(() => {
      expect(within(status).getByText("Live updates")).toBeInTheDocument();
    });
    await user.click(within(rail).getByRole("button", { name: "Hub" }));
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium");
    await waitFor(() => {
      expect(document.querySelector('[data-hub-module="hub"]')).not.toBeNull();
    });
    expect(fake.calls.windowOpen).not.toContain("hub");

    // Deep link into the already-open Brief window switches back and updates project context (ids only).
    fake.emit("atrium://deep-link", {
      window: "brief",
      project_id: RUNTIME_PROJECT_ID,
    });
    await waitFor(() => {
      expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
        "aria-current",
        "page",
      );
      expect(screen.getAllByText(/Checkout Revamp/).length).toBeGreaterThan(0);
    });
    const briefModule = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
    expect(within(briefModule).getByText(/Checkout Revamp/)).toBeInTheDocument();
    expect(document.body.textContent ?? "").not.toContain("atr_pat_");
    english.unmount();

    const cs = await renderWindow({ initialLabel: "brief", locale: "cs" });
    await waitFor(() => {
      const briefModule = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
      expect(within(briefModule).getAllByText(/Checkout Revamp/).length).toBeGreaterThan(0);
    });
    expect(
      screen.queryByText("Pro tvorbu zadání vyberte v obalu aplikace projekt."),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Tvorba zadání přijde v P8-01")).not.toBeInTheDocument();
    expect(
      screen.getByRole("navigation", { name: "Moduly pracovního prostoru" }),
    ).toBeInTheDocument();
    void cs;
  });

  it("captures module failures in a value-free error boundary and recovers on reload", async () => {
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => undefined);
    function Bomb({ throwError }: { throwError: boolean }) {
      if (throwError) throw new Error(`boom ${RUNTIME_CREATED_TOKEN}`);
      return <div>Module recovered</div>;
    }
    const { rerender } = render(
      <ModuleErrorBoundary
        title="Atrium Design"
        titleLabel="Module error"
        body="This module could not be displayed. No tokens or request data are shown."
        retryLabel="Reload module"
      >
        <Bomb throwError />
      </ModuleErrorBoundary>,
    );
    const boundary = await screen.findByTestId("module-error-boundary");
    expect(boundary).toHaveTextContent("Atrium Design · Module error");
    expect(boundary).toHaveTextContent("No tokens or request data are shown.");
    expect(boundary.textContent ?? "").not.toContain(RUNTIME_CREATED_TOKEN);
    expect(boundary.textContent ?? "").not.toContain("boom");
    rerender(
      <ModuleErrorBoundary
        title="Atrium Design"
        titleLabel="Module error"
        body="This module could not be displayed. No tokens or request data are shown."
        retryLabel="Reload module"
      >
        <Bomb throwError={false} />
      </ModuleErrorBoundary>,
    );
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Reload module" }));
    expect(await screen.findByText("Module recovered")).toBeInTheDocument();
    consoleError.mockRestore();
  });
});
