import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { LayoutDashboard, PenTool, Settings } from "lucide-react";
import {
  ActivityRail,
  AppShell,
  Inspector,
  Panel,
  PanelBody,
  PanelFooter,
  PanelHeader,
  SplitPane,
  StatusBar,
  StatusBarItem,
  TitleBar,
  Toolbar,
  ToolbarGroup,
  ToolbarSeparator,
  ToolbarSpacer,
} from "../src";

describe("AppShell and shell regions", () => {
  it("renders title bar, activity rail, central content, inspector and status bar", () => {
    render(
      <AppShell
        titleBar={
          <TitleBar
            dragRegion
            title="Atrium"
            subtitle="Checkout Revamp"
            icon={<span data-testid="app-icon">A</span>}
            center={<span>Command center</span>}
            right={<button type="button">Account</button>}
          />
        }
        activityRail={<div data-testid="rail-slot">Rail</div>}
        inspector={
          <Inspector title="Inspector" icon={<Settings />} actions={<button type="button">Hide</button>} footer={<span>Footer</span>}>
            <p>Inspector body</p>
          </Inspector>
        }
        statusBar={
          <StatusBar
            left={<StatusBarItem tone="success" dot>Connected</StatusBarItem>}
            center={<StatusBarItem>Run 1842</StatusBarItem>}
            right={<StatusBarItem>v0.1.0</StatusBarItem>}
          />
        }
      >
        <div data-testid="central-content">Board preview</div>
      </AppShell>,
    );
    const shell = document.querySelector('[data-slot="app-shell"]');
    expect(shell).toHaveClass("flex", "h-screen", "w-screen", "flex-col", "bg-window");
    const titlebar = screen.getByRole("banner");
    expect(titlebar).toHaveAttribute("data-tauri-drag-region");
    expect(titlebar).toHaveClass("h-8", "bg-toolbar", "border-subtle");
    expect(screen.getByText("Atrium")).toHaveClass("text-primary", "text-sm", "font-semibold");
    expect(screen.getByText("Checkout Revamp")).toBeInTheDocument();
    expect(screen.getByText("Command center")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Account" })).toBeInTheDocument();
    expect(screen.getByTestId("rail-slot")).toBeInTheDocument();
    expect(screen.getByTestId("central-content")).toBeInTheDocument();
    const inspector = document.querySelector('[data-slot="inspector"]');
    expect(inspector).toHaveClass("w-72", "border-l", "bg-panel");
    expect(screen.getByText("Inspector body")).toBeInTheDocument();
    expect(screen.getByText("Footer")).toBeInTheDocument();
    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(status).toHaveClass("h-6", "bg-toolbar", "border-t");
    expect(screen.getByText("Connected").closest('[data-slot="status-bar-item"]')).toHaveClass(
      "text-success",
    );
    expect(screen.getByText("Run 1842")).toBeInTheDocument();
    expect(screen.getByText("v0.1.0")).toBeInTheDocument();
  });

  it("omits the Tauri drag region attribute when disabled", () => {
    render(<TitleBar title="Atrium" />);
    expect(screen.getByRole("banner")).not.toHaveAttribute("data-tauri-drag-region");
  });
});

describe("ActivityRail", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  const items = [
    { id: "hub", label: "Hub", icon: <LayoutDashboard />, shortcut: "Ctrl 1" },
    { id: "design", label: "Design", icon: <PenTool />, badge: "2" },
    { id: "ops", label: "Ops", icon: <Settings />, disabled: true },
  ];

  it("marks the active module, renders the brand indicator and calls onSelect", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(<ActivityRail items={items} activeId="hub" onSelect={onSelect} />);
    const nav = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(nav).toHaveClass("w-11", "border-r", "bg-toolbar");
    const hub = screen.getByRole("button", { name: "Hub" });
    const design = screen.getByRole("button", { name: "Design" });
    expect(hub).toHaveAttribute("aria-current", "page");
    expect(hub).toHaveClass("bg-selected");
    expect(hub.querySelector('[data-slot="activity-rail-indicator"]')).toHaveClass("bg-brand");
    expect(design).not.toHaveAttribute("aria-current");
    expect(design).toHaveTextContent("2");
    expect(screen.getByRole("button", { name: "Ops" })).toBeDisabled();
    await user.click(design);
    expect(onSelect).toHaveBeenCalledWith("design");
  });

  it("shows a tooltip with label and shortcut on hover", async () => {
    const user = userEvent.setup();
    render(<ActivityRail items={items} activeId="hub" onSelect={vi.fn()} />);
    await user.hover(screen.getByRole("button", { name: "Hub" }));
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("Hub");
    expect(tooltip).toHaveTextContent("Ctrl 1");
  });

  it("renders structured activity badges with semantic tones, accessible labels and live summaries", async () => {
    const user = userEvent.setup();
    render(
      <ActivityRail
        items={[
          {
            id: "design",
            label: "Design",
            icon: <PenTool />,
            activityBadge: {
              label: "2 failed",
              count: 2,
              tone: "danger",
              status: "failed",
            },
          },
          {
            id: "capture",
            label: "Capture",
            icon: <LayoutDashboard />,
            activityBadge: {
              label: "1 generating",
              count: 1,
              tone: "info",
              status: "generating",
              dot: true,
            },
          },
        ]}
        activeId="design"
        onSelect={vi.fn()}
      />,
    );
    const failed = screen.getByRole("status", { name: "Design: 2 failed" });
    expect(failed).toHaveTextContent("2");
    expect(failed).toHaveClass("bg-danger-bg", "text-danger", "border-danger-border");
    expect(failed).toHaveAttribute("data-activity-tone", "danger");
    const generating = screen.getByRole("status", { name: "Capture: 1 generating" });
    expect(generating).toHaveAttribute("data-activity-status", "generating");
    expect(generating.querySelector('[data-slot="activity-rail-badge-dot"]')).toHaveClass(
      "bg-info",
    );
    const live = document.querySelector('[data-slot="activity-rail-live"]') as HTMLElement;
    expect(live).toHaveTextContent("Design: 2 failed");
    expect(live).toHaveTextContent("Capture: 1 generating");
    await user.hover(screen.getByRole("button", { name: "Design" }));
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("2 failed");
  });

  it("follows the available space until the user chooses labels or icons", async () => {
    const user = userEvent.setup();
    const rail = (wide: boolean) => (
      <ActivityRail items={items} activeId="hub" onSelect={vi.fn()} defaultExpanded={wide} />
    );
    const first = render(rail(false));
    const nav = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(nav).toHaveAttribute("data-expanded", "false");
    first.rerender(rail(true));
    expect(within(nav).getByText("Design")).toBeVisible();
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBeNull();
    await user.click(within(nav).getByRole("button", { name: "Collapse activity rail" }));
    first.rerender(rail(false));
    first.rerender(rail(true));
    expect(within(nav).queryByText("Design")).toBeNull();
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBe("false");
    first.unmount();
    const second = render(rail(true));
    await user.click(screen.getByRole("button", { name: "Expand activity rail" }));
    second.unmount();
    render(rail(false));
    expect(screen.getByRole("button", { name: "Design" })).toHaveTextContent("Design");
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBe("true");
  });

  it("expands and collapses with persisted state, visible labels and sibling detach actions", async () => {
    const user = userEvent.setup();
    const onDetach = vi.fn();
    const detachItems = items.map((item) =>
      item.id === "design"
        ? { ...item, detachLabel: "Detach Design to a new window" }
        : item,
    );
    const view = render(
      <ActivityRail
        items={detachItems}
        activeId="hub"
        onSelect={vi.fn()}
        onDetach={onDetach}
      />,
    );
    const nav = screen.getByRole("navigation", { name: "Workspace modules" });
    const expand = screen.getByRole("button", { name: "Expand activity rail" });
    expect(expand).toHaveAttribute("aria-expanded", "false");
    const controls = expand.getAttribute("aria-controls");
    expect(controls).toBeTruthy();
    expect(document.getElementById(controls!)).toBeInTheDocument();
    expect(nav).toHaveClass("w-11");
    expect(within(nav).queryByText("Design")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Detach Design to a new window" }),
    ).not.toBeInTheDocument();

    await user.click(expand);
    expect(nav).toHaveClass("w-44");
    expect(nav).not.toHaveClass("w-11");
    const collapse = screen.getByRole("button", { name: "Collapse activity rail" });
    expect(collapse).toHaveAttribute("aria-expanded", "true");
    expect(collapse).toHaveAttribute("aria-controls", controls);
    expect(within(nav).getByText("Design")).toBeInTheDocument();
    const designButton = within(nav).getByRole("button", { name: "Design" });
    expect(designButton).toHaveTextContent("Design");
    const detach = screen.getByRole("button", { name: "Detach Design to a new window" });
    expect(designButton.contains(detach)).toBe(false);
    await user.click(detach);
    expect(onDetach).toHaveBeenCalledTimes(1);
    expect(onDetach).toHaveBeenCalledWith("design");
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBe("true");

    view.unmount();
    render(
      <ActivityRail
        items={detachItems}
        activeId="hub"
        onSelect={vi.fn()}
        onDetach={onDetach}
      />,
    );
    const navAfterRemount = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(navAfterRemount).toHaveClass("w-44");
    expect(screen.getByRole("button", { name: "Collapse activity rail" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(within(navAfterRemount).getByText("Design")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Collapse activity rail" }));
    expect(navAfterRemount).toHaveClass("w-11");
    expect(within(navAfterRemount).queryByText("Design")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Expand activity rail" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBe("false");
  });

  it("updates rail badges from changing authoritative counts and clears removed badges", async () => {
    const user = userEvent.setup();
    const withBadge = (count?: string) =>
      items.map((item) =>
        item.id === "design" ? { ...item, badge: count } : item,
      );
    const view = render(
      <ActivityRail items={withBadge("3")} activeId="hub" onSelect={vi.fn()} />,
    );
    const badge = () => {
      const button = screen.getByRole("button", { name: "Design" });
      const last = button.lastElementChild;
      return last instanceof HTMLElement &&
        last.tagName === "SPAN" &&
        last.classList.contains("rounded-full")
        ? last
        : null;
    };
    let design = screen.getByRole("button", { name: "Design" });
    expect(design).toHaveTextContent("3");
    const initialBadge = badge();
    expect(initialBadge).not.toBeNull();
    expect(initialBadge).toHaveClass("bg-brand", "text-on-brand", "rounded-full");
    // Stays a real button with an accessible name and keyboard focus ring.
    expect(design).toHaveAttribute("type", "button");
    expect(design).toHaveClass("focus-visible:ring-2", "focus-visible:ring-focus-ring");
    expect(design).toHaveAccessibleName("Design");

    view.rerender(
      <ActivityRail items={withBadge("7")} activeId="hub" onSelect={vi.fn()} />,
    );
    design = screen.getByRole("button", { name: "Design" });
    expect(design).toHaveTextContent("7");
    expect(design).not.toHaveTextContent("3");

    view.rerender(
      <ActivityRail items={withBadge(undefined)} activeId="hub" onSelect={vi.fn()} />,
    );
    design = screen.getByRole("button", { name: "Design" });
    expect(design).not.toHaveTextContent("7");
    expect(badge()).toBeNull();

    // Expanded rail shows the label and badge without nesting the detach action inside the button.
    await user.click(screen.getByRole("button", { name: "Expand activity rail" }));
    view.rerender(
      <ActivityRail
        items={items.map((item) =>
          item.id === "design"
            ? { ...item, badge: "2", detachLabel: "Detach Design to a new window" }
            : item,
        )}
        activeId="hub"
        onSelect={vi.fn()}
        onDetach={vi.fn()}
      />,
    );
    const nav = screen.getByRole("navigation", { name: "Workspace modules" });
    const expandedDesign = within(nav).getByRole("button", { name: "Design" });
    expect(expandedDesign).toHaveTextContent("Design");
    expect(expandedDesign).toHaveTextContent("2");
    expect(
      within(nav).getByRole("button", { name: "Detach Design to a new window" }),
    ).toBeInTheDocument();
  });
});

describe("Panel, Toolbar and StatusBar", () => {
  it("renders panel header, body and footer with semantic classes", () => {
    render(
      <Panel bordered raised>
        <PanelHeader title="Queue" description="3 waiting" actions={<button type="button">More</button>} icon={<LayoutDashboard />} />
        <PanelBody>Panel body</PanelBody>
        <PanelFooter>
          <span>Footer left</span>
          <span>Footer right</span>
        </PanelFooter>
      </Panel>,
    );
    const panel = document.querySelector('[data-slot="panel"]');
    expect(panel).toHaveClass("bg-panel-raised", "border", "border-subtle", "rounded-md");
    const header = document.querySelector('[data-slot="panel-header"]');
    expect(header).toHaveClass("h-7", "border-b", "border-subtle", "bg-panel-raised");
    expect(screen.getByText("Queue")).toHaveClass("uppercase", "text-secondary");
    expect(screen.getByText("3 waiting")).toHaveClass("text-muted");
    expect(screen.getByRole("button", { name: "More" })).toBeInTheDocument();
    expect(screen.getByText("Panel body")).toBeInTheDocument();
    expect(screen.getByText("Footer right")).toBeInTheDocument();
  });

  it("renders an accessible toolbar with groups, separator and spacer", () => {
    render(
      <Toolbar label="Board actions">
        <ToolbarGroup>
          <button type="button">New task</button>
        </ToolbarGroup>
        <ToolbarSeparator />
        <ToolbarSpacer />
        <ToolbarGroup>
          <button type="button">Filter</button>
        </ToolbarGroup>
      </Toolbar>,
    );
    const toolbar = screen.getByRole("toolbar", { name: "Board actions" });
    expect(toolbar).toHaveAttribute("aria-orientation", "horizontal");
    expect(toolbar).toHaveClass("bg-toolbar", "border-b", "border-subtle", "shrink-0");
    expect(screen.getByRole("separator")).toHaveClass("bg-subtle");
    expect(toolbar.querySelector('[data-slot="toolbar-spacer"]')).toHaveClass("flex-1");
  });

  it("supports vertical toolbars", () => {
    render(<Toolbar label="Capture tools" orientation="vertical" />);
    expect(screen.getByRole("toolbar", { name: "Capture tools" })).toHaveAttribute(
      "aria-orientation",
      "vertical",
    );
  });

  it("renders status bar tones, dots and icons", () => {
    render(
      <StatusBar
        left={
          <>
            <StatusBarItem tone="success" dot>
              Connected
            </StatusBarItem>
            <StatusBarItem tone="warning" dot>
              1 alert
            </StatusBarItem>
            <StatusBarItem tone="danger">Failed</StatusBarItem>
            <StatusBarItem tone="info">Info</StatusBarItem>
            <StatusBarItem tone="brand" dot>
              Teal
            </StatusBarItem>
          </>
        }
        right={<StatusBarItem icon={<Settings />}>100%</StatusBarItem>}
      />,
    );
    const item = (text: string) =>
      screen.getByText(text).closest('[data-slot="status-bar-item"]');
    expect(item("Connected")).toHaveClass("text-success");
    expect(item("1 alert")).toHaveClass("text-warning");
    expect(item("Failed")).toHaveClass("text-danger");
    expect(item("Info")).toHaveClass("text-info");
    expect(item("Teal")).toHaveClass("text-brand");
    const success = item("Connected")?.querySelector('[data-slot="status-dot"]');
    expect(success).toHaveClass("bg-success");
    expect(item("Teal")?.querySelector('[data-slot="status-dot"]')).toHaveClass("bg-brand");
  });
});

describe("SplitPane", () => {
  it("renders grid geometry from the size and resizes with the keyboard", async () => {
    const onSizeChange = vi.fn();
    render(
      <SplitPane
        primary={<div>Primary content</div>}
        secondary={<div>Secondary content</div>}
        defaultSize={70}
        minSize={20}
        maxSize={80}
        onSizeChange={onSizeChange}
      />,
    );
    const pane = document.querySelector('[data-slot="split-pane"]') as HTMLElement;
    const separator = screen.getByRole("separator", { name: "Resize panels" });
    expect(pane.style.gridTemplateColumns).toBe("70fr 5px 30fr");
    expect(separator).toHaveAttribute("aria-valuenow", "70");
    expect(separator).toHaveAttribute("aria-valuemin", "20");
    expect(separator).toHaveAttribute("aria-valuemax", "80");
    expect(separator).toHaveAttribute("aria-orientation", "vertical");
    expect(separator).toHaveAttribute("tabindex", "0");
    expect(screen.getByText("Primary content")).toBeInTheDocument();
    expect(screen.getByText("Secondary content")).toBeInTheDocument();

    fireEvent.keyDown(separator, { key: "ArrowLeft" });
    expect(separator).toHaveAttribute("aria-valuenow", "68");
    expect(pane.style.gridTemplateColumns).toBe("68fr 5px 32fr");
    expect(onSizeChange).toHaveBeenLastCalledWith(68);

    fireEvent.keyDown(separator, { key: "ArrowLeft", shiftKey: true });
    expect(separator).toHaveAttribute("aria-valuenow", "58");
    fireEvent.keyDown(separator, { key: "End" });
    expect(separator).toHaveAttribute("aria-valuenow", "80");
    fireEvent.keyDown(separator, { key: "ArrowRight" });
    expect(separator).toHaveAttribute("aria-valuenow", "80");
    fireEvent.keyDown(separator, { key: "Home" });
    expect(separator).toHaveAttribute("aria-valuenow", "20");
  });

  it("supports vertical orientation and controlled size", () => {
    const onSizeChange = vi.fn();
    render(
      <SplitPane
        orientation="vertical"
        size={40}
        onSizeChange={onSizeChange}
        separatorLabel="Resize timeline"
        primary={<div>Top</div>}
        secondary={<div>Bottom</div>}
      />,
    );
    const pane = document.querySelector('[data-slot="split-pane"]') as HTMLElement;
    const separator = screen.getByRole("separator", { name: "Resize timeline" });
    expect(separator).toHaveAttribute("aria-orientation", "horizontal");
    expect(pane.style.gridTemplateRows).toBe("40fr 5px 60fr");
    fireEvent.keyDown(separator, { key: "ArrowDown" });
    expect(onSizeChange).toHaveBeenCalledWith(42);
    // Controlled: value only changes when the parent updates `size`.
    expect(separator).toHaveAttribute("aria-valuenow", "40");
  });

  it("resets to default size on double click", () => {
    render(
      <SplitPane
        defaultSize={70}
        minSize={20}
        maxSize={80}
        primary={<div>Primary</div>}
        secondary={<div>Secondary</div>}
      />,
    );
    const separator = screen.getByRole("separator");
    fireEvent.keyDown(separator, { key: "ArrowLeft" });
    expect(separator).toHaveAttribute("aria-valuenow", "68");
    fireEvent.doubleClick(separator);
    expect(separator).toHaveAttribute("aria-valuenow", "70");
  });

  it("resizes from pointer drag when geometry is available", async () => {
    const onSizeChange = vi.fn();
    render(
      <SplitPane
        primary={<div>Primary</div>}
        secondary={<div>Secondary</div>}
        defaultSize={50}
        onSizeChange={onSizeChange}
      />,
    );
    const pane = document.querySelector('[data-slot="split-pane"]') as HTMLElement;
    vi.spyOn(pane, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 1000,
      height: 500,
      right: 1000,
      bottom: 500,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    const separator = screen.getByRole("separator");
    fireEvent.pointerDown(separator, { button: 0, clientX: 500, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 300, clientY: 10 });
    fireEvent.pointerUp(window);
    await waitFor(() => {
      expect(separator).toHaveAttribute("aria-valuenow", "30");
    });
    expect(onSizeChange).toHaveBeenLastCalledWith(30);
  });
});
