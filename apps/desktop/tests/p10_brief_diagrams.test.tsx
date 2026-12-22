import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import { createBriefI18n } from "../src/modules/brief/catalog";
import { BriefEnvironmentDiagrams } from "../src/modules/brief/BriefEnvironmentDiagrams";
import {
  layoutDiagramNodes,
  normalizeDiagramNodeKind,
} from "../src/modules/brief/diagramLayout";
import type {
  BriefWorkspaceDiagram,
  BriefWorkspaceView,
} from "../src/modules/brief/types";

const { t } = createBriefI18n("en");

const FLOW_DIAGRAM: BriefWorkspaceDiagram = {
  id: "diagram-flow",
  title: "Application flow",
  kind: "application_flow",
  description: "Across the three apps",
  nodes: [
    {
      id: "n1",
      kind: "start",
      title: "Candidate",
      text: "Browser",
      group: "public",
      x: 0.12,
      y: 0.3,
    },
    { id: "n2", kind: "process", title: "API", text: "Server", group: "shared", x: 0.5, y: 0.3 },
    { id: "n3", kind: "data", title: "Database", text: "Postgres", x: 0.88, y: 0.3 },
  ],
  edges: [
    { id: "e1", from: "n1", to: "n2", kind: "flow", label: "HTTPS" },
    { id: "e2", from: "n2", to: "n3", kind: "flow", label: "SQL" },
  ],
};

const ALGORITHM_DIAGRAM: BriefWorkspaceDiagram = {
  id: "diagram-algo",
  title: "Listing approval algorithm",
  kind: "algorithm",
  nodes: [
    { id: "a1", kind: "start", title: "Submit listing", x: 0.15, y: 0.5 },
    { id: "a2", kind: "decision", title: "Validate", text: "Check fields", x: 0.5, y: 0.5 },
    { id: "a3", kind: "end", title: "Approve", x: 0.85, y: 0.5 },
  ],
  edges: [
    { id: "ae1", from: "a1", to: "a2", label: "submit" },
    { id: "ae2", from: "a2", to: "a3", label: "ok" },
  ],
};

const STATE_DIAGRAM: BriefWorkspaceDiagram = {
  id: "diagram-state",
  title: "Order state machine",
  kind: "state_machine",
  nodes: [
    { id: "s1", kind: "start", title: "Draft" },
    { id: "s2", kind: "state", title: "Submitted" },
    { id: "s3", kind: "decision", title: "Review" },
    { id: "s4", kind: "end", title: "Approved" },
  ],
  edges: [
    { id: "se1", from: "s1", to: "s2", label: "submit" },
    { id: "se2", from: "s2", to: "s3", label: "check" },
    { id: "se3", from: "s3", to: "s4", label: "approve" },
  ],
};

const ALL_DIAGRAMS = [FLOW_DIAGRAM, ALGORITHM_DIAGRAM, STATE_DIAGRAM];

function makeWorkspace(diagrams: BriefWorkspaceDiagram[]): BriefWorkspaceView {
  return { schema_version: 2, mode: "mock", diagrams };
}

function renderDiagrams(
  diagrams: BriefWorkspaceDiagram[] = ALL_DIAGRAMS,
  options: { disabled?: boolean } = {},
) {
  const onChange = vi.fn<(next: BriefWorkspaceView) => void>();
  const initialWorkspace = makeWorkspace(diagrams);
  function Harness() {
    const [workspace, setWorkspace] = React.useState<BriefWorkspaceView>(initialWorkspace);
    return (
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefEnvironmentDiagrams
          workspace={workspace}
          t={t}
          disabled={options.disabled}
          onChange={(next) => {
            onChange(next);
            setWorkspace(next);
          }}
        />
      </ThemeProvider>
    );
  }
  const view = render(<Harness />);
  const lastWorkspace = () => onChange.mock.calls[onChange.mock.calls.length - 1]?.[0];
  return { view, onChange, lastWorkspace };
}

function diagramFrom(workspace: BriefWorkspaceView | undefined, id: string) {
  return workspace?.diagrams?.find((diagram) => diagram.id === id);
}

describe("P10 curated Brief diagrams on React Flow", () => {
  it("renders a flow diagram with React Flow nodes, edges, labels, markers and controls", () => {
    renderDiagrams();
    const canvas = screen.getByLabelText("Diagram canvas");
    expect(canvas).toHaveAttribute("data-brief-diagram", "diagram-flow");
    expect(canvas).toHaveAttribute("data-brief-diagram-canvas", "diagram-flow");
    expect(canvas).toHaveAttribute("data-brief-diagram-kind", "application_flow");
    expect(canvas).toHaveAttribute("data-brief-diagram-layout", "coordinates");

    expect(canvas.querySelectorAll("[data-brief-node-id]")).toHaveLength(3);
    expect(canvas.querySelectorAll("[data-brief-edge]")).toHaveLength(2);
    expect(within(canvas).getByText("Candidate")).toBeInTheDocument();
    expect(within(canvas).getByText("Browser")).toBeInTheDocument();
    expect(within(canvas).getByText("API")).toBeInTheDocument();
    expect(within(canvas).getByText("Database")).toBeInTheDocument();
    expect(within(canvas).getByText("HTTPS")).toBeInTheDocument();
    expect(within(canvas).getByText("SQL")).toBeInTheDocument();

    const edge = canvas.querySelector('[data-brief-edge="e1"]');
    expect(edge).toHaveAttribute("data-edge-from", "n1");
    expect(edge).toHaveAttribute("data-edge-to", "n2");
    expect(edge).toHaveAttribute("data-edge-label", "HTTPS");
    const edgeLabel = canvas.querySelector('[data-brief-edge-label="e1"]');
    expect(edgeLabel).toHaveTextContent("HTTPS");

    // React Flow markers and chrome.
    expect(canvas.querySelector("marker")).not.toBeNull();
    expect(canvas.querySelector('[data-testid="rf__controls"]')).not.toBeNull();
    expect(canvas.querySelector('[data-testid="rf__background"]')).not.toBeNull();
    expect(canvas.querySelector(".react-flow__minimap")).not.toBeNull();

    // Node kinds are exposed as hooks and token-based styles.
    const startNode = canvas.querySelector('[data-brief-node-id="n1"]');
    expect(startNode).toHaveAttribute("data-node-kind", "start");
    const startContent = canvas.querySelector('[data-diagram-node="n1"]');
    expect(startContent).toHaveAttribute("data-diagram-kind", "start");
    expect(startContent?.getAttribute("style")).toContain("var(--atrium-node-success)");
    expect(canvas.querySelector('[data-brief-node-id="n2"]')).toHaveAttribute(
      "data-node-kind",
      "process",
    );
    expect(canvas.querySelector('[data-brief-node-id="n3"]')).toHaveAttribute(
      "data-node-kind",
      "data",
    );
  });

  it("selects a node, fills the inspector and edits its title through onChange", async () => {
    const user = userEvent.setup();
    const { lastWorkspace } = renderDiagrams();
    const canvas = screen.getByLabelText("Diagram canvas");

    expect(within(canvas).getByRole("button", { name: "API" })).toBeInTheDocument();
    await user.click(canvas.querySelector('[data-brief-node-id="n2"]') as HTMLElement);
    expect(canvas.querySelector('[data-brief-node-id="n2"]')).toHaveAttribute(
      "data-node-selected",
      "true",
    );
    expect(document.querySelector('[data-brief-node-editor="n2"]')).not.toBeNull();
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
    expect(within(canvas).getByText("Core API")).toBeInTheDocument();
    expect(diagramFrom(lastWorkspace(), "diagram-flow")?.nodes?.find((n) => n.id === "n2")).toMatchObject({
      title: "Core API",
      text: "Server",
      group: "shared",
    });
  });

  it("adds and deletes nodes from the inspector", async () => {
    const user = userEvent.setup();
    const { lastWorkspace } = renderDiagrams();
    const canvas = screen.getByLabelText("Diagram canvas");

    await user.click(screen.getByRole("button", { name: "Add node" }));
    expect(canvas.querySelectorAll("[data-brief-node-id]")).toHaveLength(4);
    expect(document.querySelector('[data-brief-node-editor="node-1"]')).not.toBeNull();
    expect(screen.getByLabelText("Node title")).toHaveValue("New node");
    expect(
      diagramFrom(lastWorkspace(), "diagram-flow")?.nodes?.find((node) => node.id === "node-1"),
    ).toMatchObject({ title: "New node", kind: "step" });
    expect(within(canvas).getByText("New node")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Delete node" }));
    expect(canvas.querySelectorAll("[data-brief-node-id]")).toHaveLength(3);
    expect(diagramFrom(lastWorkspace(), "diagram-flow")?.nodes?.map((node) => node.id)).toEqual([
      "n1",
      "n2",
      "n3",
    ]);
    expect(screen.getByText("Select a node to inspect it.")).toBeInTheDocument();
  });

  it("adds and deletes edges with labels", async () => {
    const user = userEvent.setup();
    const { lastWorkspace } = renderDiagrams();
    const canvas = screen.getByLabelText("Diagram canvas");

    await user.selectOptions(screen.getByLabelText("From"), "n1");
    await user.selectOptions(screen.getByLabelText("To"), "n3");
    await user.type(screen.getByLabelText("Edge label"), "sync");
    await user.click(screen.getByRole("button", { name: "Add edge" }));

    expect(canvas.querySelectorAll("[data-brief-edge]")).toHaveLength(3);
    const addedEdge = diagramFrom(lastWorkspace(), "diagram-flow")?.edges?.find(
      (edge) => edge.id === "edge-1",
    );
    expect(addedEdge).toMatchObject({ from: "n1", to: "n3", label: "sync" });
    expect(document.querySelector('[data-brief-edge-row="edge-1"]')).toHaveTextContent("sync");
    expect(canvas.querySelector('[data-brief-edge-label="edge-1"]')).toHaveTextContent("sync");

    await user.click(screen.getByRole("button", { name: "Delete edge e1" }));
    expect(canvas.querySelectorAll("[data-brief-edge]")).toHaveLength(2);
    expect(canvas.querySelector('[data-brief-edge="e1"]')).toBeNull();
    expect(diagramFrom(lastWorkspace(), "diagram-flow")?.edges?.map((edge) => edge.id)).toEqual([
      "e2",
      "edge-1",
    ]);
  });

  it("steps through algorithm diagrams, highlighting the active node and edge", async () => {
    const user = userEvent.setup();
    renderDiagrams();
    const canvas = screen.getByLabelText("Diagram canvas");
    expect(document.querySelector('[data-brief-step-through="true"]')).toBeNull();

    await user.selectOptions(screen.getByLabelText("Diagram"), "diagram-algo");
    await waitFor(() =>
      expect(screen.getByLabelText("Diagram canvas")).toHaveAttribute(
        "data-brief-diagram-canvas",
        "diagram-algo",
      ),
    );
    expect(document.querySelector('[data-brief-step-through="true"]')).not.toBeNull();
    expect(screen.getByText("Step 1 / 3")).toBeInTheDocument();
    expect(canvas.querySelector('[data-brief-node-id="a1"]')).toHaveAttribute(
      "data-node-step-active",
      "true",
    );
    expect(canvas.querySelector('[data-brief-node-id="a2"]')).toHaveAttribute(
      "data-node-step-active",
      "false",
    );
    expect(document.querySelector('[data-step-active-node="a1"]')).toHaveTextContent(
      "Submit listing",
    );
    expect(canvas.querySelector('[data-brief-edge="ae1"]')).toHaveAttribute(
      "data-edge-step-active",
      "false",
    );
    expect(screen.getByRole("button", { name: "Previous step" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Next step" }));
    expect(screen.getByText("Step 2 / 3")).toBeInTheDocument();
    expect(canvas.querySelector('[data-brief-node-id="a2"]')).toHaveAttribute(
      "data-node-step-active",
      "true",
    );
    expect(canvas.querySelector('[data-brief-node-id="a1"]')).toHaveAttribute(
      "data-node-step-active",
      "false",
    );
    expect(canvas.querySelector('[data-brief-edge="ae1"]')).toHaveAttribute(
      "data-edge-step-active",
      "true",
    );
    expect(canvas.querySelector('[data-brief-edge="ae2"]')).toHaveAttribute(
      "data-edge-step-active",
      "false",
    );
    expect(document.querySelector('[data-step-active-node="a2"]')).toHaveTextContent("Validate");

    await user.click(screen.getByRole("button", { name: "Next step" }));
    expect(screen.getByText("Step 3 / 3")).toBeInTheDocument();
    expect(canvas.querySelector('[data-brief-node-id="a3"]')).toHaveAttribute(
      "data-node-step-active",
      "true",
    );
    expect(canvas.querySelector('[data-brief-edge="ae2"]')).toHaveAttribute(
      "data-edge-step-active",
      "true",
    );
    expect(screen.getByRole("button", { name: "Next step" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Previous step" }));
    expect(screen.getByText("Step 2 / 3")).toBeInTheDocument();
    expect(canvas.querySelector('[data-brief-node-id="a2"]')).toHaveAttribute(
      "data-node-step-active",
      "true",
    );
  });

  it("switches to a state machine diagram, uses dagre for missing coordinates and keeps step-through", async () => {
    const user = userEvent.setup();
    renderDiagrams();

    await user.selectOptions(screen.getByLabelText("Diagram"), "diagram-state");
    await waitFor(() =>
      expect(screen.getByLabelText("Diagram canvas")).toHaveAttribute(
        "data-brief-diagram-canvas",
        "diagram-state",
      ),
    );
    const canvas = screen.getByLabelText("Diagram canvas");
    expect(canvas).toHaveAttribute("data-brief-diagram-kind", "state_machine");
    expect(canvas).toHaveAttribute("data-brief-diagram-layout", "dagre");
    expect(screen.getByLabelText("Diagram")).toHaveValue("diagram-state");
    expect(canvas.querySelectorAll("[data-brief-node-id]")).toHaveLength(4);
    expect(canvas.querySelectorAll("[data-brief-edge]")).toHaveLength(3);

    const kinds = ["s1", "s2", "s3", "s4"].map((id) =>
      canvas.querySelector(`[data-brief-node-id="${id}"]`)?.getAttribute("data-node-kind"),
    );
    expect(kinds).toEqual(["start", "state", "decision", "end"]);
    const positions = [...canvas.querySelectorAll("[data-brief-node-id]")].map((node) => {
      const x = Number(node.getAttribute("data-node-x"));
      const y = Number(node.getAttribute("data-node-y"));
      expect(Number.isFinite(x)).toBe(true);
      expect(Number.isFinite(y)).toBe(true);
      return `${x}:${y}`;
    });
    expect(new Set(positions).size).toBe(4);

    expect(screen.getByText("Step 1 / 4")).toBeInTheDocument();
    expect(canvas.querySelector('[data-brief-node-id="s1"]')).toHaveAttribute(
      "data-node-step-active",
      "true",
    );
    await user.click(screen.getByRole("button", { name: "Next step" }));
    expect(screen.getByText("Step 2 / 4")).toBeInTheDocument();
    expect(canvas.querySelector('[data-brief-node-id="s2"]')).toHaveAttribute(
      "data-node-step-active",
      "true",
    );
    expect(canvas.querySelector('[data-brief-edge="se1"]')).toHaveAttribute(
      "data-edge-step-active",
      "true",
    );

    await user.selectOptions(screen.getByLabelText("Diagram"), "diagram-flow");
    await waitFor(() =>
      expect(screen.getByLabelText("Diagram canvas")).toHaveAttribute(
        "data-brief-diagram-canvas",
        "diagram-flow",
      ),
    );
    expect(document.querySelector('[data-brief-step-through="true"]')).toBeNull();
    expect(screen.getByText("Select a node to inspect it.")).toBeInTheDocument();
  });

  it("renders the empty state when the workspace has no diagrams", () => {
    renderDiagrams([]);
    expect(document.querySelector('[data-brief-diagrams-empty="true"]')).not.toBeNull();
    expect(screen.getByText("No diagrams yet.")).toBeInTheDocument();
    expect(screen.queryByLabelText("Diagram canvas")).toBeNull();
  });

  it("lays out normalized/pixel coordinates deterministically and falls back to dagre", () => {
    const normalized = layoutDiagramNodes({
      id: "n",
      title: "Normalized",
      nodes: [
        { id: "a", title: "A", x: 0.5, y: 0.5 },
        { id: "b", title: "B", x: 0.15, y: 0.3 },
      ],
      edges: [],
    });
    expect(normalized.source).toBe("coordinates");
    expect(normalized.boxes.get("a")).toEqual({ x: 366, y: 228, width: 168, height: 64 });
    expect(normalized.boxes.get("b")).toEqual({
      x: 40 + 0.15 * 820 - 84,
      y: 40 + 0.3 * 440 - 32,
      width: 168,
      height: 64,
    });

    const pixel = layoutDiagramNodes({
      id: "p",
      title: "Pixel",
      nodes: [{ id: "a", title: "A", x: 150, y: 120 }],
      edges: [],
    });
    expect(pixel.source).toBe("coordinates");
    expect(pixel.boxes.get("a")).toEqual({ x: 66, y: 88, width: 168, height: 64 });

    const dagreInput: BriefWorkspaceDiagram = {
      id: "d",
      title: "Dagre",
      nodes: [
        { id: "a", title: "A" },
        { id: "b", title: "B" },
        { id: "c", title: "C" },
      ],
      edges: [
        { id: "e1", from: "a", to: "b" },
        { id: "e2", from: "b", to: "c" },
        { id: "missing", from: "a", to: "nope" },
      ],
    };
    const first = layoutDiagramNodes(dagreInput);
    const second = layoutDiagramNodes(dagreInput);
    expect(first.source).toBe("dagre");
    expect([...first.boxes.entries()]).toEqual([...second.boxes.entries()]);
    expect(first.boxes.size).toBe(3);
    const points = new Set(
      [...first.boxes.values()].map((box) => `${box.x}:${box.y}`),
    );
    expect(points.size).toBe(3);
    for (const box of first.boxes.values()) {
      expect(Number.isFinite(box.x)).toBe(true);
      expect(Number.isFinite(box.y)).toBe(true);
      expect(box.width).toBe(168);
      expect(box.height).toBe(64);
    }
    expect(normalizeDiagramNodeKind("step", "application_flow")).toBe("process");
    expect(normalizeDiagramNodeKind(undefined, "state_machine")).toBe("state");
    expect(normalizeDiagramNodeKind("Database")).toBe("data");
  });
});
