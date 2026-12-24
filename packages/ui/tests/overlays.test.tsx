import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import * as React from "react";
import {
  ConfirmDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuItem as MenuItemAlias,
  DropdownMenuTrigger,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "../src";

describe("Dialog", () => {
  it("opens from its trigger, exposes title/description and closes on Escape", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    render(
      <Dialog onOpenChange={onOpenChange}>
        <DialogTrigger>Open settings</DialogTrigger>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Workspace settings</DialogTitle>
            <DialogDescription>Configure server profile and theme sync.</DialogDescription>
          </DialogHeader>
          <p>Dialog body content</p>
        </DialogContent>
      </Dialog>,
    );
    const trigger = screen.getByRole("button", { name: "Open settings" });
    await user.click(trigger);
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-slot", "dialog-content");
    expect(dialog).toHaveClass("bg-overlay", "border-default", "max-w-lg");
    expect(screen.getByText("Workspace settings")).toBeInTheDocument();
    expect(screen.getByText("Configure server profile and theme sync.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Close" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("renders a close button that closes the dialog", async () => {
    const user = userEvent.setup();
    render(
      <Dialog>
        <DialogTrigger>Open</DialogTrigger>
        <DialogContent>
          <DialogTitle>Details</DialogTitle>
        </DialogContent>
      </Dialog>,
    );
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Close" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });
});

describe("ConfirmDialog", () => {
  it("shows destructive styling, typed consequences and fires confirm", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <ConfirmDialog
        open
        onOpenChange={onOpenChange}
        tone="destructive"
        title="Stop running run?"
        description="The worker will be asked to cancel the current run."
        consequences={[
          "The active lease is revoked and partial changes are discarded.",
          "The task returns to Ready without spending a task attempt.",
        ]}
        confirmLabel="Stop run"
        cancelLabel="Keep running"
        onConfirm={onConfirm}
      />,
    );
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-tone", "destructive");
    expect(screen.getByText("Stop running run?")).toBeInTheDocument();
    expect(screen.getByText("The worker will be asked to cancel the current run.")).toBeInTheDocument();
    const consequences = screen.getByText("Consequences").parentElement!;
    expect(consequences).toHaveTextContent(
      "The active lease is revoked and partial changes are discarded.",
    );
    expect(consequences).toHaveTextContent(
      "The task returns to Ready without spending a task attempt.",
    );
    expect(consequences).toHaveClass("border-default", "bg-panel");
    const confirm = screen.getByRole("button", { name: "Stop run" });
    expect(confirm).toHaveClass("bg-danger", "text-inverse");
    const cancel = screen.getByRole("button", { name: "Keep running" });
    expect(cancel).toHaveClass("bg-panel-raised");
    await waitFor(() => {
      expect(cancel).toHaveFocus();
    });
    await user.click(confirm);
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("cancels and closes without confirming", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <ConfirmDialog
        open
        onOpenChange={onOpenChange}
        title="Archive project?"
        onConfirm={onConfirm}
        onCancel={onCancel}
        confirmLabel="Archive"
        cancelLabel="Cancel"
      />,
    );
    const cancel = await screen.findByRole("button", { name: "Cancel" });
    expect(screen.getByRole("button", { name: "Archive" })).not.toHaveClass("bg-danger");
    await user.click(cancel);
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onConfirm).not.toHaveBeenCalled();
  });
});

describe("DropdownMenu", () => {
  it("opens a menu, exposes items and invokes the selected action", async () => {
    const user = userEvent.setup();
    const onEdit = vi.fn();
    const onDelete = vi.fn();
    render(
      <DropdownMenu>
        <DropdownMenuTrigger>Task actions</DropdownMenuTrigger>
        <DropdownMenuContent>
          <MenuItemAlias onSelect={onEdit}>Edit task</MenuItemAlias>
          <DropdownMenuItem variant="destructive" onSelect={onDelete}>
            Delete task
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>,
    );
    const trigger = screen.getByRole("button", { name: "Task actions" });
    await user.click(trigger);
    const edit = await screen.findByRole("menuitem", { name: "Edit task" });
    const remove = screen.getByRole("menuitem", { name: "Delete task" });
    expect(edit).toHaveClass("data-[highlighted]:bg-hover");
    expect(remove).toHaveClass("text-danger");
    const menu = screen.getByRole("menu");
    expect(menu).toHaveClass("bg-overlay", "border-default", "z-[var(--atrium-z-dropdown)]");
    await user.click(edit);
    expect(onEdit).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
  });

  it("closes on Escape and supports keyboard navigation", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(
      <DropdownMenu>
        <DropdownMenuTrigger>More</DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuItem onSelect={onSelect}>First action</DropdownMenuItem>
          <DropdownMenuItem onSelect={onSelect}>Second action</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>,
    );
    const trigger = screen.getByRole("button", { name: "More" });
    trigger.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    await user.keyboard("{ArrowDown}");
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
    await user.click(trigger);
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
  });

  it("elevates and keeps pointer events for menus opened inside a modal dialog", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(
      <Dialog open>
        <DialogContent>
          <DialogTitle>Settings</DialogTitle>
          <DropdownMenu>
            <DropdownMenuTrigger>Theme</DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem onSelect={onSelect}>Atrium Light</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </DialogContent>
      </Dialog>,
    );
    const trigger = screen.getByRole("button", { name: "Theme" });
    trigger.focus();
    await user.keyboard("{Enter}");
    const menu = await screen.findByRole("menu");
    expect(menu).toHaveClass("z-[var(--atrium-z-modal)]", "pointer-events-auto");
    expect(menu).not.toHaveClass("z-[var(--atrium-z-dropdown)]");
    await user.keyboard("{ArrowDown}");
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
    expect(screen.getByRole("dialog")).toBeInTheDocument();

    trigger.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    });
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});

describe("Tabs", () => {
  it("switches panels and exposes tab semantics", async () => {
    const user = userEvent.setup();
    render(
      <Tabs defaultValue="board">
        <TabsList aria-label="Hub views">
          <TabsTrigger value="board">Board</TabsTrigger>
          <TabsTrigger value="runs">Runs</TabsTrigger>
          <TabsTrigger value="evidence">Evidence</TabsTrigger>
        </TabsList>
        <TabsContent value="board">Board panel content</TabsContent>
        <TabsContent value="runs">Runs panel content</TabsContent>
        <TabsContent value="evidence">Evidence panel content</TabsContent>
      </Tabs>,
    );
    expect(screen.getByRole("tablist", { name: "Hub views" })).toBeInTheDocument();
    const board = screen.getByRole("tab", { name: "Board" });
    const runs = screen.getByRole("tab", { name: "Runs" });
    expect(board).toHaveAttribute("aria-selected", "true");
    expect(board).toHaveClass("data-[state=active]:bg-panel");
    expect(screen.getByText("Board panel content")).toBeInTheDocument();
    expect(screen.queryByText("Runs panel content")).not.toBeInTheDocument();
    await user.click(runs);
    expect(runs).toHaveAttribute("aria-selected", "true");
    expect(board).toHaveAttribute("aria-selected", "false");
    expect(screen.getByText("Runs panel content")).toBeInTheDocument();
    expect(screen.queryByText("Board panel content")).not.toBeInTheDocument();
    expect(screen.getByRole("tabpanel")).toHaveTextContent("Runs panel content");
  });

  it("supports arrow-key navigation between tabs", async () => {
    const user = userEvent.setup();
    render(
      <Tabs defaultValue="one">
        <TabsList aria-label="Steps">
          <TabsTrigger value="one">One</TabsTrigger>
          <TabsTrigger value="two">Two</TabsTrigger>
        </TabsList>
        <TabsContent value="one">First</TabsContent>
        <TabsContent value="two">Second</TabsContent>
      </Tabs>,
    );
    await user.click(screen.getByRole("tab", { name: "One" }));
    await user.keyboard("{ArrowRight}");
    await waitFor(() => {
      expect(screen.getByRole("tab", { name: "Two" })).toHaveAttribute("aria-selected", "true");
    });
    expect(screen.getByText("Second")).toBeInTheDocument();
  });
});

describe("Tooltip", () => {
  it("shows tooltip content on hover and hides it on unhover", async () => {
    const user = userEvent.setup();
    render(
      <TooltipProvider delayDuration={0}>
        <Tooltip>
          <TooltipTrigger asChild>
            <button type="button">Hover target</button>
          </TooltipTrigger>
          <TooltipContent>Create a new task</TooltipContent>
        </Tooltip>
      </TooltipProvider>,
    );
    const trigger = screen.getByRole("button", { name: "Hover target" });
    await user.hover(trigger);
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("Create a new task");
    expect(tooltip).toHaveClass("bg-panel-raised", "border-default");
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
    });
  });
});
