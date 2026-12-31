import { act, render, screen, fireEvent, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { createHubApi, HubModule } from "../src/modules/hub";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { QuotaTab } from "../src/modules/hub/settings/QuotaTab";
import type { Manual, Reading } from "../src/modules/hub/settings/quota";
import { createFakeHubApi } from "./p6_03_fakes";

it("opens the subscription view from project settings", async () => {
  const user = userEvent.setup();
  render(
    <HubModule
      api={createFakeHubApi()}
      preferencesCache={{ load: () => null, save: () => {}, clear: () => {} }}
    />,
  );
  await user.click(await screen.findByRole("button", { name: "More actions" }));
  await user.click(await screen.findByRole("menuitem", { name: "Project settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Project settings" });
  await user.click(within(dialog).getByRole("tab", { name: "Subscription" }));
  expect(await within(dialog).findByText(/No recorded phases/)).toBeInTheDocument();
});

it("renders account windows, edits both boundaries via HTTP transport, reloads and isolates projects", async () => {
  const user = userEvent.setup();
  const before: Reading[] = [];
  const after: Reading[] = [];
  const at = Date.UTC(2026, 0, 1, 1);
  const boundary = (readings: Reading[]) => ({ status: "unsupported_provider", at_ms: at, readings });
  const base = {
    pool: "shared",
    used_bp: 4200,
    observed_ms: at,
    reset_ms: Date.now() + 86400000,
    automatic: false,
    review_bp: 200,
    orchestration_bp: 100,
    typical_bp: 300,
    samples: 4,
    excluded: 0,
    resets: 0,
  };
  const api = createHubApi(async (req) => {
    if (req.path === "/api/v1/projects/b/quota") throw Error("private");
    expect(req.path).toBe("/api/v1/projects/a/quota");
    if (req.method === "POST") {
      const input = req.body as Manual;
      expect(input.run_id).toBe("run1");
      (input.edge === "before" ? before : after).push(input.reading);
      return { ok: true, status: 200, body: null };
    }
    return {
      ok: true,
      status: 200,
      body: structuredClone({
        windows: [
          { ...base, window: "rolling" },
          {
            ...base,
            window: "weekly",
            used_bp: null,
            review_bp: null,
            typical_bp: null,
            samples: 0,
            resets: 1,
            excluded: 2,
          },
        ],
        phases: [
          {
            run_id: "run1",
            role: "review",
            task_id: "task1",
            model: "openai/fixture",
            before: boundary(before),
            after: boundary(after),
          },
        ],
      }),
    };
  });
  const view = (projectId: string, canManage: boolean) => (
    <HubI18nProvider locale="en">
      <QuotaTab {...{ api, projectId, canManage }} />
    </HubI18nProvider>
  );
  const { rerender } = render(view("a", true));
  expect(await screen.findByText(/42% used · 58% remaining/)).toBeInTheDocument();
  expect(screen.getByText(/Orchestration 1 pp · Independent review 2 pp/)).toBeInTheDocument();
  expect(screen.getByText(/Typical task 3 pp · 4 samples/)).toBeInTheDocument();
  expect(screen.getByText(/Typical task unknown · 0 samples/)).toBeInTheDocument();
  expect(screen.getByText(/1 reset/)).toBeInTheDocument();
  expect(screen.getByText(/other apps/)).toBeInTheDocument();
  for (const [edge, value] of [
    ["before", "11"],
    ["after", "13"],
  ] as const) {
    await user.selectOptions(screen.getByLabelText("Boundary"), edge);
    const field = screen.getByLabelText("Used (%)");
    fireEvent.change(field, { target: { value: "101" } });
    await user.click(screen.getByRole("button", { name: "Save reading" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/0–100/);
    fireEvent.change(field, { target: { value } });
    fireEvent.change(screen.getByLabelText("Observed (UTC)"), { target: { value: "2026-01-01T01:00" } });
    fireEvent.change(screen.getByLabelText("Reset (UTC)"), { target: { value: "2026-01-02T01:00" } });
    await user.click(screen.getByRole("button", { name: "Save reading" }));
    expect(await screen.findByText(new RegExp(`${value}% · Manual`))).toBeInTheDocument();
  }
  expect(before).toEqual([
    { used_bp: 1100, step_bp: 100, window: "rolling", observed_ms: at, reset_ms: at + 86400000 },
  ]);
  expect(after[0]?.used_bp).toBe(1300);
  rerender(view("a", false));
  expect(screen.queryByRole("button", { name: "Save reading" })).toBeNull();
  rerender(view("b", false));
  expect(screen.queryByText(/openai\/fixture/)).toBeNull();
  expect(await screen.findByRole("alert")).toHaveTextContent(/unavailable/);
  rerender(view("a", false));
  expect(await screen.findByText(/11% · Manual/)).toBeInTheDocument();
});

it("keeps drafts on their original phase when a newer run arrives and blocks incomplete boundaries", async () => {
  const user = userEvent.setup();
  const phase = (id: string) => ({
    run_id: id,
    task_id: `task-${id}`,
    role: "orchestration",
    model: "opencode-go/fixture",
    before: { status: "timeout", at_ms: Date.UTC(2026, 0, 1), readings: [] },
    after: null,
  });
  let runs = [phase("first")];
  const api = createHubApi(async () => ({ ok: true, status: 200, body: { windows: [], phases: runs } }));
  render(
    <HubI18nProvider locale="en">
      <QuotaTab api={api} projectId="a" canManage />
    </HubI18nProvider>,
  );
  expect(await screen.findByText(/2026-01-01T00:00:00.000Z · Timeout/)).toBeInTheDocument();
  await user.type(screen.getByLabelText("Used (%)"), "17");
  runs = [phase("next"), phase("first")];
  await user.click(screen.getByRole("button", { name: "Refresh readings" }));
  expect(await screen.findByLabelText("Phase and run")).toHaveValue("first");
  expect(screen.getByLabelText("Used (%)")).toHaveValue("17");
  await user.selectOptions(screen.getByLabelText("Phase and run"), "next");
  expect(screen.getByLabelText("Used (%)")).toHaveValue("");
  await user.selectOptions(screen.getByLabelText("Boundary"), "after");
  expect(screen.getByRole("button", { name: "Save reading" })).toBeDisabled();
});

it("shows only observed Go windows and keeps independent review estimates across refresh", async () => {
  const user = userEvent.setup();
  const now = Date.now();
  const base = { pool: "go", automatic: true, orchestration_bp: null, resets: 0 };
  const rolling = { window: "rolling", used_bp: 2000, step_bp: 1, observed_ms: now - 500, reset_ms: now + 60000 };
  const weekly = { window: "weekly", used_bp: 4800, step_bp: 1, observed_ms: now, reset_ms: now + 120000 };
  const api = createHubApi(async () => ({
    ok: true,
    status: 200,
    body: {
      windows: [
        { ...base, ...rolling, review_bp: 600, typical_bp: 200, samples: 3, excluded: 1 },
        { ...base, ...weekly, review_bp: 2000, typical_bp: 500, samples: 4, excluded: 0 },
      ],
      phases: [
        {
          run_id: "last",
          task_id: "fourth",
          role: "review",
          model: "opencode-go/fixture",
          before: {
            status: "available",
            at_ms: now - 500,
            readings: [rolling, { ...weekly, used_bp: 4000, observed_ms: now - 500 }],
          },
          after: { status: "available", at_ms: now, readings: [weekly] },
        },
      ],
    },
  }));
  render(
    <HubI18nProvider locale="en">
      <QuotaTab api={api} projectId="a" canManage={false} />
    </HubI18nProvider>,
  );
  const check = async () => {
    const articles = await screen.findAllByRole("article");
    expect(articles).toHaveLength(2);
    expect(articles[0]).toHaveTextContent("OpenCode Go · 5 hours");
    expect(articles[0]).toHaveTextContent("20% used · 80% remaining");
    expect(articles[0]).toHaveTextContent("Orchestration unknown · Independent review 6 pp");
    expect(articles[0]).toHaveTextContent("Typical task 2 pp · 3 samples");
    expect(articles[1]).toHaveTextContent("OpenCode Go · Weekly");
    expect(articles[1]).toHaveTextContent("48% used · 52% remaining");
    expect(articles[1]).toHaveTextContent("Independent review 20 pp");
    expect(articles[1]).toHaveTextContent("Typical task 5 pp · 4 samples");
    expect(screen.queryByText(/Monthly/)).toBeNull();
    expect(screen.getAllByText(/^5 hours ·/)).toHaveLength(1);
    expect(screen.getByText(/^Weekly · 48% · OpenCode Go/)).toBeInTheDocument();
  };
  await check();
  await user.click(screen.getByRole("button", { name: "Refresh readings" }));
  await check();
});

it("expires the visible account snapshot on reset while retaining historical estimates", async () => {
  vi.useFakeTimers();
  try {
    const now = Date.now();
    const api = createHubApi(async () => ({
      ok: true,
      status: 200,
      body: {
        phases: [],
        windows: [
          {
            pool: "go",
            window: "weekly",
            used_bp: 1200,
            observed_ms: now,
            reset_ms: now + 1000,
            automatic: true,
            review_bp: 50,
            orchestration_bp: null,
            typical_bp: 50,
            samples: 3,
            resets: 0,
            excluded: 0,
          },
        ],
      },
    }));
    await act(async () => {
      render(
        <HubI18nProvider locale="en">
          <QuotaTab api={api} projectId="a" canManage={false} />
        </HubI18nProvider>,
      );
    });
    expect(screen.getByText(/12% used · 88% remaining/)).toBeInTheDocument();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });
    expect(screen.queryByText(/12% used/)).toBeNull();
    expect(screen.getByText(/Usage and remaining quota unknown/)).toBeInTheDocument();
    expect(screen.getByText(/Typical task 0.5 pp/)).toBeInTheDocument();
  } finally {
    vi.useRealTimers();
  }
});
