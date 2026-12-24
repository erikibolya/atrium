import { describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule, catalogs, createHubI18n, interpolate } from "../src/modules/hub";
import {
  HubApiError,
  type AccountPreferencesView,
  type PreferencesCache,
} from "../src/modules/hub/types";
import {
  createFakeHubApi,
  makeKnowledgeDoc,
  makeMetrics,
  makePreferences,
  makeSession,
  PROJECT_ID,
} from "./p6_03_fakes";

function memoryCache(initial?: AccountPreferencesView): PreferencesCache {
  let stored: AccountPreferencesView | null = initial ? JSON.parse(JSON.stringify(initial)) : null;
  return {
    load: () => (stored ? JSON.parse(JSON.stringify(stored)) : null),
    save: (value) => {
      stored = JSON.parse(JSON.stringify(value)) as AccountPreferencesView;
    },
    clear: () => {
      stored = null;
    },
  };
}

const managerSession = () =>
  makeSession({
    available_projects: [
      { id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout-revamp", status: "active", role: "manager" },
    ],
  });

describe("Hub knowledge curation panel", () => {
  it("keeps Active and Proposed separate, proposes only Proposed rows, and approves/rejects as a human manager", async () => {
    const user = userEvent.setup();
    const activeDoc = makeKnowledgeDoc({ id: "doc-active", title: "Active guidance", status: "active" });
    const proposedDoc = makeKnowledgeDoc({
      id: "doc-proposed",
      title: "Proposed guidance",
      status: "proposed",
      revision: 3,
    });
    const api = createFakeHubApi({
      state: { session: managerSession(), knowledge: [activeDoc, proposedDoc] },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Knowledge/ }));
    const panel = await screen.findByRole("region", { name: "Knowledge" });
    const activeSection = panel.querySelector('[data-knowledge-section="active"]') as HTMLElement;
    const proposedSection = panel.querySelector('[data-knowledge-section="proposed"]') as HTMLElement;
    await waitFor(() => expect(within(activeSection).getByText("Active guidance")).toBeInTheDocument());

    const activeBadge = activeSection.querySelector(
      '[data-knowledge-status-badge="active"]',
    ) as HTMLElement;
    expect(activeBadge).toHaveTextContent("Active");
    expect(activeBadge).toHaveClass("bg-success-bg", "text-success");
    expect(within(activeSection).queryByText("Proposed guidance")).not.toBeInTheDocument();
    expect(within(proposedSection).getByText("Proposed guidance")).toBeInTheDocument();
    const proposedBadge = proposedSection.querySelector(
      '[data-knowledge-status-badge="proposed"]',
    ) as HTMLElement;
    expect(proposedBadge).toHaveTextContent("Proposed");
    expect(proposedBadge).toHaveClass("bg-warning-bg", "text-warning");
    // Proposed document is never inside the active section.
    expect(
      panel.querySelector('[data-knowledge-section="active"] [data-knowledge-status="proposed"]'),
    ).toBeNull();
    expect(
      screen.getByText("Proposed knowledge is never used in prompts until a human approves it."),
    ).toBeInTheDocument();
    // Citations rendered as text.
    expect(within(activeSection).getByText(/Receipt task/)).toBeInTheDocument();

    // Propose -> appears only in Proposed.
    const form = screen.getByRole("form", { name: "Propose knowledge" });
    await user.type(within(form).getByLabelText("Title"), "Reject me guidance");
    await user.type(within(form).getByLabelText("Summary (optional)"), "Short summary");
    await user.type(within(form).getByLabelText("Body"), "Body text for proposal.");
    await user.selectOptions(within(form).getByLabelText("Scope"), "role");
    await user.selectOptions(within(form).getByLabelText("Role key"), "reviewer");
    await user.click(within(form).getByRole("button", { name: "Propose" }));
    expect(await screen.findByText("Proposal created as Proposed (not active).")).toBeInTheDocument();
    expect(api.calls.find((c) => c.method === "proposeKnowledge")?.args[0]).toMatchObject({
      title: "Reject me guidance",
      body: "Body text for proposal.",
      scope: "role",
      role_key: "reviewer",
      summary: "Short summary",
    });
    await waitFor(() =>
      expect(within(proposedSection).getByText("Reject me guidance")).toBeInTheDocument(),
    );
    expect(within(activeSection).queryByText("Reject me guidance")).not.toBeInTheDocument();

    // Approve existing proposed doc: confirmation dialog -> moves from Proposed to Active.
    const approveButton = proposedSection.querySelector(
      '[data-knowledge-approve="doc-proposed"]',
    ) as HTMLElement;
    await user.click(approveButton);
    let dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Activate this knowledge?")).toBeInTheDocument();
    expect(within(dialog).getByText(/Activates the document for future agent prompts\./)).toBeInTheDocument();
    await user.click(dialog.querySelector('[data-knowledge-confirm="approve"]') as HTMLElement);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Knowledge activated")).toBeInTheDocument();
    await waitFor(() =>
      expect(within(activeSection).getByText("Proposed guidance")).toBeInTheDocument(),
    );
    expect(within(proposedSection).queryByText("Proposed guidance")).not.toBeInTheDocument();
    const approveCall = api.calls.find((call) => call.method === "approveKnowledge");
    expect(approveCall?.args.slice(0, 2)).toEqual(["doc-proposed", 3]);

    // Reject the newly proposed doc with a decision note.
    const newProposed = api.state.knowledge.find((doc) => doc.title === "Reject me guidance")!;
    const rejectButton = proposedSection.querySelector(
      `[data-knowledge-reject="${newProposed.id}"]`,
    ) as HTMLElement;
    await user.click(rejectButton);
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Reject this proposal?")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Decision note (optional)"), "Not needed yet.");
    await user.click(dialog.querySelector('[data-knowledge-confirm="reject"]') as HTMLElement);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Proposal rejected")).toBeInTheDocument();
    await waitFor(() =>
      expect(within(proposedSection).queryByText("Reject me guidance")).not.toBeInTheDocument(),
    );
    expect(within(activeSection).queryByText("Reject me guidance")).not.toBeInTheDocument();
    expect(api.state.knowledge.find((doc) => doc.id === newProposed.id)?.status).toBe("rejected");
    expect(api.calls.find((call) => call.method === "rejectKnowledge")?.args[2]).toBe("Not needed yet.");
  });

  it("hides propose and approval controls for viewers and human-only approval for PATs", async () => {
    const user = userEvent.setup();
    const proposedDoc = makeKnowledgeDoc({ id: "doc-proposed", title: "Proposed guidance", status: "proposed" });
    const viewerApi = createFakeHubApi({
      state: {
        session: makeSession({
          available_projects: [
            { id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout-revamp", status: "active", role: "viewer" },
          ],
        }),
        knowledge: [proposedDoc],
      },
    });
    render(<HubModule api={viewerApi} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Knowledge/ }));
    await screen.findByText("Proposed guidance");
    expect(screen.queryByRole("form", { name: "Propose knowledge" })).not.toBeInTheDocument();
    expect(document.querySelector("[data-knowledge-approve]")).toBeNull();
    expect(document.querySelector("[data-knowledge-reject]")).toBeNull();
    expect(screen.getByText("Approval is human-only.")).toBeInTheDocument();
    expect(screen.getByText("Proposed knowledge is never used in prompts until a human approves it.")).toBeInTheDocument();
    cleanup();

    const patApi = createFakeHubApi({
      state: {
        session: makeSession({
          principal: {
            kind: "pat",
            account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
            global_role: "member",
            scopes: ["knowledge:read", "knowledge:propose", "project:read"],
            project_ids: [PROJECT_ID],
            read_only: false,
          },
          available_projects: [
            { id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout-revamp", status: "active", role: "manager" },
          ],
        }),
        knowledge: [proposedDoc],
      },
    });
    render(<HubModule api={patApi} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Knowledge/ }));
    await screen.findByText("Proposed guidance");
    // PAT with knowledge:propose may propose...
    expect(screen.getByRole("form", { name: "Propose knowledge" })).toBeInTheDocument();
    // ...but approval is human-only: hidden with explanatory text.
    expect(document.querySelector("[data-knowledge-approve]")).toBeNull();
    expect(screen.getByText("Approval is human-only.")).toBeInTheDocument();
  });

  it("surfaces proposal API errors as localized alerts", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({ state: { session: managerSession() } });
    api.proposeKnowledge = async () => {
      throw new HubApiError(403, { code: "insufficient_scope", message: "Token lacks scope." });
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Knowledge/ }));
    const form = await screen.findByRole("form", { name: "Propose knowledge" });
    await user.type(within(form).getByLabelText("Title"), "Blocked");
    await user.type(within(form).getByLabelText("Body"), "Body");
    await user.click(within(form).getByRole("button", { name: "Propose" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("This token is not allowed to perform that action.");
  });
});

describe("Hub metrics summary panel", () => {
  it("renders server metrics values, accessible charts/tables and opens Ops", async () => {
    const user = userEvent.setup();
    const onOpenModule = vi.fn();
    const api = createFakeHubApi();
    render(
      <HubModule api={api} preferencesCache={memoryCache()} onOpenModule={onOpenModule} />,
    );
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Metrics/ }));
    const panel = await screen.findByRole("region", { name: "Metrics summary" });
    await waitFor(() => expect(within(panel).getByText("Total runs")).toBeInTheDocument());

    expect(within(panel).getByText("Values come directly from the server metrics snapshot.")).toBeInTheDocument();
    expect(within(panel).getByText("Failures are never recomputed in the client.")).toBeInTheDocument();
    const cardText = (label: string) =>
      (panel.querySelector(`[data-metric-card="${label}"]`) as HTMLElement).textContent ?? "";
    expect(cardText("Total runs")).toContain("7");
    expect(cardText("Succeeded")).toContain("4");
    expect(cardText("Failed")).toContain("2");
    expect(cardText("Active")).toContain("1");
    expect(cardText("Verify")).toContain("4 passed · 1 failed");
    expect(cardText("Average duration")).toContain("10,000 ms");
    expect(panel.querySelector('[data-metric-card="Succeeded"] p:last-child')).toHaveClass("text-base");
    expect(within(panel).getByText("2.50")).toBeInTheDocument();
    expect(within(panel).getByText("7,000")).toBeInTheDocument();
    expect(within(panel).getByText("verify_failed")).toBeInTheDocument();
    const loopSection = within(panel).getByRole("region", { name: "Loop" });
    expect(within(loopSection).getByText("Active")).toBeInTheDocument();

    // Throughput accessible chart + table geometry.
    const throughputChart = within(panel).getByRole("img", {
      name: "Throughput chart: runs started per bucket",
    });
    const bars = throughputChart.querySelectorAll("[data-throughput-bar]");
    expect(bars).toHaveLength(2);
    expect((bars[0] as HTMLElement).getAttribute("data-value")).toBe("4");
    expect((bars[0] as HTMLElement).style.height).toBe("100%");
    expect((bars[1] as HTMLElement).getAttribute("data-value")).toBe("2");
    expect((bars[1] as HTMLElement).style.height).toBe("50%");
    const throughputTable = within(panel).getByRole("table", {
      name: "Throughput chart: runs started per bucket",
    });
    expect(within(throughputTable).getAllByRole("row")).toHaveLength(3);

    const costChart = within(panel).getByRole("img", {
      name: "Cost chart: cost per bucket",
    });
    const costBars = costChart.querySelectorAll("[data-cost-bar]");
    expect(costBars).toHaveLength(2);
    expect((costBars[0] as HTMLElement).style.height).toBe("100%");
    expect((costBars[1] as HTMLElement).style.height).toBe("25%");

    await user.click(within(panel).getByRole("button", { name: "Open Atrium Ops" }));
    expect(onOpenModule).toHaveBeenCalledWith("ops", { projectId: PROJECT_ID });
  });

  it("renders a stopped loop with localized state, stop reason, detail and deadline", async () => {
    const user = userEvent.setup();
    const base = makeMetrics();
    const metrics = makeMetrics({
      loop_summary: {
        ...base.loop_summary,
        state: "stopped",
        stop_reason: "deadline",
        stop_detail: "The loop deadline was reached at 10:30.",
        deadline_at: "2026-12-16T10:30:00.000Z",
      },
    });
    const api = createFakeHubApi({ state: { metrics } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Metrics/ }));
    const panel = await screen.findByRole("region", { name: "Metrics summary" });
    await waitFor(() => expect(within(panel).getByText("Stopped")).toBeInTheDocument());
    expect(within(panel).getByText("Deadline reached")).toBeInTheDocument();
    expect(within(panel).getByText("The loop deadline was reached at 10:30.")).toBeInTheDocument();
    expect(within(panel).getByText("Deadline")).toBeInTheDocument();
    const cs = createHubI18n("cs");
    expect(cs.t("metrics.loopState.stopped")).toBe("Zastavená");
    expect(cs.t("metrics.loopStopReason.deadline")).toBe("Dosažen termín");
  });

  it("shows loading, error with retry, and empty metrics states", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    let fail = true;
    api.getMetrics = async (projectId) => {
      api.calls.push({ method: "getMetrics", args: [projectId] });
      if (fail) {
        throw new HubApiError(0, { code: "network_error", message: "offline" });
      }
      return makeMetrics({
        runs: {
          ...makeMetrics().runs,
          total_runs: 0,
          by_status: { ...makeMetrics().runs.by_status, total: 0 },
        },
        tasks: { ...makeMetrics().tasks, total_tasks: 0 },
        throughput: [],
        cost: { ...makeMetrics().cost, by_bucket: [] },
      });
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Metrics/ }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Could not load metrics. The server is unreachable.");
    expect(alert).toHaveAttribute("data-hub-state", "offline");
    fail = false;
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect((await screen.findAllByText("No metrics in this window.")).length).toBeGreaterThan(0);
    expect(document.querySelector('[data-hub-state="empty"]')).not.toBeNull();
  });
});

describe("Hub localization (EN/CS catalogs from day one)", () => {
  it("has complete EN/CS catalogs and formats numbers/dates/costs per locale", () => {
    const enKeys = Object.keys(catalogs.en).sort();
    const csKeys = Object.keys(catalogs.cs).sort();
    expect(csKeys).toEqual(enKeys);
    for (const key of enKeys) {
      expect(catalogs.en[key as keyof typeof catalogs.en].length).toBeGreaterThan(0);
      expect(catalogs.cs[key as keyof typeof catalogs.cs].length).toBeGreaterThan(0);
    }
    expect(interpolate("Run {run} of {total}", { run: 2, total: 5 })).toBe("Run 2 of 5");
    const en = createHubI18n("en");
    const cs = createHubI18n("cs");
    expect(en.t("board.tab.in_progress")).toBe("In progress");
    expect(cs.t("board.tab.in_progress")).toBe("Probíhá");
    expect(cs.t("board.tab.queued")).toBe("Fronta");
    expect(cs.t("knowledge.active")).toBe("Aktivní");
    expect(cs.t("knowledge.proposed")).toBe("Navržené");
    expect(en.formatNumber(1234.5)).toBe("1,234.5");
    expect(cs.formatNumber(1234.5).replace(/\u00a0/g, " ")).toBe("1 234,5");
    expect(en.formatCost(2500000)).toBe("2.50");
    expect(cs.formatCost(2500000)).toBe("2,50");
    const dateEn = en.formatDate("2026-12-15T12:35:56.789Z");
    const dateCs = cs.formatDate("2026-12-15T12:35:56.789Z");
    expect(dateEn).toContain("2026");
    expect(dateCs).toContain("2026");
    expect(dateEn).not.toBe(dateCs);
  });

  it("renders Czech labels when synced preferences select cs", async () => {
    const api = createFakeHubApi({
      state: { preferences: makePreferences({ locale: "cs", revision: 1 }) },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    expect(await screen.findByRole("tab", { name: /Tabule/ })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /Znalosti/ })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /Metriky/ })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /Motiv/ })).toBeInTheDocument();
    expect(await screen.findByText("Add receipt PDF export")).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /^Fronta/ })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /^Probíhá/ })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /^Blokované/ })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /^Hotovo/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Otevřít v" })).toBeInTheDocument();
    expect(screen.getByText("Živé aktualizace")).toBeInTheDocument();
    expect(screen.getByRole("complementary", { name: "Soupiska týmu" })).toBeInTheDocument();
    expect(document.documentElement.lang).toBe("cs");
  });
});
