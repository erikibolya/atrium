import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ToastProvider, useToast } from "../src";

function ToastTrigger() {
  const { toast } = useToast();
  return (
    <div>
      <button
        type="button"
        onClick={() =>
          toast({
            title: "Task queued",
            description: "Run 1843 will start when a worker is free.",
            variant: "success",
          })
        }
      >
        Show success toast
      </button>
      <button
        type="button"
        onClick={() =>
          toast({
            title: "Run failed",
            description: "Worker went offline.",
            variant: "danger",
            duration: 0,
          })
        }
      >
        Show danger toast
      </button>
      <button
        type="button"
        onClick={() =>
          toast({
            title: "Clipboard copied",
            description: "Server URL copied.",
            duration: 1000,
          })
        }
      >
        Show short toast
      </button>
    </div>
  );
}

function renderToast() {
  return render(
    <ToastProvider>
      <ToastTrigger />
    </ToastProvider>,
  );
}

describe("ToastProvider", () => {
  it("renders a success toast with title, description and variant classes", async () => {
    const user = userEvent.setup();
    renderToast();
    await user.click(screen.getByRole("button", { name: "Show success toast" }));
    const status = await screen.findByRole("status");
    expect(status).toHaveAttribute("data-variant", "success");
    expect(status).toHaveClass("bg-panel-raised", "border-default", "border-l-success");
    expect(status).toHaveTextContent("Task queued");
    expect(status).toHaveTextContent("Run 1843 will start when a worker is free.");
    expect(screen.getByRole("button", { name: /Dismiss notification: Task queued/ })).toBeInTheDocument();
  });

  it("renders danger toasts as alerts and dismisses them manually", async () => {
    const user = userEvent.setup();
    renderToast();
    await user.click(screen.getByRole("button", { name: "Show danger toast" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveAttribute("data-variant", "danger");
    expect(alert).toHaveClass("border-l-danger");
    await user.click(screen.getByRole("button", { name: /Dismiss notification: Run failed/ }));
    await waitFor(() => {
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    });
  });

  it("auto-dismisses after the configured duration", () => {
    vi.useFakeTimers();
    try {
      renderToast();
      fireEvent.click(screen.getByRole("button", { name: "Show short toast" }));
      expect(screen.getByRole("status")).toHaveTextContent("Clipboard copied");
      act(() => {
        vi.advanceTimersByTime(999);
      });
      expect(screen.getByRole("status")).toBeInTheDocument();
      act(() => {
        vi.advanceTimersByTime(1);
      });
      expect(screen.queryByRole("status")).not.toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("throws a clear error when useToast is used outside ToastProvider", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => {});
    expect(() => render(<ToastTrigger />)).toThrow(/ToastProvider/);
    spy.mockRestore();
  });
});
