import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { VisualDecisionBar } from "../src";

const context = { scopeKey: "account:session", projectId: "project", taskId: "task" };
const proof = { roundId: "latest", canConfirm: true, onConfirm: vi.fn(async () => {}) };
const target = {
  taskRevision: 7, taskStatus: "running",
  run: { id: "run", status: "running" },
} as const;
const stop = { ...target, canStop: true, onStop: vi.fn(async () => {}) };
const props = { ...context, proof, stop };
const button = (name: string) => screen.getByRole("button", { name });
const change = (value: string) => fireEvent.change(screen.getByRole("textbox"), { target: { value } });

describe("VisualDecisionBar", () => {
  it("acknowledges only the displayed proof by keyboard; restores focus and drops cancelled text", async () => {
    const user = userEvent.setup();
    render(<VisualDecisionBar {...context} proof={proof} />);
    expect(screen.queryByText("STOP")).toBeNull();
    expect(screen.getByText(/verification.*review.*merge/i)).toBeVisible();
    await user.tab();
    const trigger = button("Confirm proof");
    expect(trigger).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("textbox", { name: "Note (optional)" })).toHaveFocus();
    change("discard");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());
    await user.keyboard("{Enter}");
    expect(screen.getByRole("textbox")).toHaveValue("");
    await user.tab();
    await user.tab();
    await user.keyboard("{Enter}");
    expect(proof.onConfirm).toHaveBeenCalledWith({ ...context, roundId: "latest" });
    await waitFor(() => expect(trigger).toHaveFocus());
    expect(screen.getByRole("status")).toHaveTextContent("Proof confirmed");
  });

  it("counts Unicode scalars and passes plain text, never markup", async () => {
    render(<VisualDecisionBar {...props} />);
    fireEvent.click(button("Confirm proof"));
    const note = "<img>" + "😀".repeat(995);
    change(note + "a");
    expect(button("Confirm proof")).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent("1000");
    change(` ${note} `);
    expect(document.querySelector("img")).toBeNull();
    fireEvent.click(button("Confirm proof"));
    await screen.findByText("Proof confirmed.");
    expect(proof.onConfirm).toHaveBeenCalledWith({ ...context, roundId: "latest", note });
  });

  it("requires a reason and explicit destructive confirmation in Czech, with safe initial focus", async () => {
    const user = userEvent.setup();
    render(<VisualDecisionBar {...context} locale="cs" stop={stop} />);
    expect(button("STOP")).toHaveClass("bg-danger");
    await user.click(button("STOP"));
    const dialog = screen.getByRole("dialog", { name: "Zastavit úkol?" });
    expect(dialog).toHaveClass("bg-overlay", "overflow-y-auto");
    expect(dialog).toHaveTextContent(/zruší.*úkol.*běh.*předání/i);
    expect(button("Zpět")).toHaveFocus();
    await user.tab({ shift: true });
    expect(within(dialog).getByRole("textbox", { name: /Důvod/ })).toHaveFocus();
    const submit = button("Zastavit úkol");
    expect(submit).toHaveClass("bg-danger");
    for (const invalid of [" \n\u0085", "x".repeat(1001)]) {
      change(invalid);
      expect(submit).toBeDisabled();
    }
    change("  chyba  ");
    await user.keyboard("{Enter}");
    expect(stop.onStop).not.toHaveBeenCalled();
    await user.tab();
    await user.tab();
    await user.keyboard("{Enter}");
    expect(stop.onStop).toHaveBeenCalledWith({ ...context, ...target, reason: "chyba" });
    expect(screen.getByRole("status")).toHaveTextContent("Požadavek");
  });

  it("fails closed for missing evidence, permissions and closed tasks; allows queued work", () => {
    const { rerender } = render(<VisualDecisionBar {...props} proof={{ ...proof, roundId: null }}
      stop={{ ...stop, taskStatus: "done" }} />);
    expect(button("Confirm proof")).toBeDisabled();
    expect(button("STOP")).toBeDisabled();
    rerender(<VisualDecisionBar {...props} proof={{ ...proof, canConfirm: false }}
      stop={{ ...stop, canStop: false }} />);
    expect(button("Confirm proof")).toHaveAccessibleDescription(/permission/i);
    expect(button("STOP")).toHaveAccessibleDescription(/permission/i);
    rerender(<VisualDecisionBar {...context} stop={{ ...stop, run: null, taskStatus: "ready" }} />);
    expect(button("STOP")).toBeEnabled();
  });

  it("discards drafts on each target, scope, state or permission change", () => {
    const { rerender } = render(<VisualDecisionBar {...props} />);
    for (const patch of [
      { taskId: "other" }, { projectId: "other" }, { scopeKey: "other" },
      { proof: { ...proof, roundId: "other" } }, { proof: { ...proof, canConfirm: false } },
      { stop: { ...stop, taskRevision: 8 } }, { stop: { ...stop, canStop: false } },
      { stop: { ...stop, taskStatus: "review" as const } },
      { stop: { ...stop, run: { ...target.run, id: "other" } } },
      { stop: { ...stop, run: { ...target.run, status: "starting" as const } } },
    ]) {
      fireEvent.click(button("proof" in patch ? "Confirm proof" : "STOP"));
      expect(screen.getByRole("textbox")).toHaveValue("");
      change("private");
      rerender(<VisualDecisionBar {...props} {...patch} />);
      expect(screen.queryByRole("dialog")).toBeNull();
      rerender(<VisualDecisionBar {...props} />);
    }
    expect(stop.onStop).not.toHaveBeenCalled();
    expect(proof.onConfirm).not.toHaveBeenCalled();
  });

  it("submits once and isolates late rejection from the next target", async () => {
    let reject!: () => void;
    stop.onStop.mockReturnValueOnce(new Promise<void>((_, fail) => { reject = fail; }));
    const { rerender } = render(<VisualDecisionBar {...props} />);
    fireEvent.click(button("STOP"));
    change("reason");
    const submit = button("Stop task");
    fireEvent.click(submit);
    fireEvent.click(submit);
    expect(stop.onStop).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("status")).toHaveTextContent("Sending request");
    for (const name of ["STOP", "Confirm proof"]) {
      expect(button(name)).toHaveAttribute("aria-disabled", "true");
      fireEvent.click(button(name));
      expect(screen.queryByRole("dialog")).toBeNull();
    }
    rerender(<VisualDecisionBar {...props} taskId="next" />);
    fireEvent.click(button("Confirm proof"));
    change("new");
    await act(async () => reject());
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("textbox")).toHaveValue("new");
  });

  it("does not retry or display raw server errors", async () => {
    proof.onConfirm.mockRejectedValueOnce(new Error("secret"));
    render(<VisualDecisionBar {...props} />);
    fireEvent.click(button("Confirm proof"));
    fireEvent.click(button("Confirm proof"));
    expect(await screen.findByRole("alert")).toHaveTextContent(/refresh/i);
    expect(document.body).not.toHaveTextContent("secret");
    expect(proof.onConfirm).toHaveBeenCalledTimes(1);
  });
});
