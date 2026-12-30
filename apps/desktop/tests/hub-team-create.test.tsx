import { QueryClient } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { queryKeys } from "../src/lib/events/reconcile";
import { HubModule } from "../src/modules/hub";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { TaskCreateDialog } from "../src/modules/hub/TaskCreateDialog";
import { HubApiError } from "../src/modules/hub/types";
import { createFakeHubApi, makeRole, makeSession, makeTeam, PROJECT_ID, TEAM_ID } from "./p6_03_fakes";

const qa = makeTeam({ id: "qa", name: "Quality", is_default: false });
const cache = { load: () => null, save: () => {}, clear: () => {} };
const pat = (scopes = ["project:read", "task:read", "task:write", "task:queue"]) => makeSession({
  principal: { ...makeSession().principal, kind: "pat", project_ids: [PROJECT_ID], scopes, read_only: false },
});

async function setup(teams = [makeTeam(), qa], session = makeSession(), unsupported = false) {
  const api = createFakeHubApi({ state: { teams, session, roles: [
    makeRole({ id: "specific", team_id: qa.id, name: "QA builder" }),
    makeRole({ id: "fallback", team_id: undefined, name: "Shared builder" }),
    makeRole({ id: "shared", team_id: undefined, key: "editor", name: "Shared editor" }),
    makeRole({ key: "private", name: "Development only" }),
  ] } });
  if (unsupported) api.listTeams = async () => { throw new HubApiError(404, { code: "not_found" }); };
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const user = userEvent.setup({ delay: null });
  render(<HubModule api={api} preferencesCache={cache} queryClient={client} />);
  await screen.findByText("Add receipt PDF export");
  const select = (value: string) => fireEvent.change(screen.getByLabelText("Team filter"), { target: { value } });
  const open = async () => {
    await user.click(screen.getByRole("button", { name: "New task" }));
    return within(await screen.findByRole("dialog", { name: "New task" }));
  };
  const refresh = async () => act(async () => { await client.invalidateQueries({ queryKey: queryKeys.roster(PROJECT_ID) }); });
  const writes = () => api.calls.filter(c => ["createTask", "createIntake"].includes(c.method));
  return { api, user, select, open, refresh, writes, client };
}

it.each(["Save to backlog", "Send to Aria"])("pins the selected team through %s", async name => {
  const { api, select, user, open, writes } = await setup();
  select(qa.id);
  const dialog = await open();
  expect(dialog.getByText("Target team: Quality")).toBeVisible();
  await user.type(dialog.getByLabelText("Message"), "Check checkout");
  if (name === "Send to Aria") {
    await user.upload(dialog.getByLabelText("Attach files"), new File(["sample"], "sample.txt", { type: "text/plain" }));
    expect(await dialog.findByText("sample.txt")).toBeVisible();
    await waitFor(() => expect(dialog.getByRole("button", { name })).toBeEnabled());
  }
  await user.click(dialog.getByRole("button", { name }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(writes().map(c => c.args[1])).toEqual([expect.objectContaining({ team_id: qa.id })]);
  expect(api.state.board.items[0]?.title).toBe("Check checkout");
  if (name === "Send to Aria") expect(api.state.artifacts[0]?.filename).toBe("sample.txt");
});

it("offers shared and target roles with team overrides and a fixed destination", async () => {
  const { select, open, user, writes } = await setup();
  select(qa.id);
  const dialog = await open();
  await user.click(dialog.getByRole("button", { name: "Advanced" }));
  const role = dialog.getByLabelText("Role");
  expect(role).toHaveTextContent("QA builder");
  expect(role).toHaveTextContent("Shared editor");
  expect(role).not.toHaveTextContent(/Development only|Shared builder/);
  await user.selectOptions(role, "programmer");
  await user.type(dialog.getByLabelText("Message"), "Direct");
  await user.click(dialog.getByRole("button", { name: "Create task" }));
  expect(writes()[0]?.args[1]).toMatchObject({ team_id: qa.id, role_key: "programmer" });
});

const unavailableRole = () => new HubApiError(422, {
  code: "validation_failed", details: { issues: [
    { location: "body", path: "/role_key", code: "invalid_reference", message: "private server detail" },
  ] },
});

it.each(["createTask", "createIntake"] as const)("requires a fresh role choice after %s rejects a specialist", async method => {
  const { api, select, open, user } = await setup();
  select(qa.id);
  const dialog = await open();
  const advanced = dialog.getByRole("button", { name: "Advanced" });
  await user.click(advanced);
  await user.selectOptions(dialog.getByLabelText("Role"), "editor");
  await user.type(dialog.getByLabelText("Message"), "Keep this");
  await user.click(advanced);
  const send = dialog.getByTestId("hub-new-task-send");
  const backlog = method === "createTask";
  const submit = backlog ? dialog.getByRole("button", { name: "Save to backlog" }) : send;
  if (!backlog) {
    await user.upload(dialog.getByLabelText("Attach files"), new File(["sample"], "sample.txt", { type: "text/plain" }));
    await waitFor(() => expect(send).toBeEnabled());
  }
  const post = vi.spyOn(api, method).mockRejectedValueOnce(unavailableRole());
  const refresh = vi.spyOn(api, "listRoles");
  let resolve!: (roles: typeof api.state.roles) => void;
  refresh.mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  await user.click(submit);
  expect(await dialog.findByRole("alert")).toHaveTextContent(/role is no longer available/i);
  expect(dialog.queryByText(/private server detail/)).toBeNull();
  const role = dialog.getByLabelText("Role");
  expect(role).toBeDisabled();
  expect(role).not.toHaveTextContent(/Shared editor|QA builder/);
  expect(refresh).toHaveBeenCalledWith(PROJECT_ID);
  await act(async () => resolve([
    makeRole({ team_id: qa.id, key: "review", name: "QA review" }),
    makeRole({ team_id: qa.id, key: "disabled", status: "disabled" }),
    makeRole({ team_id: qa.id, key: "foreign", project_id: "other" }),
    makeRole({ team_id: TEAM_ID, key: "private" }),
  ]));
  expect(role).toHaveTextContent("QA review");
  expect(role).not.toHaveTextContent(/disabled|foreign|private/);
  expect(role).toHaveDisplayValue("Choose a role");
  expect(dialog.getByLabelText("Message")).toHaveValue("Keep this");
  expect(send).toBeDisabled();
  expect(submit).toBeDisabled();
  expect(post).toHaveBeenCalledTimes(1);
  await user.selectOptions(role, backlog ? "review" : "");
  expect(dialog.queryByRole("alert")).toBeNull();
  expect(post).toHaveBeenCalledTimes(1);
  await user.click(submit);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(post).toHaveBeenCalledTimes(2);
  const [first, second] = post.mock.calls;
  expect(first![2]).toBeTruthy();
  expect(second![2]).toBeTruthy();
  expect(second![2]).not.toBe(first![2]);
  expect(second![1]).toEqual({ ...first![1], role_key: backlog ? "review" : undefined });
  expect(api.state.board.items[0]?.title).toBe("Keep this");
  if (!backlog) expect(api.state.artifacts[0]?.filename).toBe("sample.txt");
});

it("keeps a locked audit in Czech and never offers Aria as its default", async () => {
  const api = createFakeHubApi();
  const user = userEvent.setup({ delay: null });
  api.failNext.createIntake = unavailableRole();
  render(<HubI18nProvider locale="cs">
    <TaskCreateDialog api={api} projectId={PROJECT_ID} canWrite canQueue lockKind="audit"
      target={{ mode: "selected", team: makeTeam() }} onClose={() => undefined} />
  </HubI18nProvider>);
  await user.click(screen.getByText("Pokročilé"));
  const role = screen.getByLabelText("Role");
  await user.selectOptions(role, await within(role).findByRole("option", { name: "Programmer (programmer)" }));
  expect(role).toHaveValue("programmer");
  await user.type(screen.getByLabelText("Zpráva"), "Revize");
  let resolve!: (roles: typeof api.state.roles) => void;
  vi.spyOn(api, "listRoles").mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  await user.click(screen.getByTestId("hub-new-task-send"));
  expect(await screen.findByRole("alert")).toHaveTextContent("Vybraná role už pro tento tým není dostupná");
  expect(screen.getByLabelText("Druh")).toBeDisabled();
  expect(role).toBeDisabled();
  expect(role).not.toHaveTextContent("Aria");
  expect(screen.getByTestId("hub-new-task-send")).toBeDisabled();
  await act(async () => resolve([makeRole({ key: "review", name: "Kontrola" })]));
  expect(role).toBeEnabled();
  expect(role).toHaveTextContent("Kontrola (review)");
  expect(role).not.toHaveTextContent(/Aria|Programmer/);
  expect(role).toHaveDisplayValue("Vyberte roli");
  expect(screen.getByTestId("hub-new-task-send")).toBeDisabled();
  await user.selectOptions(role, "");
  expect(role).toHaveDisplayValue("Výchozí role pro tento typ úkolu");
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByTestId("hub-new-task-send")).toBeEnabled();
  expect(api.calls.filter(c => c.method === "createIntake")).toHaveLength(1);
});

it.each(["attention", "approvals", "all"])("uses the visible default on %s", async tab => {
  const { select, open, user, writes } = await setup();
  if (tab !== "all") {
    select(qa.id);
    await user.click(document.querySelector(`[data-board-tab="${tab}"]`)!);
  }
  const dialog = await open();
  expect(dialog.getByText("Target team: Development (default)")).toBeVisible();
  await user.type(dialog.getByLabelText("Message"), "Project request");
  await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
  expect(writes()[0]?.args[1]).toMatchObject({ team_id: TEAM_ID });
});

it("requires a deliberate choice even for a PAT with a single active non-default team", async () => {
  const { open, user, writes } = await setup([qa], pat());
  const dialog = await open();
  expect(dialog.getByLabelText("Target team")).toHaveValue("");
  expect(dialog.getByLabelText("Message")).toBeDisabled();
  await user.selectOptions(dialog.getByLabelText("Target team"), qa.id);
  await user.type(dialog.getByLabelText("Message"), "QA only");
  await user.click(dialog.getByRole("button", { name: "Save to backlog" }));
  expect(writes()[0]?.args[1]).toMatchObject({ team_id: qa.id });
});

it.each([false, true])("discards private files and text after replacing a PAT (pending role refresh: %s)", async pending => {
  const { api, client, user, open, select, writes } = await setup([qa], pat());
  select(qa.id);
  const dialog = await open();
  await user.type(dialog.getByLabelText("Message"), "Private");
  await user.upload(dialog.getByLabelText("Attach files"), new File(["secret"], "secret.txt", { type: "text/plain" }));
  let resolve!: (roles: typeof api.state.roles) => void;
  if (pending) {
    await user.click(dialog.getByText("Advanced"));
    await user.selectOptions(dialog.getByLabelText("Role"), "editor");
    api.failNext.createIntake = unavailableRole();
    vi.spyOn(api, "listRoles").mockImplementationOnce(() => new Promise(done => { resolve = done; }));
    await user.click(dialog.getByTestId("hub-new-task-send"));
    expect(await dialog.findByRole("alert")).toHaveTextContent(/role is no longer available/i);
  }
  const replacement = pat();
  replacement.principal.token_id = "replacement";
  await act(async () => { client.setQueryData(queryKeys.access, replacement); });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await screen.findByLabelText("Team filter");
  if (pending) select(qa.id);
  const fresh = await open();
  if (pending) {
    await act(async () => resolve([makeRole({ team_id: qa.id, name: "Old account" })]));
    await user.click(fresh.getByText("Advanced"));
    expect(fresh.getByLabelText("Role")).not.toHaveTextContent("Old account");
  }
  expect(fresh.queryByText("secret.txt")).toBeNull();
  expect(fresh.getByLabelText("Message")).toHaveValue("");
  expect(writes()).toHaveLength(pending ? 1 : 0);
});

it("keeps local files but blocks submission after archiving a chosen team", async () => {
  const { api, user, open, refresh, writes } = await setup([qa, makeTeam({ is_default: false })]);
  const dialog = await open();
  await user.selectOptions(dialog.getByLabelText("Target team"), qa.id);
  await user.type(dialog.getByLabelText("Message"), "Private");
  await user.upload(dialog.getByLabelText("Attach files"), new File(["secret"], "secret.txt", { type: "text/plain" }));
  const send = dialog.getByRole("button", { name: "Send to Aria" });
  await waitFor(() => expect(send).toBeEnabled());
  api.state.teams = [{ ...qa, archived_at: new Date().toISOString() }, makeTeam()];
  await refresh();
  await waitFor(() => expect(send).toBeDisabled());
  expect(dialog.getByText("secret.txt")).toBeVisible();
  expect(dialog.getByText("Target team: Quality")).toBeVisible();
  expect(dialog.queryByLabelText("Target team")).toBeNull();
  expect(writes()).toHaveLength(0);
});

it.each(["archive", "revoke", "default"])("never retargets a draft on %s", async change => {
  const { api, select, open, user, refresh, writes } = await setup();
  if (change !== "default") select(qa.id);
  const dialog = await open();
  await user.type(dialog.getByLabelText("Message"), "Private");
  api.state.teams = change === "revoke" ? [makeTeam()] : change === "archive"
    ? [makeTeam(), { ...qa, archived_at: new Date().toISOString() }]
    : [makeTeam({ is_default: false }), { ...qa, is_default: true }];
  await refresh();
  if (change === "revoke") {
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("button", { name: "New task" })).toBeDisabled();
  } else {
    await waitFor(() => expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled());
    expect(dialog.getByLabelText("Message")).toHaveValue("Private");
    expect(dialog.getByRole("button", { name: "Save to backlog" })).toBeDisabled();
  }
  expect(writes()).toHaveLength(0);
});

it.each(["intake", "backlog", "role", "timeout", "gateway"])("locks both actions after uncertain %s", async mode => {
  const { api, select, open, user, writes } = await setup();
  select(qa.id);
  const dialog = await open();
  const intake = api.createIntake, task = api.createTask;
  api.createIntake = async (...args) => {
    const result = await intake(...args);
    if (mode === "timeout") throw new TypeError("fetch failed");
    if (mode === "gateway") throw new HubApiError(504);
    if (mode === "role") return { ...result, task: { ...result.task, role_key: "programmer" } };
    return { ...result, task: { ...result.task, team_id: undefined } };
  };
  api.createTask = async (...args) => ({ ...await task(...args), team_id: TEAM_ID });
  await user.type(dialog.getByLabelText("Message"), "Only once");
  await user.click(dialog.getByRole("button", { name: mode === "backlog" ? "Save to backlog" : "Send to Aria" }));
  expect(await dialog.findByRole("alert")).toHaveTextContent(/verify/);
  expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled();
  expect(dialog.getByRole("button", { name: "Save to backlog" })).toBeDisabled();
  expect(writes()).toHaveLength(1);
});

it("cannot check a submission after switching away from its original team and back", async () => {
  const { api, select, open, user, writes } = await setup();
  select(qa.id);
  const dialog = await open();
  api.failNext.createIntake = new HubApiError(504);
  let checks = 0;
  api.replayIntake = async () => { checks++; throw new HubApiError(404); };
  await user.type(dialog.getByLabelText("Message"), "Private");
  await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
  const check = await dialog.findByRole("button", { name: "Check submission" });
  select(TEAM_ID);
  select(qa.id);
  expect(dialog.getByLabelText("Message")).toHaveValue("");
  expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled();
  expect(dialog.getByRole("button", { name: "Save to backlog" })).toBeDisabled();
  await user.click(check);
  expect(checks).toBe(0);
  expect(writes()).toHaveLength(1);
});

it("keeps the original message blocked when the Board destination changes under the dialog", async () => {
  const { open, select, user, writes } = await setup();
  select(qa.id);
  const dialog = await open();
  await user.type(dialog.getByLabelText("Message"), "Private");
  select(TEAM_ID);
  expect(dialog.getByText("Target team: Quality")).toBeVisible();
  expect(dialog.getByLabelText("Message")).toHaveValue("Private");
  expect(dialog.getByRole("button", { name: "Send to Aria" })).toBeDisabled();
  expect(dialog.getByRole("button", { name: "Save to backlog" })).toBeDisabled();
  expect(writes()).toHaveLength(0);
});

it.each(["unsupported", "no read"])("preserves implicit routing and stops on a concealed 404 (%s)", async mode => {
  const { api, open, user, writes } = await setup([qa], mode === "unsupported" ? pat()
    : pat(["task:read", "task:write", "task:queue"]), mode === "unsupported");
  const dialog = await open();
  expect(dialog.getByText("Target team: Project default")).toBeVisible();
  if (mode === "no read") expect(api.calls.some(c => ["listTeams", "listRoles"].includes(c.method))).toBe(false);
  api.failNext.createIntake = new HubApiError(404, { code: "not_found" });
  await user.type(dialog.getByLabelText("Message"), "Implicit");
  await user.click(dialog.getByRole("button", { name: "Send to Aria" }));
  expect(await dialog.findByRole("alert")).toBeVisible();
  expect(dialog.getByRole("button", { name: "Save to backlog" })).toBeDisabled();
  expect(writes().map(c => c.args[1])).toEqual([{ message: "Implicit" }]);
});
