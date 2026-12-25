import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule, createHubI18n } from "../src/modules/hub";
import type {
  AccountPreferencesView,
  PreferencesCache,
} from "../src/modules/hub/types";
import {
  AUDIT_REPORT_ID,
  PROJECT_ID,
  createFakeHubApi,
  makeAuditReport,
  makeAuditRequest,
  makeSession,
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
      {
        id: PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "manager",
      },
    ],
  });

const viewerSession = () =>
  makeSession({
    available_projects: [
      {
        id: PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "viewer",
      },
    ],
  });

function auditReportWithStatuses() {
  const base = makeAuditReport();
  const openFinding = base.findings[0]!;
  const dismissedFinding = base.findings[1]!;
  return makeAuditReport({
    findings: [
      { ...openFinding, finding_key: "missing-timeout", title: "Missing timeout", status: "open" },
      {
        ...dismissedFinding,
        finding_key: "stale-doc",
        title: "Stale documentation",
        status: "dismissed",
        dismiss_reason: "Known legacy issue",
        dismissed_at: "2026-12-15T12:30:00.000Z",
        dismissed_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
      },
      {
        ...openFinding,
        finding_key: "created-issue",
        title: "Created issue",
        description: "Already has a remediation task.",
        status: "created",
      },
    ],
  });
}

async function openAuditDetail(
  api: ReturnType<typeof createFakeHubApi>,
  user: ReturnType<typeof userEvent.setup>,
) {
  render(<HubModule api={api} preferencesCache={memoryCache()} />);
  await screen.findByText("Add receipt PDF export");
  await user.click(screen.getByRole("tab", { name: /Audits/ }));
  const panel = await screen.findByRole("region", { name: "Audits" });
  await waitFor(() =>
    expect(within(panel).getByText("Audit found one configuration gap.")).toBeInTheDocument(),
  );
  await user.click(panel.querySelector(`[data-audit-open="${AUDIT_REPORT_ID}"]`) as HTMLElement);
  await waitFor(() =>
    expect(panel.querySelector(`[data-audit-detail="${AUDIT_REPORT_ID}"]`)).not.toBeNull(),
  );
  return panel;
}

describe("P9-07 audit remediation controls", () => {
  it("shows finding status badges and dismisses/restores with a reason while persisting state", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        auditReports: [auditReportWithStatuses()],
      },
    });
    const panel = await openAuditDetail(api, user);

    const openRow = panel.querySelector('[data-audit-finding="missing-timeout"]') as HTMLElement;
    const dismissedRow = panel.querySelector('[data-audit-finding="stale-doc"]') as HTMLElement;
    const createdRow = panel.querySelector('[data-audit-finding="created-issue"]') as HTMLElement;

    const openBadge = openRow.querySelector('[data-audit-finding-status="open"]') as HTMLElement;
    expect(openBadge).toHaveTextContent("Open");
    expect(openBadge).toHaveClass("bg-info-bg", "text-info");
    const dismissedBadge = dismissedRow.querySelector(
      '[data-audit-finding-status="dismissed"]',
    ) as HTMLElement;
    expect(dismissedBadge).toHaveTextContent("Dismissed");
    expect(dismissedBadge).toHaveClass("bg-panel-raised", "text-secondary");
    const createdBadge = createdRow.querySelector(
      '[data-audit-finding-status="created"]',
    ) as HTMLElement;
    expect(createdBadge).toHaveTextContent("Created");
    expect(createdBadge).toHaveClass("bg-success-bg", "text-success");

    // Dismissed finding shows its reason and restore action, but no dismiss input.
    expect(within(dismissedRow).getByText("Dismiss reason: Known legacy issue")).toBeInTheDocument();
    expect(
      within(dismissedRow).getByRole("button", { name: "Restore finding" }),
    ).toBeInTheDocument();
    expect(dismissedRow.querySelector("[data-audit-dismiss-input]")).toBeNull();
    // Created finding has no dismiss/restore controls.
    expect(createdRow.querySelector("[data-audit-dismiss]")).toBeNull();
    expect(createdRow.querySelector("[data-audit-restore]")).toBeNull();

    // Dismiss the open finding with a bounded reason.
    const reasonInput = within(openRow).getByLabelText("Reason for dismissal (optional)");
    await user.type(reasonInput, "Won't fix in this release");
    expect(panel).toHaveAttribute("data-update-pending", "true");
    await user.click(within(openRow).getByRole("button", { name: "Dismiss finding" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "dismissAuditFinding")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "dismissAuditFinding")?.args).toEqual([
      AUDIT_REPORT_ID,
      "missing-timeout",
      { reason: "Won't fix in this release" },
    ]);
    expect(await within(panel).findByText("Finding dismissed")).toBeInTheDocument();
    await waitFor(() => {
      const row = panel.querySelector('[data-audit-finding="missing-timeout"]') as HTMLElement;
      expect(row.querySelector('[data-audit-finding-status="dismissed"]')).not.toBeNull();
    });
    const dismissedMissingRow = panel.querySelector(
      '[data-audit-finding="missing-timeout"]',
    ) as HTMLElement;
    expect(within(dismissedMissingRow).getByText("Dismiss reason: Won't fix in this release")).toBeInTheDocument();
    expect(api.state.auditReports[0]?.findings[0]?.status).toBe("dismissed");
    expect(api.state.auditReports[0]?.findings[0]?.dismiss_reason).toBe("Won't fix in this release");
    expect(panel).not.toHaveAttribute("data-update-pending", "true");

    // Restore it back to open.
    await user.click(
      within(dismissedMissingRow).getByRole("button", { name: "Restore finding" }),
    );
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "restoreAuditFinding")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "restoreAuditFinding")?.args).toEqual([
      AUDIT_REPORT_ID,
      "missing-timeout",
    ]);
    expect(await within(panel).findByText("Finding restored")).toBeInTheDocument();
    await waitFor(() => {
      const row = panel.querySelector('[data-audit-finding="missing-timeout"]') as HTMLElement;
      expect(row.querySelector('[data-audit-finding-status="open"]')).not.toBeNull();
      expect(within(row).getByLabelText("Reason for dismissal (optional)")).toBeInTheDocument();
    });
    expect(api.state.auditReports[0]?.findings[0]?.status).toBe("open");

    // Sending a blank reason omits the optional field.
    const restoredRow = panel.querySelector(
      '[data-audit-finding="missing-timeout"]',
    ) as HTMLElement;
    await user.click(within(restoredRow).getByRole("button", { name: "Dismiss finding" }));
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "dismissAuditFinding").length,
      ).toBe(2),
    );
    expect(api.calls.filter((call) => call.method === "dismissAuditFinding").at(-1)?.args).toEqual([
      AUDIT_REPORT_ID,
      "missing-timeout",
      {},
    ]);
  }, 30000);

  it("gates dismiss/restore controls for viewers while keeping status visible", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: viewerSession(),
        auditReports: [auditReportWithStatuses()],
      },
    });
    const panel = await openAuditDetail(api, user);
    const openRow = panel.querySelector('[data-audit-finding="missing-timeout"]') as HTMLElement;
    const dismissedRow = panel.querySelector('[data-audit-finding="stale-doc"]') as HTMLElement;
    expect(openRow.querySelector('[data-audit-finding-status="open"]')).not.toBeNull();
    expect(dismissedRow.querySelector('[data-audit-finding-status="dismissed"]')).not.toBeNull();
    expect(panel.querySelector("[data-audit-dismiss]")).toBeNull();
    expect(panel.querySelector("[data-audit-restore]")).toBeNull();
    expect(panel.querySelector("[data-audit-dismiss-input]")).toBeNull();
    expect(within(dismissedRow).getByText("Dismiss reason: Known legacy issue")).toBeInTheDocument();
  }, 20000);

  it("creates an audit request with scope, mode, threshold, max, budget and focus controls", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        auditReports: [],
        auditRequests: [],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Audits/ }));
    const panel = await screen.findByRole("region", { name: "Audits" });
    expect(await within(panel).findByText("No audit requests yet.")).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "New audit" }));
    const dialog = await screen.findByRole("dialog", { name: "Create audit request" });
    expect(within(dialog).getByTestId("hub-audit-request-scope")).toHaveValue("code");
    expect(within(dialog).getByTestId("hub-audit-request-mode")).toHaveValue("report_only");
    expect(within(dialog).getByTestId("hub-audit-request-threshold")).toHaveValue("high");
    expect(within(dialog).getByTestId("hub-audit-request-max-auto")).toHaveValue(8);

    await user.selectOptions(within(dialog).getByTestId("hub-audit-request-scope"), "docs");
    await user.selectOptions(within(dialog).getByTestId("hub-audit-request-mode"), "auto_create");
    await user.selectOptions(within(dialog).getByTestId("hub-audit-request-threshold"), "medium");
    const maxInput = within(dialog).getByTestId("hub-audit-request-max-auto");
    await user.clear(maxInput);
    await user.type(maxInput, "3");
    await user.type(within(dialog).getByTestId("hub-audit-request-budget"), "5");
    await user.type(
      within(dialog).getByTestId("hub-audit-request-focus"),
      "Focus on auth paths",
    );
    await user.click(within(dialog).getByRole("button", { name: "Start audit" }));

    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "createAuditRequest")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "createAuditRequest")?.args).toEqual([
      PROJECT_ID,
      {
        scope: "docs",
        mode: "auto_create",
        auto_threshold: "medium",
        auto_max_tasks: 3,
        budget_micros: 5_000_000,
        focus_note: "Focus on auth paths",
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await within(panel).findByText("Audit request created")).toBeInTheDocument();
    const requestRow = panel.querySelector("[data-audit-request]") as HTMLElement;
    expect(requestRow).not.toBeNull();
    expect(within(requestRow).getByText("Audit: Docs — Checkout Revamp")).toBeInTheDocument();
    expect(requestRow.querySelector('[data-audit-request-mode="auto_create"]')).not.toBeNull();
    expect(requestRow.querySelector('[data-audit-request-scope="docs"]')).not.toBeNull();
    expect(requestRow.querySelector('[data-audit-request-threshold="medium"]')).not.toBeNull();
    expect(requestRow.querySelector('[data-audit-request-max="3"]')).not.toBeNull();
    expect(requestRow.querySelector('[data-audit-request-status="ready"]')).not.toBeNull();
    expect(within(requestRow).getByText("Focus: Focus on auth paths")).toBeInTheDocument();
    expect(api.state.auditRequests[0]).toMatchObject({
      scope: "docs",
      mode: "auto_create",
      auto_threshold: "medium",
      auto_max_tasks: 3,
      budget_micros: 5_000_000,
      focus_note: "Focus on auth paths",
    });
  }, 30000);

  it("validates request caps locally and gates creation while listing requests read-only", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: {
        session: managerSession(),
        auditReports: [],
        auditRequests: [],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Audits/ }));
    const panel = await screen.findByRole("region", { name: "Audits" });
    await user.click(within(panel).getByRole("button", { name: "New audit" }));
    const dialog = await screen.findByRole("dialog", { name: "Create audit request" });
    const maxInput = within(dialog).getByTestId("hub-audit-request-max-auto");
    await user.clear(maxInput);
    await user.type(maxInput, "21");
    await user.click(within(dialog).getByRole("button", { name: "Start audit" }));
    expect(
      await within(dialog).findByText("Max auto tasks must be an integer between 1 and 20."),
    ).toBeInTheDocument();
    await user.clear(maxInput);
    await user.type(maxInput, "2");
    await user.type(within(dialog).getByTestId("hub-audit-request-budget"), "1000001");
    await user.click(within(dialog).getByRole("button", { name: "Start audit" }));
    expect(
      await within(dialog).findByText(
        "Budget must be a non-negative USD amount up to 1,000,000.",
      ),
    ).toBeInTheDocument();
    expect(api.calls.some((call) => call.method === "createAuditRequest")).toBe(false);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  }, 30000);

  it("renders persisted requests with auto-created status read-only for viewers", async () => {
    const user = userEvent.setup({ delay: null });
    const request = makeAuditRequest({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f21",
      title: "Audit: All — Checkout Revamp",
      scope: "all",
      mode: "auto_create",
      auto_threshold: "high",
      auto_max_tasks: 2,
      budget_micros: 2_500_000,
      focus_note: "Look at authentication boundaries",
      auto_created_count: 2,
      task_status: "done",
      report_id: AUDIT_REPORT_ID,
    });
    const api = createFakeHubApi({
      state: {
        session: viewerSession(),
        auditReports: [auditReportWithStatuses()],
        auditRequests: [request],
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Audits/ }));
    const panel = await screen.findByRole("region", { name: "Audits" });
    const row = (await waitFor(() => {
      const element = panel.querySelector("[data-audit-request]") as HTMLElement | null;
      expect(element).not.toBeNull();
      return element!;
    })) as HTMLElement;
    expect(within(row).getByText("Audit: All — Checkout Revamp")).toBeInTheDocument();
    expect(row.querySelector('[data-audit-request-mode="auto_create"]')).not.toBeNull();
    expect(row.querySelector('[data-audit-request-scope="all"]')).not.toBeNull();
    expect(row.querySelector('[data-audit-request-threshold="high"]')).not.toBeNull();
    expect(row.querySelector('[data-audit-request-max="2"]')).not.toBeNull();
    expect(row.querySelector('[data-audit-request-status="done"]')).not.toBeNull();
    expect(row.querySelector('[data-audit-request-auto-created="2"]')).not.toBeNull();
    expect(within(row).getByText("Focus: Look at authentication boundaries")).toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "New audit" })).not.toBeInTheDocument();
    await user.click(within(row).getByRole("button", { name: "Open report" }));
    await waitFor(() =>
      expect(panel.querySelector(`[data-audit-detail="${AUDIT_REPORT_ID}"]`)).not.toBeNull(),
    );
  }, 30000);

  it("provides EN and CS catalog strings for finding status and dismiss/restore controls", () => {
    const en = createHubI18n("en");
    const cs = createHubI18n("cs");
    expect(en.t("audits.status.open")).toBe("Open");
    expect(en.t("audits.status.created")).toBe("Created");
    expect(en.t("audits.status.dismissed")).toBe("Dismissed");
    expect(en.t("audits.dismissFinding")).toBe("Dismiss finding");
    expect(en.t("audits.restoreFinding")).toBe("Restore finding");
    expect(en.t("audits.findingDismissed")).toBe("Finding dismissed");
    expect(en.t("audits.findingRestored")).toBe("Finding restored");
    expect(cs.t("audits.status.open")).toBe("Otevřený");
    expect(cs.t("audits.status.created")).toBe("Vytvořen");
    expect(cs.t("audits.status.dismissed")).toBe("Zamítnutý");
    expect(cs.t("audits.dismissReason")).toBe("Důvod zamítnutí (volitelné)");
    expect(cs.t("audits.dismissFinding")).toBe("Zamítnout nález");
    expect(cs.t("audits.restoreFinding")).toBe("Obnovit nález");
    expect(cs.t("audits.findingDismissed")).toBe("Nález zamítnut");
    expect(cs.t("audits.findingRestored")).toBe("Nález obnoven");
    expect(en.t("audits.requestDialogTitle")).toBe("Create audit request");
    expect(en.t("audits.mode.auto_create")).toBe("Auto-create remediation tasks");
    expect(en.t("audits.requestCreated")).toBe("Audit request created");
    expect(cs.t("audits.requestDialogTitle")).toBe("Vytvořit auditní požadavek");
    expect(cs.t("audits.mode.auto_create")).toBe("Automaticky vytvořit nápravné úkoly");
    expect(cs.t("audits.requestCreated")).toBe("Auditní požadavek vytvořen");
  });
});
