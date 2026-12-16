import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { BUILT_IN_THEMES, getBuiltInTheme } from "@atrium/tokens";
import { App } from "../src/app/App";

afterEach(() => {
  window.localStorage.clear();
});

function brandVar() {
  return document.documentElement.style.getPropertyValue("--atrium-brand");
}

describe("Atrium Desktop shell", () => {
  it("renders the Hub mock screen with title bar, rail, board, inspector and status bar", () => {
    render(<App />);
    const root = document.documentElement;
    const dark = getBuiltInTheme("atrium-dark")!;
    expect(root.dataset.atriumTheme).toBe("atrium-dark");
    expect(brandVar()).toBe(dark.tokens.brand.brand);

    // App toolbar: brand mark, project switcher, command trigger and notifications only.
    // Window chrome (minimize/maximize/close, drag) is native to the OS and not duplicated here.
    const banner = screen.getByRole("banner");
    expect(banner).not.toHaveAttribute("data-tauri-drag-region");
    expect(within(banner).getByText("Atrium")).toHaveClass("text-primary", "font-semibold");
    const brandMark = document.querySelector('[data-slot="brand-mark"]');
    expect(brandMark).toHaveClass("bg-brand", "text-on-brand");
    expect(
      screen.getByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open command palette" })).toBeInTheDocument();
    const right = banner.querySelector('[data-slot="titlebar-right"]') as HTMLElement;
    expect(within(right).getAllByRole("button")).toHaveLength(1);
    expect(
      within(right).getByRole("button", { name: "Notifications, 2 unread" }),
    ).toBeInTheDocument();
    expect(within(right).queryByLabelText("Atrium Teal accent")).not.toBeInTheDocument();
    expect(within(right).queryByRole("button", { name: /^Theme:/ })).not.toBeInTheDocument();
    expect(within(right).queryByRole("button", { name: "Settings" })).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Atrium Teal accent")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Theme:/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Minimize window" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Maximize window" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Close window" })).not.toBeInTheDocument();

    // Activity rail: Hub active with brand indicator.
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    for (const label of ["Design", "Capture", "Brief", "Ops"]) {
      expect(within(rail).getByRole("button", { name: label })).toBeInTheDocument();
    }
    expect(screen.getByRole("button", { name: "Account: Erik Bolya" })).toBeInTheDocument();

    // Board lanes and counts equal rendered cards.
    const lanes = screen.getByRole("region", { name: "Board lanes" });
    expect(lanes).toHaveClass("bg-canvas");
    for (const [title, count] of [
      ["Queued", 2],
      ["In progress", 2],
      ["Review", 1],
      ["Done", 2],
    ] as const) {
      const column = screen.getByRole("region", { name: `${title} column` });
      const cards = within(column).getAllByRole("button");
      expect(cards).toHaveLength(count);
      const header = column.querySelector('[data-slot="panel-header"]') as HTMLElement;
      expect(within(header).getByText(String(count))).toBeInTheDocument();
    }
    const inProgress = screen.getByRole("region", { name: "In progress column" });
    const selectedCard = within(inProgress).getByRole("button", {
      name: /Fix checkout button overlap at 1440px/,
    });
    expect(selectedCard).toHaveAttribute("aria-pressed", "true");
    expect(selectedCard).toHaveClass("border-brand");
    expect(within(selectedCard).getByText("High")).toHaveClass("bg-warning-bg", "text-warning");
    expect(within(selectedCard).getByText("62%")).toBeInTheDocument();

    // Inspector shows selected task details.
    const inspector = document.querySelector('[data-slot="inspector"]') as HTMLElement;
    expect(inspector).toHaveClass("w-72", "border-l", "bg-panel");
    expect(within(inspector).getByText("Inspector")).toBeInTheDocument();
    expect(within(inspector).getByRole("heading", { name: /Fix checkout button overlap/ })).toBeInTheDocument();
    expect(within(inspector).getByText("Run 1842")).toBeInTheDocument();
    expect(within(inspector).getByText("wsl-worker-1")).toBeInTheDocument();
    expect(within(inspector).getByText("Button no longer overlaps the footer at 1440x900")).toBeInTheDocument();
    expect(within(inspector).getByText("fix/checkout-overlap")).toBeInTheDocument();
    expect(within(inspector).getByText("1 local draft queued")).toBeInTheDocument();

    // Status bar: connection, active run, environment and zoom.
    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(within(status).getByText("Connected")).toBeInTheDocument();
    expect(within(status).getByText("Run 1842 · verify · 62%")).toBeInTheDocument();
    expect(within(status).getByText("Workers 2/3")).toBeInTheDocument();
    expect(within(status).getByText("v0.1.0-dev")).toBeInTheDocument();
    expect(within(status).getByText("100%")).toBeInTheDocument();
  });

  it("switches between Board, Runs and Evidence tabs and filters board cards", async () => {
    const user = userEvent.setup();
    render(<App />);
    expect(screen.getByRole("tab", { name: "Board" })).toHaveAttribute("aria-selected", "true");

    await user.click(screen.getByRole("tab", { name: "Runs" }));
    const runsTable = screen.getByRole("table", { name: "Recent runs" });
    expect(runsTable).toBeInTheDocument();
    expect(within(runsTable).getAllByText("wsl-worker-2").length).toBeGreaterThan(0);
    expect(within(runsTable).getByText("Succeeded")).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Evidence" }));
    expect(screen.getByText("Checkout footer overlap")).toBeInTheDocument();
    expect(screen.getByText("Checkout fix proof")).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Board" }));
    const filter = screen.getByLabelText("Filter tasks");
    await user.type(filter, "theme");
    const lanes = screen.getByRole("region", { name: "Board lanes" });
    await waitFor(() => {
      expect(
        within(lanes).queryByText("Fix checkout button overlap at 1440px"),
      ).not.toBeInTheDocument();
    });
    expect(
      within(lanes).getByText("Theme editor contrast warnings with exact ratios"),
    ).toBeInTheDocument();
    const queued = screen.getByRole("region", { name: "Queued column" });
    expect(within(queued).getAllByRole("button")).toHaveLength(1);
    expect(
      within(queued.querySelector('[data-slot="panel-header"]') as HTMLElement).getByText("1"),
    ).toBeInTheDocument();
    const done = screen.getByRole("region", { name: "Done column" });
    expect(within(done).getByText("No matching tasks")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Clear" }));
    expect(
      within(lanes).getByText("Fix checkout button overlap at 1440px"),
    ).toBeInTheDocument();
  });

  it("selects a task card and updates the inspector and status bar", async () => {
    const user = userEvent.setup();
    render(<App />);
    const review = screen.getByRole("region", { name: "Review column" });
    const card = within(review).getByRole("button", {
      name: /Review proof round for mobile navigation/,
    });
    await user.click(card);
    expect(card).toHaveAttribute("aria-pressed", "true");
    const inspector = document.querySelector('[data-slot="inspector"]') as HTMLElement;
    expect(
      within(inspector).getByRole("heading", { name: "Review proof round for mobile navigation" }),
    ).toBeInTheDocument();
    expect(within(inspector).getByText("No active run for this task.")).toBeInTheDocument();
    expect(within(inspector).getByText("3 rounds")).toBeInTheDocument();
    expect(screen.getByText("No active run")).toBeInTheDocument();
  });

  it("switches all built-in themes from the command palette, updating tokens and labels", async () => {
    const user = userEvent.setup();
    render(<App />);
    const root = document.documentElement;
    for (const theme of BUILT_IN_THEMES) {
      await user.keyboard("{Control>}k{/Control}");
      await screen.findByRole("dialog");
      await user.type(
        screen.getByPlaceholderText("Type a command or search..."),
        theme.name,
      );
      await user.keyboard("{ArrowDown}{Enter}");
      await waitFor(() => {
        expect(root.dataset.atriumTheme).toBe(theme.id);
      });
      expect(root.style.getPropertyValue("--atrium-brand")).toBe(theme.tokens.brand.brand);
      expect(root.style.getPropertyValue("--atrium-bg-window")).toBe(
        theme.tokens.surfaces["bg-window"],
      );
      expect(screen.queryByRole("button", { name: /^Theme:/ })).not.toBeInTheDocument();
      await waitFor(() => {
        expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      });
    }
  });

  it("navigates modules from the activity rail and placeholder windows", async () => {
    const user = userEvent.setup();
    render(<App />);
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    await user.click(within(rail).getByRole("button", { name: "Design" }));
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(within(rail).getByRole("button", { name: "Hub" })).not.toHaveAttribute(
      "aria-current",
    );
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(screen.getByText("window: studio")).toHaveClass("bg-selected");
    expect(screen.getByText("P6-04")).toBeInTheDocument();
    expect(document.title).toBe("Atrium Design");

    await user.click(screen.getByRole("button", { name: "Back to Hub" }));
    expect(screen.getByRole("region", { name: "Board lanes" })).toBeInTheDocument();

    await user.click(within(rail).getByRole("button", { name: "Ops" }));
    expect(screen.getByRole("heading", { name: "Atrium Ops" })).toBeInTheDocument();
    expect(screen.getByText("web dashboard")).toBeInTheDocument();

    await user.click(within(rail).getByRole("button", { name: "Capture" }));
    expect(screen.getByRole("heading", { name: "Atrium Capture" })).toBeInTheDocument();
    expect(screen.getByText("window: capture")).toBeInTheDocument();
  });

  it("expands and collapses the mock activity rail with persisted labels", async () => {
    const user = userEvent.setup();
    const first = render(<App />);
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(rail).toHaveClass("w-11");
    const toggle = screen.getByRole("button", { name: "Expand activity rail" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(within(rail).queryByText("Design")).not.toBeInTheDocument();
    await user.click(toggle);
    expect(rail).toHaveClass("w-44");
    expect(within(rail).getByText("Design")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Collapse activity rail" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(window.localStorage.getItem("atrium.activity-rail.expanded")).toBe("true");

    first.unmount();
    render(<App />);
    const railAfterRemount = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(railAfterRemount).toHaveClass("w-44");
    expect(within(railAfterRemount).getByText("Brief")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Collapse activity rail" }));
    expect(railAfterRemount).toHaveClass("w-11");
    expect(within(railAfterRemount).queryByText("Brief")).not.toBeInTheDocument();
  });

  it("starts on the window selected by the window label prop", () => {
    render(<App initialLabel="studio" />);
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(screen.getByText("window: studio")).toBeInTheDocument();

    cleanupAndRenderCapture();
    expect(screen.getByRole("heading", { name: "Atrium Capture" })).toBeInTheDocument();
  });

  it("opens the command palette with Ctrl+K, switches theme and navigates", async () => {
    const user = userEvent.setup();
    render(<App />);
    const root = document.documentElement;
    await user.keyboard("{Control>}k{/Control}");
    expect(await screen.findByRole("dialog")).toHaveAttribute("data-slot", "command-palette");
    const input = screen.getByPlaceholderText("Type a command or search...");
    await user.type(input, "Light");
    await user.keyboard("{ArrowDown}{Enter}");
    const light = getBuiltInTheme("atrium-light")!;
    await waitFor(() => {
      expect(root.dataset.atriumTheme).toBe("atrium-light");
    });
    expect(root.style.getPropertyValue("--atrium-brand")).toBe(light.tokens.brand.brand);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(screen.getByRole("status")).toHaveTextContent("Theme set to Atrium Light");
    expect(screen.queryByRole("button", { name: /^Theme:/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Notifications, 2 unread" })).toBeInTheDocument();

    await user.keyboard("{Control>}k{/Control}");
    await screen.findByRole("dialog");
    await user.type(screen.getByPlaceholderText("Type a command or search..."), "Design");
    await user.keyboard("{ArrowDown}{Enter}");
    expect(await screen.findByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();

    await user.keyboard("{Control>}k{/Control}");
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("asks for destructive confirmation before stopping the active run", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "Stop run" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-tone", "destructive");
    expect(within(dialog).getByText("Stop active run?")).toBeInTheDocument();
    expect(
      within(dialog).getByText("Run 1842 is verify on wsl-worker-1."),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText("The worker lease is revoked and partial changes are discarded."),
    ).toBeInTheDocument();
    const confirm = within(dialog).getByRole("button", { name: "Stop run now" });
    expect(confirm).toHaveClass("bg-danger", "text-inverse");
    const cancel = within(dialog).getByRole("button", { name: "Keep running" });
    await waitFor(() => {
      expect(cancel).toHaveFocus();
    });
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(screen.queryByRole("status")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Stop run" }));
    const dialogAgain = await screen.findByRole("dialog");
    await user.click(within(dialogAgain).getByRole("button", { name: "Stop run now" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(screen.getByRole("status")).toHaveTextContent("Stop requested");
    expect(screen.getByRole("status")).toHaveTextContent(
      "Run 1842 will stop at the next heartbeat (mock).",
    );
  });

  it("toggles the inspector, creates a mock task toast and switches projects", async () => {
    const user = userEvent.setup();
    render(<App />);
    expect(document.querySelector('[data-slot="inspector"]')).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Hide inspector" }));
    expect(document.querySelector('[data-slot="inspector"]')).toBeNull();
    await user.click(screen.getByRole("button", { name: "Show inspector" }));
    expect(document.querySelector('[data-slot="inspector"]')).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "New task" }));
    expect(await screen.findByRole("status")).toHaveTextContent("New task draft");

    await user.click(
      screen.getByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    expect(
      await screen.findByRole("button", { name: "Switch project (current: Billing Portal)" }),
    ).toBeInTheDocument();
  });
});

function cleanupAndRenderCapture() {
  cleanup();
  render(<App initialLabel="capture" />);
}
