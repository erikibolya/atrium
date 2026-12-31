import { QueryClient } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it, onTestFinished } from "vitest";
import { RealtimeStreamClient } from "../src/lib/events/client";
import { createRealtimeQueryBridge, queryKeys } from "../src/lib/events/reconcile";
import { HubModule } from "../src/modules/hub";
import { HubApiError } from "../src/modules/hub/types";
import { createFakeHubApi, makeTeam, PROJECT_ID, TEAM_ID } from "./p6_03_fakes";

const filter = () => screen.getByRole("combobox", { name: "Team filter" });
const card = "Add receipt PDF export";
const teams = (project: string) => [...queryKeys.roster(project), "teams"];

async function setup() {
  const api = createFakeHubApi();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
  const bridge = createRealtimeQueryBridge(client);
  function connect(streamKey: string, path: string) {
    let chunk!: (frame: string) => void;
    const stream = new RealtimeStreamClient({
      profileId: "test", streamKey, path,
      snapshot: { fetch: async () => ({ snapshot: null, asOfSeq: 1 }), apply: () => {} },
      transport: { async open(_, handlers) {
        chunk = frame => handlers.onChunk(frame);
        return () => {};
      } },
      onEvent: event => bridge.apply(event),
    });
    stream.start();
    onTestFinished(() => stream.stop());
    return (frame: string) => chunk(frame);
  }
  const account = connect("account", "/api/v1/me/events");
  const projectStream = connect(`project:${PROJECT_ID}`, `/api/v1/projects/${PROJECT_ID}/events`);
  render(<HubModule api={api} queryClient={client} selectedProjectId={PROJECT_ID}
    preferencesCache={{ load: () => null, save: () => {}, clear: () => {} }} />);
  await screen.findByText(card);
  fireEvent.change(filter(), { target: { value: TEAM_ID } });
  await screen.findByText(card);
  expect(filter()).toHaveDisplayValue("Development");
  const send = async (seq: number, type: string, project = PROJECT_ID, id = TEAM_ID) => {
    const event = {
      id: `event-${seq}`, seq, stream_id: `project:${project}`, type, version: 1,
      project_id: project, occurred_at: "2026-12-14T12:00:00Z", actor: { kind: "user", id: "another" },
      resource: { kind: "team", id, revision: type === "team.deleted" ? undefined : seq },
      payload: { team_id: id, name: "Untrusted", project_id: PROJECT_ID, is_default: true },
    };
    const frame = `id: ${seq}\nevent: ${type}\ndata: ${JSON.stringify(event)}\n\n`;
    await act(async () => account(frame));
    if (project === PROJECT_ID) await act(async () => projectStream(frame));
  };
  const reads = () => api.calls.filter(c => c.method === "listTeams").map(c => c.args[0]);
  return { api, client, send, reads };
}

it("refreshes only the affected directory from REST and keeps the selected ID across changes", async () => {
  const { api, client, send, reads } = await setup();
  const otherKey = [...teams("other"), "scope"];
  client.setQueryData(otherKey, []);
  await send(2, "team.updated", "other", "other-team");
  expect(reads()).toEqual([PROJECT_ID]);
  expect(filter()).toHaveValue(TEAM_ID);
  expect(client.getQueryState(otherKey)?.isInvalidated).toBe(true);
  client.setQueryData(otherKey, []);

  const renamed = makeTeam({ name: "Platform", revision: 3 });
  api.state.teams = [renamed];
  await send(3, "team.updated");
  await waitFor(() => expect(filter()).toHaveDisplayValue("Platform"));
  expect(filter()).toHaveValue(TEAM_ID);
  expect(JSON.stringify(client.getQueriesData({ queryKey: teams(PROJECT_ID) }))).not.toMatch(/Development|Untrusted/);
  await send(3, "team.updated");
  expect(reads()).toEqual([PROJECT_ID, PROJECT_ID]);

  api.state.teams = [{ ...renamed, archived_at: "2026-12-14T12:00:00Z", revision: 4 }];
  await send(4, "team.archived");
  await waitFor(() => expect(filter()).toHaveDisplayValue(/Platform.*Archived/));
  api.state.teams = [{ ...renamed, revision: 5 }];
  await send(5, "team.restored");
  await waitFor(() => expect(filter()).toHaveDisplayValue("Platform"));
  const qa = makeTeam({ id: "qa", name: "Quality", slug: "quality", is_default: false });
  api.state.teams.push(qa);
  await send(6, "team.created", PROJECT_ID, qa.id);
  await screen.findByRole("option", { name: "Quality" });
  api.state.teams = [{ ...renamed, is_default: false }, { ...qa, is_default: true }];
  await send(7, "team.default_changed", PROJECT_ID, qa.id);
  expect(client.getQueriesData({ queryKey: teams(PROJECT_ID) })[0]?.[1]).toEqual(api.state.teams);
  expect(filter()).toHaveValue(TEAM_ID);
  expect(client.getQueryState(otherKey)?.isInvalidated).toBe(false);
  expect(reads()).toEqual(Array(6).fill(PROJECT_ID));
});

it.each(["deleted", "denied"])("blocks the selected team after a remote change (%s) without widening", async mode => {
  const { api, client, send, reads } = await setup();
  const boards = () => api.calls.filter(c => c.method === "getBoard");
  const before = boards().length;
  api.state.teams = [makeTeam({ id: "qa", name: "Quality" })];
  if (mode === "denied") {
    api.listTeams = async () => { throw new HubApiError(403, { code: "forbidden" }); };
  }
  await send(2, mode === "deleted" ? "team.deleted" : "team.updated");
  // Deletion carries no resource revision: only the shared bridge can deduplicate it.
  if (mode === "deleted") expect(reads()).toEqual([PROJECT_ID, PROJECT_ID]);
  await waitFor(() => expect(filter()).toHaveAccessibleDescription(mode === "deleted"
    ? /Selected team is unavailable/ : /Could not load accessible teams/));
  expect(filter()).toHaveValue("unavailable");
  expect(screen.queryByText(card)).toBeNull();
  expect(screen.queryByRole("option", { name: /Development|Untrusted/ })).toBeNull();
  expect(JSON.stringify(client.getQueriesData({ queryKey: teams(PROJECT_ID) }))).not.toMatch(/Development|Untrusted/);
  await waitFor(() => expect(JSON.stringify(client.getQueriesData({ queryKey: queryKeys.board(PROJECT_ID) })))
    .not.toContain(card));
  for (const call of boards().slice(before)) expect(call.args[1]).toMatchObject({ team_id: TEAM_ID });
});
