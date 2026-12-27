import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { queryKeys, RealtimeQueryBridge } from "../src/lib/events/reconcile";
import { ProjectSettingsDialog } from "../src/modules/hub/ProjectSettingsDialog";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { HubApiError, type ProjectView } from "../src/modules/hub/types";
import { createFakeHubApi, makeProject, makeSession, PROJECT_ID } from "./p6_03_fakes";

const replacement = makeProject({ id: "replacement", name: "Replacement", status: "archived" });
const hidden = makeProject({ id: "hidden", name: "Read-only archive", status: "archived" });

async function setup() {
  const project = makeProject();
  const session = makeSession();
  session.available_projects[0]!.role = "manager";
  session.available_projects.push({ ...replacement, role: "manager" }, { ...hidden, role: "viewer" });
  const api = createFakeHubApi({ state: { session, projects: [project, replacement, hidden] } });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const user = userEvent.setup({ delay: null });
  const close = vi.fn();
  const settings = (row = project, actor = session, open = true) => (
    <QueryClientProvider client={client}>
      <HubI18nProvider locale="en">
        <ProjectSettingsDialog api={api} project={row} open={open} onOpenChange={close}
          session={actor} />
      </HubI18nProvider>
    </QueryClientProvider>
  );
  const view = render(settings());
  const form = within(await screen.findByRole("dialog", { name: "Project settings" }));
  const name = form.getByLabelText("Project name");
  await user.clear(name);
  await user.type(name, "Local draft");
  return {
    user, api, form, client, project, close, name, session,
    change: (row?: ProjectView, actor = session, open = true) => view.rerender(settings(row, actor, open)),
  };
}

describe("Project settings draft and confirmation", () => {
  it("withdraws an open agent deletion after the manager loses permission", async () => {
    const { user, form, change, project, api } = await setup();
    await user.click(form.getByRole("tab", { name: "Roles & Agents" }));
    await user.click(await form.findByRole("button", { name: "Delete agent" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Delete this agent?" }));
    const confirm = dialog.getByRole("button", { name: "Delete agent" });
    expect(confirm).toBeEnabled();
    change(project, makeSession());
    if (confirm.isConnected) expect(confirm).toBeDisabled();
    expect(api.state.agents).toHaveLength(1);
    expect(api.calls.some(c => c.method === "deleteAgent")).toBe(false);
  });

  it.each(["role", "agent"])("keeps a %s draft read-only if the project changes while editing", async kind => {
    const { user, form, change, project, api } = await setup();
    await user.click(form.getByRole("tab", { name: "Roles & Agents" }));
    await user.click(await form.findByRole("button", { name: `New ${kind}` }));
    const dialog = within(await screen.findByRole("dialog", { name: `Create ${kind}` }));
    const input = dialog.getByLabelText(kind === "role" ? "Role name" : "Agent name");
    await user.type(input, "Local copy");
    const create = dialog.getByRole("button", { name: `Create ${kind}` });
    expect(create).toBeEnabled();
    change({ ...project, revision: project.revision + 1 });
    expect(create).toBeDisabled();
    expect(input).toHaveValue("Local copy");
    expect(api.calls.some(c => c.method === "createAgent" || c.method === "createRole")).toBe(false);
  });

  it("withdraws an open member removal when the manager loses permission", async () => {
    const {user, form, change, project, api} = await setup();
    await user.click(form.getByRole("tab", {name: "Members"}));
    await user.click(await form.findByRole("button", {name: "Remove member"}));
    const dialog = within(await screen.findByRole("dialog", {name: "Remove this member?"}));
    const confirm = dialog.getByRole("button", {name: "Remove member"});
    expect(confirm).toBeEnabled();
    change(project, makeSession());
    if (confirm.isConnected) expect(confirm).toBeDisabled();
    expect(api.state.memberships).toHaveLength(1);
    expect(api.calls.some(c => c.method === "removeMembership")).toBe(false);
  });

  it("refreshes members in the open settings tab without replacing the typed account", async () => {
    const {user, form, client, api} = await setup();
    await user.click(form.getByRole("tab", {name: "Members"}));
    expect(await form.findByRole("button", {name: "Remove member"})).toBeVisible();
    const input = form.getByLabelText("Account ID");
    await user.type(input, "unsubmitted");
    const [target] = api.state.memberships;
    api.state.memberships = [];
    const bridge = new RealtimeQueryBridge(client, {accountId: "another"});
    bridge.apply({
      id: "removed", seq: 2, version: 1, type: "membership.removed", project_id: PROJECT_ID,
      actor: {kind: "system", id: "system"}, stream_id: `project:${PROJECT_ID}`,
      occurred_at: "2026-12-16T10:00:00.000Z",
      payload: {account_id: target!.account_id, role: target!.role},
    });
    await waitFor(() => expect(form.queryByRole("button", {name: "Remove member"})).toBeNull());
    expect(input).toHaveValue("unsubmitted");
    expect(document.querySelector("[data-member-count]")).toHaveTextContent("0");
    expect(api.calls.filter(c => c.method === "listMemberships")).toHaveLength(2);
  });

  it("keeps the original fields through refresh and only edits the new revision after reopening", async () => {
    const { user, api, change, form, name, project } = await setup();
    const latest = { ...project, revision: 4, name: "Remote edit", settings: { untouched: true } };
    api.state.projects[0] = latest;
    change(latest);
    expect(name).toHaveValue("Local draft");
    const save = form.getByRole("button", { name: "Save project" });
    expect(save).toBeDisabled();
    expect(form.getByRole("alert")).toHaveTextContent(/project has changed/i);
    await user.click(save);
    expect(api.state.projects[0]).toEqual(latest);
    expect(api.calls.some(c => c.method === "updateProject")).toBe(false);
    change(latest, undefined, false);
    change(latest);
    const fresh = within(await screen.findByRole("dialog", { name: "Project settings" }));
    const input = fresh.getByLabelText("Project name");
    expect(input).toHaveValue("Remote edit");
    await user.type(input, " reviewed");
    await user.click(fresh.getByRole("button", { name: "Save project" }));
    expect(await fresh.findByText("Project settings saved")).toBeVisible();
    expect(api.state.projects[0]).toMatchObject({ name: "Remote edit reviewed", revision: 5, settings: { untouched: true } });
  });

  it.each([
    ["Archive project", "Archive this project?", "archiveProject"],
    ["Delete project", "Delete this project?", "deleteProject"],
    ["Delete permanently", "Permanently delete this project?", "permanentlyDeleteProject"],
  ])("blocks an already open %s confirmation on a new revision", async (label, title, action) => {
    const { user, api, change, form, project } = await setup();
    await user.click(form.getByRole("button", { name: label }));
    const dialog = within(await screen.findByRole("dialog", { name: title }));
    const confirmation = dialog.queryByLabelText("Type the exact name to confirm");
    if (confirmation) await user.type(confirmation, project.name);
    const button = dialog.getByRole("button", { name: label });
    expect(button).toBeEnabled();
    change({ ...project, revision: project.revision + 1 });
    expect(button).toBeDisabled();
    expect(dialog.getByText(/project has changed/i)).toBeVisible();
    if (confirmation) expect(confirmation).toHaveValue(project.name);
    await user.click(button);
    expect(api.calls.some(c => c.method === action)).toBe(false);
    expect(api.state.projects[0]).toEqual(project);
  });

  it("keeps the draft but disables all writes on demotion and discards it on identity change", async () => {
    const { form, name, change, session } = await setup();
    change(undefined, makeSession());
    expect(name).toHaveValue("Local draft");
    for (const label of ["Save project", "Archive project", "Delete project", "Delete permanently"]) {
      expect(form.getByRole("button", { name: label })).toBeDisabled();
    }
    change(undefined, { ...session, account: { ...session.account, id: "other-account" } });
    expect(screen.queryByDisplayValue("Local draft")).not.toBeInTheDocument();
  });

  it("discards a typed deletion when a different project with the same name is selected", async () => {
    const { user, form, change, project } = await setup();
    await user.click(form.getByRole("button", { name: "Delete permanently" }));
    await user.type(await screen.findByLabelText("Type the exact name to confirm"), project.name);
    change({ ...project, id: replacement.id });
    expect(screen.queryByRole("dialog", { name: "Permanently delete this project?" })).not.toBeInTheDocument();
    expect(screen.queryByDisplayValue("Local draft")).not.toBeInTheDocument();
  });

  it("keeps a denied save or revision conflict from being resubmitted before refreshing", async () => {
    const { user, form, name, api } = await setup();
    const submit = vi.spyOn(api, "updateProject").mockRejectedValueOnce(
      new HubApiError(409, { code: "revision_conflict", message: "Conflict", details: { revision: 4 } }),
    );
    const save = form.getByRole("button", { name: "Save project" });
    await user.click(save);
    expect(await form.findByRole("alert")).toHaveTextContent(/project has changed/i);
    expect(save).toBeDisabled();
    expect(name).toHaveValue("Local draft");
    await user.click(save);
    expect(submit).toHaveBeenCalledTimes(1);
    expect(api.state.projects[0]?.name).toBe("Checkout Revamp");
  });

  it.each(["wrong project", "wrong replacement", "not deleted", "access lost"] as const)(
    "keeps the typed confirmation and refuses another attempt on %s", async mismatch => {
      const { api, user, form, project, close, name } = await setup();
      const isolated = createFakeHubApi({ state: { projects: [project] } });
      const receipt = await isolated.permanentlyDeleteProject(project.id, {
        expected_revision: project.revision, confirmation: project.name,
      });
      const remove = vi.spyOn(api, "permanentlyDeleteProject").mockImplementation(async () => {
        if (mismatch === "access lost") throw new HubApiError(404, { code: "not_found" });
        return {
          ...receipt, project_id: mismatch === "wrong project" ? "another" : project.id,
          deleted: mismatch !== "not deleted",
          replacement_project_id: mismatch === "wrong replacement" ? hidden.id : undefined,
        };
      });
      await user.click(form.getByRole("button", { name: "Delete permanently" }));
      const dialog = within(await screen.findByRole("dialog", { name: "Permanently delete this project?" }));
      const field = dialog.getByLabelText("Type the exact name to confirm");
      await user.type(field, project.name);
      const submit = dialog.getByRole("button", { name: "Delete permanently" });
      await user.click(submit);
      expect(await dialog.findByRole("alert")).toBeVisible();
      expect(submit).toBeDisabled();
      expect(field).toHaveValue(project.name);
      expect(name).toHaveValue("Local draft");
      await user.click(submit);
      expect(remove).toHaveBeenCalledTimes(1);
      expect(close).not.toHaveBeenCalled();
      expect(api.state.projects[0]).toEqual(project);
    },
  );

  it("does not leave the project after deletion acknowledges another project", async () => {
    const { api, user, form, project, close } = await setup();
    api.deleteProject = async () => ({ deleted: true, project_id: "another" });
    await user.click(form.getByRole("button", { name: "Delete project" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Delete this project?" }));
    await user.click(dialog.getByRole("button", { name: "Delete project" }));
    expect(await form.findByRole("alert")).toBeVisible();
    expect(form.getByRole("button", { name: "Delete project" })).toBeDisabled();
    expect(close).not.toHaveBeenCalled();
    expect(api.state.projects[0]).toEqual(project);
  });

  it("does not revive an old draft or overwrite a later cache revision with a delayed save", async () => {
    const { user, form, client, change, api, project } = await setup();
    let respond!: (project: ProjectView) => void;
    api.updateProject = () => new Promise(resolve => { respond = resolve; });
    await user.click(form.getByRole("button", { name: "Save project" }));
    const latest = { ...project, revision: 5, name: "Later change" };
    client.setQueryData(queryKeys.projects, [latest]);
    change(latest, undefined, false);
    change(latest);
    await act(async () => { respond({ ...project, revision: 4, name: "Local draft" }); });
    expect(screen.getByLabelText("Project name")).toHaveValue("Later change");
    expect(client.getQueryData(queryKeys.projects)).toEqual([latest]);
    expect(screen.queryByText("Project settings saved")).not.toBeInTheDocument();
  });

  it("only offers manageable replacements and requires a fresh selection if one changes", async () => {
    const { user, api, form, client, project } = await setup();
    await user.click(form.getByRole("button", { name: "Delete permanently" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Permanently delete this project?" }));
    const select = await dialog.findByLabelText(/Replacement project/);
    expect(within(select).queryByRole("option", { name: /Read-only archive/ })).toBeNull();
    await user.selectOptions(select, replacement.id);
    await user.type(dialog.getByLabelText("Type the exact name to confirm"), project.name);
    const confirm = dialog.getByRole("button", { name: "Delete permanently" });
    expect(confirm).toBeEnabled();
    await act(async () => {
      client.setQueryData(queryKeys.projects, [project, { ...replacement, revision: 4 }]);
    });
    await waitFor(() => expect(confirm).toBeDisabled());
    await user.click(confirm);
    expect(api.state.projects[0]?.id).toBe(PROJECT_ID);
    expect(api.calls.some(c => c.method === "permanentlyDeleteProject")).toBe(false);
  });
});
