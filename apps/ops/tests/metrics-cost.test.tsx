import { render, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { OpsApp } from "../src/app/OpsApp";
import { createFakeApi, createPreferencesCache, emptyPreferences, fixtureMetrics } from "./fakes";

async function show(data: ReturnType<typeof fixtureMetrics>, locale: "en" | "cs" = "en") {
  const api = createFakeApi({
    getMetrics: async () => data,
    getPreferences: async () => ({ preferences: { ...emptyPreferences(), locale } }),
  });
  render(<OpsApp api={api} initialView="metrics" preferencesCache={createPreferencesCache()} />);
  return screen.findByTestId("cost-chart");
}

it("plots cost_micros independently even with identical total_tokens", async () => {
  const data = fixtureMetrics();
  data.cost.by_bucket = data.cost.by_bucket.map((bucket, i) => ({
    ...bucket, cost_micros: i ? 1_000_000 : 250_000, total_tokens: 6_000,
  }));
  const chart = await show(data);
  const heights = (svg: HTMLElement) =>
    Array.from(svg.querySelectorAll("rect"), bar => Number(bar.getAttribute("height")));
  const [low, high] = heights(chart);
  expect(high).toBeGreaterThan(0);
  expect(low! / high!).toBeCloseTo(0.25);
  const [first, second] = heights(screen.getByTestId("token-chart"));
  expect(first).toBeGreaterThan(0);
  expect(first).toBe(second);
});

it.each(["en", "cs"] as const)("distinguishes unknown, partial, zero and empty buckets in %s", async locale => {
  const data = fixtureMetrics();
  const cs = locale === "cs";
  data.cost.by_bucket = [
    { entries: 1, known_cost_entries: 0, unknown_cost_entries: 1, cost_micros: 0 },
    { entries: 2, known_cost_entries: 1, unknown_cost_entries: 1, cost_micros: 1 },
    { entries: 1, known_cost_entries: 1, unknown_cost_entries: 0, cost_micros: 0 },
    { entries: 0, known_cost_entries: 0, unknown_cost_entries: 0, cost_micros: 0 },
  ].map((bucket, i) => ({
    ...data.cost.by_bucket[0]!, ...bucket,
    bucket_start: new Date(Date.UTC(2026, 11, 15, i)).toISOString(),
    bucket_end: new Date(Date.UTC(2026, 11, 15, i + 1)).toISOString(),
    known_token_entries: bucket.entries,
  }));
  const chart = await show(data, locale);
  expect(chart.querySelectorAll("rect")).toHaveLength(1);
  const image = screen.getByRole("img", { name: cs ? "Graf nákladů a tokenů" : "Cost and tokens chart" });
  expect(image).toHaveAccessibleDescription(/UTC/);
  const rows = within(screen.getByTestId("metrics-cost-table")).getAllByRole("row").slice(1);
  const cells = rows.map(row => within(row).getAllByRole("cell")[2]!.textContent);
  expect(cells[0]).toBe(cs ? "Neznámé" : "Unknown");
  expect(cells[1]).toContain(cs ? "0,000001 jednotky nákladů" : "0.000001 cost units");
  expect(cells[1]).toContain(cs ? "Částečné" : "Partial");
  expect(cells[2]).toBe(cs ? "0 jednotky nákladů" : "0 cost units");
  expect(cells[3]).toBe(cs ? "Bez záznamů" : "No entries");
});

it("keeps an unknown cost scale separate from measured zero tokens", async () => {
  const data = fixtureMetrics();
  for (const row of [data.cost, ...data.cost.by_bucket]) {
    row.cost_micros = 0;
    row.known_cost_entries = 0;
    row.unknown_cost_entries = row.entries;
    row.tokens_in = row.tokens_out = row.total_tokens = 0;
  }
  const chart = await show(data);
  expect(chart.querySelectorAll("rect")).toHaveLength(0);
  expect(chart.querySelectorAll("path")).toHaveLength(2);
  expect(screen.getByTestId("token-chart").querySelectorAll("circle")).toHaveLength(2);
  expect(screen.getByRole("img", { name: "Cost and tokens chart" }))
    .toHaveAccessibleDescription(/Total cost: Unknown Total tokens: 0/);
  expect(screen.getByText("Total cost", { selector: "[data-slot=ops-metric] > div" }).parentElement)
    .toHaveTextContent("Unknown");
});
