import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import * as React from "react";
import {
  CommandPalette,
  CommandPaletteEmpty,
  CommandPaletteFooter,
  CommandPaletteGroup,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
} from "../src";

function PaletteHarness({
  onRun,
  initialOpen = true,
}: {
  onRun: (action: string) => void;
  initialOpen?: boolean;
}) {
  const [open, setOpen] = React.useState(initialOpen);
  return (
    <div>
      <button type="button" onClick={() => setOpen(true)}>
        Open command palette
      </button>
      <CommandPalette open={open} onOpenChange={setOpen}>
        <CommandPaletteInput placeholder="Type a command..." />
        <CommandPaletteList>
          <CommandPaletteEmpty>No commands found.</CommandPaletteEmpty>
          <CommandPaletteGroup heading="Navigation">
            <CommandPaletteItem onSelect={() => onRun("hub")} shortcut="Ctrl 1">
              Go to Hub
            </CommandPaletteItem>
            <CommandPaletteItem onSelect={() => onRun("design")} shortcut="Ctrl 2">
              Open Atrium Design
            </CommandPaletteItem>
          </CommandPaletteGroup>
          <CommandPaletteGroup heading="Actions">
            <CommandPaletteItem onSelect={() => onRun("theme")}>
              Switch theme
            </CommandPaletteItem>
          </CommandPaletteGroup>
        </CommandPaletteList>
        <CommandPaletteFooter>
          <span>Enter to run</span>
          <span>Esc to close</span>
        </CommandPaletteFooter>
      </CommandPalette>
    </div>
  );
}

describe("CommandPalette", () => {
  it("renders groups, shortcuts and filters commands as the user types", async () => {
    const user = userEvent.setup();
    render(<PaletteHarness onRun={vi.fn()} />);
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-slot", "command-palette");
    expect(screen.getByText("Navigation")).toBeInTheDocument();
    expect(screen.getByText("Actions")).toBeInTheDocument();
    expect(screen.getByText("Ctrl 1")).toBeInTheDocument();
    expect(screen.getByText("Enter to run")).toBeInTheDocument();
    const input = screen.getByPlaceholderText("Type a command...");
    expect(input).toHaveClass("bg-transparent");

    await user.type(input, "theme");
    await waitFor(() => {
      expect(screen.getByText("Switch theme")).toBeInTheDocument();
    });
    expect(screen.queryByText("Go to Hub")).not.toBeInTheDocument();
    expect(screen.queryByText("Open Atrium Design")).not.toBeInTheDocument();

    await user.clear(input);
    await user.type(input, "zzzzzz");
    expect(await screen.findByText("No commands found.")).toBeInTheDocument();
  });

  it("runs the selected command with Enter and closes the palette", async () => {
    const user = userEvent.setup();
    const onRun = vi.fn();
    render(<PaletteHarness onRun={onRun} />);
    await screen.findByRole("dialog");
    await user.type(screen.getByPlaceholderText("Type a command..."), "hub");
    await user.keyboard("{ArrowDown}");
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(onRun).toHaveBeenCalledWith("hub");
    });
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("closes with Escape and can reopen from its trigger", async () => {
    const user = userEvent.setup();
    render(<PaletteHarness onRun={vi.fn()} />);
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    await user.click(screen.getByRole("button", { name: "Open command palette" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });
});
