import { describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import type {
  AccountPreferencesView,
  PreferencesCache,
  RunEventView,
} from "../src/modules/hub/types";
import {
  PROJECT_ID,
  RUN_ID,
  createFakeHubApi,
  makeRun,
  makeRunDetail,
  makeRunEvents,
  makeSession,
} from "./p6_03_fakes";

function memoryCache(): PreferencesCache {
  let stored: AccountPreferencesView | null = null;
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

const TRIGGER_RUN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71";
const OTHER_RUN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e72";

const ESCALATION = {
  reason: "new_hypothesis_after_substantive_failure",
  failure_reason: "verify_failed",
  hypothesis:
    "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys",
  model: "anthropic/claude-opus-4",
  estimated_cost_micros: 500_000,
  trigger_run_id: RUN_ID,
};

function escalationSkipEvent(
  overrides: Partial<RunEventView> = {},
): RunEventView {
  return {
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eb9",
    seq: 3,
    project_id: PROJECT_ID,
    task_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44",
    run_id: RUN_ID,
    type: "run.event",
    version: 1,
    occurred_at: "2026-12-15T12:02:30.000Z",
    actor: { kind: "system", id: "server" },
    payload: {
      event_type: "run.escalation_skipped",
      reason: "budget_insufficient",
      phase: "dispatch_revalidation",
      failure_reason: "verify_failed",
      policy: "enabled",
    },
    ...overrides,
  };
}

function runState(
  runOverrides: Partial<ReturnType<typeof makeRun>>,
  runEvents: RunEventView[] = makeRunEvents(),
) {
  const run = makeRun({ status: "failed", ...runOverrides });
  const runDetail = makeRunDetail({ run });
  return { run, runDetail, runEvents };
}

function expectEscalationDetails(
  notice: HTMLElement,
  phase: "triggered" | "applied" | "invalidated",
) {
  expect(notice).toHaveAttribute("data-run-escalation", "true");
  expect(notice).toHaveAttribute("data-escalation-phase", phase);
  expect(notice).toHaveAttribute("data-escalation-reason", ESCALATION.reason);
  expect(notice).toHaveAttribute("data-escalation-model", ESCALATION.model);
  expect(notice).toHaveAttribute("data-escalation-cost-micros", "500000");
  expect(notice).toHaveClass("bg-warning-bg", "text-warning");
  expect(
    within(notice).getByRole("heading", {
      name:
        phase === "applied"
          ? "Escalated run"
          : phase === "invalidated"
            ? "Escalation skipped at dispatch"
            : "Escalation recorded",
    }),
  ).toBeInTheDocument();
  expect(
    within(notice).getByText(
      phase === "applied"
        ? "This run used the stronger model."
        : phase === "invalidated"
          ? "The retry continued on the normal model and this task cannot escalate again."
          : "The next attempt will use the stronger model.",
    ),
  ).toBeInTheDocument();
  expect(within(notice).getByText("Escalation reason")).toBeInTheDocument();
  expect(
    within(notice).getAllByText(/New hypothesis after substantive failure/).length,
  ).toBeGreaterThan(0);
  expect(within(notice).getByText("Stronger model")).toBeInTheDocument();
  expect(within(notice).getByText(ESCALATION.model)).toBeInTheDocument();
  expect(within(notice).getByText("Estimated cost")).toBeInTheDocument();
  expect(within(notice).getByText("0.50")).toBeInTheDocument();
  expect(within(notice).getByText("verify_failed")).toBeInTheDocument();
  expect(within(notice).getByText("New hypothesis")).toBeInTheDocument();
  expect(within(notice).getByText(ESCALATION.hypothesis)).toBeInTheDocument();
  if (phase === "applied") {
    expect(within(notice).getByText("Actual cost")).toBeInTheDocument();
    expect(within(notice).getByText("0.125")).toBeInTheDocument();
    expect(
      within(notice).getByText(`Triggered by run ${TRIGGER_RUN_ID}`),
    ).toBeInTheDocument();
  } else {
    expect(within(notice).queryByText("Actual cost")).toBeNull();
  }
  if (phase === "invalidated") {
    expect(notice).toHaveAttribute(
      "data-escalation-skip-reason",
      "budget_insufficient",
    );
    expect(within(notice).getByText("Skip reason")).toBeInTheDocument();
    expect(
      within(notice).getByText("Insufficient remaining budget"),
    ).toBeInTheDocument();
  } else {
    expect(notice).not.toHaveAttribute("data-escalation-skip-reason");
  }
}

describe("AT-S05 run escalation visibility", () => {
  it("presents a triggering run as recorded escalation, not an escalated run", async () => {
    const user = userEvent.setup({ delay: null });
    const { run, runDetail, runEvents } = runState({
      id: RUN_ID,
      escalation: { ...ESCALATION, trigger_run_id: RUN_ID },
    });
    const api = createFakeHubApi({
      state: { session: managerSession(), runs: [run], runDetail, runEvents },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByRole("button", { name: /Add receipt PDF export/ }, { timeout: 5000 });
    await user.click(screen.getByRole("tab", { name: /Runs/ }));
    const panel = await screen.findByRole("region", { name: "Runs" });
    await waitFor(() => expect(panel.querySelector("[data-run-id]")).not.toBeNull());

    const badge = panel.querySelector(
      '[data-escalation-badge="true"]',
    ) as HTMLElement;
    expect(badge).toHaveTextContent("Escalation recorded");
    expect(badge).toHaveAttribute("data-run-escalated", "false");
    expect(badge).toHaveAttribute("data-run-escalation-phase", "triggered");
    expect(within(panel).queryByText("Escalated")).toBeNull();

    await user.click(within(panel).getByRole("button", { name: /Attempt 2/ }));
    await waitFor(() =>
      expect(panel.querySelector("[data-run-escalation]")).not.toBeNull(),
    );
    expectEscalationDetails(
      panel.querySelector("[data-run-escalation]") as HTMLElement,
      "triggered",
    );
  });

  it("presents an escalated run with stronger model, trigger and actual cost in the task evidence panel", async () => {
    const user = userEvent.setup({ delay: null });
    const { run, runDetail, runEvents } = runState({
      id: RUN_ID,
      escalation: { ...ESCALATION, trigger_run_id: TRIGGER_RUN_ID },
    });
    const api = createFakeHubApi({
      state: { session: managerSession(), runs: [run], runDetail, runEvents },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const detail = await screen.findByRole("region", { name: "Overview" });
    await waitFor(() =>
      expect(detail.querySelector("[data-run-escalation]")).not.toBeNull(),
    );
    const badge = detail.querySelector(
      '[data-escalation-badge="true"]',
    ) as HTMLElement;
    expect(badge).toHaveTextContent("Escalated");
    expect(badge).toHaveAttribute("data-run-escalated", "true");
    expect(badge).toHaveAttribute("data-run-escalation-phase", "applied");
    expectEscalationDetails(
      detail.querySelector("[data-run-escalation]") as HTMLElement,
      "applied",
    );
    cleanup();
  });

  it("shows dispatch revalidation invalidation without claiming the trigger run escalated", async () => {
    const user = userEvent.setup({ delay: null });
    const { run, runDetail } = runState({
      id: RUN_ID,
      escalation: { ...ESCALATION, trigger_run_id: RUN_ID },
    });
    const runEvents = [...makeRunEvents(), escalationSkipEvent()];
    const api = createFakeHubApi({
      state: { session: managerSession(), runs: [run], runDetail, runEvents },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /Runs/ }));
    const panel = await screen.findByRole("region", { name: "Runs" });
    await waitFor(() => expect(panel.querySelector("[data-run-id]")).not.toBeNull());
    await user.click(within(panel).getByRole("button", { name: /Attempt 2/ }));
    await waitFor(() =>
      expect(
        panel.querySelector('[data-run-escalation][data-escalation-phase="invalidated"]'),
      ).not.toBeNull(),
    );
    await waitFor(() => {
      const badge = panel.querySelector(
        '[data-escalation-badge="true"]',
      ) as HTMLElement;
      expect(badge).toHaveTextContent("Escalation skipped");
      expect(badge).toHaveAttribute("data-run-escalation-phase", "invalidated");
    });
    expectEscalationDetails(
      panel.querySelector("[data-run-escalation]") as HTMLElement,
      "invalidated",
    );
    expect(within(panel).queryByText("Escalated")).toBeNull();
  });

  it.each(["Runs", "Overview"] as const)(
    "keeps invalidation on the trigger only while switching runs and returning in %s",
    async (surface) => {
      const user = userEvent.setup({ delay: null });
      const invalidatedRun = makeRun({
        id: RUN_ID,
        attempt_number: 2,
        status: "failed",
        escalation: { ...ESCALATION, trigger_run_id: RUN_ID },
      });
      const otherRun = makeRun({
        id: OTHER_RUN_ID,
        attempt_number: 3,
        status: "failed",
      });
      const invalidatedDetail = makeRunDetail({ run: invalidatedRun });
      const otherDetail = makeRunDetail({ run: otherRun });
      const invalidatedEvents = [...makeRunEvents(), escalationSkipEvent()];
      otherDetail.evidence.branch_name = "feat/normal-retry";
      let finishRetry!: (events: RunEventView[]) => void;
      const retryEvents = new Promise<RunEventView[]>((resolve) => {
        finishRetry = resolve;
      });
      const api = createFakeHubApi({
        state: {
          session: managerSession(),
          runs: [invalidatedRun, otherRun],
          runDetail: invalidatedDetail,
          runEvents: invalidatedEvents,
        },
      });
      const history = () => ({ runs: api.state.runs, events: api.state.runEvents });
      const before = structuredClone(history());
      api.getRunDetail = async (runId) =>
        runId === OTHER_RUN_ID ? otherDetail : invalidatedDetail;
      api.listRunEvents = async (runId) =>
        runId === OTHER_RUN_ID
          ? retryEvents
          : api.state.runEvents.filter((event) => event.run_id === runId);
      render(<HubModule api={api} preferencesCache={memoryCache()} />);
      await screen.findByText("Add receipt PDF export");
      await user.click(
        surface === "Runs"
          ? screen.getByRole("tab", { name: /Runs/ })
          : screen.getByRole("button", { name: /Add receipt PDF export/ }),
      );
      const panel = await screen.findByRole("region", { name: surface });
      await waitFor(() => {
        expect(panel.querySelector(`[data-run-id="${RUN_ID}"]`)).not.toBeNull();
        expect(panel.querySelector(`[data-run-id="${OTHER_RUN_ID}"]`)).not.toBeNull();
      });
      const badgeFor = (runId: string) =>
        panel.querySelector(
          `[data-run-id="${runId}"] [data-escalation-badge="true"]`,
        ) as HTMLElement | null;
      if (surface === "Runs") {
        expect(badgeFor(RUN_ID)).toHaveTextContent("Escalation recorded");
        await user.click(within(panel).getByRole("button", { name: /Attempt 2/ }));
      }
      await waitFor(() => {
        expect(badgeFor(RUN_ID)).toHaveAttribute(
          "data-run-escalation-phase",
          "invalidated",
        );
        expect(badgeFor(RUN_ID)).toHaveTextContent("Escalation skipped");
        expect(
          panel.querySelector(
            '[data-run-escalation][data-escalation-phase="invalidated"]',
          ),
        ).not.toBeNull();
      });

      const retry = within(panel).getByRole("button", { name: /Attempt 3/ });
      await user.click(retry);
      expect(retry).toHaveAttribute("aria-pressed", "true");
      expect(badgeFor(RUN_ID)).toHaveTextContent("Escalation skipped");
      expect(badgeFor(OTHER_RUN_ID)).toBeNull();
      expect(panel.querySelector("[data-run-escalation]")).toBeNull();
      finishRetry([]);
      await within(panel).findByText("feat/normal-retry");
      expect(
        panel.querySelector("[data-run-escalation], [data-run-escalation-skipped]"),
      ).toBeNull();
      expect(badgeFor(RUN_ID)).toHaveAttribute("data-run-escalated", "false");
      expect(badgeFor(RUN_ID)).toHaveAttribute(
        "data-run-escalation-phase",
        "invalidated",
      );
      expect(badgeFor(RUN_ID)).toHaveTextContent("Escalation skipped");
      await user.click(within(panel).getByRole("button", { name: /Attempt 2/ }));
      await within(panel).findByRole("heading", {
        name: "Escalation skipped at dispatch",
      });
      expectEscalationDetails(
        panel.querySelector("[data-run-escalation]") as HTMLElement,
        "invalidated",
      );
      expect(badgeFor(RUN_ID)).toHaveTextContent("Escalation skipped");
      expect(badgeFor(OTHER_RUN_ID)).toBeNull();
      expect(history()).toEqual(before);
    },
  );

  it("shows the skip reason for an escalation that never recorded a transition", async () => {
    const user = userEvent.setup({ delay: null });
    const { run, runDetail } = runState({
      id: RUN_ID,
      escalation: undefined,
    });
    const runEvents = [
      ...makeRunEvents(),
      escalationSkipEvent({
        payload: {
          event_type: "run.escalation_skipped",
          reason: "hypothesis_missing",
          failure_reason: "verify_failed",
          policy: "enabled",
        },
      }),
    ];
    const api = createFakeHubApi({
      state: { session: managerSession(), runs: [run], runDetail, runEvents },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    const detail = await screen.findByRole("region", { name: "Overview" });
    await waitFor(() =>
      expect(detail.querySelector("[data-run-escalation-skipped]")).not.toBeNull(),
    );
    const skipped = detail.querySelector(
      "[data-run-escalation-skipped]",
    ) as HTMLElement;
    expect(within(skipped).getByText("Escalation skipped")).toBeInTheDocument();
    expect(
      within(skipped).getByText("No substantive failure hypothesis"),
    ).toBeInTheDocument();
    expect(
      within(skipped).getByText(
        "Escalation did not apply; the normal retry policy continues.",
      ),
    ).toBeInTheDocument();
    expect(skipped).toHaveAttribute(
      "data-escalation-skip-reason",
      "hypothesis_missing",
    );
    expect(detail.querySelector("[data-run-escalation]")).toBeNull();
    cleanup();
  });
});
