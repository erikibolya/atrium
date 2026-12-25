import * as React from "react";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import {
  BRIEF_ID,
  PROJECT_ID,
  createFakeBriefApi,
  makeBrief,
  type FakeBriefApi,
} from "./p8_01_brief_fakes";
import {
  BriefModule,
  PROTOTYPE_CSP,
  PROTOTYPE_PREVIEW_MAX_BYTES,
  buildPrototypeFrameUrl,
  buildPrototypeSrcDoc,
  createBriefApi,
  workspaceHasContent,
  type BriefTransport,
  type BriefTransportRequest,
  type BriefWorkspaceView,
} from "../src/modules/brief";

const PROJECT = { id: PROJECT_ID, name: "ActiJobs Demo" };
const BRIEF_TITLE = "ActiJobs demo brief";

export function makeWorkspace(): BriefWorkspaceView {
  return {
    schema_version: 1,
    mode: "mock",
    overview: {
      summary: "A hiring marketplace connecting local businesses with candidates.",
      apps: [
        {
          key: "business",
          name: "ActiJobs Business",
          purpose: "Employer portal",
          tech: "Blazor Server",
        },
        {
          key: "public",
          name: "ActiJobs Public",
          purpose: "Candidate job search",
          tech: "Blazor WASM",
        },
      ],
      tech_stack: [".NET 10", "PostgreSQL 17", "Blazor"],
      constraints: ["Czech localization first", "No external payments in slice 1"],
      sources: [
        { kind: "prompt", label: "Founder vision note", note: "Initial briefing" },
        {
          kind: "doc",
          label: "External design doc",
          url: "https://example.com/design",
          note: "Reference",
        },
        { kind: "legacy", label: "Legacy link", url: "javascript:alert(1)" },
      ],
    },
    steps: [
      {
        id: "step-1",
        title: "Discovery interviews",
        summary: "Talk to employers",
        detail: "Interview notes and themes",
        status: "done",
        app_key: "business",
        open_questions: [],
      },
      {
        id: "step-2",
        parent_id: "step-1",
        title: "Design application flow",
        summary: "Map screens",
        detail: "Flow details for candidate and employer",
        status: "in_progress",
        app_key: "public",
        open_questions: ["Which roles can approve?", "What is the SLA?"],
      },
      {
        id: "step-3",
        title: "Implement checkout",
        summary: "Billing basics",
        detail: "Billing detail",
        status: "todo",
        app_key: "business",
      },
    ],
    diagrams: [
      {
        id: "diagram-flow",
        title: "Application flow",
        kind: "application_flow",
        description: "Across the three apps",
        nodes: [
          { id: "n1", title: "Candidate", text: "Browser", x: 0.15, y: 0.3, group: "public" },
          { id: "n2", title: "API", text: "Server", x: 0.5, y: 0.3, group: "shared" },
          { id: "n3", title: "Database", text: "Postgres", x: 0.85, y: 0.3 },
        ],
        edges: [
          { id: "e1", from: "n1", to: "n2", label: "HTTPS" },
          { id: "e2", from: "n2", to: "n3" },
        ],
      },
      {
        id: "diagram-algo",
        title: "Listing approval algorithm",
        kind: "algorithm",
        description: "Approval steps",
        nodes: [
          { id: "a1", title: "Submit listing", x: 0.15, y: 0.5 },
          { id: "a2", title: "Validate", text: "Check fields", x: 0.5, y: 0.5 },
          { id: "a3", title: "Approve", x: 0.85, y: 0.5 },
        ],
        edges: [
          { id: "ae1", from: "a1", to: "a2" },
          { id: "ae2", from: "a2", to: "a3" },
        ],
      },
    ],
    data_models: [
      {
        id: "model-core",
        title: "Core data model",
        description: "Marketplace entities",
        entities: [
          {
            id: "customers",
            name: "Customers",
            description: "Employers",
            columns: [
              { id: "c-id", name: "id", data_type: "uuid", primary_key: true, nullable: false },
              {
                id: "c-email",
                name: "email",
                data_type: "text",
                nullable: false,
                unique: true,
              },
            ],
          },
          {
            id: "orders",
            name: "Orders",
            columns: [
              { id: "o-id", name: "id", data_type: "uuid", primary_key: true, nullable: false },
              { id: "o-customer", name: "customer_id", data_type: "uuid", nullable: false },
            ],
          },
        ],
        relations: [
          {
            id: "rel-1",
            from_entity: "orders",
            from_columns: ["customer_id"],
            to_entity: "customers",
            to_columns: ["id"],
            cardinality: "one_to_many",
            label: "places",
          },
        ],
      },
    ],
    prototype: {
      id: "proto-1",
      title: "Clickable prototype",
      html: '<!doctype html><html><head><title>Proto</title></head><body><button id="start">Start</button><script>document.body.dataset.ready="1";</script></body></html>',
      screens: [
        { id: "screen-home", title: "Home", description: "Search jobs" },
        { id: "screen-detail", title: "Job detail", description: "Apply for a job" },
      ],
      notes: "Static demo data only.",
      updated_at: "2026-12-15T10:00:00.000Z",
    },
    plan: {
      status: "draft",
      milestones: [
        {
          id: "m1",
          title: "M1 Public MVP",
          description: "Launch candidate search",
          status: "in_progress",
          wave_ids: ["wave-1", "wave-2"],
        },
      ],
      waves: [
        { id: "wave-1", milestone_id: "m1", title: "Foundations", sequence: 1, state: "done" },
        { id: "wave-2", milestone_id: "m1", title: "Search & apply", sequence: 2, state: "ready" },
      ],
      tasks: [
        {
          id: "t1",
          wave_id: "wave-1",
          title: "Set up repository",
          description: "Bootstrap",
          role_key: "programmer",
          kind: "implementation",
          priority: 10,
          acceptance_criteria: ["Builds locally"],
          dependency_ids: [],
          state: "done",
          materialized_task_id: "real-task-1",
        },
        {
          id: "t2",
          wave_id: "wave-2",
          title: "Build job search",
          description: "Filters and listing",
          role_key: "programmer",
          kind: "implementation",
          priority: 5,
          acceptance_criteria: ["Search returns results"],
          dependency_ids: ["t1"],
          state: "ready",
        },
        {
          id: "t3",
          wave_id: "wave-2",
          title: "Design job detail",
          role_key: "designer",
          kind: "design_study",
          priority: 3,
          acceptance_criteria: ["Mobile layout"],
          state: "draft",
        },
      ],
    },
    activity: [
      {
        id: "act-1",
        at: "2026-12-15T10:00:00.000Z",
        actor: "Aria",
        action: "generated_workspace",
        detail: "Drafted mock workspace",
      },
      {
        id: "act-2",
        at: "2026-12-15T10:05:00.000Z",
        actor: "erik",
        action: "edited_step",
        detail: "Updated design step",
      },
    ],
  };
}

function seedApi(workspace: BriefWorkspaceView = makeWorkspace()): FakeBriefApi {
  return createFakeBriefApi({ title: BRIEF_TITLE, workspace });
}

async function openEnvironment(
  api = seedApi(),
  options: { locale?: "en" | "cs"; title?: string; onDirtyChange?: (dirty: boolean) => void } = {},
) {
  const user = userEvent.setup();
  const title = options.title ?? BRIEF_TITLE;
  const view = render(
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule
        api={api}
        authStatus="authenticated"
        connection="online"
        project={PROJECT}
        locale={options.locale ?? "en"}
        onDirtyChange={options.onDirtyChange}
      />
    </ThemeProvider>,
  );
  const openButton = await screen.findByRole("button", {
    name: options.locale === "cs" ? `Otevřít zadání: ${title}` : `Open brief: ${title}`,
  });
  await user.click(openButton);
  await waitFor(() =>
    expect(document.querySelector('[data-brief-workspace-view="environment"]')).not.toBeNull(),
  );
  return { api, user, view };
}

describe("P10 Atrium Brief workspace environment", () => {
  it("navigates the vertical sections by keyboard without modifying the brief", async () => {
    const { user, api } = await openEnvironment();
    const tabs = screen.getAllByRole("tab");
    tabs[0]!.focus();
    await user.keyboard("{ArrowDown}");
    expect(tabs[1]).toHaveFocus();
    expect(tabs[1]).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("tabpanel")).toHaveAttribute("aria-labelledby", tabs[1]!.id);
    await user.keyboard("{End}");
    expect(tabs.at(-1)).toHaveFocus();
    await user.keyboard("{Home}");
    expect(tabs[0]).toHaveFocus();
    expect(api.state.updateCalls).toBe(0);
  });
  it("keeps the loaded brief list on unrelated shell refreshes", async () => {
    const api = seedApi();
    const list = vi.spyOn(api, "listBriefs");
    const module = () => <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule api={api} authStatus="authenticated" connection="online" project={{ ...PROJECT }} />
    </ThemeProvider>;
    const view = render(module());
    await screen.findByRole("button", { name: `Open brief: ${BRIEF_TITLE}` });
    view.rerender(module());
    expect(list).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: `Open brief: ${BRIEF_TITLE}` })).toBeVisible();
  });
  it("detects non-empty workspace content and falls back for empty objects", () => {
    expect(workspaceHasContent(undefined)).toBe(false);
    expect(workspaceHasContent({})).toBe(false);
    expect(workspaceHasContent({ activity: [{ id: "a", action: "x" }] })).toBe(false);
    expect(workspaceHasContent({ overview: { summary: "x" } })).toBe(true);
    expect(workspaceHasContent({ steps: [{ id: "s", title: "S" }] })).toBe(true);
    expect(workspaceHasContent({ diagrams: [{ id: "d", title: "D" }] })).toBe(true);
    expect(workspaceHasContent({ data_models: [{ id: "m", title: "M" }] })).toBe(true);
    expect(workspaceHasContent({ prototype: { id: "p", title: "P", html: "<p>x</p>" } })).toBe(
      true,
    );
    expect(workspaceHasContent({ prototype: {} } as BriefWorkspaceView)).toBe(false);
    expect(workspaceHasContent({ plan: { waves: [{ id: "w", title: "W" }] } })).toBe(true);
  });

  it("sends workspace in create and update request bodies through the Brief API", async () => {
    const requests: BriefTransportRequest[] = [];
    const returned = makeBrief({ workspace: { mode: "mock" } });
    const transport: BriefTransport = async (request) => {
      requests.push(request);
      return {
        status: request.method === "POST" ? 201 : 200,
        ok: true,
        body: returned,
      };
    };
    const api = createBriefApi(transport);
    await api.createBrief(PROJECT_ID, {
      title: "Workspace brief",
      workspace: { schema_version: 1, mode: "mock" },
    });
    await api.updateBrief(
      PROJECT_ID,
      BRIEF_ID,
      { workspace: { mode: "existing_project", overview: { summary: "Patched" } } },
      3,
    );
    expect(requests[0]?.body).toMatchObject({
      title: "Workspace brief",
      workspace: { schema_version: 1, mode: "mock" },
    });
    expect(requests[1]?.body).toMatchObject({
      workspace: { mode: "existing_project", overview: { summary: "Patched" } },
      expected_revision: 3,
    });
  });

  it("renders all seven sections, overview counts/apps and wizard dialogs", async () => {
    const { user, view } = await openEnvironment();
    expect(document.querySelector('[data-brief-workspace-view="environment"]')).not.toBeNull();
    expect(screen.queryByLabelText("Brief graph canvas")).toBeNull();

    const tabs = screen.getAllByRole("tab");
    expect(tabs.map((tab) => tab.textContent?.trim())).toEqual([
      "Overview",
      "Logical steps",
      "Flows & algorithms",
      "Data model",
      "Prototype",
      "Task plan",
      "Agents & sources",
    ]);
    expect(tabs[0]).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("Mock demo")).toBeInTheDocument();
    expect(document.querySelector('[data-brief-mode="mock"]')).not.toBeNull();
    expect(screen.getByText("ActiJobs demo brief")).toBeInTheDocument();

    expect(document.querySelector('[data-brief-count="steps"]')).toHaveTextContent("3 steps");
    expect(document.querySelector('[data-brief-count="diagrams"]')).toHaveTextContent("2 diagrams");
    expect(document.querySelector('[data-brief-count="entities"]')).toHaveTextContent("2 entities");
    expect(document.querySelector('[data-brief-count="tasks"]')).toHaveTextContent(
      "3 plan tasks",
    );
    expect(document.querySelector('[data-brief-count="sources"]')).toHaveTextContent("3 sources");

    const businessApp = document.querySelector('[data-brief-app="business"]') as HTMLElement;
    expect(businessApp).toHaveTextContent("ActiJobs Business");
    expect(businessApp).toHaveTextContent("Employer portal");
    expect(businessApp).toHaveTextContent("Blazor Server");
    expect(screen.getByText("PostgreSQL 17")).toBeInTheDocument();
    expect(screen.getByText("Czech localization first")).toBeInTheDocument();

    // Unsafe source URLs stay plain text; only http(s) links become anchors.
    const designLink = screen.getByRole("link", { name: /External design doc/ });
    expect(designLink).toHaveAttribute("href", "https://example.com/design");
    expect(document.querySelector('a[href^="javascript"]')).toBeNull();
    expect(screen.getByText("Legacy link")).toBeInTheDocument();
    expect(screen.getByText("javascript:alert(1)")).toBeInTheDocument();

    // Editable overview fields update the workspace and mark it dirty.
    const summaryInput = screen.getByLabelText("Summary / vision");
    expect(summaryInput).toHaveValue(
      "A hiring marketplace connecting local businesses with candidates.",
    );
    fireEvent.change(screen.getByLabelText("Tech stack"), {
      target: { value: ".NET 10\nPostgreSQL 17" },
    });
    expect(document.querySelector('[data-dirty="true"]')).not.toBeNull();

    // Wizard entry forms are present but do not fake AI generation.
    await user.click(screen.getByRole("button", { name: "New project" }));
    let dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Start a new project brief")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Project prompt")).toBeInTheDocument();
    expect(within(dialog).getByRole("note")).toHaveTextContent(
      "No AI work is started from this dialog.",
    );
    expect(within(dialog).getByRole("button", { name: "Generate (next slice)" })).toBeDisabled();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await user.click(screen.getByRole("button", { name: "Adopt existing project" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Adopt an existing project")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Repository URL")).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Analyze repository (next slice)" }),
    ).toBeDisabled();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    expect(view.container.querySelector('[data-brief-module="brief"]')).toHaveClass(
      "bg-window",
      "text-primary",
    );
  });

  it("edits a logical step (title/summary/status) and saves the workspace patch", async () => {
    const { api, user } = await openEnvironment();
    await user.click(screen.getByRole("tab", { name: "Logical steps" }));
    const tree = document.querySelector('[data-brief-step-tree="true"]') as HTMLElement;
    expect(within(tree).getAllByRole("button")).toHaveLength(3);
    expect(document.querySelector('[data-brief-step-id="step-2"]')).toHaveAttribute(
      "data-step-depth",
      "1",
    );
    expect(document.querySelector('[data-brief-step-id="step-1"]')).toHaveAttribute(
      "data-step-status",
      "done",
    );

    await user.click(document.querySelector('[data-brief-step-id="step-2"]') as HTMLElement);
    const titleInput = screen.getByLabelText("Step title");
    expect(titleInput).toHaveValue("Design application flow");
    await user.clear(titleInput);
    await user.type(titleInput, "Design application flow v2");
    const summaryInput = screen.getByLabelText("Step summary");
    await user.clear(summaryInput);
    await user.type(summaryInput, "Map screens and states");
    await user.selectOptions(screen.getByLabelText("Step status"), "needs_decision");
    expect(screen.getByLabelText("Open questions (one per line)")).toHaveValue(
      "Which roles can approve?\nWhat is the SLA?",
    );
    expect(document.querySelector('[data-dirty="true"]')).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    const saved = api.state.briefs.get(BRIEF_ID)!;
    expect(saved.workspace?.steps?.find((step) => step.id === "step-2")).toMatchObject({
      title: "Design application flow v2",
      summary: "Map screens and states",
      status: "needs_decision",
    });
    expect(api.state.updateInputs[0]).toEqual({ workspace: saved.workspace });
    expect(api.state.updateInputs[0]?.title).toBeUndefined();
    expect(document.querySelector("[data-brief-revision]")).toHaveAttribute(
      "data-brief-revision",
      "2",
    );
    expect(screen.getByText("Saved")).toBeInTheDocument();

    // Add and delete step drafts.
    await user.click(screen.getByRole("button", { name: "Add step" }));
    expect(document.querySelectorAll("[data-brief-step-id]")).toHaveLength(4);
    await user.click(screen.getByRole("button", { name: "Delete step" }));
    expect(document.querySelectorAll("[data-brief-step-id]")).toHaveLength(3);
  });

  it("shows the conflict banner inline in the environment and preserves local workspace edits", async () => {
    const { api, user } = await openEnvironment();
    fireEvent.change(screen.getByLabelText("Summary / vision"), {
      target: { value: "Local summary kept" },
    });
    api.state.failNextUpdateConflict = true;
    await user.click(screen.getByRole("button", { name: "Save" }));
    const conflict = await screen.findByRole("alert");
    expect(conflict).toHaveAttribute("data-brief-conflict", "true");
    expect(conflict).toHaveTextContent("Your local edits are preserved");
    expect(screen.getByLabelText("Summary / vision")).toHaveValue("Local summary kept");
    await user.click(screen.getByRole("button", { name: "Reload latest" }));
    await waitFor(() => expect(document.querySelector('[data-brief-conflict="true"]')).toBeNull());
    expect(screen.getByLabelText("Summary / vision")).toHaveValue(
      "A hiring marketplace connecting local businesses with candidates.",
    );
    expect(api.state.updateCalls).toBe(1);
  });

  it("saves pending classic changes from the workspace and clears shell dirty state", async () => {
    const changes: boolean[] = [];
    const { api, user } = await openEnvironment(seedApi(), { onDirtyChange: d => changes.push(d) });
    await user.click(screen.getByRole("button", { name: "Classic graph editor" }));
    fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Mixed edits" } });
    await user.click(screen.getByRole("button", { name: "Brief workspace" }));
    await user.click(screen.getByRole("tab", { name: "Logical steps" }));
    await user.click(document.querySelector('[data-brief-step-id="step-2"]') as HTMLElement);
    fireEvent.change(screen.getByLabelText("Step title"), { target: { value: "Updated step" } });
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Mixed edits"));
    expect(api.state.briefs.get(BRIEF_ID)?.workspace?.steps?.find(s => s.id === "step-2")?.title)
      .toBe("Updated step");
    expect(changes).toEqual([false, true, false]);
    await user.click(screen.getByRole("button", { name: "Project contents" }));
    expect(await screen.findByRole("button", { name: "Open brief: Mixed edits" })).toBeVisible();
  });

  it("keeps edits made while a save is in flight dirty until the following save", async () => {
    const changes: boolean[] = [];
    const { api, user } = await openEnvironment(seedApi(), { onDirtyChange: d => changes.push(d) });
    const update = api.updateBrief.bind(api);
    let release!: () => void;
    const pending = new Promise<void>(resolve => { release = resolve; });
    api.updateBrief = async (...args) => {
      await pending;
      return update(...args);
    };
    await user.click(screen.getByRole("button", { name: "Classic graph editor" }));
    const title = screen.getByLabelText("Title");
    fireEvent.change(title, { target: { value: "First" } });
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getByRole("button", { name: "Project contents" })).toBeDisabled();
    fireEvent.change(title, { target: { value: "Second" } });
    release();
    await waitFor(() => expect(screen.getByRole("button", { name: "Project contents" })).toBeEnabled());
    expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("First");
    expect(title).toHaveValue("Second");
    expect(changes.at(-1)).toBe(true);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Second"));
    expect(changes.at(-1)).toBe(false);
  });

  it("guards Project contents in both editors and resets shell dirty state on discard", async () => {
    const changes: boolean[] = [];
    const { api, user } = await openEnvironment(seedApi(), { onDirtyChange: d => changes.push(d) });
    await user.click(screen.getByRole("button", { name: "Classic graph editor" }));
    fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Not saved" } });
    await user.click(screen.getByRole("button", { name: "Project contents" }));
    await user.click(screen.getByRole("button", { name: "Keep editing" }));
    expect(screen.getByLabelText("Title")).toHaveValue("Not saved");
    expect(changes.at(-1)).toBe(true);
    await user.click(screen.getByRole("button", { name: "Brief workspace" }));
    await user.click(screen.getByRole("button", { name: "Project contents" }));
    await user.click(screen.getByRole("button", { name: "Discard changes" }));
    expect(await screen.findByRole("button", { name: `Open brief: ${BRIEF_TITLE}` })).toBeVisible();
    expect(api.state.updateCalls).toBe(0);
    expect(changes.at(-1)).toBe(false);
  });

  it.each([{ main: { 0: "start" } }, { main: 42 }])(
    "keeps the selected state when returning from Functional map with invalid journey.main: $main",
    async ({ main }) => {
      const { user, api } = await openEnvironment(seedApi({
        schema_version: 2,
        spec_nodes: [
          // Simulate an existing document that bypassed the journey file importer.
          { id: "flow", kind: "journey", title: "Checkout", main: main as unknown as string[] },
          { id: "start", kind: "state", title: "Confirm order", parent_id: "flow" },
        ],
      }));
      expect(screen.getByRole("heading", { name: "Checkout" })).toBeVisible();
      await user.click(screen.getByRole("tab", { name: "Functional map" }));
      await user.type(screen.getByRole("searchbox"), "Confirm");
      await user.click(screen.getByRole("button", { name: /Confirm order/ }));
      await user.click(screen.getByRole("tab", { name: "User journeys" }));
      expect(screen.getByRole("heading", { name: "Confirm order" })).toBeVisible();
      expect(screen.queryByRole("navigation", { name: "Main path" })).toBeNull();
      await user.click(screen.getByRole("button", { name: "Checkout" }));
      expect(screen.getByRole("heading", { name: "Checkout" })).toBeVisible();
      expect(api.state.updateCalls).toBe(0);
    },
  );

  it("opens the selected approved frame in Journeys and keeps it across tabs", async () => {
    const { user } = await openEnvironment(seedApi({
      schema_version: 2,
      spec_nodes: [
        { id: "flow", kind: "journey", title: "Flow", main: ["start"] },
        { id: "start", kind: "state", title: "Start", parent_id: "flow", reference: "screen" },
        { id: "screen", kind: "screen", title: "Form", frames: [
          { image: 0, label: "Empty form" }, { image: 1, label: "Filled form" },
        ] },
      ],
      journey_previews: ["UklGRg==", "UklGRw=="],
      journey_designs: [
        { node_id: "screen", frame: 0, approved: "<p>Empty</p>" },
        { node_id: "screen", frame: 1, approved: "<p>Filled</p>" },
      ],
    }));
    await user.click(screen.getByRole("tab", { name: "Prototype" }));
    await user.selectOptions(screen.getByLabelText("Approved screens"), "1");
    await user.click(screen.getByRole("tab", { name: "User journeys" }));
    expect(screen.getByLabelText("Screen state")).toHaveValue("1");
    expect(screen.getByAltText("Filled form")).toBeVisible();
    await user.click(screen.getByRole("tab", { name: "Prototype" }));
    expect(screen.getByLabelText("Approved screens")).toHaveValue("1");
  });

  it("switches to the classic graph editor and back while preserving workspace on save", async () => {
    const { api, user } = await openEnvironment();
    await user.click(screen.getByRole("button", { name: "Classic graph editor" }));
    const canvas = await screen.findByLabelText("Brief graph canvas");
    expect(canvas.querySelectorAll("[data-node-id]").length).toBe(3);

    expect(screen.getByRole("button", { name: "Brief workspace" })).toBeInTheDocument();
    const titleInput = screen.getByLabelText("Title");
    await user.clear(titleInput);
    await user.type(titleInput, "Classic renamed");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    const saved = api.state.briefs.get(BRIEF_ID)!;
    expect(saved.title).toBe("Classic renamed");
    expect(saved.workspace?.mode).toBe("mock");
    expect(saved.workspace?.steps).toHaveLength(3);
    expect(api.state.updateInputs[0]?.workspace?.overview?.summary).toBe(
      "A hiring marketplace connecting local businesses with candidates.",
    );

    await user.click(screen.getByRole("button", { name: "Brief workspace" }));
    await waitFor(() =>
      expect(document.querySelector('[data-brief-workspace-view="environment"]')).not.toBeNull(),
    );
    expect(document.querySelector('[data-brief-title="true"]')).toHaveTextContent(
      "Classic renamed",
    );
    expect(screen.getByText("Mock demo")).toBeInTheDocument();
  });

  it("renders diagrams, edits node inspector, adds/deletes edges and steps through algorithms", async () => {
    const { api, user } = await openEnvironment();
    await user.click(screen.getByRole("tab", { name: "Flows & algorithms" }));
    const canvas = screen.getByLabelText("Diagram canvas");
    expect(canvas).toHaveAttribute("data-brief-diagram-canvas", "diagram-flow");
    expect(canvas.querySelectorAll("[data-brief-node-id]")).toHaveLength(3);
    expect(canvas.querySelectorAll("[data-brief-edge]")).toHaveLength(2);
    expect(screen.getByText("Across the three apps")).toBeInTheDocument();

    await user.click(canvas.querySelector('[data-brief-node-id="n2"]') as SVGGElement);
    const titleInput = screen.getByLabelText("Node title");
    expect(titleInput).toHaveValue("API");
    await user.clear(titleInput);
    await user.type(titleInput, "Core API");
    await waitFor(() =>
      expect(canvas.querySelector('[data-brief-node-id="n2"]')).toHaveAttribute(
        "data-node-title",
        "Core API",
      ),
    );
    fireEvent.change(screen.getByLabelText("Group"), { target: { value: "backend" } });
    fireEvent.change(screen.getByLabelText("X"), { target: { value: "0.6" } });
    fireEvent.change(screen.getByLabelText("Node text"), { target: { value: "API service" } });

    // Add a node and delete it again.
    await user.click(screen.getByRole("button", { name: "Add node" }));
    expect(canvas.querySelectorAll("[data-brief-node-id]")).toHaveLength(4);
    await user.click(screen.getByRole("button", { name: "Delete node" }));
    expect(canvas.querySelectorAll("[data-brief-node-id]")).toHaveLength(3);

    // Add an edge with selects, then delete an existing edge.
    await user.selectOptions(screen.getByLabelText("From"), "n1");
    await user.selectOptions(screen.getByLabelText("To"), "n3");
    fireEvent.change(screen.getByLabelText("Edge label"), { target: { value: "sync" } });
    await user.click(screen.getByRole("button", { name: "Add edge" }));
    expect(canvas.querySelectorAll("[data-brief-edge]")).toHaveLength(3);
    expect(document.querySelector('[data-brief-edge-row="edge-1"]')).toHaveTextContent("sync");
    await user.click(screen.getByRole("button", { name: "Delete edge e1" }));
    expect(canvas.querySelectorAll("[data-brief-edge]")).toHaveLength(2);

    // Algorithm diagram exposes step-through controls.
    await user.selectOptions(screen.getByLabelText("Diagram"), "diagram-algo");
    await waitFor(() =>
      expect(screen.getByLabelText("Diagram canvas")).toHaveAttribute(
        "data-brief-diagram-canvas",
        "diagram-algo",
      ),
    );
    expect(document.querySelector('[data-brief-step-through="true"]')).not.toBeNull();
    expect(screen.getByText("Step 1 / 3")).toBeInTheDocument();
    expect(
      document.querySelector('[data-brief-node-id="a1"]'),
    ).toHaveAttribute("data-node-step-active", "true");
    await user.click(screen.getByRole("button", { name: "Next step" }));
    expect(screen.getByText("Step 2 / 3")).toBeInTheDocument();
    expect(
      document.querySelector('[data-brief-node-id="a2"]'),
    ).toHaveAttribute("data-node-step-active", "true");
    expect(
      document.querySelector('[data-brief-node-id="a1"]'),
    ).toHaveAttribute("data-node-step-active", "false");
    await user.click(screen.getByRole("button", { name: "Previous step" }));
    expect(screen.getByText("Step 1 / 3")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    const savedDiagram = api.state.briefs
      .get(BRIEF_ID)
      ?.workspace?.diagrams?.find((diagram) => diagram.id === "diagram-flow");
    expect(savedDiagram?.nodes?.find((node) => node.id === "n2")).toMatchObject({
      title: "Core API",
      group: "backend",
      text: "API service",
      x: 0.6,
    });
    expect(savedDiagram?.edges?.map((edge) => edge.id)).toEqual(["e2", "edge-1"]);
  });

  it("renders ER-style data model, toggles table view and edits entities/columns/relations", async () => {
    const { api, user } = await openEnvironment();
    await user.click(screen.getByRole("tab", { name: "Data model" }));
    const er = document.querySelector('[data-brief-er="true"]') as SVGElement;
    expect(er).not.toBeNull();
    const customers = er.querySelector('[data-brief-entity-id="customers"]') as SVGElement;
    const orders = er.querySelector('[data-brief-entity-id="orders"]') as SVGElement;
    expect(customers).toHaveTextContent("Customers");
    expect(customers).toHaveTextContent("email");
    expect(customers).toHaveTextContent("text");
    expect(orders).toHaveTextContent("Orders");
    expect(orders).toHaveTextContent("customer_id");
    expect(
      er.querySelector('[data-brief-er-column-id="c-id"]'),
    ).toHaveAttribute("data-column-pk", "true");
    expect(
      er.querySelector('[data-brief-er-column-id="o-customer"]'),
    ).toHaveAttribute("data-column-fk", "true");

    const relationRow = document.querySelector(
      '[data-brief-relation-row="rel-1"]',
    ) as HTMLElement;
    expect(relationRow).toHaveTextContent("1 : N (one to many)");
    expect(relationRow).toHaveTextContent("Orders → Customers");
    expect(document.querySelector('[data-brief-relation-id="rel-1"]')).toHaveTextContent("1 : N");

    await user.click(screen.getByRole("button", { name: "Table" }));
    const table = document.querySelector('[data-brief-er-table="true"]') as HTMLElement;
    expect(table).not.toBeNull();
    expect(within(table).getByText("email")).toBeInTheDocument();
    expect(within(table).getByText("text")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Visual" }));
    expect(document.querySelector('[data-brief-er="true"]')).not.toBeNull();

    // Edit entity: add and rename/type a column on Orders.
    const entityPanel = document.querySelector('[data-brief-entity-editor="true"]') as HTMLElement;
    await user.click(within(entityPanel).getByRole("button", { name: "Orders" }));
    expect(screen.getByLabelText("Entity name")).toHaveValue("Orders");
    await user.click(screen.getByRole("button", { name: "Add column" }));
    const columnName = screen.getByLabelText("Column name column-1");
    await user.clear(columnName);
    await user.type(columnName, "total");
    const columnType = screen.getByLabelText("Data type column-1");
    await user.clear(columnType);
    await user.type(columnType, "numeric");

    // Edit existing relation cardinality, add a relation, delete one.
    await user.selectOptions(screen.getByLabelText("Cardinality rel-1"), "one_to_one");
    expect(document.querySelector('[data-brief-relation-row="rel-1"]')).toHaveAttribute(
      "data-relation-cardinality",
      "one_to_one",
    );
    await user.selectOptions(screen.getByLabelText("Cardinality rel-1"), "one_to_many");
    await user.click(screen.getByRole("button", { name: "Add relation" }));
    expect(document.querySelectorAll("[data-brief-relation-row]")).toHaveLength(2);
    await user.selectOptions(screen.getByLabelText("Cardinality relation-1"), "many_to_many");
    expect(document.querySelector('[data-brief-relation-row="relation-1"]')).toHaveAttribute(
      "data-relation-cardinality",
      "many_to_many",
    );
    await user.click(screen.getByRole("button", { name: "Delete relation rel-1" }));
    expect(document.querySelectorAll("[data-brief-relation-row]")).toHaveLength(1);

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    const savedModel = api.state.briefs.get(BRIEF_ID)?.workspace?.data_models?.[0];
    expect(
      savedModel?.entities?.find((entity) => entity.id === "orders")?.columns,
    ).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ name: "total", data_type: "numeric" }),
      ]),
    );
    expect(savedModel?.relations).toHaveLength(1);
    expect(savedModel?.relations?.[0]).toMatchObject({
      id: "relation-1",
      cardinality: "many_to_many",
    });
  });

  it("serves prototypes from the isolated custom protocol while keeping the app CSP strict", () => {
    // srcdoc inherits Tauri's document CSP (including its injected script hash), which blocks
    // inline prototype scripts. The preview therefore uses the atriumproto: frame source.
    const tauriConf = path.resolve(
      path.dirname(fileURLToPath(import.meta.url)),
      "../src-tauri/tauri.conf.json",
    );
    const config = JSON.parse(readFileSync(tauriConf, "utf8")) as {
      app: { security: { csp: string } };
    };
    const csp = config.app.security.csp;
    const directives = csp.split(";").map((part) => part.trim());
    const scriptSrc = directives.find((part) => part.startsWith("script-src "));
    expect(scriptSrc).toBeDefined();
    expect(scriptSrc!.split(/\s+/)).toEqual(["script-src", "'self'"]);
    expect(csp).not.toContain("'unsafe-eval'");
    expect(csp).not.toContain("*");
    const frameSrc = directives.find((part) => part.startsWith("frame-src "));
    expect(frameSrc).toBeDefined();
    expect(frameSrc!.split(/\s+/)).toEqual(
      expect.arrayContaining([
        "frame-src",
        "'self'",
        "http://atriumproto.localhost",
        "atriumproto:",
      ]),
    );
    const srcRoot = path.resolve(path.dirname(tauriConf), "src");
    const rust = readFileSync(path.join(srcRoot, "prototype.rs"), "utf8");
    const lib = readFileSync(path.join(srcRoot, "lib.rs"), "utf8");
    expect(rust).toContain('pub const PROTOTYPE_SCHEME: &str = "atriumproto"');
    expect(rust).toContain("connect-src 'none'");
    expect(rust).not.toContain("std::fs");
    expect(lib).toContain("register_uri_scheme_protocol(prototype::PROTOTYPE_SCHEME");
  });

  it("renders a sandboxed prototype with injected CSP, screens, viewport toggle, fullscreen and HTML editing", async () => {
    expect(buildPrototypeSrcDoc("<div>x</div>")).toContain(PROTOTYPE_CSP);
    expect(buildPrototypeSrcDoc("<html><head></head><body>x</body></html>")).toContain(
      `<head><meta http-equiv="Content-Security-Policy" content="${PROTOTYPE_CSP}"></head>`,
    );
    const probeUrl = buildPrototypeFrameUrl("<b>x</b>", "http://atriumproto.localhost");
    expect(probeUrl).toMatch(/^http:\/\/atriumproto\.localhost\/preview\?p=/);
    expect(
      Buffer.from(new URL(probeUrl).searchParams.get("p") ?? "", "base64url").toString("utf8"),
    ).toBe("<b>x</b>");
    expect(PROTOTYPE_PREVIEW_MAX_BYTES).toBe(45 * 1024);

    const { api, user } = await openEnvironment();
    await user.click(screen.getByRole("tab", { name: "Prototype" }));
    const frame = document.querySelector(
      '[data-brief-prototype-frame="inline"]',
    ) as HTMLIFrameElement;
    expect(frame).not.toBeNull();
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame.getAttribute("sandbox")).not.toContain("allow-same-origin");
    expect(frame.getAttribute("srcdoc")).toBeNull();
    const frameSrc = frame.getAttribute("src") ?? "";
    expect(frameSrc).toMatch(
      /^(atriumproto:\/\/localhost|http:\/\/atriumproto\.localhost)\/preview\?p=/,
    );
    const srcdoc = Buffer.from(frameSrc.split("?p=")[1] ?? "", "base64url").toString("utf8");
    expect(srcdoc).toContain('<button id="start">Start</button>');
    expect(srcdoc).toContain("Content-Security-Policy");
    expect(srcdoc).toContain(PROTOTYPE_CSP);
    const headClose = srcdoc.indexOf("</head>");
    expect(srcdoc.indexOf("Content-Security-Policy")).toBeLessThan(headClose);

    // Screen list selection.
    await user.click(document.querySelector('[data-brief-prototype-screen="screen-detail"]') as HTMLElement);
    expect(document.querySelector('[data-brief-prototype-screen="screen-detail"]')).toHaveAttribute(
      "data-screen-selected",
      "true",
    );
    expect(document.querySelector('[data-brief-prototype-screen="screen-home"]')).toHaveAttribute(
      "data-screen-selected",
      "false",
    );
    expect(screen.getByText("Apply for a job")).toBeInTheDocument();
    expect(screen.getByText("Static demo data only.")).toBeInTheDocument();

    // Viewport toggle changes width semantics.
    const viewport = document.querySelector('[data-brief-prototype-viewport]') as HTMLElement;
    expect(viewport).toHaveAttribute("data-brief-prototype-viewport", "desktop");
    expect(viewport).toHaveClass("w-full");
    await user.click(screen.getByRole("button", { name: "Mobile" }));
    expect(viewport).toHaveAttribute("data-brief-prototype-viewport", "mobile");
    expect(viewport).toHaveClass("w-[375px]");
    await user.click(screen.getByRole("button", { name: "Desktop" }));
    expect(viewport).toHaveClass("w-full");

    // Reload remounts the iframe.
    const beforeReload = document.querySelector('[data-brief-prototype-frame="inline"]');
    await user.click(screen.getByRole("button", { name: "Reload" }));
    expect(document.querySelector('[data-brief-prototype-frame="inline"]')).not.toBe(beforeReload);

    // Fullscreen dialog hosts another sandboxed frame.
    await user.click(screen.getByRole("button", { name: "Fullscreen" }));
    const dialog = await screen.findByRole("dialog");
    const fullFrame = dialog.querySelector("iframe") as HTMLIFrameElement;
    expect(fullFrame).not.toBeNull();
    expect(fullFrame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(fullFrame.getAttribute("src")).toMatch(
      /^(atriumproto:\/\/localhost|http:\/\/atriumproto\.localhost)\/preview\?p=/,
    );
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    // HTML editing updates the workspace and persists on Save.
    await user.click(screen.getByRole("button", { name: "Edit HTML" }));
    const htmlEditor = screen.getByLabelText("Prototype HTML");
    expect((htmlEditor as HTMLTextAreaElement).value).toContain('<button id="start">Start</button>');
    fireEvent.change(htmlEditor, {
      target: { value: '<html><head></head><body><button id="start">Go</button></body></html>' },
    });
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    expect(api.state.briefs.get(BRIEF_ID)?.workspace?.prototype?.html).toContain(
      '<button id="start">Go</button>',
    );
    const updatedFrame = document.querySelector(
      '[data-brief-prototype-frame="inline"]',
    ) as HTMLIFrameElement;
    expect(updatedFrame.getAttribute("srcdoc")).toBeNull();
    const updatedPayload = (updatedFrame.getAttribute("src") ?? "").split("?p=")[1] ?? "";
    expect(Buffer.from(updatedPayload, "base64url").toString("utf8")).toContain("Go");
  });

  it("shows a bound fallback when prototype HTML exceeds the local preview limit", async () => {
    const workspace = makeWorkspace();
    const prototype = workspace.prototype!;
    workspace.prototype = {
      ...prototype,
      html: `<html><body>${"x".repeat(PROTOTYPE_PREVIEW_MAX_BYTES + 1)}</body></html>`,
    };
    const { user } = await openEnvironment(seedApi(workspace));
    await user.click(screen.getByRole("tab", { name: "Prototype" }));
    expect(document.querySelector('[data-brief-prototype-frame="inline"]')).toBeNull();
    expect(document.querySelector('[data-brief-prototype-too-large="true"]')).not.toBeNull();
    expect(
      screen.getByText("Prototype HTML exceeds the 45 KiB local preview limit."),
    ).toBeInTheDocument();
  });

  it("renders task plan waves/task cards/progress, edits drafts and shows the materialize note", async () => {
    const { api, user } = await openEnvironment();
    await user.click(screen.getByRole("tab", { name: "Task plan" }));
    expect(document.querySelector('[data-brief-plan="true"]')).not.toBeNull();
    expect(screen.getByText("1 / 3 tasks done")).toBeInTheDocument();
    expect(document.querySelector('[data-brief-plan-progress]')).toHaveAttribute(
      "data-brief-plan-progress",
      "33",
    );
    expect(screen.getByText("M1 Public MVP")).toBeInTheDocument();
    const wave1 = document.querySelector('[data-brief-wave-id="wave-1"]') as HTMLElement;
    const wave2 = document.querySelector('[data-brief-wave-id="wave-2"]') as HTMLElement;
    expect(wave1).toHaveTextContent("Wave 1");
    expect(wave1).toHaveTextContent("Foundations");
    expect(wave2).toHaveTextContent("Wave 2");
    expect(wave2).toHaveTextContent("Search & apply");
    expect(wave1.querySelector('[data-wave-state-badge="done"]')).toHaveClass(
      "border-success-border",
      "bg-success-bg",
      "text-success",
    );
    const readyBadge = wave2.querySelector('[data-wave-state-badge="ready"]') as HTMLElement;
    expect(readyBadge).toHaveClass("border-info-border", "bg-info-bg", "text-info");
    expect(readyBadge).toHaveTextContent("Ready");

    const task1 = document.querySelector('[data-brief-plan-task="t1"]') as HTMLElement;
    expect(task1).toHaveTextContent("Set up repository");
    expect(task1).toHaveTextContent("programmer");
    expect(task1).toHaveTextContent("Priority 10");
    expect(task1).toHaveTextContent("Builds locally");
    expect(task1).toHaveTextContent("Materialized task real-task-1");
    const task2 = document.querySelector('[data-brief-plan-task="t2"]') as HTMLElement;
    expect(task2).toHaveTextContent("Build job search");
    expect(task2).toHaveTextContent("Dependencies: t1");
    expect(task2).toHaveTextContent("Search returns results");
    expect(task2.querySelector('[data-task-state-badge="ready"]')).toHaveTextContent("Ready");

    // Edit a task draft (title/state/role) and persist it via workspace save.
    await user.click(task2);
    const taskTitle = screen.getByLabelText("Task title");
    await user.clear(taskTitle);
    await user.type(taskTitle, "Build job search and filters");
    const taskState = screen.getByLabelText("Task state");
    await user.clear(taskState);
    await user.type(taskState, "in_progress");
    const taskRole = screen.getByLabelText("Role key");
    await user.clear(taskRole);
    await user.type(taskRole, "senior_programmer");

    // Add/delete task drafts.
    await user.click(document.querySelector('[data-brief-add-task="wave-2"]') as HTMLElement);
    expect(document.querySelectorAll("[data-brief-plan-task]")).toHaveLength(4);
    await user.click(screen.getByRole("button", { name: "Delete task draft" }));
    expect(document.querySelectorAll("[data-brief-plan-task]")).toHaveLength(3);

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    expect(
      api.state.briefs
        .get(BRIEF_ID)
        ?.workspace?.plan?.tasks?.find((task) => task.id === "t2"),
    ).toMatchObject({
      title: "Build job search and filters",
      state: "in_progress",
      role_key: "senior_programmer",
    });

    // Materialize button shows an honest next-slice note and creates nothing.
    await user.click(
      screen.getByRole("button", { name: "Approve and materialize next wave" }),
    );
    const note = document.querySelector(
      '[data-brief-materialize-note="true"]',
    ) as HTMLElement;
    expect(note).not.toBeNull();
    expect(note).toHaveTextContent("Next wave: Wave 2");
    expect(note).toHaveTextContent("No tasks were created");
    expect(api.state.updateCalls).toBe(1);
    expect(
      api.state.briefs
        .get(BRIEF_ID)
        ?.workspace?.plan?.tasks?.find((task) => task.id === "t2")?.materialized_task_id,
    ).toBeUndefined();
  });

  it("shows sources, activity and the Agent API/MCP reference with scopes and no secrets", async () => {
    const { user } = await openEnvironment();
    await user.click(screen.getByRole("tab", { name: "Agents & sources" }));
    expect(document.querySelector('[data-brief-agents="true"]')).not.toBeNull();

    expect(document.querySelector('[data-mcp-tool="atrium_brief_list"]')).toHaveTextContent(
      "atrium_brief_list",
    );
    expect(document.querySelector('[data-mcp-tool="atrium_brief_get"]')).toHaveTextContent(
      "atrium_brief_get",
    );
    expect(
      document.querySelector('[data-mcp-tool="atrium_brief_update_draft"]'),
    ).toHaveTextContent("atrium_brief_update_draft");
    expect(document.querySelector('[data-mcp-tool="atrium_brief_update_draft"]')).toHaveTextContent(
      "brief:write",
    );
    expect(document.querySelector('[data-brief-agent-api="true"]')).toHaveTextContent(
      "/api/v1/projects/{project_id}/briefs/{brief_id}",
    );
    expect(document.querySelector('[data-brief-agent-api="true"]')).toHaveTextContent("Planned");
    expect(document.querySelector('[data-brief-agent-api="true"]')).toHaveTextContent("Available");

    expect(screen.getByText("Founder vision note")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /External design doc/ })).toHaveAttribute(
      "href",
      "https://example.com/design",
    );
    expect(document.querySelector('a[href^="javascript"]')).toBeNull();
    expect(screen.getByText("generated_workspace")).toBeInTheDocument();
    expect(screen.getByText("Updated design step")).toBeInTheDocument();
    expect(screen.queryByText(/atr_pat_/)).toBeNull();
  });

  it("renders Czech labels and handles a partial workspace gracefully", async () => {
    const api = seedApi();
    const { user, view } = await openEnvironment(api, { locale: "cs" });
    expect(document.documentElement.lang).toBe("cs");
    expect(document.querySelector('[data-brief-workspace-view="environment"]')).not.toBeNull();
    expect(screen.getAllByText("Ukázkové demo").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Uložit" })).toBeInTheDocument();
    const navLabels = screen.getAllByRole("tab").map((tab) => tab.textContent?.trim());
    expect(navLabels).toEqual([
      "Přehled",
      "Logické kroky",
      "Toky a algoritmy",
      "Datový model",
      "Prototyp",
      "Plán úkolů",
      "Agenti a zdroje",
    ]);
    await user.click(screen.getByRole("tab", { name: "Logické kroky" }));
    expect(screen.getByRole("button", { name: "Přidat krok" })).toBeInTheDocument();
    expect(screen.getByLabelText("Název kroku")).toHaveValue("Discovery interviews");
    await user.click(screen.getByRole("tab", { name: "Prototyp" }));
    await user.click(screen.getByRole("button", { name: "Mobil" }));
    expect(document.querySelector('[data-brief-prototype-viewport="mobile"]')).not.toBeNull();
    expect(screen.getByText("Obrazovky")).toBeInTheDocument();
    view.unmount();

    // Partial workspace with only an overview summary renders every section gracefully.
    const partialApi = seedApi({ mode: "new_project", overview: { summary: "Only a summary." } });
    const partialView = render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          api={partialApi}
          authStatus="authenticated"
          connection="online"
          project={PROJECT}
          locale="en"
        />
      </ThemeProvider>,
    );
    const partialUser = userEvent.setup();
    await partialUser.click(
      await screen.findByRole("button", { name: `Open brief: ${BRIEF_TITLE}` }),
    );
    await waitFor(() =>
      expect(document.querySelector('[data-brief-workspace-view="environment"]')).not.toBeNull(),
    );
    expect(document.querySelector('[data-brief-mode-badge="new_project"]')).toHaveTextContent(
      "New project",
    );
    expect(screen.getByLabelText("Summary / vision")).toHaveValue("Only a summary.");
    await partialUser.click(screen.getByRole("tab", { name: "Logical steps" }));
    expect(screen.getByText("No logical steps yet.")).toBeInTheDocument();
    await partialUser.click(screen.getByRole("tab", { name: "Flows & algorithms" }));
    expect(screen.getByText("No diagrams yet.")).toBeInTheDocument();
    await partialUser.click(screen.getByRole("tab", { name: "Data model" }));
    expect(screen.getByText("No data models yet.")).toBeInTheDocument();
    await partialUser.click(screen.getByRole("tab", { name: "Prototype" }));
    expect(screen.getByText(/No prototype yet/)).toBeInTheDocument();
    await partialUser.click(screen.getByRole("tab", { name: "Task plan" }));
    expect(screen.getByText("No task plan yet.")).toBeInTheDocument();
    await partialUser.click(screen.getByRole("tab", { name: "Agents & sources" }));
    expect(screen.getByText("No activity yet.")).toBeInTheDocument();
    expect(screen.getByText("No sources yet.")).toBeInTheDocument();
    partialView.unmount();

    // Legacy brief with an empty workspace object keeps opening in the classic editor.
    const legacyApi = seedApi({});
    render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          api={legacyApi}
          authStatus="authenticated"
          connection="online"
          project={PROJECT}
          locale="en"
        />
      </ThemeProvider>,
    );
    const legacyUser = userEvent.setup();
    await legacyUser.click(
      await screen.findByRole("button", { name: `Open brief: ${BRIEF_TITLE}` }),
    );
    await screen.findByLabelText("Brief graph canvas");
    expect(document.querySelector('[data-brief-workspace-view="environment"]')).toBeNull();
  });

  it("opens, navigates and saves a Brief v2 workspace from the BriefModule", async () => {
    const v2Workspace: BriefWorkspaceView = {
      schema_version: 2,
      mode: "mock",
      overview: {
        summary: "ActiJobs v2 integration brief",
        apps: [{ key: "business", name: "ActiJobs Business" }],
        open_questions: ["Who owns the approval flow?"],
        sources: [
          {
            kind: "bookstack",
            label: "BookStack kniha: Homepage",
            url: "https://bookstack.vpn.actijobs.com/books/homepage",
          },
          {
            kind: "repository",
            label: "Repo ActiJobs (read-only scaffold)",
            path: "D:\\dev\\ActiJobs",
          },
        ],
      },
      spec_nodes: [
        { id: "portfolio-root", kind: "portfolio", title: "ActiJobs portfolio", order: 0 },
        {
          id: "app-business",
          parent_id: "portfolio-root",
          app_key: "business",
          kind: "app",
          title: "Business app",
          order: 1,
        },
        {
          id: "page-home",
          parent_id: "app-business",
          app_key: "business",
          kind: "page",
          title: "Business dashboard",
          summary: "Original summary",
          status: "documented",
          screen_id: "screen-home",
          source_refs: [
            { kind: "bookstack", label: "BookStack: Homepage", url: "https://bookstack.vpn.actijobs.com/books/homepage/page/home" },
            { kind: "repository", label: "Razor: Business/Pages/Home.razor", path: "Business/Pages/Home.razor" },
          ],
          order: 2,
        },
      ],
      spec_edges: [],
      screens: [
        {
          id: "screen-home",
          app_key: "business",
          route: "/ucet",
          title: "Business dashboard",
          layout: "dashboard",
          sections: [{ id: "sec-1", kind: "header", title: "Dashboard", text: "Overview" }],
          source_refs: [
            { kind: "bookstack", label: "BookStack: Homepage", url: "https://bookstack.vpn.actijobs.com/books/homepage/page/home" },
            { kind: "repository", label: "Razor: Business/Pages/Home.razor", path: "Business/Pages/Home.razor" },
          ],
          states: ["active"],
          actions: ["Open"],
        },
      ],
    };
    const api = seedApi(v2Workspace);
    const { user } = await openEnvironment(api);

    const tabs = screen.getAllByRole("tab").map((tab) => tab.textContent?.trim());
    expect(tabs).toEqual([
      "Overview",
      "User journeys",
      "Functional map",
      "Catalog",
      "Flows & algorithms",
      "Data model",
      "Prototype",
      "Task plan",
      "Agents & sources",
    ]);

    // App cards deep-link into Catalog pre-filtered to the selected application.
    fireEvent.click(document.querySelector('[data-brief-app-open="business"]') as HTMLElement);
    await waitFor(() =>
      expect(document.querySelector('[data-brief-catalog-tree="true"]')).not.toBeNull(),
    );
    expect(screen.getByRole("tab", { name: "Catalog" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(
      document.querySelector<HTMLSelectElement>('[data-brief-catalog-filter="app"]')?.value,
    ).toBe("business");
    expect(document.querySelector('[data-brief-catalog-row="page-home"]')).not.toBeNull();
    expect(document.querySelector('[data-brief-catalog-row="app-business"]')).toHaveAttribute(
      "data-selected",
      "true",
    );
    await user.click(screen.getByRole("tab", { name: "Overview" }));

    // Overview counters navigate to the related workspace section.
    fireEvent.click(
      document.querySelector('[data-brief-count-nav="functions"]') as HTMLElement,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-brief-map="true"]')).not.toBeNull(),
    );
    expect(document.querySelector('[data-brief-map="true"]')).toHaveAttribute(
      "data-map-focus",
      "portfolio-root",
    );
    expect(screen.getByRole("tab", { name: "Functional map" })).toHaveAttribute(
      "aria-selected",
      "true",
    );

    await user.click(screen.getByRole("tab", { name: "Catalog" }));
    await waitFor(() =>
      expect(document.querySelector('[data-brief-catalog-tree="true"]')).not.toBeNull(),
    );
    fireEvent.click(
      document.querySelector('[data-brief-catalog-row="page-home"]') as HTMLElement,
    );
    const titleInput = await screen.findByLabelText("Step title");
    expect(titleInput).toHaveValue("Business dashboard");
    fireEvent.change(titleInput, { target: { value: "Business home" } });
    expect(document.querySelector('[data-dirty="true"]')).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    const saved = api.state.briefs.get(BRIEF_ID)!;
    expect(saved.workspace?.schema_version).toBe(2);
    expect(saved.workspace?.spec_nodes?.find((node) => node.id === "page-home")?.title).toBe(
      "Business home",
    );
    expect(saved.workspace?.screens).toHaveLength(1);
    expect(saved.workspace?.screens?.[0]?.id).toBe("screen-home");
    expect(api.state.updateInputs[0]?.workspace?.screens?.[0]?.sections?.[0]?.id).toBe("sec-1");

    // Shared selection: the node chosen in Catalog opens in the Functional map inspector.
    await user.click(screen.getByRole("tab", { name: "Functional map" }));
    await waitFor(() =>
      expect(document.querySelector('[data-map-inspector="true"]')).toHaveAttribute(
        "data-map-inspector-node",
        "page-home",
      ),
    );

    await user.click(screen.getByRole("tab", { name: "Prototype" }));
    await waitFor(() =>
      expect(document.querySelector('[data-brief-gallery="true"]')).not.toBeNull(),
    );
    expect(document.querySelector('[data-brief-gallery-screen="screen-home"]')).not.toBeNull();

    await user.click(screen.getByRole("tab", { name: "Agents & sources" }));
    const sourceSearch = await screen.findByLabelText("Filter sources…");
    expect(document.querySelector('[data-brief-agent-source-count="true"]')).toHaveTextContent(
      "2 of 2 sources",
    );
    fireEvent.change(sourceSearch, { target: { value: "Homepage" } });
    expect(document.querySelector('[data-brief-agent-source-count="true"]')).toHaveTextContent(
      "1 of 2 sources",
    );
    expect(document.querySelectorAll("[data-brief-agent-source]")).toHaveLength(1);
    expect(
      document.querySelector('[data-brief-agent-source-usage="true"]'),
    ).toHaveTextContent("1 nodes · 1 screens");
    fireEvent.change(sourceSearch, { target: { value: "neexistujici-zdroj" } });
    expect(document.querySelector('[data-brief-agent-source-empty="true"]')).toHaveTextContent(
      "No sources match the filter.",
    );
  });
});
