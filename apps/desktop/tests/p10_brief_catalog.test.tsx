import * as React from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ThemeProvider } from "@atrium/ui";

import {
  CATALOG_TREE_HEIGHT,
  BriefEnvironmentCatalog,
} from "../src/modules/brief/BriefEnvironmentCatalog";
import { createBriefI18n } from "../src/modules/brief/catalog";
import type { BriefSpecNode, BriefWorkspaceView } from "../src/modules/brief/types";

const { t: enT } = createBriefI18n("en");

function makeCatalogWorkspace(): BriefWorkspaceView {
  return {
    schema_version: 2,
    mode: "mock",
    overview: {
      summary: "Catalog demo workspace",
      apps: [
        { key: "business", name: "ActiJobs Business" },
        { key: "public", name: "ActiJobs Public" },
      ],
      open_questions: ["Which roles can approve?"],
    },
    spec_nodes: [
      {
        id: "n-root",
        kind: "portfolio",
        title: "ActiJobs portfolio",
        order: 0,
      },
      {
        id: "n-app",
        parent_id: "n-root",
        app_key: "business",
        kind: "app",
        title: "Business app",
        summary: "Employer portal",
        order: 1,
      },
      {
        id: "n-screen",
        parent_id: "n-app",
        app_key: "business",
        kind: "screen",
        title: "Jobs list",
        summary: "Browse jobs",
        detail: "Jobs list detail",
        route: "/jobs",
        status: "in_progress",
        screen_id: "scr-jobs",
        tags: ["jobs", "list"],
        source_refs: [
          {
            kind: "bookstack",
            label: "Jobs book",
            url: "https://bookstack.example/jobs",
            note: "Page 12",
          },
          { kind: "legacy", label: "Legacy source", url: "javascript:alert(1)" },
        ],
        order: 2,
      },
      {
        id: "n-action",
        parent_id: "n-screen",
        app_key: "business",
        kind: "action",
        title: "Approve listing",
        summary: "Approve or reject a listing",
        detail: "Action detail",
        status: "draft",
        screen_id: "scr-jobs",
        element_id: "approve-btn",
        order: 3,
      },
      {
        id: "n-rule",
        parent_id: "n-action",
        app_key: "business",
        kind: "rule",
        title: "Only verified employers",
        status: "approved",
        source_refs: [
          { kind: "repo", label: "JobRepository", path: "src/Jobs/JobRepository.cs" },
        ],
        order: 4,
      },
      {
        id: "n-other",
        parent_id: "n-app",
        app_key: "business",
        kind: "screen",
        title: "Employer settings",
        status: "draft",
        order: 5,
      },
      {
        id: "n-public",
        parent_id: "n-root",
        app_key: "public",
        kind: "app",
        title: "Public portal",
        order: 6,
      },
      {
        id: "n-search",
        parent_id: "n-public",
        app_key: "public",
        kind: "screen",
        title: "Job search",
        summary: "Candidate search",
        status: "approved",
        screen_id: "scr-search",
        order: 7,
      },
    ],
    spec_edges: [
      {
        id: "edge-1",
        from: "n-action",
        to: "n-rule",
        kind: "requires",
        label: "needs verification",
      },
      {
        id: "e-2",
        from: "n-search",
        to: "n-action",
        kind: "navigation",
        label: "opens detail",
      },
    ],
    screens: [
      {
        id: "scr-jobs",
        app_key: "business",
        route: "/jobs",
        title: "Jobs list",
        layout: "list",
        sections: [
          { id: "main", kind: "list", title: "Open jobs", items: ["Cashier"] },
        ],
        actions: ["Approve"],
      },
      {
        id: "scr-search",
        app_key: "public",
        route: "/search",
        title: "Job search",
        layout: "public_home",
        sections: [],
      },
    ],
  };
}

function rowIds(): string[] {
  return Array.from(document.querySelectorAll<HTMLElement>("[data-brief-catalog-row]")).map(
    (element) => element.getAttribute("data-brief-catalog-row") ?? "",
  );
}

function row(id: string): HTMLElement {
  const element = document.querySelector<HTMLElement>(`[data-brief-catalog-row="${id}"]`);
  if (!element) throw new Error(`Row not rendered: ${id}`);
  return element;
}

function countText(): string {
  return document.querySelector<HTMLElement>('[data-brief-catalog-count="true"]')?.textContent ?? "";
}

function detailRoot(): HTMLElement {
  const element = document.querySelector<HTMLElement>("[data-brief-catalog-detail]");
  if (!element) throw new Error("Detail panel not rendered");
  return element;
}

function detailId(): string {
  return detailRoot().getAttribute("data-brief-catalog-detail") ?? "";
}

interface HarnessProps {
  initial: BriefWorkspaceView;
  disabled?: boolean;
  onChange?: (next: BriefWorkspaceView) => void;
}

function CatalogHarness({ initial, disabled, onChange }: HarnessProps) {
  const [workspace, setWorkspace] = React.useState(initial);
  return (
    <BriefEnvironmentCatalog
      workspace={workspace}
      t={enT}
      disabled={disabled}
      onChange={(next) => {
        setWorkspace(next);
        onChange?.(next);
      }}
    />
  );
}

function renderCatalog(
  initial: BriefWorkspaceView = makeCatalogWorkspace(),
  options: { disabled?: boolean; onChange?: (next: BriefWorkspaceView) => void } = {},
) {
  const view = render(
    <ThemeProvider defaultTheme="atrium-dark">
      <CatalogHarness
        initial={initial}
        disabled={options.disabled}
        onChange={options.onChange}
      />
    </ThemeProvider>,
  );
  return { view, onChange: options.onChange };
}

describe("P10 Brief functional catalog", () => {
  beforeEach(() => {
    // jsdom reports zero layout metrics; give the virtualizer a realistic tree viewport.
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get: () => CATALOG_TREE_HEIGHT,
    });
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get: () => 720,
    });
    Object.defineProperty(HTMLElement.prototype, "scrollHeight", {
      configurable: true,
      get() {
        return Math.max(this.scrollTop + CATALOG_TREE_HEIGHT, 30 * 1500);
      },
    });
    // jsdom has no Element.scrollTo; emulate it so virtualizer.scrollToIndex can move the viewport.
    Object.defineProperty(HTMLElement.prototype, "scrollTo", {
      configurable: true,
      writable: true,
      value: function scrollTo(options: ScrollToOptions | number) {
        const top = typeof options === "number" ? options : options?.top;
        // Browsers do not emit scroll for a no-op scrollTo (including mount at 0).
        if (typeof top === "number" && this.scrollTop !== top) {
          this.scrollTop = top;
          this.dispatchEvent(new Event("scroll"));
        }
      },
    });
  });

  afterEach(() => {
    delete (HTMLElement.prototype as unknown as { clientHeight?: unknown }).clientHeight;
    delete (HTMLElement.prototype as unknown as { clientWidth?: unknown }).clientWidth;
    delete (HTMLElement.prototype as unknown as { scrollHeight?: unknown }).scrollHeight;
    delete (HTMLElement.prototype as unknown as { scrollTo?: unknown }).scrollTo;
  });

  it("renders the hierarchy with indentation, counts, coverage, icons and expand/collapse", () => {
    const errors = vi.spyOn(console, "error");
    renderCatalog();
    expect(errors.mock.calls.flat().join(" ")).not.toContain("flushSync was called");

    expect(screen.getByRole("tree")).toBeInTheDocument();
    expect(rowIds()).toEqual([
      "n-root",
      "n-app",
      "n-screen",
      "n-other",
      "n-public",
      "n-search",
    ]);
    expect(countText()).toBe("Showing 6 of 8 nodes");

    const root = row("n-root");
    const app = row("n-app");
    const screenRow = row("n-screen");
    expect(root).toHaveAttribute("data-depth", "0");
    expect(root).toHaveAttribute("aria-level", "1");
    expect(root.style.paddingLeft).toBe("6px");
    expect(app).toHaveAttribute("data-depth", "1");
    expect(app.style.paddingLeft).toBe("20px");
    expect(screenRow).toHaveAttribute("data-depth", "2");
    expect(screenRow.style.paddingLeft).toBe("34px");
    expect(screenRow).toHaveAttribute("aria-level", "3");
    expect(screenRow).toHaveAttribute("aria-expanded", "false");
    expect(screenRow).toHaveAttribute("role", "treeitem");
    expect(screenRow).toHaveTextContent("Jobs list");

    // Coverage line: 3 of 8 nodes resolve to a linked screen/mockup.
    const coverage = document.querySelector<HTMLElement>('[data-brief-catalog-coverage="true"]');
    expect(coverage).toHaveTextContent("Mockup coverage");
    expect(coverage).toHaveTextContent("3 / 5 nodes with linked mockup");
    expect(
      document.querySelector('[data-brief-catalog-open-questions="1"]'),
    ).not.toBeNull();

    // Row icons: mockup and source indicators.
    expect(screenRow).toHaveAttribute("data-has-mockup", "true");
    expect(screenRow).toHaveAttribute("data-has-sources", "true");
    expect(screenRow.querySelector('[data-brief-catalog-row-mockup="true"]')).not.toBeNull();
    expect(screenRow.querySelector('[data-brief-catalog-row-sources="true"]')).not.toBeNull();
    const actionRow = (() => {
      // n-action is initially hidden under the collapsed n-screen row.
      expect(document.querySelector('[data-brief-catalog-row="n-action"]')).toBeNull();
      return null;
    })();
    expect(actionRow).toBeNull();

    // Expand n-screen via its chevron; selecting does not change.
    fireEvent.click(screenRow.querySelector('[data-brief-catalog-toggle="n-screen"]') as HTMLElement);
    expect(countText()).toBe("Showing 7 of 8 nodes");
    const expandedAction = row("n-action");
    expect(expandedAction).toHaveAttribute("data-depth", "3");
    expect(expandedAction).toHaveAttribute("data-has-mockup", "true");
    expect(expandedAction).toHaveAttribute("data-has-sources", "false");
    expect(detailId()).toBe("n-root");

    fireEvent.click(
      expandedAction.querySelector('[data-brief-catalog-toggle="n-action"]') as HTMLElement,
    );
    expect(countText()).toBe("Showing 8 of 8 nodes");
    expect(row("n-rule")).toHaveAttribute("data-depth", "4");
    expect(row("n-rule")).not.toHaveAttribute("aria-expanded");

    fireEvent.click(screenRow.querySelector('[data-brief-catalog-toggle="n-screen"]') as HTMLElement);
    expect(countText()).toBe("Showing 6 of 8 nodes");
    expect(document.querySelector('[data-brief-catalog-row="n-action"]')).toBeNull();

    // Collapse all / expand all toolbar buttons.
    fireEvent.click(screen.getByRole("button", { name: "Collapse all" }));
    expect(rowIds()).toEqual(["n-root"]);
    expect(countText()).toBe("Showing 1 of 8 nodes");
    fireEvent.click(screen.getByRole("button", { name: "Expand all" }));
    expect(countText()).toBe("Showing 8 of 8 nodes");
    expect(rowIds()).toHaveLength(8);
  });

  it("searches, filters by app/kind/status/mockup/sources and selects a result", () => {
    const { view } = renderCatalog();
    const search = screen.getByRole("searchbox", { name: "Search" });

    // Search title/summary/detail/tags/sources via the shared index search.
    fireEvent.change(search, { target: { value: "verified" } });
    expect(countText()).toBe("Showing 5 of 8 nodes");
    expect(rowIds()).toEqual(["n-root", "n-app", "n-screen", "n-action", "n-rule"]);
    fireEvent.click(row("n-rule"));
    expect(detailId()).toBe("n-rule");
    expect(screen.getByLabelText("Step title")).toHaveValue("Only verified employers");
    expect(detailRoot()).toHaveTextContent("src/Jobs/JobRepository.cs");

    // Clicking the filtered result kept its ancestors expanded for the full tree.
    fireEvent.change(search, { target: { value: "" } });
    expect(countText()).toBe("Showing 8 of 8 nodes");
    expect(row("n-rule")).toHaveAttribute("data-selected", "true");

    // App filter shows matches plus ancestors.
    const appFilter = document.querySelector<HTMLSelectElement>(
      '[data-brief-catalog-filter="app"]',
    ) as HTMLSelectElement;
    fireEvent.change(appFilter, { target: { value: "public" } });
    expect(rowIds()).toEqual(["n-root", "n-public", "n-search"]);
    expect(document.querySelector('[data-brief-catalog-row="n-app"]')).toBeNull();
    fireEvent.change(appFilter, { target: { value: "" } });

    // Kind filter.
    const kindFilter = document.querySelector<HTMLSelectElement>(
      '[data-brief-catalog-filter="kind"]',
    ) as HTMLSelectElement;
    fireEvent.change(kindFilter, { target: { value: "action" } });
    expect(rowIds()).toEqual(["n-root", "n-app", "n-screen", "n-action"]);
    expect(document.querySelector('[data-brief-catalog-row="n-public"]')).toBeNull();
    fireEvent.change(kindFilter, { target: { value: "" } });

    // Status filter.
    const statusFilter = document.querySelector<HTMLSelectElement>(
      '[data-brief-catalog-filter="status"]',
    ) as HTMLSelectElement;
    fireEvent.change(statusFilter, { target: { value: "approved" } });
    expect(rowIds()).toEqual([
      "n-root",
      "n-app",
      "n-screen",
      "n-action",
      "n-rule",
      "n-public",
      "n-search",
    ]);
    expect(document.querySelector('[data-brief-catalog-row="n-other"]')).toBeNull();
    fireEvent.change(statusFilter, { target: { value: "" } });

    // With mockup toggle.
    const withMockup = screen.getByRole("button", { name: "With mockup" });
    fireEvent.click(withMockup);
    expect(withMockup).toHaveAttribute("aria-pressed", "true");
    expect(rowIds()).toEqual(["n-root", "n-app", "n-screen", "n-action", "n-public", "n-search"]);
    expect(document.querySelector('[data-brief-catalog-row="n-rule"]')).toBeNull();
    expect(document.querySelector('[data-brief-catalog-row="n-other"]')).toBeNull();
    fireEvent.click(withMockup);
    expect(withMockup).toHaveAttribute("aria-pressed", "false");

    // With source toggle.
    const withSources = screen.getByRole("button", { name: "With source" });
    fireEvent.click(withSources);
    expect(rowIds()).toEqual(["n-root", "n-app", "n-screen", "n-action", "n-rule"]);
    expect(document.querySelector('[data-brief-catalog-row="n-public"]')).toBeNull();
    fireEvent.click(withSources);

    // Search that matches nothing shows the empty-result message, not a crash.
    fireEvent.change(search, { target: { value: "nothing-matches-this" } });
    expect(document.querySelector('[data-brief-catalog-no-results="true"]')).toHaveTextContent(
      "No functions match the filters.",
    );
    expect(document.querySelectorAll("[data-brief-catalog-row]")).toHaveLength(0);
    expect(countText()).toBe("Showing 0 of 8 nodes");

    // Selecting from a search result in the detail panel clears active filters when hidden.
    fireEvent.click(screen.getByRole("button", { name: "With source" }));
    fireEvent.change(search, { target: { value: "" } });
    expect(rowIds()).toEqual(["n-root", "n-app", "n-screen", "n-action", "n-rule"]);
    fireEvent.click(row("n-screen"));
    expect(detailId()).toBe("n-screen");
    view.unmount();
  });

  it("shows detail metadata, mockup iframe, safe sources, navigation and editable fields", () => {
    const onChange = vi.fn<(next: BriefWorkspaceView) => void>();
    renderCatalog(makeCatalogWorkspace(), { onChange });

    expect(detailId()).toBe("n-root");
    expect(screen.getByLabelText("Step title")).toHaveValue("ActiJobs portfolio");

    // Select the Jobs list screen.
    fireEvent.click(row("n-screen"));
    expect(detailId()).toBe("n-screen");
    expect(
      document.querySelector('[data-brief-catalog-detail-kind="screen"]'),
    ).toHaveTextContent("screen");
    expect(
      document.querySelector('[data-brief-catalog-detail-app="business"]'),
    ).toHaveTextContent("ActiJobs Business");
    expect(
      document.querySelector('[data-brief-catalog-detail-status="in_progress"]'),
    ).toHaveTextContent("In progress");
    expect(
      document.querySelector('[data-brief-catalog-detail-route="/jobs"]'),
    ).toHaveTextContent("/jobs");
    expect(detailRoot()).toHaveTextContent("jobs");
    expect(detailRoot()).toHaveTextContent("list");

    // Mockup preview uses the linked screen and node.
    const mockup = document.querySelector<HTMLElement>('[data-brief-catalog-mockup="true"]');
    expect(mockup).not.toBeNull();
    const mockupCard = mockup!.querySelector<HTMLElement>('[data-brief-mockup="true"]');
    expect(mockupCard).toHaveAttribute("data-brief-mockup-screen", "scr-jobs");
    expect(mockupCard).toHaveAttribute("data-brief-mockup-node", "n-screen");
    const frame = mockup!.querySelector<HTMLIFrameElement>('[data-brief-mockup-frame="true"]');
    expect(frame).not.toBeNull();
    expect(frame!.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame!.getAttribute("sandbox")).not.toContain("allow-same-origin");
    expect(frame!.getAttribute("src")).toMatch(
      /^(atriumproto:\/\/localhost|http:\/\/atriumproto\.localhost)\/preview\?p=/,
    );
    expect(frame!.getAttribute("title")).toContain("Jobs list");

    // Safe source links only; unsafe URLs remain plain text.
    const sourceLink = screen.getByRole("link", { name: "Jobs book" });
    expect(sourceLink).toHaveAttribute("href", "https://bookstack.example/jobs");
    expect(sourceLink).toHaveAttribute("target", "_blank");
    expect(sourceLink.getAttribute("rel")).toContain("noopener");
    expect(document.querySelector('a[href^="javascript"]')).toBeNull();
    expect(detailRoot()).toHaveTextContent("Legacy source");
    expect(detailRoot()).toHaveTextContent("javascript:alert(1)");

    // Parent link navigates to the parent step.
    fireEvent.click(
      detailRoot().querySelector('[data-brief-catalog-parent-link="n-app"]') as HTMLElement,
    );
    expect(detailId()).toBe("n-app");
    expect(screen.getByLabelText("Step title")).toHaveValue("Business app");

    // Child chips navigate to children; navigating also reveals collapsed branches.
    fireEvent.click(
      detailRoot().querySelector('[data-brief-catalog-child-link="n-other"]') as HTMLElement,
    );
    expect(detailId()).toBe("n-other");
    expect(document.querySelector('[data-brief-mockup="empty"]')).toHaveTextContent(
      "No static HTML mockup is linked to this step.",
    );
    expect(document.querySelector('[data-brief-mockup-frame="true"]')).toBeNull();

    // Navigate to the action and use outgoing/incoming link chips.
    fireEvent.click(row("n-screen"));
    fireEvent.click(
      row("n-screen").querySelector('[data-brief-catalog-toggle="n-screen"]') as HTMLElement,
    );
    fireEvent.click(row("n-action"));
    expect(detailId()).toBe("n-action");
    expect(
      detailRoot().querySelector('[data-brief-catalog-outgoing-link="n-rule"]'),
    ).not.toBeNull();
    expect(
      detailRoot().querySelector('[data-brief-catalog-incoming-link="n-search"]'),
    ).not.toBeNull();
    fireEvent.click(
      detailRoot().querySelector('[data-brief-catalog-outgoing-link="n-rule"]') as HTMLElement,
    );
    expect(detailId()).toBe("n-rule");
    expect(
      detailRoot().querySelector('[data-brief-catalog-incoming-link="n-action"]'),
    ).not.toBeNull();

    // Edit title/summary/detail/status; workspace.spec_nodes updates through onChange.
    fireEvent.click(row("n-screen"));
    expect(detailId()).toBe("n-screen");
    const titleInput = screen.getByLabelText("Step title");
    fireEvent.change(titleInput, { target: { value: "Jobs list v2" } });
    const summaryInput = screen.getByLabelText("Step summary");
    fireEvent.change(summaryInput, { target: { value: "Browse and filter jobs" } });
    const detailInput = screen.getByLabelText("Step detail");
    fireEvent.change(detailInput, { target: { value: "Updated detail text" } });
    const statusSelect = screen.getByLabelText("Step status");
    fireEvent.change(statusSelect, { target: { value: "approved" } });

    expect(onChange).toHaveBeenCalled();
    expect(onChange.mock.calls.length).toBeGreaterThanOrEqual(4);
    const last = onChange.mock.calls.at(-1)![0];
    const saved = last.spec_nodes?.find((node) => node.id === "n-screen");
    expect(saved).toMatchObject({
      title: "Jobs list v2",
      summary: "Browse and filter jobs",
      detail: "Updated detail text",
      status: "approved",
    });
    expect(last.spec_nodes).toHaveLength(8);
    expect(last.spec_nodes?.find((node) => node.id === "n-root")?.title).toBe(
      "ActiJobs portfolio",
    );
    expect(last.screens).toHaveLength(2);
    expect(screen.getByLabelText("Step title")).toHaveValue("Jobs list v2");
    expect(row("n-screen")).toHaveTextContent("Jobs list v2");

    // Detail links clear active filters when the target would otherwise be hidden.
    fireEvent.click(screen.getByRole("button", { name: "With source" }));
    expect(row("n-screen")).toBeDefined();
    fireEvent.click(row("n-action"));
    expect(detailId()).toBe("n-action");
    fireEvent.click(
      detailRoot().querySelector('[data-brief-catalog-incoming-link="n-search"]') as HTMLElement,
    );
    // n-search has no source, so the source filter resets to reveal it in the tree.
    expect(detailId()).toBe("n-search");
    expect(row("n-search")).toHaveAttribute("data-selected", "true");
    expect(
      screen.getByRole("button", { name: "With source" }),
    ).toHaveAttribute("aria-pressed", "false");
  });

  it("supports keyboard navigation, selection and expand/collapse", () => {
    renderCatalog();

    const rootRow = row("n-root");
    expect(rootRow).toHaveAttribute("tabindex", "0");
    fireEvent.keyDown(rootRow, { key: "ArrowDown" });
    expect(row("n-app")).toHaveAttribute("data-selected", "true");
    expect(row("n-app")).toHaveAttribute("aria-selected", "true");
    expect(detailId()).toBe("n-app");

    fireEvent.keyDown(row("n-app"), { key: "ArrowDown" });
    expect(row("n-screen")).toHaveAttribute("data-selected", "true");
    expect(row("n-screen")).toHaveAttribute("aria-expanded", "false");

    // ArrowRight expands a collapsed parent, then moves to the first child.
    fireEvent.keyDown(row("n-screen"), { key: "ArrowRight" });
    expect(row("n-screen")).toHaveAttribute("aria-expanded", "true");
    expect(row("n-action")).toHaveAttribute("data-depth", "3");
    fireEvent.keyDown(row("n-screen"), { key: "ArrowRight" });
    expect(row("n-action")).toHaveAttribute("data-selected", "true");

    // Expand the action and enter its child rule.
    fireEvent.keyDown(row("n-action"), { key: "ArrowRight" });
    expect(row("n-rule")).toHaveAttribute("data-depth", "4");
    fireEvent.keyDown(row("n-action"), { key: "ArrowRight" });
    expect(row("n-rule")).toHaveAttribute("data-selected", "true");
    expect(detailId()).toBe("n-rule");

    // ArrowLeft on a leaf moves to the parent; on an expanded parent collapses it.
    fireEvent.keyDown(row("n-rule"), { key: "ArrowLeft" });
    expect(row("n-action")).toHaveAttribute("data-selected", "true");
    fireEvent.keyDown(row("n-action"), { key: "ArrowLeft" });
    expect(row("n-action")).toHaveAttribute("aria-expanded", "false");
    expect(document.querySelector('[data-brief-catalog-row="n-rule"]')).toBeNull();
    fireEvent.keyDown(row("n-action"), { key: "ArrowLeft" });
    expect(row("n-screen")).toHaveAttribute("data-selected", "true");
    fireEvent.keyDown(row("n-screen"), { key: "ArrowLeft" });
    expect(row("n-screen")).toHaveAttribute("aria-expanded", "false");
    expect(document.querySelector('[data-brief-catalog-row="n-action"]')).toBeNull();

    // Enter toggles expansion of the focused row.
    fireEvent.keyDown(row("n-screen"), { key: "Enter" });
    expect(row("n-screen")).toHaveAttribute("aria-expanded", "true");
    expect(row("n-action")).toBeInTheDocument();
  });

  it("keeps browsing available but disables edits when disabled", () => {
    const onChange = vi.fn();
    renderCatalog(makeCatalogWorkspace(), { disabled: true, onChange });

    expect(screen.getByLabelText("Step title")).toBeDisabled();
    expect(screen.getByLabelText("Step summary")).toBeDisabled();
    expect(screen.getByLabelText("Step detail")).toBeDisabled();
    expect(screen.getByLabelText("Step status")).toBeDisabled();

    fireEvent.click(row("n-screen"));
    expect(detailId()).toBe("n-screen");
    fireEvent.change(screen.getByLabelText("Step title"), { target: { value: "Blocked edit" } });
    expect(onChange).not.toHaveBeenCalled();
  });

  it("shows an empty state when there are no spec nodes and never falls back to legacy steps", () => {
    const workspace: BriefWorkspaceView = {
      schema_version: 2,
      mode: "mock",
      steps: [{ id: "legacy-step", title: "Legacy step should not render", status: "todo" }],
      spec_nodes: [],
    };
    renderCatalog(workspace);
    expect(document.querySelector('[data-brief-catalog-empty="true"]')).toHaveTextContent(
      "No functions match the filters.",
    );
    expect(document.querySelector("[data-brief-step-tree]")).toBeNull();
    expect(screen.queryByText("Legacy step should not render")).toBeNull();
    expect(screen.queryByRole("tree")).toBeNull();
  });

  it("virtualizes 1,500 nodes with bounded DOM rows and finds/selects a deep leaf", () => {
    const workspace = makeLargeWorkspace();
    expect(workspace.spec_nodes).toHaveLength(1500);
    renderCatalog(workspace);

    // Default expansion shows root + apps + books; only the visible slice is in the DOM.
    expect(countText()).toBe("Showing 19 of 1500 nodes");
    const initialRows = document.querySelectorAll("[data-brief-catalog-row]").length;
    expect(initialRows).toBeGreaterThan(0);
    expect(initialRows).toBeLessThan(80);
    expect(document.querySelector('[data-brief-catalog-row="leaf-0"]')).toBeNull();

    // Search finds a deep leaf (matched by summary/detail) across 1,500 nodes.
    const search = screen.getByRole("searchbox", { name: "Search" });
    fireEvent.change(search, { target: { value: "zxqv-1500" } });
    expect(countText()).toBe("Showing 5 of 1500 nodes");
    expect(document.querySelectorAll("[data-brief-catalog-row]").length).toBeLessThan(80);
    expect(rowIds()).toEqual(["large-root", "app-0", "book-0-0", "page-0-0-0", "leaf-0"]);
    fireEvent.click(row("leaf-0"));
    expect(detailId()).toBe("leaf-0");
    expect(screen.getByLabelText("Step title")).toHaveValue("Approve payroll batch");
    expect(screen.getByLabelText("Step detail")).toHaveValue("Deep detail marker zxqv-1500");
    expect(screen.getByLabelText("Step status")).toHaveValue("draft");

    // Clearing the search keeps the leaf's ancestors expanded and reveals the selected leaf.
    fireEvent.change(search, { target: { value: "" } });
    expect(document.querySelectorAll("[data-brief-catalog-row]").length).toBeLessThan(80);
    expect(row("leaf-0")).toHaveAttribute("data-selected", "true");
    expect(Number(/Showing (\d+) of 1500 nodes/.exec(countText())?.[1] ?? "0")).toBeGreaterThan(
      19,
    );

    // A broad filter (all 1,331 action leaves + ancestors) still renders a bounded slice.
    const kindFilter = document.querySelector<HTMLSelectElement>(
      '[data-brief-catalog-filter="kind"]',
    ) as HTMLSelectElement;
    fireEvent.change(kindFilter, { target: { value: "action" } });
    expect(countText()).toBe("Showing 1500 of 1500 nodes");
    const filteredRows = document.querySelectorAll("[data-brief-catalog-row]").length;
    expect(filteredRows).toBeGreaterThan(0);
    expect(filteredRows).toBeLessThan(80);
    expect(row("leaf-0")).toBeInTheDocument();
    fireEvent.click(row("leaf-0"));
    expect(detailId()).toBe("leaf-0");

    // Combining filters narrows results without crashing.
    const appFilter = document.querySelector<HTMLSelectElement>(
      '[data-brief-catalog-filter="app"]',
    ) as HTMLSelectElement;
    fireEvent.change(appFilter, { target: { value: "public" } });
    expect(document.querySelector('[data-brief-catalog-row="leaf-0"]')).toBeNull();
    expect(document.querySelectorAll("[data-brief-catalog-row]").length).toBeLessThan(80);
    expect(countText()).toContain("of 1500 nodes");

    // A filtered search with no matches shows the empty result state without crashing.
    fireEvent.change(search, { target: { value: "zxqv-1500" } });
    expect(document.querySelector('[data-brief-catalog-no-results="true"]')).toHaveTextContent(
      "No functions match the filters.",
    );
    expect(countText()).toBe("Showing 0 of 1500 nodes");
    expect(document.querySelectorAll("[data-brief-catalog-row]")).toHaveLength(0);
  });

  it("keeps DOM focus on the selected row across End/Home jumps in a 1,500-node tree", async () => {
    const workspace = makeLargeWorkspace();
    renderCatalog(workspace);
    fireEvent.click(document.querySelector('[data-brief-catalog-expand-all="true"]') as HTMLElement);
    await waitFor(() => expect(countText()).toBe("Showing 1500 of 1500 nodes"));

    const rootRow = row("large-root");
    rootRow.focus();
    expect(document.activeElement).toBe(rootRow);
    fireEvent.keyDown(rootRow, { key: "End" });
    await waitFor(() => {
      const selected = document.querySelector<HTMLElement>(
        '[data-brief-catalog-row][data-selected="true"]',
      );
      expect(selected).not.toBeNull();
      expect(document.activeElement).toBe(selected);
      expect(selected?.getAttribute("data-brief-catalog-row")).toBe("leaf-1330");
    });

    const endRow = document.activeElement as HTMLElement;
    fireEvent.keyDown(endRow, { key: "ArrowUp" });
    await waitFor(() => {
      const selected = document.querySelector<HTMLElement>(
        '[data-brief-catalog-row][data-selected="true"]',
      );
      expect(document.activeElement).toBe(selected);
      expect(selected?.getAttribute("data-brief-catalog-row")).not.toBe("leaf-1330");
      expect(selected?.getAttribute("data-brief-catalog-row")).toBe("leaf-1329");
    });

    const movedRow = document.activeElement as HTMLElement;
    fireEvent.keyDown(movedRow, { key: "Home" });
    await waitFor(() => {
      const selected = document.querySelector<HTMLElement>(
        '[data-brief-catalog-row][data-selected="true"]',
      );
      expect(selected?.getAttribute("data-brief-catalog-row")).toBe("large-root");
      expect(document.activeElement).toBe(selected);
    });
    expect(detailId()).toBe("large-root");
  });
});

/**
 * Synthetic 1,500-node functional tree:
 * portfolio (1) -> 3 apps -> 5 books each (15) -> 10 pages each (150) -> 1,331 action leaves.
 * The first leaf under the first app/book/page carries unique searchable markers.
 */
function makeLargeWorkspace(): BriefWorkspaceView {
  const nodes: BriefSpecNode[] = [];
  const screens: NonNullable<BriefWorkspaceView["screens"]> = [];
  let order = 0;

  nodes.push({
    id: "large-root",
    kind: "portfolio",
    title: "Large portfolio",
    order: order++,
  });

  const appKeys = ["business", "public", "admin"];
  const appTitles = ["Business app", "Public app", "Admin app"];

  for (let appIndex = 0; appIndex < 3; appIndex += 1) {
    const appKey = appKeys[appIndex]!;
    nodes.push({
      id: `app-${appIndex}`,
      parent_id: "large-root",
      app_key: appKey,
      kind: "app",
      title: appTitles[appIndex]!,
      order: order++,
    });
    for (let bookIndex = 0; bookIndex < 5; bookIndex += 1) {
      const bookId = `book-${appIndex}-${bookIndex}`;
      nodes.push({
        id: bookId,
        parent_id: `app-${appIndex}`,
        app_key: appKey,
        kind: "book",
        title: `Book ${appIndex}.${bookIndex}`,
        order: order++,
      });
      for (let pageIndex = 0; pageIndex < 10; pageIndex += 1) {
        const flatPage = appIndex * 50 + bookIndex * 10 + pageIndex;
        const pageId = `page-${appIndex}-${bookIndex}-${pageIndex}`;
        const screenId = `large-screen-${flatPage}`;
        nodes.push({
          id: pageId,
          parent_id: bookId,
          app_key: appKey,
          kind: "page",
          title: `Page ${appIndex}.${bookIndex}.${pageIndex}`,
          route: `/route/${flatPage}`,
          status: flatPage % 2 === 0 ? "in_progress" : "approved",
          screen_id: screenId,
          order: order++,
        });
        screens.push({
          id: screenId,
          app_key: appKey,
          route: `/route/${flatPage}`,
          title: `Screen ${flatPage}`,
          layout: "list",
          sections: [{ id: "main", kind: "list", title: "Section", items: ["One"] }],
        });
      }
    }
  }

  let leafIndex = 0;
  for (let flatPage = 0; flatPage < 150; flatPage += 1) {
    const appIndex = Math.floor(flatPage / 50);
    const withinApp = flatPage % 50;
    const bookIndex = Math.floor(withinApp / 10);
    const pageIndex = withinApp % 10;
    const pageId = `page-${appIndex}-${bookIndex}-${pageIndex}`;
    const appKey = appKeys[appIndex]!;
    const leafCount = flatPage < 131 ? 9 : 8; // 131*9 + 19*8 = 1179 + 152 = 1331
    for (let i = 0; i < leafCount && leafIndex < 1331; i += 1) {
      const id = `leaf-${leafIndex}`;
      const isSpecial = leafIndex === 0;
      nodes.push({
        id,
        parent_id: pageId,
        app_key: appKey,
        kind: "action",
        title: isSpecial ? "Approve payroll batch" : `Action ${leafIndex}`,
        summary: isSpecial ? "Unique deep leaf zxqv-1500" : `Summary ${leafIndex}`,
        detail: isSpecial ? "Deep detail marker zxqv-1500" : "",
        status: leafIndex % 3 === 0 ? "draft" : leafIndex % 3 === 1 ? "in_progress" : "approved",
        tags: isSpecial ? ["payroll", "zxqv"] : undefined,
        source_refs:
          leafIndex > 0 && leafIndex % 50 === 0
            ? [{ kind: "repo", label: `Leaf ${leafIndex} source`, path: `src/Leaf${leafIndex}.cs` }]
            : undefined,
        order: order++,
      });
      leafIndex += 1;
    }
  }

  return {
    schema_version: 2,
    mode: "mock",
    overview: {
      summary: "Synthetic large catalog",
      apps: [
        { key: "business", name: "Business" },
        { key: "public", name: "Public" },
        { key: "admin", name: "Admin" },
      ],
    },
    spec_nodes: nodes,
    screens,
    spec_edges: [
      { id: "large-edge-1", from: "leaf-0", to: "leaf-1", kind: "related" },
    ],
  };
}
