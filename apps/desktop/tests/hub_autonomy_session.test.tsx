import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { AutonomyPanel } from "../src/modules/hub/AutonomyPanel";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { derivePermissions } from "../src/modules/hub/permissions";
import { HubApiError } from "../src/modules/hub/types";
import {
  createFakeHubApi, makeAutonomyFeature, makeAutonomyReport, makeAutonomySession,
  makeSession, PROJECT_ID, RUN_ID, SESSION_ID, TASK_ID,
} from "./p6_03_fakes";

const other = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9abc";
const button = (attribute: string) =>
  document.querySelector<HTMLButtonElement>(`[data-autonomy-${attribute}]`)!;

async function setup(scopes?: string[], role: "member" | "manager" = "manager", readOnly = false, locale: "en" | "cs" = "en") {
  const user = userEvent.setup({ delay: null });
  const session = makeSession();
  session.available_projects[0]!.role = role;
  if (scopes) session.principal = {
    ...session.principal, kind: "pat", project_ids: [PROJECT_ID], scopes, read_only: readOnly,
  };
  const api = createFakeHubApi({ state: {
    session,
    autonomySessions: [makeAutonomySession(), makeAutonomySession({ id: other })],
    autonomyFeatures: [makeAutonomyFeature(), makeAutonomyFeature({ session_id: other, title: "Other feature" })],
    autonomyReports: [makeAutonomyReport({ content_hash: "first hash" }),
      makeAutonomyReport({ session_id: other, id: other, content_hash: "second hash" })],
  } });
  render(<HubI18nProvider locale={locale}>
    <AutonomyPanel api={api} projectId={PROJECT_ID} reviewPolicy="human_approval"
      permissions={derivePermissions(session, { id: PROJECT_ID, status: "active" })} />
  </HubI18nProvider>);
  const open = async (id = SESSION_ID) => {
    const selector = `session-open="${id}"`;
    await waitFor(() => expect(button(selector)).toBeVisible());
    await user.click(button(selector));
  };
  return { api, user, open };
}

it.each(["detail", "features", "report"])("ignores late %s after switching sessions", async phase => {
  const { api, user, open } = await setup();
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  const get = api.getAutonomySession;
  const list = api.listAutonomySessionFeatures;
  const report = api.getAutonomyReport;
  api.getAutonomySession = async (...args) => {
    const result = await get(...args);
    if (args[1] === SESSION_ID && phase === "detail") await gate;
    if (phase === "features") delete result.features;
    return result;
  };
  api.listAutonomySessionFeatures = async (...args) => {
    const result = await list(...args);
    if (args[1] === SESSION_ID) await gate;
    return result;
  };
  api.getAutonomyReport = async (...args) => {
    const result = await report(...args);
    if (args[1] === SESSION_ID) await gate;
    return result;
  };
  await open();
  if (phase === "report") await user.click(button("load-report"));
  await user.keyboard("{Escape}");
  await open(other);
  await screen.findByText("Other feature");
  expect(button("load-report")).toBeEnabled();
  await user.click(button("load-report"));
  await screen.findByText("second hash");
  await act(async () => { release(); });
  expect(screen.getByText("Other feature")).toBeVisible();
  expect(screen.getByText("second hash")).toBeVisible();
  await user.click(button("report-reviewed-submit"));
  expect(api.calls.find(c => c.method === "markAutonomyReportReviewed")?.args.slice(0, 2))
    .toEqual([PROJECT_ID, other]);
});

it("retries missing inline features after a read failure and accepts an empty list", async () => {
  const { api, user, open } = await setup();
  const get = api.getAutonomySession;
  api.getAutonomySession = async (...args) => ({ ...await get(...args), features: undefined });
  const list = vi.spyOn(api, "listAutonomySessionFeatures")
    .mockRejectedValueOnce(new HubApiError(403, { code: "forbidden" }))
    .mockResolvedValueOnce({ items: [] });
  await open();
  expect(screen.queryByText(/No autonomy-linked/)).toBeNull();
  expect(screen.getByRole("alert")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Retry" }));
  expect(await screen.findByText(/No autonomy-linked/)).toBeVisible();
  expect(list.mock.calls).toEqual([[PROJECT_ID, SESSION_ID], [PROJECT_ID, SESSION_ID]]);
  expect(screen.queryByRole("alert")).toBeNull();
});

it("removes a stale report on read failure and retries only the report", async () => {
  const { api, user, open } = await setup();
  await open();
  await user.click(button("load-report"));
  expect(await screen.findByText("first hash")).toBeVisible();
  vi.spyOn(api, "getAutonomyReport").mockRejectedValueOnce(new HubApiError(500, { code: "internal_error" }));
  await user.click(button("load-report"));
  expect(screen.getByRole("alert")).toBeVisible();
  expect(button("report-reviewed-submit")).toBeNull();
  await user.click(button("load-report"));
  expect(await screen.findByText("first hash")).toBeVisible();
  expect(api.getAutonomyReport).toHaveBeenLastCalledWith(PROJECT_ID, SESSION_ID);
  expect(api.calls.filter(c => c.method === "getAutonomySession")).toHaveLength(1);
});

it("invalidates the old decision on 409 and requires fresh confirmation for the new run", async () => {
  const { api, user, open } = await setup();
  const decide = vi.spyOn(api, "decideAutonomyFeature")
    .mockRejectedValueOnce(new HubApiError(409, { code: "conflict" }));
  await open();
  await user.click(button("feature-approve"));
  api.state.autonomyFeatures[0] = makeAutonomyFeature({ run_id: other, verify_command: "new verify" });
  await user.click(button("feature-decision-confirm"));
  expect(button("feature-decision-confirm")).toBeNull();
  expect(screen.getByRole("alert")).toBeVisible();
  expect(button("feature-approve")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Retry" }));
  expect(await screen.findByText("new verify")).toBeVisible();
  expect(decide).toHaveBeenCalledTimes(1);
  await user.click(button("feature-approve"));
  await user.click(button("feature-decision-confirm"));
  expect(decide.mock.calls).toEqual([RUN_ID, other].map(run_id =>
    [PROJECT_ID, SESSION_ID, TASK_ID, { decision: "approve", run_id }]));
  await waitFor(() => expect(button("feature-approve")).toBeNull());
});

it.each([["project:write"], ["task:review"]])("requires both permissions for a manager PAT with %s", async scope => {
  const { api, open } = await setup([scope]);
  await open();
  expect(await screen.findByText("cargo test")).toBeVisible();
  for (const action of ["approve", "reject", "request-changes"]) expect(button(`feature-${action}`)).toBeNull();
  expect(api.calls.some(c => c.method === "decideAutonomyFeature")).toBe(false);
});

const allScopes = ["project:read", "project:write", "task:review"];
it.each([
  [undefined, false, true],
  [allScopes, false, true],
  [allScopes, true, false],
  [["project:read", "task:review"], false, false],
  [["project:read", "project:write"], false, false],
] as const)("autonomy member permissions: %j readOnly=%s", async (scopes, readOnly, allowed) => {
  const { api, user, open } = await setup(scopes && [...scopes], "member", readOnly);
  await open();
  await user.click(button("load-report"));
  expect(screen.getByText("first hash")).toBeVisible();
  expect(button("report-reviewed-submit")).toBeNull();
  expect(button("regenerate-report")).toBeNull();
  expect(button("stop-session")).toBeNull();
  if (allowed) {
    await user.click(button("feature-approve"));
    await user.click(button("feature-decision-confirm"));
  } else {
    expect(button("feature-approve")).toBeNull();
  }
  expect(api.calls.filter(c => c.method === "decideAutonomyFeature").map(c => c.args))
    .toEqual(allowed ? [[PROJECT_ID, SESSION_ID, TASK_ID, { decision: "approve", run_id: RUN_ID }]] : []);
});

it("autonomy denies a manager PAT without project read", async () => {
  const { open } = await setup(["project:write", "task:review"]);
  await open();
  expect(screen.getByText("cargo test")).toBeVisible();
  expect(button("feature-approve")).toBeNull();
});

it("autonomy reaches feature 201 and decides its own run without dropping the first page", async () => {
  const { api, open } = await setup(undefined, "manager", false, "cs");
  api.state.autonomyFeatures = Array.from({ length: 201 }, (_, i) =>
    makeAutonomyFeature({ title: `Card ${i + 1}`, task_id: `task-${i}`, run_id: `run-${i}`,
      can_decide: i === 200, verify_command: undefined, verify_exit_code: undefined }));
  await open();
  expect(screen.queryByText("Card 201")).toBeNull();
  expect(document.querySelectorAll("[data-autonomy-feature]")).toHaveLength(200);
  await act(async () => { fireEvent.click(screen.getByText("Načíst další")); });
  expect(screen.getByText("Card 201")).toBeVisible();
  expect(screen.getByText("Card 1")).toBeVisible();
  expect(screen.queryByText("Načíst další")).toBeNull();
  await act(async () => { fireEvent.click(button("feature-approve")); });
  await act(async () => { fireEvent.click(button("feature-decision-confirm")); });
  expect(api.calls.find(c => c.method === "decideAutonomyFeature")?.args)
    .toEqual([PROJECT_ID, SESSION_ID, "task-200", { decision: "approve", run_id: "run-200" }]);
  expect(document.querySelectorAll("[data-autonomy-feature]")).toHaveLength(201);
});

const second = makeAutonomyFeature({ task_id: "second", title: "Second" });
it("autonomy fallback preserves cards and retries the same cursor on failure or a cursor cycle", async () => {
  const { api, open, user } = await setup();
  vi.spyOn(api, "getAutonomySession").mockResolvedValue(makeAutonomySession());
  const page = vi.spyOn(api, "listAutonomySessionFeatures")
    .mockResolvedValueOnce({ items: [makeAutonomyFeature()], has_more: true, next_cursor: "a" })
    .mockRejectedValueOnce(new HubApiError(500, { code: "internal_error" }))
    .mockResolvedValueOnce({ items: [second], has_more: true, next_cursor: "b" })
    .mockResolvedValueOnce({ items: [makeAutonomyFeature({ task_id: "third", title: "Third" })], has_more: true, next_cursor: "a" })
    .mockResolvedValueOnce({ items: [], has_more: false });
  await open();
  await user.click(screen.getByText("Load more"));
  expect(screen.getByRole("alert")).toBeVisible();
  expect(within(screen.getByRole("dialog")).getByText("Add retry metrics")).toBeVisible();
  await user.click(screen.getByText("Retry"));
  expect(screen.getByText("Second")).toBeVisible();
  await user.click(screen.getByText("Load more"));
  expect(screen.getByRole("alert")).toBeVisible();
  expect(screen.queryByText("Third")).toBeNull();
  await user.click(screen.getByText("Retry"));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.queryByText("Load more")).toBeNull();
  expect(document.querySelectorAll("[data-autonomy-feature]")).toHaveLength(2);
  expect(page.mock.calls.map(args => args[2])).toEqual([undefined, "a", "a", "b", "b"]);
});

it("autonomy rejects invalid pages without replacing prior cards", async () => {
  const { api, open, user } = await setup();
  vi.spyOn(api, "getAutonomySession").mockResolvedValue(makeAutonomySession({
    features: [makeAutonomyFeature()], features_next_cursor: "next",
  }));
  const page = vi.spyOn(api, "listAutonomySessionFeatures");
  await open();
  for (const bad of [
    { items: [makeAutonomyFeature({ session_id: other, task_id: "foreign" })] },
    { items: [makeAutonomyFeature()] }, { items: [second, second] },
    { items: [second], has_more: true }, { items: [second], has_more: true, next_cursor: "next" },
    { items: [], has_more: true, next_cursor: "another" },
    { items: [second], has_more: false, next_cursor: "unexpected" },
  ]) {
    page.mockResolvedValueOnce(bad);
    await user.click(screen.getByText(/^(Load more|Retry)$/));
    expect(screen.getByRole("alert")).toBeVisible();
    expect(document.querySelectorAll("[data-autonomy-feature]")).toHaveLength(1);
    expect(within(screen.getByRole("dialog")).getByText("Add retry metrics")).toBeVisible();
    expect(page).toHaveBeenLastCalledWith(PROJECT_ID, SESSION_ID, "next");
  }
});

it("autonomy discards a late page after switching sessions", async () => {
  const { api, open, user } = await setup();
  vi.spyOn(api, "getAutonomySession").mockResolvedValueOnce(makeAutonomySession({
    features: [makeAutonomyFeature()], features_next_cursor: "next",
  }));
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  vi.spyOn(api, "listAutonomySessionFeatures").mockImplementationOnce(async () => {
    await gate;
    return { items: [second], has_more: false };
  });
  await open();
  await user.click(screen.getByText("Load more"));
  await user.keyboard("{Escape}");
  await open(other);
  await act(async () => { release(); });
  expect(screen.getByText("Other feature")).toBeVisible();
  expect(screen.queryByText("Second")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("autonomy rejects an invalid inline cursor and refetches the session on retry", async () => {
  const { api, open, user } = await setup();
  const get = vi.spyOn(api, "getAutonomySession").mockResolvedValueOnce(makeAutonomySession({
    features: [makeAutonomyFeature()], features_next_cursor: "  ",
  }));
  await open();
  expect(screen.getByRole("alert")).toBeVisible();
  expect(button("feature-approve")).toBeNull();
  await user.click(screen.getByText("Retry"));
  expect(await within(screen.getByRole("dialog")).findByText("Add retry metrics")).toBeVisible();
  expect(get.mock.calls).toEqual([[PROJECT_ID, SESSION_ID], [PROJECT_ID, SESSION_ID]]);
});

it("autonomy review conflict requires reading the current report before resubmission", async () => {
  const { api, open, user } = await setup();
  await open();
  await user.click(button("load-report"));
  api.state.autonomyReports.push(makeAutonomyReport({ id: "latest", version: 3, content_hash: "updated" }));
  await user.click(button("report-reviewed-submit"));
  expect(screen.getByRole("alert")).toBeVisible();
  expect(button("report-reviewed-submit")).toBeNull();
  expect(api.state.autonomyReports.every(r => !r.reviewed_at)).toBe(true);
  await user.click(button("load-report"));
  expect(screen.getByText("updated")).toBeVisible();
  await user.click(button("report-reviewed-submit"));
  expect(api.calls.filter(c => c.method === "markAutonomyReportReviewed").map(c => c.args))
    .toEqual([1, 3].map(version => [PROJECT_ID, SESSION_ID, undefined, version]));
  expect(api.state.autonomyReports.at(-1)?.reviewed_at).toBeTruthy();
  expect(button("report-reviewed")).toBeVisible();
});

it.each([{ version: 2 }, { id: other }])("autonomy rejects a review receipt with mismatched %j", async mismatch => {
  const { api, open, user } = await setup();
  vi.spyOn(api, "markAutonomyReportReviewed").mockResolvedValueOnce(makeAutonomyReport({
    ...mismatch, reviewed_at: "2026-12-16T11:00:00.000Z",
  }));
  await open();
  await user.click(button("load-report"));
  await user.click(button("report-reviewed-submit"));
  expect(screen.getByRole("alert")).toBeVisible();
  expect(button("report-reviewed")).toBeNull();
  expect(button("report-reviewed-submit")).toBeNull();
  await user.click(button("load-report"));
  expect(button("report-reviewed-submit")).toBeEnabled();
});
