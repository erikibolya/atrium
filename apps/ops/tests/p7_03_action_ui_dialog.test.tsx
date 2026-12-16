import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsI18nProvider } from "../src/lib/i18n";
import { OpsApiError } from "../src/lib/api";
import { OPS_ACTION_REASON_CODES } from "../src/features/actions/reason-codes";
import {
  ReasonedActionDialog,
  type ReasonedActionDialogProps,
} from "../src/features/actions/ReasonedActionDialog";
import type { OpsLocale } from "../src/lib/types";

function setupDialog(
  overrides: Partial<ReasonedActionDialogProps> & { locale?: OpsLocale } = {},
) {
  const { locale = "en", ...rest } = overrides;
  const base: ReasonedActionDialogProps = {
    open: true,
    title: "Revoke worker?",
    targetLabel: "wsl-worker-1 (worker-1)",
    consequences: [
      "The worker is marked revoked and offline immediately.",
      "Bound agent tokens are revoked in the same action.",
      "Active leases expire and recover under the stale-lease policy.",
    ],
    confirmLabel: "Revoke worker",
    destructive: true,
    onCancel: vi.fn(),
    onSubmit: vi.fn(),
    ...rest,
  };
  const view = render(
    <OpsI18nProvider locale={locale}>
      <ReasonedActionDialog {...base} />
    </OpsI18nProvider>,
  );
  const rerenderDialog = (next: Partial<ReasonedActionDialogProps>) => {
    view.rerender(
      <OpsI18nProvider locale={locale}>
        <ReasonedActionDialog {...base} {...next} />
      </OpsI18nProvider>,
    );
  };
  return { ...view, base, rerenderDialog };
}

describe("P7-03 ReasonedActionDialog", () => {
  it("renders target, consequences, typeable reason options, bounded note and destructive styling", async () => {
    const user = userEvent.setup();
    const { base } = setupDialog();
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Revoke worker?")).toBeInTheDocument();
    expect(within(dialog).getByText(/wsl-worker-1 \(worker-1\)/)).toBeInTheDocument();
    expect(within(dialog).getByText("Consequences")).toBeInTheDocument();
    expect(
      within(dialog).getByText("Bound agent tokens are revoked in the same action."),
    ).toBeInTheDocument();
    expect(dialog).toHaveAttribute("data-destructive", "true");
    expect(dialog).toHaveAttribute("data-tone", "destructive");
    expect(dialog).toHaveClass("bg-overlay", "border-default", "text-primary");

    const consequences = dialog.querySelector("[data-slot='action-consequences']");
    expect(consequences).toHaveClass("border-danger-border", "bg-danger-bg");

    const select = within(dialog).getByLabelText("Reason") as HTMLSelectElement;
    expect(Array.from(select.options).map((option) => option.value)).toEqual([
      "",
      ...OPS_ACTION_REASON_CODES,
    ]);
    expect(within(select).getByRole("option", { name: "Deploy" })).toHaveValue("deploy");
    expect(within(select).getByRole("option", { name: "Backup / restore" })).toHaveValue(
      "backup_restore",
    );
    await user.selectOptions(select, "deploy");
    expect(select).toHaveValue("deploy");

    const note = within(dialog).getByLabelText("Note (optional)") as HTMLTextAreaElement;
    expect(note).toHaveAttribute("maxlength", "500");
    expect(within(dialog).getByText("0/500")).toBeInTheDocument();
    await user.type(note, "planned");
    expect(within(dialog).getByText("7/500")).toBeInTheDocument();

    const cancel = within(dialog).getByRole("button", { name: "Cancel" });
    expect(cancel).toHaveAttribute("data-action-cancel");
    expect(cancel).toHaveClass("focus-visible:ring-focus-ring");
    const confirm = within(dialog).getByRole("button", { name: "Revoke worker" });
    expect(confirm).toHaveAttribute("data-action-confirm");
    expect(confirm).toHaveAttribute("data-destructive", "true");
    expect(confirm).toHaveClass("bg-danger", "text-inverse");
    expect(base.onSubmit).not.toHaveBeenCalled();
  });

  it("uses primary styling and semantic token classes for non-destructive actions", async () => {
    setupDialog({
      title: "Pause project loop?",
      targetLabel: "P702 Project (project-1)",
      consequences: ["Stops new claims immediately."],
      confirmLabel: "Pause loop",
      destructive: false,
    });
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(dialog).toHaveAttribute("data-destructive", "false");
    expect(dialog).toHaveAttribute("data-tone", "default");
    expect(dialog.querySelector("[data-slot='action-consequences']")).toHaveClass(
      "border-default",
      "bg-panel",
    );
    expect(screen.getByRole("button", { name: "Pause loop" })).toHaveClass("bg-brand");
    expect(
      screen.getByRole("button", { name: "Pause loop" }),
    ).toHaveAttribute("data-destructive", "false");
  });

  it("validates required reason and note bounds/control characters before submitting", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    setupDialog({ onSubmit });
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    const confirm = within(dialog).getByRole("button", { name: "Revoke worker" });
    const select = within(dialog).getByLabelText("Reason");
    const note = within(dialog).getByLabelText("Note (optional)");

    await user.click(confirm);
    expect(onSubmit).not.toHaveBeenCalled();
    expect(
      await within(dialog).findByText("Choose a typed reason before continuing."),
    ).toBeInTheDocument();
    expect(select).toHaveAttribute("aria-invalid", "true");

    await user.selectOptions(select, "deploy");
    expect(within(dialog).queryByText("Choose a typed reason before continuing.")).toBeNull();

    fireEvent.change(note, { target: { value: "  planned rollout  " } });
    expect(within(dialog).getByText("19/500")).toBeInTheDocument();
    await user.click(confirm);
    expect(onSubmit).toHaveBeenLastCalledWith({
      reason_code: "deploy",
      note: "planned rollout",
    });

    fireEvent.change(note, { target: { value: "   " } });
    await user.click(confirm);
    const lastBody = onSubmit.mock.calls.at(-1)?.[0] as Record<string, unknown>;
    expect(lastBody).toEqual({ reason_code: "deploy" });
    expect(lastBody).not.toHaveProperty("note");

    fireEvent.change(note, { target: { value: "bad\nline" } });
    expect(
      await within(dialog).findByText(
        "The note must not contain line breaks or control characters.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("8/500")).toBeInTheDocument();
    const callsBefore = onSubmit.mock.calls.length;
    await user.click(confirm);
    expect(onSubmit.mock.calls.length).toBe(callsBefore);

    fireEvent.change(note, { target: { value: "a".repeat(501) } });
    expect(
      await within(dialog).findByText("The note must be at most 500 characters."),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("501/500")).toBeInTheDocument();
    await user.click(confirm);
    expect(onSubmit.mock.calls.length).toBe(callsBefore);

    fireEvent.change(note, { target: { value: "valid" } });
    await user.click(confirm);
    expect(onSubmit).toHaveBeenLastCalledWith({ reason_code: "deploy", note: "valid" });
  });

  it("traps focus, uses safe initial focus and closes on Escape when not busy", async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn();
    const { rerenderDialog } = setupDialog({ onCancel });
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    const cancel = within(dialog).getByRole("button", { name: "Cancel" });
    await waitFor(() => expect(cancel).toHaveFocus());

    for (let index = 0; index < 5; index += 1) {
      await user.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
    await user.keyboard("{Escape}");
    expect(onCancel).toHaveBeenCalledTimes(1);

    rerenderDialog({ busy: true, open: true });
    const busyDialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(busyDialog).getByRole("button", { name: /Cancel/ })).toBeDisabled();
    const busyConfirm = within(busyDialog).getByRole("button", { name: /Revoke worker/ });
    expect(busyConfirm).toBeDisabled();
    expect(busyConfirm).toHaveAttribute("aria-busy", "true");
    expect(within(busyDialog).getByText("Working…")).toBeInTheDocument();
    const callsBeforeEscape = onCancel.mock.calls.length;
    await user.keyboard("{Escape}");
    expect(onCancel.mock.calls.length).toBe(callsBeforeEscape);
  });

  it("focuses the reason select first for non-destructive dialogs", async () => {
    setupDialog({
      title: "Pause project loop?",
      confirmLabel: "Pause loop",
      destructive: false,
    });
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    const select = within(dialog).getByLabelText("Reason");
    await waitFor(() => expect(select).toHaveFocus());
  });

  it("shows localized typed errors for conflict, rate limit, scope and CSRF failures", async () => {
    const { rerenderDialog } = setupDialog({
      error: new OpsApiError(409, {
        code: "conflict",
        message: "Run has an active lease.",
        request_id: "req-conflict-1",
        retryable: false,
        details: { reason_code: "active_lease" },
      }),
    });
    let dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "The run still has an active lease; recovery is refused until it expires.",
    );
    expect(within(dialog).getByText("Request ID: req-conflict-1")).toBeInTheDocument();

    rerenderDialog({
      error: new OpsApiError(409, {
        code: "conflict",
        message: "conflicting",
        details: { reason_code: "run_active" },
      }),
    });
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "The run is still active; recover it instead of retrying.",
    );

    rerenderDialog({
      error: new OpsApiError(429, {
        code: "rate_limited",
        message: "Too many requests.",
        retryable: true,
        details: { retry_after_ms: 5000 },
      }),
    });
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Too many requests. Try again in 5 s.",
    );

    rerenderDialog({
      error: new OpsApiError(429, {
        code: "rate_limited",
        message: "Too many requests.",
        retryable: true,
      }),
    });
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Too many requests. Try again shortly.",
    );

    rerenderDialog({
      error: new OpsApiError(409, {
        code: "idempotency_conflict",
        message: "Key reused.",
      }),
    });
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "This idempotency key was already used with a different request.",
    );

    rerenderDialog({
      error: new OpsApiError(403, {
        code: "insufficient_scope",
        message: "Token is read-only.",
      }),
    });
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "This token is not allowed to perform that operation.",
    );

    rerenderDialog({
      error: new OpsApiError(403, { code: "csrf_failed", message: "CSRF failed." }),
    });
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Security check failed. Reload the page and try again.",
    );
  });

  it("shows success and replay receipts instead of the form", async () => {
    const user = userEvent.setup();
    const onCloseReceipt = vi.fn();
    const { rerenderDialog } = setupDialog({
      receipt: {
        replayed: false,
        title: "Worker revoked",
        lines: ["Agent tokens revoked: 2", "Active leases recovering: 1"],
      },
      onCloseReceipt,
    });
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    const receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-replay", "false");
    expect(receipt).toHaveTextContent("Worker revoked");
    expect(receipt).toHaveTextContent("Agent tokens revoked: 2");
    expect(receipt).toHaveTextContent("Active leases recovering: 1");
    expect(within(dialog).queryByLabelText("Reason")).toBeNull();
    expect(within(dialog).queryByLabelText("Note (optional)")).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    expect(onCloseReceipt).toHaveBeenCalledTimes(1);

    const onCancel = vi.fn();
    rerenderDialog({
      receipt: {
        replayed: true,
        tone: "warning",
        title: "Session already revoked",
        lines: ["Revoked at: Dec 15, 2026, 12:35:00 PM UTC"],
        warning: "Your current session was revoked. You will be signed out on the next request.",
      },
      onCloseReceipt: undefined,
      onCancel,
    });
    const replayDialog = await screen.findByTestId("reasoned-action-dialog");
    const replayReceipt = await within(replayDialog).findByRole("status");
    expect(replayReceipt).toHaveAttribute("data-replay", "true");
    expect(replayReceipt).toHaveTextContent("Session already revoked");
    expect(
      replayReceipt.querySelector("[data-slot='action-receipt-replay']"),
    ).toHaveTextContent("Idempotent replay: the original response was returned.");
    expect(replayReceipt).toHaveTextContent(
      "Your current session was revoked. You will be signed out on the next request.",
    );
    await user.click(within(replayDialog).getByRole("button", { name: "Close" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("renders Czech dialog strings while keeping server reason enum values", async () => {
    setupDialog({
      locale: "cs",
      title: "Zrušit workera?",
      targetLabel: "wsl-worker-1 (worker-1)",
      consequences: ["Worker se okamžitě označí jako zrušený."],
      confirmLabel: "Zrušit workera",
      onCancel: vi.fn(),
      onSubmit: vi.fn(),
    });
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Zrušit workera?")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Důvod")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Poznámka (volitelná)")).toBeInTheDocument();
    expect(within(dialog).getByRole("option", { name: "Vyberte důvod…" })).toHaveValue("");
    expect(within(dialog).getByRole("option", { name: "Údržba" })).toHaveValue("maintenance");
    expect(within(dialog).getByText("Důsledky")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Zrušit" })).toBeInTheDocument();
    expect(within(dialog).getByText("0/500")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Zrušit workera" })).toHaveClass(
      "bg-danger",
    );
  });
});
