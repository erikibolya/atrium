import * as React from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ThemeProvider } from "@atrium/ui";
import { BriefModule } from "../src/modules/brief";
import { BriefApiError } from "../src/modules/brief/api";
import { BRIEF_ID, PROJECT_ID, createFakeBriefApi } from "./p8_01_brief_fakes";

async function review(locale: "en" | "cs" = "en", api = createFakeBriefApi({ status: "in_review" })) {
  const user = userEvent.setup();
  const editor = (allowed: boolean) => (
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule api={api} authStatus="authenticated" connection="online" locale={locale}
        project={{ id: PROJECT_ID, name: "Checkout" }} canReviewBrief={allowed} />
    </ThemeProvider>
  );
  const view = render(editor(true));
  await user.click(await screen.findByRole("button", { name: /: Checkout brief$/ }));
  const label = locale === "cs" ? "Schválit zadání" : "Approve brief";
  const trigger = await screen.findByRole("button", { name: label });
  const confirm = () => within(screen.getByRole("dialog")).getByRole("button", { name: label });
  return { api, user, trigger, confirm, revoke: () => view.rerender(editor(false)) };
}

it("returns focus on Escape and keeps keyboard feedback for the next confirmation", async () => {
  const { api, user, trigger, confirm } = await review();
  const input = screen.getByLabelText(/Feedback \(required/);
  await user.type(input, "Checked{Enter}Totals");
  await user.tab();
  expect(trigger).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
  await user.keyboard("{Escape}");
  await waitFor(() => expect(trigger).toHaveFocus());
  expect(input).toHaveValue("Checked\nTotals");
  expect(api.state.reviews.get(BRIEF_ID)).toEqual([]);
  await user.keyboard(" ");
  await user.tab();
  expect(confirm()).toHaveFocus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(document.querySelector('[data-review-action="approved"]')).toHaveTextContent("Checked Totals"));
  expect(api.state.reviews.get(BRIEF_ID)).toMatchObject([{ feedback: "Checked\nTotals", action: "approved" }]);
});

it("keeps the approved revision in history when the opening request finishes last", async () => {
  const api = createFakeBriefApi({ status: "in_review" });
  let release!: () => void;
  vi.spyOn(api, "listReviews").mockImplementationOnce(() => new Promise(resolve => {
    release = () => resolve({ items: [], has_more: false });
  }));
  const { user, trigger, confirm } = await review("en", api);
  await user.click(trigger);
  await user.click(confirm());
  const approved = () => document.querySelector('[data-review-action="approved"]');
  await waitFor(() => expect(approved()).toHaveTextContent("Approved"));
  await act(async () => release());
  expect(approved()).toHaveTextContent("Approved");
  expect(api.state.reviews.get(BRIEF_ID)).toHaveLength(1);
});

it("confirms once in Czech, records the decision and leaves Proposed knowledge untouched", async () => {
  const { api, user, trigger, confirm } = await review("cs");
  const approve = vi.spyOn(api, "approveBrief");
  await user.click(trigger);
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveAccessibleDescription(/Checkout brief · revize 1.*neměnný snímek.*navržené znalosti/);
  expect(approve).not.toHaveBeenCalled();
  const send = confirm();
  act(() => { fireEvent.click(send); fireEvent.click(send); });
  await waitFor(() => expect(document.querySelector('[data-review-action="approved"]')).toHaveTextContent("Schváleno"));
  expect(approve).toHaveBeenCalledExactlyOnceWith(PROJECT_ID, BRIEF_ID, 1, undefined);
  expect(api.state.reviews.get(BRIEF_ID)).toHaveLength(1);
  expect(api.state.links.get(BRIEF_ID)?.find(link => link.id === "link-proposed")?.target_status).toBe("proposed");
});

it.each([{ revision: 2 }, { is_reference: true }, { archived_at: "2026-12-30T12:00:00Z" }])(
  "refuses changed review targets %o and retains feedback", async change => {
    const { api, user, trigger, confirm } = await review();
    const approve = vi.spyOn(api, "approveBrief");
    const input = screen.getByLabelText(/Feedback \(required/);
    await user.type(input, "Reviewed");
    await user.click(trigger);
    Object.assign(api.state.briefs.get(BRIEF_ID)!, change);
    await user.click(confirm());
    expect(await screen.findByText(/your access has changed/)).toBeVisible();
    expect(input).toHaveValue("Reviewed");
    expect(approve).not.toHaveBeenCalled();
    expect(api.state.reviews.get(BRIEF_ID)).toEqual([]);
  },
);

it("cancels the access check if task write access is revoked", async () => {
  const { api, user, trigger, confirm, revoke } = await review();
  const approve = vi.spyOn(api, "approveBrief");
  const latest = await api.getBrief(PROJECT_ID, BRIEF_ID);
  let release!: () => void;
  vi.spyOn(api, "getBrief").mockImplementationOnce(() => new Promise(resolve => {
    release = () => resolve(latest);
  }));
  await user.click(trigger);
  await user.click(confirm());
  revoke();
  await act(async () => release());
  expect(trigger).toBeDisabled();
  expect(screen.getByRole("button", { name: "Request changes" })).toBeDisabled();
  expect(approve).not.toHaveBeenCalled();
  expect(api.state.reviews.get(BRIEF_ID)).toEqual([]);
});

it.each([403, 409])("preserves feedback and history on server rejection %i", async status => {
  const { api, user } = await review();
  vi.spyOn(api, "requestChanges").mockRejectedValueOnce(new BriefApiError(status, {
    code: status === 403 ? "forbidden" : "revision_conflict", message: "Rejected",
  }));
  const input = screen.getByLabelText(/Feedback \(required/);
  await user.type(input, "Fix totals");
  const name = "Request changes";
  await user.click(screen.getByRole("button", { name }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
  expect(await screen.findByText(/your access has changed/)).toBeVisible();
  expect(input).toHaveValue("Fix totals");
  expect(api.state.briefs.get(BRIEF_ID)?.status).toBe("in_review");
  expect(api.state.reviews.get(BRIEF_ID)).toEqual([]);
});
