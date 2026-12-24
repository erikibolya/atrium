import { describe, expect, it, vi } from "vitest";
import { act, render, screen, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { HubModule } from "../src/modules/hub";
import {
  BUDGET_STATUS_REFRESH_MS,
  BudgetStatusBar,
} from "../src/modules/hub/BudgetStatusBar";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import type { AccountPreferencesView, PreferencesCache } from "../src/modules/hub/types";
import {
  PROJECT_ID,
  TASK_ID,
  createFakeHubApi,
  makeBudgetStatus,
  makePreferences,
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

describe("AT-S02 Hub budget status", () => {
  it("shows remaining project/daily budget and the waiting reason", async () => {
    const api = createFakeHubApi({
      state: {
        budgetStatus: makeBudgetStatus({
          decision: "wait",
          project_spent_micros: 3_750_000,
          project_remaining_micros: 1_250_000,
          project_remaining_tokens: 42_000,
          daily_spent_micros: 500_000,
          daily_remaining_micros: 500_000,
          daily_remaining_tokens: 7_500,
          task_id: TASK_ID,
          task_spent_micros: 250_000,
          task_remaining_micros: 250_000,
          task_remaining_tokens: 1_500,
          unknown_cost_entries: 1,
          unknown_token_entries: 1,
          waits: [
            {
              task_id: TASK_ID,
              task_title: "Add receipt PDF export",
              reason_code: "project_budget_exceeded",
              reasons: [{ code: "project_budget_exceeded" }],
              started_at: "2026-12-14T09:00:00.000Z",
            },
          ],
        }),
      },
    });
    render(
      <HubModule
        api={api}
        preferencesCache={memoryCache(makePreferences())}
      />,
    );
    const status = await screen.findByRole("status", { name: "Budget status" });
    expect(within(status).getByText("Remaining budget: 1.25")).toBeInTheDocument();
    expect(within(status).getByText("Remaining tokens: 42,000")).toBeInTheDocument();
    expect(within(status).getByText("Daily remaining: 0.50")).toBeInTheDocument();
    expect(within(status).getByText("Daily remaining tokens: 7,500")).toBeInTheDocument();
    expect(within(status).getByText("Task remaining: 0.25")).toBeInTheDocument();
    expect(within(status).getByText("Task remaining tokens: 1,500")).toBeInTheDocument();
    expect(within(status).getByText("Waiting for budget: project budget exceeded")).toBeInTheDocument();
    expect(status).toHaveAttribute("data-hub-budget-status", "true");
    expect(status.querySelector("[data-budget-project-remaining='1250000']")).not.toBeNull();
    expect(status.querySelector("[data-budget-project-tokens-remaining='42000']")).not.toBeNull();
    expect(status.querySelector("[data-budget-daily-remaining='500000']")).not.toBeNull();
    expect(status.querySelector("[data-budget-daily-tokens-remaining='7500']")).not.toBeNull();
    expect(status.querySelector("[data-budget-task-remaining='250000']")).not.toBeNull();
    expect(status.querySelector("[data-budget-task-tokens-remaining='1500']")).not.toBeNull();
    expect(status.querySelector("[data-budget-wait-reason='project_budget_exceeded']")).not.toBeNull();
    expect(status.querySelector("[data-budget-unknown-cost='1']")).not.toBeNull();
    expect(status.querySelector("[data-budget-unknown-tokens='1']")).not.toBeNull();
    expect(api.calls.some((call) => call.method === "getBudgetStatus")).toBe(true);
  });

  it("renders Czech labels for remaining budget and waiting reason", async () => {
    const api = createFakeHubApi({
      state: {
        session: makeSession(),
        preferences: makePreferences({ locale: "cs" }),
        budgetStatus: makeBudgetStatus({
          decision: "wait",
          project_remaining_tokens: 42_000,
          daily_remaining_tokens: 7_500,
          task_id: TASK_ID,
          task_remaining_micros: 250_000,
          task_remaining_tokens: 1_500,
          waits: [
            {
              task_id: TASK_ID,
              task_title: "Add receipt PDF export",
              reason_code: "daily_budget_exceeded",
              reasons: [],
              started_at: "2026-12-14T09:00:00.000Z",
            },
          ],
        }),
      },
    });
    render(
      <HubModule
        api={api}
        locale="cs"
        preferencesCache={memoryCache(makePreferences({ locale: "cs" }))}
      />,
    );
    const status = await screen.findByRole("status", { name: "Stav rozpočtu" });
    expect(within(status).getByText("Zbývající rozpočet: 5,00")).toBeInTheDocument();
    expect(within(status).getByText(/Zbývající tokeny:/)).toBeInTheDocument();
    expect(within(status).getByText("Denní zbývající: 1,00")).toBeInTheDocument();
    expect(within(status).getByText(/Denní zbývající tokeny:/)).toBeInTheDocument();
    expect(within(status).getByText("Zbývající rozpočet úkolu: 0,25")).toBeInTheDocument();
    expect(within(status).getByText(/Zbývající tokeny úkolu:/)).toBeInTheDocument();
    expect(within(status).getByText("Čeká na rozpočet: vyčerpán denní rozpočet")).toBeInTheDocument();
    expect(status.querySelector("[data-budget-project-tokens-remaining='42000']")).not.toBeNull();
    expect(status.querySelector("[data-budget-task-tokens-remaining='1500']")).not.toBeNull();
  });

  it("refreshes budget status while open and stops after unmount", async () => {
    vi.useFakeTimers();
    try {
      const queryClient = new QueryClient({
        defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
      });
      const api = createFakeHubApi({
        state: {
          budgetStatus: makeBudgetStatus({
            project_remaining_micros: 1_000_000,
            project_remaining_tokens: 10_000,
          }),
        },
      });
      const view = render(
        <QueryClientProvider client={queryClient}>
          <HubI18nProvider locale="en">
            <BudgetStatusBar api={api} projectId={PROJECT_ID} />
          </HubI18nProvider>
        </QueryClientProvider>,
      );
      await act(async () => {
        // Flush the initial fetch microtasks plus TanStack Query's batched subscriber timer.
        await vi.advanceTimersByTimeAsync(1);
      });
      expect(screen.getByText("Remaining budget: 1.00")).toBeInTheDocument();
      const initialCalls = api.calls.filter(
        (call) => call.method === "getBudgetStatus",
      ).length;
      expect(initialCalls).toBe(1);

      api.state.budgetStatus = makeBudgetStatus({
        project_remaining_micros: 2_500_000,
        project_remaining_tokens: 42_000,
      });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(BUDGET_STATUS_REFRESH_MS);
        // TanStack Query batches subscriber notifications with a setTimeout(0) after the interval
        // callback resolves the fetch; advance one tick so React renders the refreshed snapshot.
        await vi.advanceTimersByTimeAsync(1);
      });
      expect(screen.getByText("Remaining budget: 2.50")).toBeInTheDocument();
      expect(screen.getByText("Remaining tokens: 42,000")).toBeInTheDocument();
      const refreshedCalls = api.calls.filter(
        (call) => call.method === "getBudgetStatus",
      ).length;
      expect(refreshedCalls).toBeGreaterThan(initialCalls);

      view.unmount();
      const callsAfterUnmount = api.calls.filter(
        (call) => call.method === "getBudgetStatus",
      ).length;
      await act(async () => {
        await vi.advanceTimersByTimeAsync(BUDGET_STATUS_REFRESH_MS * 3);
      });
      expect(
        api.calls.filter((call) => call.method === "getBudgetStatus").length,
      ).toBe(callsAfterUnmount);
    } finally {
      vi.useRealTimers();
    }
  });
});
