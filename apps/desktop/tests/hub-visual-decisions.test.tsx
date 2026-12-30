import { createHash, webcrypto } from "node:crypto";
import { QueryClient } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { queryKeys } from "../src/lib/events/reconcile";
import { AtriumApiClient } from "../src/lib/api/client";
import { createHubBridgeTransport } from "../src/app/runtime/module-clients";
import { HubModule, createHubApi } from "../src/modules/hub";
import { derivePermissions } from "../src/modules/hub/permissions";
import type { HubTransportRequest } from "../src/modules/hub/types";
import { createFakeHubApi, makePreferences, makeSession, makeTask, PROJECT_ID, TASK_ID } from "./p6_03_fakes";

const id = (n: number) => `0193b7a2-5c1e-7f30-9a44-2b8f1c6d000${n}`;
const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=", "base64");
const sha256 = `sha256:${createHash("sha256").update(png).digest("hex")}`;
const time = "2026-12-15T11:05:00Z";
const receipt = { round_id: id(3), project_id: PROJECT_ID, task_id: TASK_ID,
  actor_account_id: makeSession().account.id, acknowledgement_only: true, created_at: time };
function snapshot() {
  const rounds = [1, 2, 3].map(n => {
    const ref = { artifact_id: id(n + 3), kind: "screenshot", sha256 };
    return {
      id: id(n), project_id: PROJECT_ID, task_id: TASK_ID, schema_version: 1, capture_id: id(7),
      kind: n === 1 ? "intake" : "proof", status: "submitted", round_number: n,
      run_id: n > 1 ? id(8) : null, previous_round_id: n > 1 ? id(n - 1) : null,
      created_by: { id: id(9), kind: "user" }, created_at: time, annotations: [],
      is_original: n === 1, is_latest_proof: n === 3, artifacts: [ref],
      artifact_details: [{ ...ref, available: true, filename: `${n}.png`, mime: "image/png", size_bytes: png.length }],
    };
  });
  return {
    project_id: PROJECT_ID, task_id: TASK_ID, task: makeTask(), revision: 4, generated_at: time,
    chain_valid: true, has_original: true, has_proof: true, proof_is_evidence_only: true,
    requires_explicit_review_decision: true, automerge_permitted: false, latest_proof_confirmed: false,
    latest_proof_is_latest_round: true, needs_confirmation: true, rounds,
    original_round: rounds[0], latest_proof_round: rounds[2],
    original_artifacts: rounds[0]!.artifact_details, proof_artifacts: rounds[2]!.artifact_details,
    original_annotations: [], proof_annotations: [],
    annotation_diff: { original_count: 0, proof_count: 0, truncated: false, added_notes: [], removed_notes: [], persisting_notes: [] },
  };
}
afterEach(() => vi.unstubAllGlobals());

function setup(locale: "cs" | "en" = "en") {
  const api = createFakeHubApi({ state: { runs: [], preferences: makePreferences({ locale }) } });
  const cache = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const user = userEvent.setup();
  const view = snapshot();
  const posts: HubTransportRequest[] = [];
  const reply = vi.fn(async (request: HubTransportRequest) => {
    if (request.path.endsWith("/stop")) {
      api.state.task = makeTask({ revision: 5, status: "cancelled" });
      return { status: 200, ok: true, body: { task: api.state.task, replayed: false,
        cancelled_run_count: 0, cancelled_command_count: 0 } as unknown };
    }
    Object.assign(view, { latest_proof_confirmed: true, needs_confirmation: false,
      latest_confirmation: receipt, confirmations: [receipt] });
    return { status: 200, ok: true, body: { acknowledgement_only: true, confirmation: receipt } as unknown };
  });
  const wire = createHubApi(request => { posts.push(request); return reply(request); });
  api.stopTask = wire.stopTask;
  api.confirmProof = wire.confirmProof;
  vi.stubGlobal("crypto", webcrypto);
  let serial = 0;
  vi.stubGlobal("URL", Object.assign(class extends URL {}, {
    createObjectURL: () => `blob:proof-${++serial}`, revokeObjectURL: vi.fn(),
  }));
  const request = vi.fn(async (_method: string, path: string) => ({
    status: 200, data: path.endsWith("/visual-proof") ? view : {
      state: "available", project_id: PROJECT_ID, artifact_id: path.split("/")[4],
      mime: "image/png", size_bytes: png.length, sha256,
    },
  }));
  const client = { request, rawBinary: async () => ({ status: 200, preview_state: "available",
    body_base64: png.toString("base64"), content_type: "image/png" }) };
  const hub = (proof = client) => <HubModule queryClient={cache} api={api} initialProjectId={PROJECT_ID} initialTaskId={TASK_ID}
    locale={locale} proofClient={proof as unknown as AtriumApiClient} />;
  const rendered = render(hub());
  const open = async () => {
    await user.click(await screen.findByRole("button", { name: "Show visual proof" }));
    return screen.findByTestId("proof-image");
  };
  return { user, cache, api, posts, reply, view, request, open,
    changeClient: () => rendered.rerender(hub({ ...client })) };
}

it("stops a task with the keyboard and a required reason at the displayed revision", async () => {
  const { user, api, posts } = setup("cs");
  (await screen.findByRole("button", { name: "STOP" })).focus();
  await user.keyboard("{Enter}");
  const dialog = within(await screen.findByRole("dialog"));
  expect(dialog.getByRole("button", { name: "Zpět" })).toHaveFocus();
  const send = dialog.getByRole("button", { name: "Zastavit úkol" });
  expect(send).toBeDisabled();
  await user.type(dialog.getByRole("textbox"), "  Chybný vstup  ");
  send.focus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "cancelled"));
  expect(posts).toEqual([{ method: "POST", path: `/api/v1/tasks/${TASK_ID}/stop`,
    body: { reason: "Chybný vstup", expected_revision: 4 }, ifMatch: 'W/"4"' }]);
  expect(api.calls.filter(c => c.method === "getTask").length).toBeGreaterThan(1);
  expect(screen.queryByRole("button", { name: "STOP" })).toBeNull();
});

it("keeps ordinary cancellation in More task actions without offering two primary cancellations", async () => {
  const { user, posts } = setup();
  await screen.findByRole("button", { name: "STOP" });
  expect(screen.queryByRole("button", { name: "Cancel task" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "More task actions" }));
  await user.click(await screen.findByRole("menuitem", { name: "Cancel task" }));
  expect(await screen.findByRole("dialog", { name: "Cancel this task?" })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(posts).toHaveLength(0);
});

it("forwards the stop revision to the native proxy without retry keys or raw credentials", async () => {
  const request = vi.fn(async () => ({ status: 200, body: JSON.stringify({
    task: makeTask({ revision: 5, status: "cancelled" }), replayed: false,
    cancelled_command_count: 1, cancelled_run_count: 1,
  }), etag: 'W/"5"' }));
  const api = createHubApi(createHubBridgeTransport(new AtriumApiClient({ request }, () => "profile")));
  const body = { reason: "Wrong queue", expected_revision: 4 };
  await api.stopTask(TASK_ID, body);
  expect(request.mock.calls).toEqual([["profile", {
    method: "POST", path: `/api/v1/tasks/${TASK_ID}/stop`, body, if_match_revision: 4,
  }]]);
});

it("confirms only the rendered latest proof, then reads the saved acknowledgement", async () => {
  const { open, user, posts, view, request, api } = setup();
  const image = await open();
  const confirm = () => screen.queryByRole("button", { name: "Confirm proof" });
  expect(confirm()).toBeNull();
  fireEvent.load(image);
  await user.click(confirm()!);
  await user.keyboard("{Escape}");
  expect(confirm()).toHaveFocus();
  const history = screen.getByRole("combobox", { name: /round history/i });
  await user.selectOptions(history, id(2));
  fireEvent.load(await screen.findByTestId("proof-image"));
  expect(confirm()).toBeNull();
  await user.selectOptions(history, id(3));
  fireEvent.load(await screen.findByTestId("proof-image"));
  await user.click(confirm()!);
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByText(/does not change verification/)).toHaveTextContent(id(3));
  await user.type(dialog.getByRole("textbox"), "  OK  ");
  await user.click(dialog.getByRole("button", { name: "Confirm proof" }));
  await waitFor(() => expect(request.mock.calls.filter(([, path]) => path.endsWith("visual-proof"))).toHaveLength(2));
  fireEvent.load(await screen.findByTestId("proof-image"));
  expect(confirm()).toBeNull();
  expect(view.latest_proof_confirmed).toBe(true);
  expect(posts).toEqual([{ method: "POST", path: `/api/v1/tasks/${TASK_ID}/confirm`,
    body: { round_id: id(3), note: "OK" } }]);
  expect(api.calls.some(c => c.method === "submitReview")).toBe(false);
});

it.each([
  ["task:queue", true, false], ["task:write", true, false], ["run:cancel", true, false],
  ["run:write", true, true], ["capture:write", false, true], ["task:review", false, true],
  ["task:*", true, true], ["task:*:bad", false, false], ["task:read", false, false],
] as const)("checks PAT grant %s with project and account binding", (scope, stop, confirm) => {
  const s = makeSession();
  Object.assign(s.principal, { kind: "pat", project_ids: [PROJECT_ID], token_id: id(8), scopes: ["task:read", scope] });
  const access = () => derivePermissions(s, { id: PROJECT_ID, status: "active" }).visual;
  expect(access()).toMatchObject({ stop, confirm });
  s.principal.read_only = true;
  expect(access()?.stop).toBeFalsy();
  s.principal.read_only = false;
  s.principal.project_ids = [id(6)];
  expect(access()?.confirm).toBeFalsy();
  s.principal.project_ids = [PROJECT_ID];
  s.principal.account_id = id(7);
  expect(access()).toBeUndefined();
});

it("discards open drafts on revision, client and authority changes", async () => {
  const { user, cache, api, posts, changeClient } = setup();
  for (const change of [
    () => act(() => { cache.setQueryData(queryKeys.task(TASK_ID), makeTask({ revision: 5 })); }),
    changeClient,
    () => act(() => {
      const session = makeSession();
      session.available_projects[0]!.role = "tester";
      cache.setQueryData(queryKeys.access, session);
    }),
  ]) {
    await user.click(await screen.findByRole("button", { name: "STOP" }));
    await user.type(within(screen.getByRole("dialog")).getByRole("textbox"), "private");
    change();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  }
  expect(screen.queryByRole("button", { name: "STOP" })).toBeNull();
  expect(posts).toEqual([]);
  expect(api.state.task.status).toBe("backlog");
});

it.each([409, 200, 202])("refetches without replay after conflict or unverified STOP (%i)", async status => {
  const { user, reply, posts, api } = setup();
  reply.mockResolvedValueOnce({ status, ok: status !== 409, body: status === 409
    ? { error: { code: "revision_conflict", message: "private" } }
    : { task: makeTask({ status: "cancelled", revision: 5, project_id: status === 200 ? id(1) : PROJECT_ID }),
        replayed: false, cancelled_run_count: 0, cancelled_command_count: 0 } });
  await user.click(await screen.findByRole("button", { name: "STOP" }));
  const dialog = within(screen.getByRole("dialog"));
  await user.type(dialog.getByRole("textbox"), "stop");
  await user.click(dialog.getByRole("button", { name: "Stop task" }));
  await screen.findByText(status === 409 ? /changed elsewhere/ : /verify the server response/);
  await waitFor(() => expect(api.calls.filter(c => c.method === "getTask").length).toBeGreaterThan(1));
  expect(screen.queryByText(/private/)).toBeNull();
  expect(posts).toHaveLength(1);
  expect(document.querySelector("[data-task-status]")).toHaveAttribute("data-task-status", "backlog");
});

it.each(["viewer", "tester", "member", "manager", "owner", "admin"] as const)(
  "uses the RunAction matrix for %s and rejects archived projects", role => {
    const s = makeSession();
    if (role === "admin" || role === "owner") {
      s.account.global_role = s.principal.global_role = role;
      s.available_projects[0]!.role = undefined;
    } else s.available_projects[0]!.role = role;
    const allowed = role !== "viewer" && role !== "tester";
    expect(derivePermissions(s, { id: PROJECT_ID, status: "active" }).visual)
      .toMatchObject({ stop: allowed, confirm: allowed });
    expect(derivePermissions(s, { id: PROJECT_ID, status: "archived" }).visual).toBeUndefined();
    s.principal.kind = "agent_token";
    expect(derivePermissions(s, { id: PROJECT_ID, status: "active" }).visual).toBeUndefined();
  });

it.each(["newer revision", "superseded proof", "unavailable file", "decode error"])(
  "cannot confirm a proof with %s", async problem => {
    const { open, view, posts } = setup();
    if (problem === "newer revision") view.revision = view.task.revision = 5;
    if (problem === "superseded proof") {
      view.rounds.push({ ...view.rounds[2]!, kind: "revision", round_number: 4, id: id(9),
        previous_round_id: id(3), is_latest_proof: false, artifacts: [], artifact_details: [] });
      view.needs_confirmation = view.latest_proof_is_latest_round = false;
    }
    if (problem === "unavailable file") view.original_artifacts[0]!.available = false;
    const image = await open();
    fireEvent.load(image);
    if (problem === "decode error") {
      await screen.findByRole("button", { name: "Confirm proof" });
      fireEvent.error(image);
    }
    expect(screen.queryByRole("button", { name: "Confirm proof" })).toBeNull();
    expect(posts).toHaveLength(0);
  });

it.each([
  { actor_account_id: id(7) }, { task_id: id(6) }, { project_id: id(8) }, { round_id: id(2) },
  { acknowledgement_only: false }, { created_at: "invalid" },
])("rejects a mismatched receipt %j and refetches only reads", async override => {
  const { open, reply, posts, user, request } = setup();
  reply.mockResolvedValueOnce({ status: 200, ok: true, body: {
    confirmation: { ...receipt, ...override }, acknowledgement_only: true,
  } });
  fireEvent.load(await open());
  await user.click(await screen.findByRole("button", { name: "Confirm proof" }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Confirm proof" }));
  expect(await screen.findByText(/verify the server response/)).toBeVisible();
  expect(posts.map(p => p.body)).toEqual([{ round_id: id(3) }]);
  expect(request.mock.calls.filter(([, path]) => path.endsWith("visual-proof"))).toHaveLength(2);
  expect(screen.queryByText(/Visual proof confirmed for/)).toBeNull();
});

it("drops a pending confirmation after client replacement and never invalidates the new task", async () => {
  const { user, open, reply, posts, changeClient, api } = setup();
  let release!: () => void;
  reply.mockImplementationOnce(async () => {
    await new Promise<void>(resolve => { release = resolve; });
    return { status: 200, ok: true, body: { acknowledgement_only: true, confirmation: receipt } };
  });
  fireEvent.load(await open());
  await user.click(await screen.findByRole("button", { name: "Confirm proof" }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Confirm proof" }));
  const reads = () => api.calls.filter(c => c.method === "getTask").length;
  const before = reads();
  changeClient();
  await screen.findByTestId("proof-image");
  await act(async () => release());
  expect(screen.queryByText(/Visual proof confirmed for/)).toBeNull();
  expect(posts).toHaveLength(1);
  expect(reads()).toBe(before);
});

it("blocks stale authority after a denied write and refreshes the session", async () => {
  const { user, open, reply, posts, api } = setup();
  reply.mockResolvedValueOnce({ status: 403, ok: false, body: {
    error: { code: "insufficient_scope", message: "private" },
  } });
  fireEvent.load(await open());
  const reads = api.calls.filter(c => c.method === "getSession").length;
  await user.click(await screen.findByRole("button", { name: "Confirm proof" }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Confirm proof" }));
  await waitFor(() => expect(api.calls.filter(c => c.method === "getSession").length).toBeGreaterThan(reads));
  fireEvent.load(await screen.findByTestId("proof-image"));
  expect(screen.queryByRole("button", { name: "Confirm proof" })).toBeNull();
  expect(screen.queryByRole("button", { name: "STOP" })).toBeNull();
  expect(screen.queryByText(/private/)).toBeNull();
  expect(posts).toHaveLength(1);
});
