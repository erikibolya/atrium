import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Badge, Button, IconButton, Input, Select, Textarea, buttonVariants, cn } from "../src";

describe("cn", () => {
  it("merges conflicting Tailwind classes", () => {
    expect(cn("bg-panel px-2", false && "hidden", "px-4")).toBe("bg-panel px-4");
  });
});

describe("Button", () => {
  it("renders semantic variant and size classes", () => {
    render(
      <>
        <Button variant="primary" size="md">
          Queue run
        </Button>
        <Button variant="secondary">Cancel</Button>
        <Button variant="ghost" size="xs">
          Details
        </Button>
        <Button variant="danger">Delete</Button>
        <Button variant="outline" size="lg">
          Filter
        </Button>
        <Button variant="link">Open</Button>
      </>,
    );
    const queue = screen.getByRole("button", { name: "Queue run" });
    expect(queue).toHaveClass("bg-brand", "text-on-brand", "h-8", "rounded-sm");
    expect(queue).toHaveClass("focus-visible:ring-focus-ring");
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveClass(
      "bg-panel-raised",
      "border-default",
      "h-7",
    );
    expect(screen.getByRole("button", { name: "Details" })).toHaveClass("h-6", "text-xs");
    expect(screen.getByRole("button", { name: "Delete" })).toHaveClass("bg-danger", "text-inverse");
    expect(screen.getByRole("button", { name: "Filter" })).toHaveClass("h-9");
    expect(screen.getByRole("button", { name: "Open" })).toHaveClass("text-link");
    expect(buttonVariants({ variant: "primary", size: "sm" })).toContain("bg-brand");
  });

  it("handles clicks, disabled state and asChild slot rendering", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(
      <>
        <Button onClick={onClick}>Run</Button>
        <Button disabled onClick={onClick}>
          Disabled
        </Button>
        <Button asChild>
          <a href="#docs">Docs link</a>
        </Button>
      </>,
    );
    await user.click(screen.getByRole("button", { name: "Run" }));
    expect(onClick).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Disabled" }));
    expect(onClick).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: "Disabled" })).toBeDisabled();
    const link = screen.getByRole("link", { name: "Docs link" });
    expect(link).toHaveAttribute("href", "#docs");
    expect(link).toHaveClass("bg-panel-raised");
  });
});

describe("IconButton", () => {
  it("exposes its accessible label and variant classes", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(
      <>
        <IconButton label="Close panel" onClick={onClick}>
          <span aria-hidden="true">x</span>
        </IconButton>
        <IconButton label="Add task" variant="brand" size="lg">
          <span aria-hidden="true">+</span>
        </IconButton>
        <IconButton label="Remove run" variant="danger">
          <span aria-hidden="true">-</span>
        </IconButton>
      </>,
    );
    const close = screen.getByRole("button", { name: "Close panel" });
    expect(close).toHaveClass("h-6", "w-6", "text-secondary");
    await user.click(close);
    expect(onClick).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: "Add task" })).toHaveClass(
      "bg-brand",
      "text-on-brand",
      "h-8",
      "w-8",
    );
    expect(screen.getByRole("button", { name: "Remove run" })).toHaveClass("text-danger");
  });
});

describe("form controls", () => {
  it("renders labeled input, textarea and select and forwards changes", async () => {
    const user = userEvent.setup();
    const onInput = vi.fn();
    render(
      <form>
        <label htmlFor="task-title">Task title</label>
        <Input id="task-title" placeholder="Short description" onChange={onInput} />
        <label htmlFor="notes">Notes</label>
        <Textarea id="notes" placeholder="More detail" />
        <label htmlFor="role">Role</label>
        <Select id="role" defaultValue="builder">
          <option value="builder">Builder</option>
          <option value="reviewer">Reviewer</option>
        </Select>
      </form>,
    );
    const input = screen.getByLabelText("Task title");
    expect(input).toHaveClass("bg-input", "border-default", "h-7", "text-primary");
    await user.type(input, "Fix overlap");
    expect(input).toHaveValue("Fix overlap");
    expect(onInput).toHaveBeenCalled();

    const textarea = screen.getByLabelText("Notes");
    expect(textarea).toHaveClass("bg-input", "min-h-16");
    await user.type(textarea, "At 1440px");
    expect(textarea).toHaveValue("At 1440px");

    const select = screen.getByLabelText("Role");
    expect(select).toHaveClass("appearance-none", "pr-7");
    await user.selectOptions(select, "reviewer");
    expect(select).toHaveValue("reviewer");
  });

  it("supports aria-invalid and disabled styling hooks", () => {
    render(
      <>
        <Input aria-label="Invalid input" aria-invalid="true" />
        <Input aria-label="Disabled input" disabled />
      </>,
    );
    expect(screen.getByLabelText("Invalid input")).toHaveClass("aria-invalid:border-danger");
    expect(screen.getByLabelText("Disabled input")).toBeDisabled();
  });
});

describe("Badge", () => {
  it("renders status variants with semantic token classes", () => {
    render(
      <>
        <Badge>Neutral</Badge>
        <Badge variant="brand">Brand</Badge>
        <Badge variant="success">Done</Badge>
        <Badge variant="warning">Attention</Badge>
        <Badge variant="danger">Failed</Badge>
        <Badge variant="info">Info</Badge>
        <Badge variant="outline">Outline</Badge>
      </>,
    );
    expect(screen.getByText("Neutral")).toHaveClass("bg-panel-raised", "text-secondary");
    expect(screen.getByText("Brand")).toHaveClass("border-brand", "bg-selected");
    expect(screen.getByText("Done")).toHaveClass("bg-success-bg", "text-success");
    expect(screen.getByText("Attention")).toHaveClass("bg-warning-bg", "text-warning");
    expect(screen.getByText("Failed")).toHaveClass("bg-danger-bg", "text-danger");
    expect(screen.getByText("Info")).toHaveClass("bg-info-bg", "text-info");
    expect(screen.getByText("Outline")).toHaveClass("bg-transparent");
  });
});
