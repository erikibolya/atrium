import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import type { ApiResponse, AuthSessionView, ProxyRequest } from "../src/lib/runtime/types";
import {
  MODEL_DEFAULT_ROLE_KEYS,
  type InstanceModelDefaultsView,
  type RoleModelDefaults,
} from "../src/lib/models/model-defaults";
import { createFakeRuntime, createFakeSession } from "./helpers/fake-runtime";
import { settleWorkspaceImports } from "./helpers/workspace";

function jsonResponse(
  status: number,
  body: unknown,
  headers: Partial<ApiResponse> = {},
): ApiResponse {
  return {
    status,
    body: JSON.stringify(body),
    content_type: "application/json",
    ...headers,
  };
}

function errorResponse(status: number, code: string, message: string, details?: unknown) {
  return jsonResponse(status, {
    error: {
      code,
      message,
      request_id: "req-ai-models",
      retryable: status >= 500,
      ...(details === undefined ? {} : { details }),
    },
  });
}

function builtInDefaults(): RoleModelDefaults {
  return {
    orchestrator: { model: "openai/gpt-6.3-astra", variant: "high" },
    reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
    programmer: { model: "deepseek/deepseek-flash", variant: null },
    qa: { model: "deepseek/deepseek-flash", variant: null },
  };
}

function initialView(revision = 1): InstanceModelDefaultsView {
  return {
    schema_version: 1,
    revision,
    updated_at: "2026-12-23T10:00:00.000Z",
    roles: builtInDefaults(),
  };
}

function sessionFor(options: {
  globalRole?: "owner" | "admin" | "member";
  kind?: "session" | "pat";
  scopes?: string[];
  readOnly?: boolean;
} = {}): AuthSessionView {
  const base = createFakeSession();
  const globalRole = options.globalRole ?? "owner";
  return {
    ...base,
    account: { ...base.account, global_role: globalRole },
    principal: {
      ...base.principal,
      kind: options.kind ?? "session",
      global_role: globalRole,
      scopes: options.scopes ?? [],
      read_only: options.readOnly ?? false,
    },
  };
}

interface FakePutError {
  status: number;
  code: string;
  message: string;
  details?: unknown;
}

interface FakeModelBackendOptions {
  revision?: number;
  session?: AuthSessionView;
  putError?: FakePutError | null;
}

interface FakeProjectAgent {
  id: string;
  name: string;
  roleKey: string;
  model: string | null;
}

function createFakeModelBackend(options: FakeModelBackendOptions = {}) {
  let view = initialView(options.revision ?? 1);
  const session = options.session ?? sessionFor();
  let putError = options.putError ?? null;
  const projectId = "project-1";
  // Explicit per-project overrides live in separate backend state so tests can verify that
  // instance default mutations do not rewrite them and that inheritance resolves freshly.
  const projectRoleOverrides: Record<string, string | null> = {
    orchestrator: null,
    reviewer: null,
    programmer: "anthropic/claude-explicit#max",
    qa: null,
  };
  const projectAgents: FakeProjectAgent[] = [
    { id: "agent-aria", name: "Aria", roleKey: "orchestrator", model: null },
    { id: "agent-milo", name: "Milo", roleKey: "programmer", model: null },
    { id: "agent-vera", name: "Vera", roleKey: "programmer", model: "google/gemini-explicit" },
    { id: "agent-quinn", name: "Quinn", roleKey: "qa", model: null },
  ];
  const inheritedModel = (roleKey: keyof RoleModelDefaults): string => {
    const role = view.roles[roleKey];
    return role.variant ? `${role.model}#${role.variant}` : role.model;
  };
  const effectiveRoleModel = (roleKey: keyof RoleModelDefaults): string => {
    const override = projectRoleOverrides[roleKey];
    return override ?? inheritedModel(roleKey);
  };
  const effectiveAgentModel = (agent: FakeProjectAgent): string =>
    agent.model ?? effectiveRoleModel(agent.roleKey as keyof RoleModelDefaults);
  const roles = { ...view.roles };
  const handler = (request: ProxyRequest): ApiResponse => {
    const url = new URL(request.path, "http://localhost");
    if (request.method === "GET" && url.pathname === "/api/v1/projects") {
      return jsonResponse(200, { items: [], next_cursor: null, has_more: false });
    }
    if (request.method === "GET" && url.pathname === "/api/v1/auth/session") {
      return jsonResponse(200, session);
    }
    if (request.method === "GET" && url.pathname === "/api/v1/me/preferences") {
      return jsonResponse(200, {
        schema_version: 1,
        revision: 1,
        theme_id: "atrium-dark",
        density: "compact",
        locale: "en",
        layout: {},
        custom_themes: [],
      });
    }
    if (request.method === "GET" && url.pathname === "/api/v1/me/notifications/unread-count") {
      return jsonResponse(200, { unread_count: 0 });
    }
    if (request.method === "GET" && url.pathname === "/api/v1/me/notifications") {
      return jsonResponse(200, { items: [], next_cursor: null, has_more: false });
    }
    if (request.method === "GET" && url.pathname === "/api/v1/settings/model-defaults") {
      return jsonResponse(200, view, { etag: `W/"${view.revision}"` });
    }
    if (request.method === "PUT" && url.pathname === "/api/v1/settings/model-defaults") {
      if (putError) {
        const current = putError;
        putError = null;
        return errorResponse(current.status, current.code, current.message, current.details);
      }
      const body = request.body as {
        expected_revision?: number;
        roles?: RoleModelDefaults;
      };
      if (typeof body?.expected_revision !== "number" || !body.roles) {
        return errorResponse(
          422,
          "validation_failed",
          "Request validation failed.",
        );
      }
      if (body.expected_revision !== view.revision) {
        return errorResponse(
          409,
          "revision_conflict",
          "Resource revision does not match.",
          { revision: view.revision },
        );
      }
      const nextRoles = {} as RoleModelDefaults;
      for (const roleKey of MODEL_DEFAULT_ROLE_KEYS) {
        const role = body.roles[roleKey];
        nextRoles[roleKey] = { model: role.model, variant: role.variant ?? null };
      }
      view = {
        schema_version: 1,
        revision: view.revision + 1,
        updated_at: "2026-12-23T10:05:00.000Z",
        roles: nextRoles,
      };
      return jsonResponse(200, view, { etag: `W/"${view.revision}"` });
    }
    if (request.method === "GET" && url.pathname === `/api/v1/projects/${projectId}/roles`) {
      return jsonResponse(200, {
        items: MODEL_DEFAULT_ROLE_KEYS.map((roleKey) => {
          const override = projectRoleOverrides[roleKey];
          return {
            id: `${projectId}-role-${roleKey}`,
            project_id: projectId,
            key: roleKey,
            name: roleKey,
            is_system: false,
            status: "active",
            agent_name: roleKey,
            ...(override ? { model: override } : {}),
            effective_model: effectiveRoleModel(roleKey),
            prompt: "",
            permissions: {},
            agent_count: 0,
            revision: 1,
            created_at: "2026-12-23T09:00:00.000Z",
            updated_at: "2026-12-23T09:00:00.000Z",
          };
        }),
        next_cursor: null,
        has_more: false,
      });
    }
    if (request.method === "GET" && url.pathname === `/api/v1/projects/${projectId}/agents`) {
      return jsonResponse(200, {
        items: projectAgents.map((agent) => ({
          id: agent.id,
          project_id: projectId,
          role_key: agent.roleKey,
          name: agent.name,
          status: "active",
          system_managed: false,
          immutable: false,
          ...(agent.model ? { model: agent.model } : {}),
          effective_model: effectiveAgentModel(agent),
          config: {},
          revision: 1,
          created_at: "2026-12-23T09:00:00.000Z",
          updated_at: "2026-12-23T09:00:00.000Z",
        })),
        next_cursor: null,
        has_more: false,
      });
    }
    return errorResponse(404, "not_found", "Not found.");
  };
  return {
    handler,
    roles,
    session,
    getView: () => view,
    setView: (next: InstanceModelDefaultsView) => {
      view = next;
    },
    setPutError: (next: FakePutError | null) => {
      putError = next;
    },
  };
}

async function renderSettings(
  backend: ReturnType<typeof createFakeModelBackend>,
  options: {
    credentialKind?: "session" | "pat";
    locale?: "en" | "cs";
    openTab?: boolean;
  } = {},
) {
  const user = userEvent.setup({ delay: null });
  const fake = createFakeRuntime({
    initialAuth: "authenticated",
    credentialKind: options.credentialKind ?? "session",
    session: backend.session,
    apiHandler: backend.handler,
  });
  render(
    <App
      runtime={fake.runtime}
      initialSettings={fake.state.settings}
      locale={options.locale}
    />,
  );
  await settleWorkspaceImports();
  const navName = options.locale === "cs" ? /Moduly pracovního prostoru/ : "Workspace modules";
  await screen.findByRole("navigation", { name: navName });
  await user.click(
    screen.getByRole("button", {
      name: options.locale === "cs" ? "Účet: Erik Bolya" : "Account: Erik Bolya",
    }),
  );
  await user.click(
    await screen.findByRole("menuitem", {
      name: options.locale === "cs" ? "Nastavení" : "Settings",
    }),
  );
  const dialog = await screen.findByRole("dialog");
  const tabName = options.locale === "cs" ? "AI modely" : "AI Models";
  if (options.openTab !== false) {
    await user.click(within(dialog).getByRole("tab", { name: tabName }));
  }
  return { user, fake, dialog, tabName };
}

function modelSelects(dialog: HTMLElement) {
  return {
    orchestratorProvider: within(dialog).getByLabelText("Orchestrator provider"),
    orchestratorModel: within(dialog).getByLabelText("Orchestrator model"),
    orchestratorVariant: within(dialog).getByLabelText("Orchestrator variant"),
    reviewerModel: within(dialog).getByLabelText("Reviewer model"),
    reviewerVariant: within(dialog).getByLabelText("Reviewer variant"),
    programmerVariant: within(dialog).getByLabelText("Programmer variant"),
  };
}

describe("Settings → AI Models", () => {
  it("keeps edits on the General tab and refuses restart until they are explicitly saved", async () => {
    const backend = createFakeModelBackend();
    const { user, fake, dialog, tabName } = await renderSettings(backend);
    const ready = vi.spyOn(fake.runtime.native, "updaterReady");
    const variant = await within(dialog).findByLabelText("Orchestrator variant");
    await user.selectOptions(variant, "max");
    await user.click(within(dialog).getByRole("tab", { name: "General" }));
    expect(variant).not.toBeVisible();
    act(() => fake.emit("atrium://prepare-update", "before-save"));
    expect(await screen.findByText("Preparing to restart Atrium…")).toBeVisible();
    expect(ready).toHaveBeenCalledWith("before-save", false);
    expect(ready).not.toHaveBeenCalledWith("before-save", true);
    act(() => fake.emit("atrium://finish-update", "before-save"));
    await user.click(within(dialog).getByRole("tab", { name: tabName }));
    expect(await within(dialog).findByLabelText("Orchestrator variant")).toHaveValue("max");
    expect(backend.getView().roles.orchestrator.variant).toBe("high");
    await user.click(within(dialog).getByRole("button", { name: "Save default models" }));
    const confirm = await screen.findByRole("dialog", { name: "Save default role models?" });
    await user.click(within(confirm).getByRole("button", { name: "Save defaults" }));
    await within(dialog).findByText("Default models saved.");
    expect(backend.getView().roles.orchestrator.variant).toBe("max");
    act(() => fake.emit("atrium://prepare-update", "saved"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("saved", true));
    act(() => fake.emit("atrium://finish-update", "saved"));
  });

  it("selects provider, model and variant, explains impact, saves and reloads authoritative values after reopening", async () => {
    const backend = createFakeModelBackend();
    const { user, fake, dialog, tabName } = await renderSettings(backend);
    const selects = modelSelects(dialog);
    await waitFor(() => {
      expect(selects.orchestratorProvider).toHaveValue("openai");
    });
    expect(selects.orchestratorModel).toHaveValue("gpt-6.3-astra");
    expect(selects.orchestratorVariant).toHaveValue("high");
    expect(selects.programmerVariant).toHaveValue("");

    // Baseline project projections before saving: inherited roles/agents resolve the current
    // instance defaults, while explicit role/agent exceptions already win over them.
    const baselineRolesResponse = await fake.runtime.native.apiRequest(undefined, {
      method: "GET",
      path: "/api/v1/projects/project-1/roles",
    });
    const baselineRoles = JSON.parse(baselineRolesResponse.body).items as Array<
      Record<string, unknown>
    >;
    const baselineRole = (key: string) =>
      baselineRoles.find((item) => item.key === key) as Record<string, unknown>;
    expect(baselineRole("orchestrator")).not.toHaveProperty("model");
    expect(baselineRole("orchestrator")).toMatchObject({
      effective_model: "openai/gpt-6.3-astra#high",
    });
    expect(baselineRole("programmer")).toMatchObject({
      model: "anthropic/claude-explicit#max",
      effective_model: "anthropic/claude-explicit#max",
    });
    const baselineAgentsResponse = await fake.runtime.native.apiRequest(undefined, {
      method: "GET",
      path: "/api/v1/projects/project-1/agents",
    });
    const baselineAgents = JSON.parse(baselineAgentsResponse.body).items as Array<
      Record<string, unknown>
    >;
    const baselineAgent = (name: string) =>
      baselineAgents.find((item) => item.name === name) as Record<string, unknown>;
    expect(baselineAgent("Aria")).toMatchObject({
      effective_model: "openai/gpt-6.3-astra#high",
    });
    expect(baselineAgent("Vera")).toMatchObject({
      model: "google/gemini-explicit",
      effective_model: "google/gemini-explicit",
    });

    await user.selectOptions(selects.orchestratorProvider, "deepseek");
    expect(selects.orchestratorModel).toHaveValue("deepseek-flash");
    await user.selectOptions(selects.orchestratorModel, "deepseek-reasoner");
    await user.selectOptions(selects.orchestratorVariant, "max");

    await user.click(screen.getByRole("button", { name: "Save default models" }));
    const confirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    expect(
      within(confirm).getByText(
        "Projects without explicit role or agent model overrides inherit the new defaults.",
      ),
    ).toBeInTheDocument();
    expect(
      within(confirm).getByText(
        "Projects with explicit role or agent model overrides keep their existing exceptions unchanged.",
      ),
    ).toBeInTheDocument();
    expect(
      within(confirm).getByText(
        "Only the four instance-wide defaults are updated; existing project data is not rewritten.",
      ),
    ).toBeInTheDocument();
    // No write happens before the operator confirms the explained impact.
    expect(
      fake.calls.api.some(
        (call) =>
          call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
      ),
    ).toBe(false);

    await user.click(within(confirm).getByRole("button", { name: "Save defaults" }));
    await waitFor(() => {
      expect(backend.getView().revision).toBe(2);
    });
    const putCall = fake.calls.api.find(
      (call) => call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
    );
    expect(putCall?.body).toEqual({
      expected_revision: 1,
      roles: {
        orchestrator: { model: "deepseek/deepseek-reasoner", variant: "max" },
        reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
        programmer: { model: "deepseek/deepseek-flash", variant: null },
        qa: { model: "deepseek/deepseek-flash", variant: null },
      },
    });
    expect(await within(dialog).findByText("Default models saved.")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        /Explicit role and agent model exceptions are preserved/,
      ),
    ).toBeInTheDocument();

    // Read the persisted project projections after the save: explicit project role and agent
    // exceptions stay verbatim while non-overridden roles/agents inherit the new defaults.
    const projectRolesResponse = await fake.runtime.native.apiRequest(undefined, {
      method: "GET",
      path: "/api/v1/projects/project-1/roles",
    });
    const projectRoles = JSON.parse(projectRolesResponse.body).items as Array<
      Record<string, unknown>
    >;
    const roleByKey = (key: string) =>
      projectRoles.find((item) => item.key === key) as Record<string, unknown>;
    expect(roleByKey("programmer")).toMatchObject({
      model: "anthropic/claude-explicit#max",
      effective_model: "anthropic/claude-explicit#max",
    });
    expect(roleByKey("orchestrator")).not.toHaveProperty("model");
    expect(roleByKey("orchestrator")).toMatchObject({
      // Inherited default changed from the baseline openai/gpt-6.3-astra#high above.
      effective_model: "deepseek/deepseek-reasoner#max",
    });

    const projectAgentsResponse = await fake.runtime.native.apiRequest(undefined, {
      method: "GET",
      path: "/api/v1/projects/project-1/agents",
    });
    const projectAgents = JSON.parse(projectAgentsResponse.body).items as Array<
      Record<string, unknown>
    >;
    const agentByName = (name: string) =>
      projectAgents.find((item) => item.name === name) as Record<string, unknown>;
    expect(agentByName("Vera")).toMatchObject({
      model: "google/gemini-explicit",
      effective_model: "google/gemini-explicit",
    });
    // Milo has no per-agent override, so the explicit project role exception still wins over the
    // new instance default.
    expect(agentByName("Milo")).not.toHaveProperty("model");
    expect(agentByName("Milo")).toMatchObject({
      effective_model: "anthropic/claude-explicit#max",
    });
    expect(agentByName("Aria")).toMatchObject({
      effective_model: "deepseek/deepseek-reasoner#max",
    });

    const getCountAfterSave = fake.calls.api.filter(
      (call) =>
        call.method === "GET" && call.path === "/api/v1/settings/model-defaults",
    ).length;
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const reopened = await screen.findByRole("dialog");
    const reopenedTab = within(reopened).getByRole("tab", { name: tabName });
    if (reopenedTab.getAttribute("aria-selected") !== "true") {
      await user.click(reopenedTab);
    }
    await waitFor(() => {
      expect(within(reopened).getByLabelText("Orchestrator provider")).toHaveValue(
        "deepseek",
      );
    });
    expect(within(reopened).getByLabelText("Orchestrator model")).toHaveValue(
      "deepseek-reasoner",
    );
    expect(within(reopened).getByLabelText("Orchestrator variant")).toHaveValue("max");
    await waitFor(() => {
      const gets = fake.calls.api.filter(
        (call) =>
          call.method === "GET" && call.path === "/api/v1/settings/model-defaults",
      );
      expect(gets.length).toBeGreaterThan(getCountAfterSave);
    });
  });

  it.each([
    {
      name: "global member",
      options: { globalRole: "member" as const, kind: "session" as const },
      expected: /Only instance owners and admins can change default models/,
    },
    {
      name: "PAT without ops:admin scope",
      options: {
        globalRole: "owner" as const,
        kind: "pat" as const,
        scopes: ["project:read", "task:read"],
      },
      expected: /lacks the ops:admin scope/,
    },
    {
      name: "read-only PAT with ops:admin scope",
      options: {
        globalRole: "admin" as const,
        kind: "pat" as const,
        scopes: ["ops:admin"],
        readOnly: true,
      },
      expected: /Read-only tokens cannot change default models/,
    },
  ])("shows defaults read-only for a $name", async ({ options, expected }) => {
    const session = sessionFor(options);
    const backend = createFakeModelBackend({ session });
    const { fake, dialog } = await renderSettings(backend, {
      credentialKind: options.kind,
    });
    await waitFor(() => {
      expect(within(dialog).getByLabelText("Orchestrator provider")).toHaveValue("openai");
    });
    expect(
      within(dialog).getByText(expected, { selector: '[data-slot="model-defaults-permission"]' }),
    ).toBeInTheDocument();
    for (const select of Object.values(modelSelects(dialog))) {
      expect(select).toBeDisabled();
    }
    expect(
      within(dialog).queryByRole("button", { name: "Save default models" }),
    ).not.toBeInTheDocument();
    expect(
      fake.calls.api.some(
        (call) =>
          call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
      ),
    ).toBe(false);
  });

  it("keeps the draft and reports a save failure, including a server-side permission denial", async () => {
    const backend = createFakeModelBackend({
      putError: {
        status: 500,
        code: "internal_error",
        message: "Database unavailable.",
      },
    });
    const { user, fake, dialog } = await renderSettings(backend);
    const selects = modelSelects(dialog);
    await waitFor(() => {
      expect(selects.orchestratorVariant).toHaveValue("high");
    });
    await user.selectOptions(selects.orchestratorVariant, "low");
    await user.click(screen.getByRole("button", { name: "Save default models" }));
    const confirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    await user.click(within(confirm).getByRole("button", { name: "Save defaults" }));

    const errorBox = await waitFor(() => {
      const element = dialog.querySelector('[data-slot="model-defaults-error"]');
      expect(element).not.toBeNull();
      return element as HTMLElement;
    });
    expect(errorBox).toHaveAttribute("role", "alert");
    expect(errorBox).toHaveAttribute("data-error-code", "internal_error");
    expect(errorBox).toHaveTextContent("Default models could not be saved.");
    expect(selects.orchestratorVariant).toHaveValue("low");
    expect(backend.getView().revision).toBe(1);
    expect(backend.getView().roles.orchestrator.variant).toBe("high");
    expect(within(dialog).queryByText("Default models saved.")).not.toBeInTheDocument();

    backend.setPutError({
      status: 403,
      code: "forbidden",
      message: "Forbidden.",
    });
    await user.click(screen.getByRole("button", { name: "Save default models" }));
    const secondConfirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    await user.click(within(secondConfirm).getByRole("button", { name: "Save defaults" }));
    await waitFor(() => {
      expect(dialog.querySelector('[data-slot="model-defaults-error"]')).toHaveAttribute(
        "data-error-code",
        "forbidden",
      );
    });
    expect(dialog.querySelector('[data-slot="model-defaults-error"]')).toHaveTextContent(
      "You are not allowed to change default models.",
    );
    const puts = fake.calls.api.filter(
      (call) => call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
    );
    expect(puts).toHaveLength(2);
  });

  it("surfaces a revision conflict, preserves the draft and reloads the latest values", async () => {
    const backend = createFakeModelBackend({ revision: 1 });
    const { user, fake, dialog } = await renderSettings(backend);
    const selects = modelSelects(dialog);
    await waitFor(() => {
      expect(selects.orchestratorModel).toHaveValue("gpt-6.3-astra");
    });
    await user.selectOptions(selects.orchestratorProvider, "deepseek");
    await user.selectOptions(selects.orchestratorModel, "deepseek-reasoner");
    await user.selectOptions(selects.orchestratorVariant, "medium");

    // Another operator saves revision 2 before this draft is submitted.
    backend.setView({
      schema_version: 1,
      revision: 2,
      updated_at: "2026-12-23T10:03:00.000Z",
      roles: {
        orchestrator: { model: "openai/gpt-6.3-astra", variant: "high" },
        reviewer: { model: "anthropic/claude-sonnet-4-5", variant: "high" },
        programmer: { model: "deepseek/deepseek-flash", variant: null },
        qa: { model: "deepseek/deepseek-flash", variant: "low" },
      },
    });

    await user.click(screen.getByRole("button", { name: "Save default models" }));
    const confirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    await user.click(within(confirm).getByRole("button", { name: "Save defaults" }));

    const errorBox = await waitFor(() => {
      const element = dialog.querySelector('[data-slot="model-defaults-error"]');
      expect(element).not.toBeNull();
      return element as HTMLElement;
    });
    expect(errorBox).toHaveAttribute("data-error-code", "revision_conflict");
    expect(errorBox).toHaveTextContent(
      "The default models were changed by someone else. Reload the latest values before saving.",
    );
    // User draft is retained until they explicitly reload the newer revision.
    expect(selects.orchestratorModel).toHaveValue("deepseek-reasoner");
    expect(selects.orchestratorVariant).toHaveValue("medium");
    expect(backend.getView().revision).toBe(2);

    await user.click(within(dialog).getByRole("button", { name: "Load latest" }));
    await waitFor(() => {
      expect(selects.orchestratorModel).toHaveValue("gpt-6.3-astra");
    });
    expect(selects.orchestratorProvider).toHaveValue("openai");
    expect(selects.reviewerModel).toHaveValue("claude-sonnet-4-5");
    expect(
      within(dialog).getByText("Latest default models loaded."),
    ).toBeInTheDocument();
    expect(dialog.querySelector('[data-slot="model-defaults-error"]')).toBeNull();
    expect(dialog.querySelector('[data-slot="model-defaults-revision"]')).toHaveAttribute(
      "data-revision",
      "2",
    );
    const puts = fake.calls.api.filter(
      (call) => call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
    );
    expect(puts).toHaveLength(1);
  });

  it("supports keyboard navigation, focus rings and confirmation through the shared dialog", async () => {
    const backend = createFakeModelBackend();
    const { user, fake, dialog } = await renderSettings(backend, { openTab: false });
    const tab = within(dialog).getByRole("tab", { name: "AI Models" });
    tab.focus();
    expect(tab).toHaveFocus();
    await user.keyboard("{Enter}");
    const provider = await screen.findByLabelText("Orchestrator provider");
    await waitFor(() => expect(provider).toHaveValue("openai"));
    expect(provider).toHaveClass("focus-visible:ring-2", "focus-visible:ring-focus-ring");
    expect(within(dialog).getByLabelText("Orchestrator model")).toHaveClass(
      "focus-visible:ring-2",
    );
    expect(within(dialog).getByLabelText("Orchestrator variant")).toHaveClass(
      "focus-visible:ring-2",
    );

    provider.focus();
    expect(provider).toHaveFocus();
    await user.tab();
    expect(within(dialog).getByLabelText("Orchestrator model")).toHaveFocus();
    await user.selectOptions(provider, "deepseek");
    expect(provider).toHaveValue("deepseek");

    const save = within(dialog).getByRole("button", { name: "Save default models" });
    save.focus();
    await user.keyboard("{Enter}");
    const confirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    const cancel = within(confirm).getByRole("button", { name: "Cancel" });
    const accept = within(confirm).getByRole("button", { name: "Save defaults" });
    expect(cancel).toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Save default role models?" })).not.toBeInTheDocument();
    });
    expect(
      fake.calls.api.some(
        (call) =>
          call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
      ),
    ).toBe(false);

    save.focus();
    await user.keyboard("{Enter}");
    const secondConfirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    expect(within(secondConfirm).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await user.tab();
    expect(within(secondConfirm).getByRole("button", { name: "Save defaults" })).toHaveFocus();
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(backend.getView().revision).toBe(2);
    });
    expect(backend.getView().roles.orchestrator.model).toBe("deepseek/deepseek-flash");
  });

  it("keeps the Settings dialog viewport-scrollable and reaches the lower role controls and Save by keyboard", async () => {
    const backend = createFakeModelBackend();
    const { user, dialog } = await renderSettings(backend);
    // The dialog height is bounded to the viewport and its overflowing content scrolls instead of
    // clipping the lower role rows and Save action.
    expect(dialog).toHaveClass("max-h-[90vh]", "overflow-y-auto");

    const provider = within(dialog).getByLabelText("Orchestrator provider");
    await waitFor(() => expect(provider).toHaveValue("openai"));
    const save = within(dialog).getByRole("button", { name: "Save default models" });
    provider.focus();
    const visited: string[] = [];
    for (let step = 0; step < 40 && document.activeElement !== save; step += 1) {
      await user.tab();
      const active = document.activeElement as HTMLElement | null;
      visited.push(active?.getAttribute("aria-label") ?? active?.textContent?.trim() ?? "");
    }
    expect(document.activeElement).toBe(save);
    expect(visited).toContain("QA variant");
    expect(visited).toContain("Programmer variant");
  });

  it("renders Czech labels for the AI Models tab and impact explanation", async () => {
    const backend = createFakeModelBackend();
    const { user, dialog } = await renderSettings(backend, { locale: "cs" });
    await waitFor(() => {
      expect(
        within(dialog).getByLabelText("Orchestrátor – poskytovatel"),
      ).toHaveValue("openai");
    });
    expect(within(dialog).getByText("Výchozí modely rolí")).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Uložit výchozí modely" }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(/Výslovné výjimky modelů rolí a agentů zůstanou zachovány/),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Uložit výchozí modely" }));
    const confirm = await screen.findByRole("dialog", {
      name: "Uložit výchozí modely rolí?",
    });
    expect(
      within(confirm).getByText(
        "Projekty bez výslovné výjimky modelu role nebo agenta zdědí nové výchozí hodnoty.",
      ),
    ).toBeInTheDocument();
    expect(
      within(confirm).getByText(
        "Projekty s výslovnou výjimkou modelu role nebo agenta si své stávající výjimky ponechají beze změny.",
      ),
    ).toBeInTheDocument();
  });

  it("validates draft input before opening the confirmation dialog", async () => {
    const backend = createFakeModelBackend();
    const { user, fake, dialog } = await renderSettings(backend);
    const selects = modelSelects(dialog);
    await waitFor(() => {
      expect(selects.orchestratorProvider).toHaveValue("openai");
    });
    await user.selectOptions(selects.orchestratorVariant, "__custom__");
    const customVariant = within(dialog).getByLabelText("Orchestrator custom variant");
    await user.type(customVariant, "bad variant!");
    await user.click(within(dialog).getByRole("button", { name: "Save default models" }));
    expect(
      screen.queryByRole("dialog", { name: "Save default role models?" }),
    ).not.toBeInTheDocument();
    expect(
      await within(dialog).findByText(
        "Variant must contain only letters, digits, '-', '_' or '.' (maximum 64 characters).",
      ),
    ).toBeInTheDocument();
    expect(
      fake.calls.api.some(
        (call) =>
          call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
      ),
    ).toBe(false);
  });

  it("rejects a slash-containing custom provider with a localized validation error and no PUT, while keeping nested model IDs under valid providers", async () => {
    const backend = createFakeModelBackend();
    const { user, fake, dialog } = await renderSettings(backend);
    const selects = modelSelects(dialog);
    await waitFor(() => {
      expect(selects.orchestratorProvider).toHaveValue("openai");
    });

    await user.selectOptions(selects.orchestratorProvider, "__custom__");
    const customProvider = within(dialog).getByLabelText("Orchestrator custom provider ID");
    const customModel = within(dialog).getByLabelText("Orchestrator custom model ID");
    await user.type(customProvider, "custom/gateway");
    await user.clear(customModel);
    await user.type(customModel, "anthropic/claude-sonnet-4-5");

    await user.click(within(dialog).getByRole("button", { name: "Save default models" }));
    expect(
      screen.queryByRole("dialog", { name: "Save default role models?" }),
    ).not.toBeInTheDocument();
    const error = await within(dialog).findByText(
      "Provider ID must contain only letters, digits, '.', '_' or '-'.",
    );
    expect(error).toHaveAttribute("role", "alert");
    expect(error).toHaveAttribute("data-slot", "model-default-role-error");
    expect(error.closest('[data-slot="model-default-role"]')).toHaveAttribute(
      "data-role",
      "orchestrator",
    );
    expect(
      fake.calls.api.some(
        (call) =>
          call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
      ),
    ).toBe(false);

    // A valid provider still accepts the nested model id as-is.
    await user.clear(customProvider);
    await user.type(customProvider, "custom-gateway");
    await user.click(within(dialog).getByRole("button", { name: "Save default models" }));
    const confirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    await user.click(within(confirm).getByRole("button", { name: "Save defaults" }));
    await waitFor(() => {
      expect(backend.getView().revision).toBe(2);
    });
    const putCall = fake.calls.api.find(
      (call) => call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
    );
    expect(putCall?.body).toEqual({
      expected_revision: 1,
      roles: {
        orchestrator: {
          model: "custom-gateway/anthropic/claude-sonnet-4-5",
          variant: "high",
        },
        reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
        programmer: { model: "deepseek/deepseek-flash", variant: null },
        qa: { model: "deepseek/deepseek-flash", variant: null },
      },
    });
  });

  it("rejects an empty custom provider after switching from a nested OpenRouter model, then saves and reopens the exact reference", async () => {
    const backend = createFakeModelBackend();
    backend.setView({
      schema_version: 1,
      revision: 1,
      updated_at: "2026-12-23T10:00:00.000Z",
      roles: {
        orchestrator: { model: "openrouter/anthropic/claude-sonnet-4-5", variant: "max" },
        reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
        programmer: { model: "deepseek/deepseek-flash", variant: null },
        qa: { model: "deepseek/deepseek-flash", variant: null },
      },
    });
    const { user, fake, dialog, tabName } = await renderSettings(backend);
    const selects = modelSelects(dialog);
    await waitFor(() => {
      expect(selects.orchestratorProvider).toHaveValue("openrouter");
    });
    expect(selects.orchestratorModel).toHaveValue("anthropic/claude-sonnet-4-5");
    expect(selects.orchestratorVariant).toHaveValue("max");

    await user.selectOptions(selects.orchestratorProvider, "__custom__");
    const customProvider = within(dialog).getByLabelText("Orchestrator custom provider ID");
    expect(customProvider).toHaveValue("");
    expect(within(dialog).getByLabelText("Orchestrator custom model ID")).toHaveValue(
      "anthropic/claude-sonnet-4-5",
    );

    // An empty custom provider must not silently reinterpret the nested model id as provider/model.
    await user.click(within(dialog).getByRole("button", { name: "Save default models" }));
    expect(
      screen.queryByRole("dialog", { name: "Save default role models?" }),
    ).not.toBeInTheDocument();
    expect(
      await within(dialog).findByText("Enter a model in provider/model format."),
    ).toBeInTheDocument();
    expect(
      fake.calls.api.some(
        (call) =>
          call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
      ),
    ).toBe(false);

    await user.type(customProvider, "custom-gateway");
    await user.click(within(dialog).getByRole("button", { name: "Save default models" }));
    const confirm = await screen.findByRole("dialog", {
      name: "Save default role models?",
    });
    await user.click(within(confirm).getByRole("button", { name: "Save defaults" }));
    await waitFor(() => {
      expect(backend.getView().revision).toBe(2);
    });
    const putCall = fake.calls.api.find(
      (call) => call.method === "PUT" && call.path === "/api/v1/settings/model-defaults",
    );
    expect(putCall?.body).toEqual({
      expected_revision: 1,
      roles: {
        orchestrator: {
          model: "custom-gateway/anthropic/claude-sonnet-4-5",
          variant: "max",
        },
        reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
        programmer: { model: "deepseek/deepseek-flash", variant: null },
        qa: { model: "deepseek/deepseek-flash", variant: null },
      },
    });
    expect(backend.getView().roles.orchestrator).toEqual({
      model: "custom-gateway/anthropic/claude-sonnet-4-5",
      variant: "max",
    });

    const getCountAfterSave = fake.calls.api.filter(
      (call) =>
        call.method === "GET" && call.path === "/api/v1/settings/model-defaults",
    ).length;
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const reopened = await screen.findByRole("dialog");
    const reopenedTab = within(reopened).getByRole("tab", { name: tabName });
    if (reopenedTab.getAttribute("aria-selected") !== "true") {
      await user.click(reopenedTab);
    }
    await waitFor(() => {
      expect(within(reopened).getByLabelText("Orchestrator provider")).toHaveValue(
        "__custom__",
      );
    });
    expect(within(reopened).getByLabelText("Orchestrator custom provider ID")).toHaveValue(
      "custom-gateway",
    );
    expect(within(reopened).getByLabelText("Orchestrator model")).toHaveValue("__custom__");
    expect(within(reopened).getByLabelText("Orchestrator custom model ID")).toHaveValue(
      "anthropic/claude-sonnet-4-5",
    );
    expect(within(reopened).getByLabelText("Orchestrator variant")).toHaveValue("max");
    await waitFor(() => {
      const gets = fake.calls.api.filter(
        (call) =>
          call.method === "GET" && call.path === "/api/v1/settings/model-defaults",
      );
      expect(gets.length).toBeGreaterThan(getCountAfterSave);
    });
  });
});
