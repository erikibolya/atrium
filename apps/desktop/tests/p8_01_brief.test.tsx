import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import { BriefModule } from "../src/modules/brief";
import {
  ACTIVE_KNOWLEDGE_ID,
  BRIEF_ID,
  CAPTURE_ID,
  PROJECT_ID,
  createFakeBriefApi,
  makeBrief,
} from "./p8_01_brief_fakes";

const PROJECT = { id: PROJECT_ID, name: "Checkout Revamp" };

async function openWorkspace(
  api = createFakeBriefApi(),
  options: { locale?: "en" | "cs"; onOpenTask?: (id: string) => void; title?: string } = {},
) {
  const user = userEvent.setup();
  const view = render(
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule
        api={api}
        authStatus="authenticated"
        connection="online"
        project={PROJECT}
        locale={options.locale ?? "en"}
        onOpenTask={options.onOpenTask}
      />
    </ThemeProvider>,
  );
  const openButton = await screen.findByRole("button", {
    name: options.locale === "cs"
      ? `Otevřít zadání: ${options.title ?? "Checkout brief"}`
      : `Open brief: ${options.title ?? "Checkout brief"}`,
  });
  await user.click(openButton);
  await screen.findByLabelText(
    options.locale === "cs" ? "Plátno grafu zadání" : "Brief graph canvas",
  );
  return { api, user, view };
}

describe("P8-01 Atrium Brief authoring workspace", () => {
  it("keeps submission pending until the displayed revision is confirmed", async () => {
    const { user, api } = await openWorkspace();
    const trigger = screen.getByRole("button", { name: "Submit for review" });
    await user.type(screen.getByLabelText("Submission note (optional)"), "Check totals");
    await user.click(trigger);
    expect(api.state.briefs.get(BRIEF_ID)?.status).toBe("draft");
    expect(api.state.reviews.get(BRIEF_ID)).toEqual([]);
    const dialog = screen.getByRole("dialog", { name: /Submit for review/ });
    expect(dialog).toHaveTextContent("Checkout brief");
    expect(dialog).toHaveTextContent("revision 1");
    expect(dialog).toHaveTextContent("Check totals");
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());
    expect(screen.getByLabelText("Submission note (optional)")).toHaveValue("Check totals");
    expect(api.state.reviews.get(BRIEF_ID)).toEqual([]);
  });

  it.each(["restore", "reload"])("keeps edits made while a revision %s is in flight", async (action) => {
    const api = createFakeBriefApi();
    await api.updateBrief(PROJECT_ID, BRIEF_ID, { title: "Second revision" }, 1);
    const { user } = await openWorkspace(api, { title: "Second revision" });
    const title = screen.getByLabelText("Title");
    const change = (value: string) => fireEvent.change(title, { target: { value } });
    const save = () => user.click(screen.getByRole("button", { name: "Save" }));
    const revision = () => document.querySelector("[data-brief-revision]")?.getAttribute("data-brief-revision");
    let release!: () => void;
    const reply = new Promise<void>((resolve) => { release = resolve; });
    if (action === "restore") {
      const restore = api.restoreRevision;
      api.restoreRevision = async (...args) => {
        const restored = await restore(...args);
        await reply;
        return restored;
      };
      const button = document.querySelector<HTMLButtonElement>('[data-revision-row="1"] button')!;
      await user.click(button);
      expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Checkout brief");
    } else {
      await api.updateBrief(PROJECT_ID, BRIEF_ID, { title: "Other client's revision" }, 2);
      change("Before conflict");
      await save();
      const get = api.getBrief;
      api.getBrief = async (...args) => {
        const latest = await get(...args);
        await reply;
        return latest;
      };
      await user.click(await screen.findByRole("button", { name: "Reload latest" }));
    }

    expect(revision()).toBe("2");
    change("Edited during request");
    await act(async () => { release(); await reply; });
    expect(title).toHaveValue("Edited during request");
    expect(document.querySelector('[data-dirty="true"]')).not.toBeNull();
    if (action === "restore") {
      expect(revision()).toBe("3");
      await save();
      await waitFor(() => expect(revision()).toBe("4"));
      expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Edited during request");
    } else {
      // Another client's revision must remain protected until explicitly reloaded.
      expect(revision()).toBe("2");
      await save();
      expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Other client's revision");
      expect(title).toHaveValue("Edited during request");
      await user.click(await screen.findByRole("button", { name: "Reload latest" }));
      await waitFor(() => expect(title).toHaveValue("Other client's revision"));
      expect(revision()).toBe("3");
    }
  });

  it("lists/creates/opens briefs and supports graph editing, save conflict handling and revisions", async () => {
    const api = createFakeBriefApi();
    const { user, view } = await openWorkspace(api);

    // List previously had the seeded brief; create a second empty brief and return.
    await user.click(screen.getByRole("button", { name: "Project contents" }));
    await screen.findByRole("heading", { name: "Project contents" });
    await user.click(screen.getByText("Create or import a document"));
    await user.type(screen.getByLabelText("Brief title"), "Second brief");
    await user.click(screen.getByRole("button", { name: "Create brief" }));
    await screen.findByLabelText("Brief graph canvas");
    expect(api.state.briefs.size).toBe(2);

    await user.click(screen.getByRole("button", { name: "Project contents" }));
    const openSeeded = await screen.findByRole("button", {
      name: "Open brief: Checkout brief",
    });
    await user.click(openSeeded);
    const canvas = await screen.findByLabelText("Brief graph canvas");
    const taskNode = canvas.querySelector('[data-node-id="task"]') as SVGGElement;
    expect(taskNode).not.toBeNull();
    expect(taskNode).toHaveAttribute("data-node-x", "0.4000");
    expect(canvas.querySelectorAll('[data-node-id]').length).toBe(3);
    expect(canvas.querySelector('[data-edge-id="e1"]')).toHaveAttribute("data-edge-kind", "dependency");

    // Keyboard move + undo/redo.
    taskNode.focus();
    fireEvent.keyDown(taskNode, { key: "ArrowRight" });
    await waitFor(() => expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute("data-node-x", "0.4200"));
    await user.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute("data-node-x", "0.4000"));
    await user.click(screen.getByRole("button", { name: "Redo" }));
    await waitFor(() => expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute("data-node-x", "0.4200"));
    await user.click(screen.getByRole("button", { name: "Undo" }));

    // Add node (selected), delete it, undo restores it.
    await user.click(screen.getByRole("button", { name: "Add node" }));
    expect(canvas.querySelectorAll("[data-node-id]").length).toBe(4);
    await user.click(screen.getByRole("button", { name: "Delete selected" }));
    expect(canvas.querySelectorAll("[data-node-id]").length).toBe(3);
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(canvas.querySelectorAll("[data-node-id]").length).toBe(4);
    await user.click(screen.getByRole("button", { name: "Delete selected" }));

    // Connect two nodes in flow mode.
    await user.click(screen.getByRole("button", { name: "Connect" }));
    await user.click(canvas.querySelector('[data-node-id="goal"]') as SVGGElement);
    await user.click(canvas.querySelector('[data-node-id="task"]') as SVGGElement);
    expect(canvas.querySelectorAll("[data-edge-id]").length).toBe(2);

    // Zoom controls.
    const zoomBefore = canvas.getAttribute("data-zoom");
    await user.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(canvas.getAttribute("data-zoom")).not.toBe(zoomBefore);
    await user.click(screen.getByRole("button", { name: "Fit" }));
    expect(canvas.getAttribute("data-zoom")).toBe("1");

    // Explicit save increments revision and persists title.
    const titleInput = screen.getByLabelText("Title");
    await user.clear(titleInput);
    await user.type(titleInput, "Checkout brief v2");
    expect(document.querySelector('[data-dirty="true"]')).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    await waitFor(() =>
      expect(document.querySelector("[data-brief-revision]")).toHaveAttribute("data-brief-revision", "2"),
    );
    expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Checkout brief v2");

    // Conflict banner preserves local draft and explicit reload discards it.
    api.state.failNextUpdateConflict = true;
    await user.clear(titleInput);
    await user.type(titleInput, "Local draft kept");
    await user.click(screen.getByRole("button", { name: "Save" }));
    const conflict = await screen.findByRole("alert");
    expect(conflict).toHaveAttribute("data-brief-conflict", "true");
    expect(conflict).toHaveTextContent("Your local edits are preserved");
    expect(titleInput).toHaveValue("Local draft kept");
    await user.click(screen.getByRole("button", { name: "Reload latest" }));
    await waitFor(() => expect(screen.getByLabelText("Title")).toHaveValue("Checkout brief v2"));
    expect(document.querySelector('[data-brief-conflict="true"]')).toBeNull();

    // Revision history lists snapshots; restore opens a new revision.
    expect(document.querySelector('[data-revision-row="1"]')).not.toBeNull();
    expect(document.querySelector('[data-revision-row="2"]')).not.toBeNull();
    const restoreButtons = screen.getAllByRole("button", { name: "Restore" });
    await user.click(restoreButtons[restoreButtons.length - 1]!);
    await waitFor(() => expect(screen.getByLabelText("Title")).toHaveValue("Checkout brief"));
    expect(document.querySelector("[data-brief-revision]")).toHaveAttribute("data-brief-revision", "3");
    expect(view.container.querySelector('[data-brief-module="brief"]')).toHaveClass("bg-window", "text-primary");
  });

  it("previews editable conversion drafts, commits Backlog tasks and opens Hub task detail", async () => {
    const onOpenTask = vi.fn();
    const api = createFakeBriefApi();
    const { user } = await openWorkspace(api, { onOpenTask });
    const canvas = screen.getByLabelText("Brief graph canvas");

    // Multi-select with shift click.
    await user.click(canvas.querySelector('[data-node-id="task"]') as SVGGElement);
    fireEvent.click(canvas.querySelector('[data-node-id="goal"]') as SVGGElement, { shiftKey: true });
    expect(screen.getByText("2 selected")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Convert selected" }));

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Convert selected nodes")).toBeInTheDocument();
    const taskTitle = await within(dialog).findByLabelText("Task title task");
    expect((taskTitle as HTMLInputElement).value).toBe("Build checkout");
    await user.clear(taskTitle);
    await user.type(taskTitle, "Edited checkout task");
    await user.click(within(dialog).getByRole("button", { name: "Create Backlog tasks" }));

    await within(dialog).findByText("Linked tasks");
    expect(api.state.committed?.drafts.find((draft) => draft.node_id === "task")?.title).toBe(
      "Edited checkout task",
    );
    expect(api.state.committed?.tasks.every((task) => task.status === "backlog")).toBe(true);
    const openButtons = within(dialog).getAllByRole("button", { name: "Open in Hub" });
    await user.click(openButtons[0]!);
    expect(onOpenTask).toHaveBeenCalledTimes(1);
    expect(onOpenTask.mock.calls[0]![0]).toMatch(/^0193/);
  });

  it("renders markdown and sketch content as text (no HTML execution) and handles links/review", async () => {
    const api = createFakeBriefApi();
    const { user, view } = await openWorkspace(api);

    // Markdown preview shows raw markup as text; no injected script element exists.
    const preview = document.querySelector('[data-brief-markdown="true"]') as HTMLElement;
    expect(preview).toHaveTextContent("<script>alert(1)</script>");
    expect(view.container.querySelector("script")).toBeNull();

    // Sketch node inspector renders sanitized shapes/labels and clamps additions.
    const canvas = screen.getByLabelText("Brief graph canvas");
    await user.click(canvas.querySelector('[data-node-id="sk"]') as SVGGElement);
    const sketchSvg = await screen.findByLabelText("Sketch canvas");
    expect(sketchSvg.querySelector('[data-shape-kind="rectangle"]')).not.toBeNull();
    expect(sketchSvg.querySelector("img")).toBeNull();
    expect(sketchSvg).toHaveTextContent("Button <img src=x onerror=alert(1)>");
    const labelInput = screen.getByLabelText("Label s1") as HTMLInputElement;
    expect(labelInput.value).toBe("Button <img src=x onerror=alert(1)>");
    await user.click(screen.getByRole("button", { name: "+ Ellipse" }));
    expect(sketchSvg.querySelectorAll("[data-shape-id]").length).toBe(2);
    await user.click(screen.getByRole("button", { name: "Remove shape s1" }));
    expect(sketchSvg.querySelectorAll("[data-shape-id]").length).toBe(1);

    // Knowledge links show Proposed vs Active distinctly; broken links degrade gracefully.
    const activeBadge = document.querySelector('[data-knowledge-status="active"]') as HTMLElement;
    const proposedBadge = document.querySelector('[data-knowledge-status="proposed"]') as HTMLElement;
    expect(activeBadge).toHaveClass("border-success-border", "bg-success-bg", "text-success");
    expect(proposedBadge).toHaveClass("border-warning-border", "bg-warning-bg", "text-warning");
    expect(proposedBadge).toHaveTextContent("Proposed");
    expect(activeBadge).toHaveTextContent("Active");
    expect(screen.getByText(/never activates knowledge or sends it to agent prompts/)).toBeInTheDocument();
    expect(document.querySelector('[data-broken="true"]')).not.toBeNull();
    expect(document.querySelector('[data-broken-indicator="true"]')).toHaveTextContent("Broken link");

    // Add and remove link via fake API.
    await user.selectOptions(screen.getByLabelText("Link target kind"), "capture");
    await user.type(screen.getByLabelText("Target id"), CAPTURE_ID);
    await user.click(screen.getByRole("button", { name: "Add link" }));
    await waitFor(() =>
      expect(api.state.addLinkCalls).toContain(`capture:${CAPTURE_ID}`),
    );
    expect(await screen.findByText("Checkout capture")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove link: Active totals rule" }));
    await waitFor(() => expect(screen.queryByText("Active totals rule")).toBeNull());

    // Save sketch edits before submitting the clean revision for review.
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(document.querySelector("[data-brief-revision]")).toHaveAttribute("data-brief-revision", "2"),
    );

    // Review flow: submit, feedback-required request changes, approve.
    const confirm = async (name: string, revision: number, consequence: string, feedback?: string) => {
      const dialog = screen.getByRole("dialog", { name });
      expect(dialog).toHaveTextContent(`revision ${revision}`);
      expect(dialog).toHaveTextContent(consequence);
      if (feedback) expect(dialog).toHaveTextContent(feedback);
      expect(api.state.briefs.get(BRIEF_ID)?.revision).toBe(revision);
      await user.click(within(dialog).getByRole("button", { name }));
    };
    await user.click(screen.getByRole("button", { name: "Submit for review" }));
    await confirm("Submit for review", 2, "locks editing");
    await waitFor(() =>
      expect(document.querySelector("[data-brief-status]")).toHaveAttribute("data-brief-status", "in_review"),
    );
    await user.click(screen.getByRole("button", { name: "Request changes" }));
    expect(await screen.findByText("Feedback is required when requesting changes.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Feedback (required to request changes)"), "Clarify scope");
    await user.click(screen.getByRole("button", { name: "Request changes" }));
    await confirm("Request changes", 3, "returns the brief for editing", "Clarify scope");
    await waitFor(() =>
      expect(document.querySelector("[data-brief-status]")).toHaveAttribute(
        "data-brief-status",
        "changes_requested",
      ),
    );
    expect(document.querySelector('[data-review-action="changes_requested"]')).toHaveTextContent(
      "Clarify scope",
    );
    await user.click(screen.getByRole("button", { name: "Submit for review" }));
    await confirm("Submit for review", 4, "locks editing");
    await waitFor(() =>
      expect(document.querySelector("[data-brief-status]")).toHaveAttribute("data-brief-status", "in_review"),
    );
    await user.type(screen.getByLabelText("Feedback (required to request changes)"), "Looks good");
    await user.click(screen.getByRole("button", { name: "Approve brief" }));
    await confirm("Approve brief", 5, "immutable snapshot", "Looks good");
    await waitFor(() =>
      expect(document.querySelector("[data-brief-status]")).toHaveAttribute("data-brief-status", "approved"),
    );
    expect(document.querySelector('[data-review-action="approved"]')).toHaveTextContent("Looks good");
    expect(api.state.links.get(BRIEF_ID)).toBeTruthy();
  });

  it("edits sketch shape geometry with 0..1 clamping and persists it on save", async () => {
    const api = createFakeBriefApi();
    const { user } = await openWorkspace(api);
    const canvas = screen.getByLabelText("Brief graph canvas");
    await user.click(canvas.querySelector('[data-node-id="sk"]') as SVGGElement);
    const sketchSvg = await screen.findByLabelText("Sketch canvas");
    const rect = sketchSvg.querySelector('[data-shape-id="s1"] rect') as SVGRectElement;
    expect(rect).not.toBeNull();
    expect(Number(rect.getAttribute("x"))).toBeCloseTo(32);
    expect(Number(rect.getAttribute("y"))).toBeCloseTo(20);
    expect(Number(rect.getAttribute("width"))).toBeCloseTo(96);
    expect(Number(rect.getAttribute("height"))).toBeCloseTo(40);

    const xInput = screen.getByLabelText("X s1") as HTMLInputElement;
    expect(xInput).toHaveAttribute("data-shape-field", "x");
    expect(xInput).toHaveAttribute("data-shape-for", "s1");
    fireEvent.change(xInput, { target: { value: "0.5" } });
    await waitFor(() => expect(Number(rect.getAttribute("x"))).toBeCloseTo(160));
    fireEvent.change(screen.getByLabelText("Width s1"), { target: { value: "0.25" } });
    await waitFor(() => expect(Number(rect.getAttribute("width"))).toBeCloseTo(80));
    // Out-of-range values are clamped into 0..1.
    fireEvent.change(screen.getByLabelText("Y s1"), { target: { value: "2" } });
    await waitFor(() => expect(Number(rect.getAttribute("y"))).toBeCloseTo(200));
    fireEvent.change(screen.getByLabelText("Height s1"), { target: { value: "-0.5" } });
    await waitFor(() => expect(Number(rect.getAttribute("height"))).toBeCloseTo(0));
    fireEvent.change(screen.getByLabelText("Y s1"), { target: { value: "0.25" } });
    await waitFor(() => expect(Number(rect.getAttribute("y"))).toBeCloseTo(50));

    // Lines expose to_x/to_y geometry inputs in addition to x/y.
    await user.click(screen.getByRole("button", { name: "+ Line" }));
    const line = sketchSvg.querySelector('[data-shape-id="shape-1"] line') as SVGLineElement;
    expect(line).not.toBeNull();
    const toXInput = screen.getByLabelText("To X shape-1") as HTMLInputElement;
    expect(toXInput).toHaveAttribute("data-shape-field", "to_x");
    fireEvent.change(toXInput, { target: { value: "0.8" } });
    await waitFor(() => expect(Number(line.getAttribute("x2"))).toBeCloseTo(256));
    fireEvent.change(screen.getByLabelText("To Y shape-1"), { target: { value: "5" } });
    await waitFor(() => expect(Number(line.getAttribute("y2"))).toBeCloseTo(200));

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    const savedShapes = api.state.briefs.get(BRIEF_ID)!.sketches[0]!.shapes;
    expect(savedShapes.find((shape) => shape.id === "s1")).toMatchObject({
      x: 0.5,
      y: 0.25,
      width: 0.25,
      height: 0,
    });
    expect(savedShapes.find((shape) => shape.id === "shape-1")).toMatchObject({
      kind: "line",
      to_x: 0.8,
      to_y: 1,
    });
  });

  it("edits dependencies with the structured list and add select, persisting string[]", async () => {
    const base = makeBrief();
    const api = createFakeBriefApi({
      graph: {
        ...base.graph,
        nodes: base.graph.nodes.map((node) =>
          node.id === "task" ? { ...node, dependencies: ["goal", "missing-node"] } : node,
        ),
      },
    });
    const { user, view } = await openWorkspace(api);
    const canvas = screen.getByLabelText("Brief graph canvas");
    await user.click(canvas.querySelector('[data-node-id="task"]') as SVGGElement);

    const goalRow = document.querySelector('[data-dependency-id="goal"]') as HTMLElement;
    expect(goalRow).toHaveTextContent("Goal: checkout");
    expect(goalRow).toHaveTextContent("goal");
    expect(within(goalRow).getByRole("button")).toHaveAccessibleName("Remove dependency: goal");
    const missingRow = document.querySelector(
      '[data-dependency-id="missing-node"]',
    ) as HTMLElement;
    expect(missingRow).toHaveAttribute("data-dependency-missing", "true");
    expect(missingRow).toHaveTextContent("Not in graph");
    expect(missingRow).toHaveTextContent("missing-node");

    const addSelect = screen.getByLabelText("Add dependency") as HTMLSelectElement;
    expect(addSelect).toHaveAttribute("data-add-dependency", "true");
    expect(Array.from(addSelect.options).map((option) => option.value)).toEqual([
      "",
      "goal",
      "sk",
    ]);
    await user.selectOptions(addSelect, "sk");
    const sketchRow = document.querySelector('[data-dependency-id="sk"]') as HTMLElement;
    expect(sketchRow).toHaveTextContent("Sketch node");
    expect(sketchRow).toHaveTextContent("sk");

    // Remove a stale dependency id that is not present in the graph.
    await user.click(within(missingRow).getByRole("button"));
    await waitFor(() =>
      expect(document.querySelector('[data-dependency-id="missing-node"]')).toBeNull(),
    );

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(1));
    expect(
      api.state.briefs.get(BRIEF_ID)?.graph.nodes.find((node) => node.id === "task")
        ?.dependencies,
    ).toEqual(["goal", "sk"]);

    // Saving clears selection; re-select the node and remove the remaining dependencies.
    const refreshedCanvas = screen.getByLabelText("Brief graph canvas");
    await user.click(refreshedCanvas.querySelector('[data-node-id="task"]') as SVGGElement);
    await user.click(screen.getByRole("button", { name: "Remove dependency: goal" }));
    await user.click(screen.getByRole("button", { name: "Remove dependency: sk" }));
    await waitFor(() => expect(screen.getByText("No dependencies")).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.state.updateCalls).toBe(2));
    expect(
      api.state.briefs.get(BRIEF_ID)?.graph.nodes.find((node) => node.id === "task")
        ?.dependencies,
    ).toEqual([]);
    expect(view.container.querySelector('[data-brief-module="brief"]')).toHaveClass(
      "bg-window",
      "text-primary",
    );
  });

  it("renders Czech labels, theme tokens and supports keyboard shortcuts/dialog dismissal", async () => {
    const api = createFakeBriefApi({ title: "Czech brief" });
    const { user, view } = await openWorkspace(api, { locale: "cs", title: "Czech brief" });
    expect(screen.getByRole("heading", { name: "Atrium Brief" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Uložit" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Převést vybrané" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Recenze" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Historie revizí" })).toBeInTheDocument();
    expect(screen.getAllByText("Navrženo").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Aktivní").length).toBeGreaterThan(0);
    expect(document.documentElement.lang).toBe("cs");
    expect(view.container.querySelector('[data-brief-module="brief"]')).toHaveClass("bg-window", "text-primary");
    const rect = document.querySelector('[data-node-id="task"] rect') as SVGRectElement;
    expect(rect.style.fill).toBe("var(--atrium-node-bg)");

    // Escape closes the conversion dialog.
    const canvas = screen.getByLabelText("Plátno grafu zadání");
    await user.click(canvas.querySelector('[data-node-id="task"]') as SVGGElement);
    expect(screen.getByText("Závislosti")).toBeInTheDocument();
    expect(screen.getByLabelText("Přidat závislost")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Odebrat závislost: goal" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Převést vybrané" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});
