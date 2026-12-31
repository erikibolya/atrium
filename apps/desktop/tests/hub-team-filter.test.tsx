import { QueryClient } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { queryKeys } from "../src/lib/events/reconcile";
import { HubModule } from "../src/modules/hub";
import { HubApiError } from "../src/modules/hub/types";
import {
  createFakeHubApi, makeMetrics, makePreferences, makeProject, makeSession, makeTeam, PROJECT_ID, TEAM_ID,
} from "./p6_03_fakes";

const other = makeTeam({ id: "another", name: "Archive QA", archived_at: "2026-01-02T00:00:00Z" });
const cache = { load: () => null, save: () => {}, clear: () => {} };
const selector = () => screen.getByRole("combobox", { name: "Team filter" });
const select = (value: string) => fireEvent.change(selector(), { target: { value } });
const pat = (scopes = ["project:read"]) => makeSession({
  account: { ...makeSession().account, global_role: "owner" },
  principal: { ...makeSession().principal, kind: "pat", project_ids: [PROJECT_ID], scopes, read_only: true },
});

it("shares the member's team across board and metrics, keeping project queues separate", async () => {
  const user = userEvent.setup({ delay: null });
  const api = createFakeHubApi({ state: { teams: [makeTeam(), other] } });
  const get = api.getBoard;
  api.getBoard = async (id, query) => {
    const page = await get(id, query);
    if (query.team_id === other.id) return { ...page, items: [], counts: { ...page.counts, queued: 0 } };
    return page;
  };
  render(<HubModule api={api} preferencesCache={cache} />);
  await screen.findByText("Add receipt PDF export");
  expect(selector()).toHaveDisplayValue("All accessible teams");
  expect(selector()).toHaveClass("min-w-0", "max-w-full");
  await user.selectOptions(selector(), other.id);
  expect(selector()).toHaveFocus();
  expect(selector()).toHaveDisplayValue(/Archive QA.*Archived/);
  expect(await screen.findByText("No matching tasks.")).toBeVisible();
  expect(screen.queryByText("Add receipt PDF export")).toBeNull();
  for (const tab of ["attention", "approvals"]) {
    await user.click(document.querySelector(`[data-board-tab="${tab}"]`)!);
    expect(screen.getByText("Project-wide · Team filter does not apply")).toBeVisible();
    expect(screen.queryByLabelText("Team filter")).toBeNull();
  }
  await user.click(document.querySelector('[data-board-tab="queued"]')!);
  expect(selector()).toHaveValue(other.id);
  await user.click(screen.getByRole("tab", { name: /Metrics/ }));
  expect(selector()).toHaveValue(other.id);
  const panel = within(screen.getByRole("region", { name: "Metrics summary" }));
  await user.selectOptions(panel.getByLabelText("Role filter"), "qa");
  await user.click(panel.getByRole("button", { name: "Apply" }));
  select(TEAM_ID);
  const last = () => api.calls.filter(c => c.method === "getMetrics").at(-1)?.args;
  expect(last()).toEqual([PROJECT_ID, { team_id: TEAM_ID, role_key: "qa" }]);
  await user.click(panel.getByRole("button", { name: "Reset" }));
  expect(last()).toEqual([PROJECT_ID, { team_id: TEAM_ID }]);
  await user.click(screen.getByRole("tab", { name: "Board" }));
  expect(selector()).toHaveValue(TEAM_ID);
  await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
  await user.click(await screen.findByRole("button", { name: "Back to board" }));
  expect(selector()).toHaveValue(TEAM_ID);
  await user.click(screen.getByRole("button", { name: "Clear filters (1)" }));
  expect(selector()).toHaveValue("");
  expect(screen.getByLabelText("Search tasks")).toHaveFocus();
});

it.each(["en", "cs"] as const)("offers a granted team after an owner PAT gets unfiltered metrics 404 (%s)", async locale => {
  const api = createFakeHubApi({ state: { session: pat(), preferences: makePreferences({ locale }) } });
  api.getMetrics = async (_, query) => {
    if (!query?.team_id) throw new HubApiError(404, { code: "not_found" });
    const data = makeMetrics();
    data.runs.total_runs = 829;
    return data;
  };
  render(<HubModule api={api} initialView="metrics" preferencesCache={cache} />);
  const hint = locale === "en" ? /Select an accessible team to view metrics/ : /Vyberte dostupný tým pro zobrazení metrik/;
  expect(await screen.findByText(hint)).toBeVisible();
  const field = screen.getByLabelText(locale === "en" ? "Team filter" : "Filtr týmu");
  expect(field).toHaveDisplayValue(locale === "en" ? "All accessible teams" : "Všechny dostupné týmy");
  fireEvent.change(field, { target: { value: TEAM_ID } });
  expect(await screen.findByText("829")).toBeVisible();
  expect(screen.queryByText(hint)).toBeNull();
});

it("keeps unrestricted PAT metrics and skips directory reads without project:read", async () => {
  const api = createFakeHubApi({ state: { session: pat(["run:read"]) } });
  render(<HubModule api={api} initialView="metrics" preferencesCache={cache} />);
  await waitFor(() => expect(api.calls.find(c => c.method === "getMetrics")?.args).toEqual([PROJECT_ID]));
  expect(screen.queryByLabelText("Team filter")).toBeNull();
  expect(api.calls.some(c => c.method === "listTeams")).toBe(false);
});

it("shares a single roster refresh with the PAT filter on rename and revocation", async () => {
  const api = createFakeHubApi({ state: { session: pat() } });
  render(<HubModule api={api} preferencesCache={cache} />);
  await screen.findByText("Add receipt PDF export");
  select(TEAM_ID);
  await screen.findByText("Add receipt PDF export");
  const refresh = screen.getByRole("button", { name: "Refresh roster" });
  const reads = () => api.calls.filter(c => c.method === "listTeams").length;
  const before = reads();
  api.state.teams = [makeTeam({ name: "Platform" })];
  fireEvent.click(refresh);
  await waitFor(() => expect(selector()).toHaveDisplayValue("Platform"));
  expect(reads()).toBe(before + 1);
  api.state.teams = [other];
  await waitFor(() => expect(refresh).toBeEnabled());
  fireEvent.click(refresh);
  await waitFor(() => expect(selector()).toHaveValue("unavailable"));
  expect(screen.queryByText("Add receipt PDF export")).toBeNull();
  expect(reads()).toBe(before + 2);
});

it.each(["board", "metrics"] as const)("refreshes only PAT teams while the roster is busy on %s", async initialView => {
  const api = createFakeHubApi({ state: { session: pat() } });
  api.listAgents = () => new Promise(() => {});
  render(<HubModule api={api} initialView={initialView} preferencesCache={cache} />);
  await screen.findByLabelText("Team filter");
  select(TEAM_ID);
  const method = initialView === "board" ? "getBoard" : "getMetrics";
  const data = () => api.calls.filter(c => c.method === method);
  await waitFor(() => expect(data().at(-1)?.args[1]).toMatchObject({ team_id: TEAM_ID }));
  const before = data().length;
  expect(screen.getByRole("button", { name: "Refresh roster" })).toBeDisabled();
  const refresh = () => screen.getByRole("button", { name: "Reload teams" });
  const reads = () => api.calls.filter(c => c.method === "listTeams").length;
  const start = reads();
  api.state.teams = [];
  const list = api.listTeams;
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  api.listTeams = async id => {
    const teams = await list(id);
    await gate;
    return teams;
  };
  fireEvent.click(refresh());
  await waitFor(() => expect(refresh()).toHaveAttribute("aria-busy", "true"));
  fireEvent.click(refresh());
  expect(selector()).toHaveValue(TEAM_ID);
  await act(async () => release());
  await waitFor(() => expect(selector()).toHaveValue("unavailable"));
  expect(reads()).toBe(start + 1);
  expect(data()).toHaveLength(before);
  api.state.teams = [makeTeam()];
  fireEvent.click(refresh());
  await waitFor(() => expect(selector()).toHaveValue(TEAM_ID));
  expect(reads()).toBe(start + 2);
  expect(data().slice(before).map(c => c.args[1])).toEqual([expect.objectContaining({ team_id: TEAM_ID })]);
  expect(api.calls.filter(c => c.method === "listRoles")).toHaveLength(1);
});

it("clears denied directory data and requires a fresh selection or retry", async () => {
  const api = createFakeHubApi();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(<HubModule api={api} queryClient={client} preferencesCache={cache} />);
  await screen.findByText("Add receipt PDF export");
  select(TEAM_ID);
  await screen.findByText("Add receipt PDF export");
  api.listTeams = async () => { throw new HubApiError(403, { code: "forbidden" }); };
  await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.roster(PROJECT_ID) }); });
  const retry = await screen.findByRole("button", { name: "Reload teams" });
  expect(screen.queryByText("Add receipt PDF export")).toBeNull();
  expect(selector()).toHaveAccessibleDescription("Could not load accessible teams.");
  expect(JSON.stringify(client.getQueriesData({ queryKey: [...queryKeys.roster(PROJECT_ID), "teams"] })))
    .not.toContain("Development");
  api.listTeams = async () => [makeTeam()];
  fireEvent.click(retry);
  await waitFor(() => expect(selector()).toHaveValue(TEAM_ID));
  expect(await screen.findByText("Add receipt PDF export")).toBeVisible();
});

it("rechecks the directory when the server withdraws a selected team's board", async () => {
  const api = createFakeHubApi();
  render(<HubModule api={api} preferencesCache={cache} />);
  await screen.findByText("Add receipt PDF export");
  api.listTeams = async () => [other];
  api.getBoard = async () => { throw new HubApiError(404, { code: "not_found" }); };
  select(TEAM_ID);
  await waitFor(() => expect(selector()).toHaveAccessibleDescription(/Selected team is unavailable/));
  expect(within(selector()).queryByText("Development")).toBeNull();
  expect(screen.queryByText("Add receipt PDF export")).toBeNull();
});

it("isolates accounts and token replacements when the project and query client stay mounted", async () => {
  const user = userEvent.setup({ delay: null });
  const api = createFakeHubApi();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
  render(<HubModule api={api} preferencesCache={cache} queryClient={client} />);
  await screen.findByText("Add receipt PDF export");
  select(TEAM_ID);
  await screen.findByText("Add receipt PDF export");
  const get = api.getBoard;
  for (const token of ["first", "second"]) {
    const session = pat();
    session.account.id = "new-owner";
    session.principal.account_id = "new-owner";
    session.principal.token_id = token;
    const team = makeTeam({ id: token, name: `Only ${token}` });
    api.listTeams = async () => [team];
    api.getNeedsAttention = async () => ({
      count: 1, items: [{ task_id: token, title: `Attention ${token}`, priority: 2, reasons: ["blocked"] }],
    });
    api.getBoard = async (...args) => {
      const page = await get(...args);
      return { ...page, items: page.items.map(card => ({ ...card, title: `${token} only` })) };
    };
    await act(async () => { client.setQueryData(queryKeys.access, session); });
    await screen.findByText(`${token} only`);
    expect(selector()).toHaveValue("");
    expect(within(selector()).getAllByRole("option").map(o => o.textContent)).toEqual([
      "All accessible teams", team.name,
    ]);
    select(token);
    await screen.findByText(`${token} only`);
    expect(screen.queryByText("Add receipt PDF export")).toBeNull();
    await user.click(document.querySelector('[data-board-tab="attention"]')!);
    expect(await screen.findByText(`Attention ${token}`)).toBeVisible();
    await user.click(document.querySelector('[data-board-tab="queued"]')!);
  }
});

it("ignores late metrics and removes stale totals on a selected-team denial", async () => {
  const api = createFakeHubApi({ state: { teams: [makeTeam(), other] } });
  let release!: () => void;
  const wait = new Promise<void>(resolve => { release = resolve; });
  api.getMetrics = async (_, query) => {
    const metrics = makeMetrics();
    if (query?.team_id === TEAM_ID) await wait;
    if (query?.team_id === other.id) throw new HubApiError(404, { code: "not_found" });
    metrics.runs.total_runs = query?.team_id ? 833 : 834;
    return metrics;
  };
  render(<HubModule api={api} initialView="metrics" preferencesCache={cache} />);
  await screen.findByText("834");
  select(TEAM_ID);
  expect(screen.queryByText("834")).toBeNull();
  select(other.id);
  await act(async () => { release(); });
  const panel = within(screen.getByRole("region", { name: "Metrics summary" }));
  expect(await panel.findByRole("alert")).not.toHaveTextContent("Select an accessible team");
  expect(panel.queryByText("833")).toBeNull();
  expect(panel.queryByText("834")).toBeNull();
});

it("drops a hidden team and its cards without silently widening the filter", async () => {
  const api = createFakeHubApi({ state: { teams: [makeTeam(), other] } });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(<HubModule api={api} queryClient={client} preferencesCache={cache} />);
  await screen.findByText("Add receipt PDF export");
  select(TEAM_ID);
  await screen.findByText("Add receipt PDF export");
  api.listTeams = async () => [other];
  await act(async () => { await client.invalidateQueries({ queryKey: queryKeys.roster(PROJECT_ID) }); });
  await waitFor(() => expect(selector()).toHaveAccessibleDescription(/Selected team is unavailable/));
  expect(screen.queryByText("Add receipt PDF export")).toBeNull();
  expect(within(selector()).queryByText("Development")).toBeNull();
  expect(api.calls.filter(c => c.method === "getBoard").at(-1)?.args[1]).toMatchObject({ team_id: TEAM_ID });
  await waitFor(() => expect(JSON.stringify(client.getQueriesData({ queryKey: queryKeys.board(PROJECT_ID) })))
    .not.toContain("Add receipt PDF export"));
  select("");
  expect(await screen.findByText("Add receipt PDF export")).toBeVisible();
});

it("discards late cursor pages and never forwards a team to another project", async () => {
  const api = createFakeHubApi({ state: { projects: [makeProject(), makeProject({ id: "next" })] } });
  const get = api.getBoard;
  let release!: () => void;
  const wait = new Promise<void>(resolve => { release = resolve; });
  api.getBoard = async (id, query) => {
    const page = await get(id, query);
    if (query.cursor) {
      await wait;
      return { ...page, items: [{ ...page.items[0]!, id: "late", title: "Late private card" }] };
    }
    return { ...page, project_id: id, has_more: !!query.team_id, next_cursor: query.team_id ? "next" : undefined };
  };
  const view = render(<HubModule api={api} preferencesCache={cache} selectedProjectId={PROJECT_ID} />);
  await screen.findByText("Add receipt PDF export");
  select(TEAM_ID);
  fireEvent.click(await screen.findByRole("button", { name: "Load more" }));
  expect(api.calls.filter(c => c.method === "getBoard").at(-1)?.args[1]).toMatchObject({ cursor: "next", team_id: TEAM_ID });
  select("");
  await act(async () => { release(); });
  expect(screen.queryByText("Late private card")).toBeNull();
  select(TEAM_ID);
  view.rerender(<HubModule api={api} preferencesCache={cache} selectedProjectId="next" />);
  await waitFor(() => expect(api.calls.some(c => c.method === "getBoard" && c.args[0] === "next")).toBe(true));
  for (const call of api.calls.filter(c => c.method === "getBoard" && c.args[0] === "next")) {
    expect(call.args[1]).not.toHaveProperty("team_id");
  }
});
