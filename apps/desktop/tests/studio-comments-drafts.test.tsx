import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { StudioModule } from "../src/modules/studio";
import type { DesignCommentView } from "../src/modules/studio/types";
import {
  createFakeStudioApi, makeComment, makeRound, makeStudy,
  STUDIO_PROJECT_ID as project, STUDIO_STUDY_ID as study,
  STUDIO_ROUND1_ID as first, STUDIO_ROUND2_ID as second,
  STUDIO_VARIANT_A_ID as a, STUDIO_VARIANT_B_ID as b,
} from "./p6_04_fakes";

const input = () => screen.getByRole("textbox", { name: "Write a plain-text comment…" });
const write = (value: string) => fireEvent.change(input(), { target: { value } });
const send = () => fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true });
const select = (id: string) => fireEvent.click(document.querySelector(`[data-variant-id="${id}"]`)!);

async function setup() {
  const user = userEvent.setup();
  const api = createFakeStudioApi({
    rounds: [makeRound(), makeRound({ id: second, round_number: 2 })],
  });
  const post = vi.spyOn(api, "createComment");
  const runtime = { session: api.state.session, projects: api.state.projects };
  const view = (id: string) => <StudioModule api={api} initialStudyId={id} runtime={runtime} />;
  const { rerender } = render(view(study));
  async function open(id: string) {
    rerender(view(id));
    await waitFor(() => expect(document.querySelector("[data-study-id]")).toHaveAttribute("data-study-id", id));
    await user.click(await screen.findByRole("tab", { name: "Comments" }));
  }
  await open(study);
  return { api, post, open, runtime, user };
}

it("keeps variant drafts separate for the keyboard and button, including the saved target", async () => {
  const { api, post, user } = await setup();
  write("  for A  ");
  select(b);
  expect(input()).toHaveValue("");
  expect(screen.getByRole("button", { name: "Add comment" })).toBeDisabled();
  send();
  expect(post).not.toHaveBeenCalled();
  write("for B");
  select(a);
  expect(input()).toHaveValue("  for A  ");
  await user.click(screen.getByRole("button", { name: "Add comment" }));
  expect(post).toHaveBeenCalledWith(project, study, { body: "for A", round_id: first, variant_id: a });
  expect(api.state.comments[study]?.[0]).toMatchObject({ body: "for A", variant_id: a });
  select(b);
  expect(input()).toHaveValue("for B");
  select(a);
  expect(input()).toHaveValue("");
});

it("restores drafts across rounds and inspector tabs, omitting a missing variant", async () => {
  const { post, user } = await setup();
  const round = screen.getByRole("option", { name: /Round 2/ }).closest("select")!;
  write("first round");
  fireEvent.change(round, { target: { value: second } });
  expect(input()).toHaveValue("");
  write("second round");
  await user.click(screen.getByRole("tab", { name: "Brief" }));
  await user.click(screen.getByRole("tab", { name: "Comments" }));
  expect(input()).toHaveValue("second round");
  await user.click(screen.getByRole("button", { name: "Add comment" }));
  expect(post).toHaveBeenCalledWith(project, study, { body: "second round", round_id: second });
  fireEvent.change(round, { target: { value: first } });
  expect(input()).toHaveValue("first round");
});

it("restores the original study in one shell and drops drafts on account change", async () => {
  const { open, api, runtime } = await setup();
  api.state.studies.other = makeStudy({ id: "other", title: "Other study" });
  write("private");
  await open("other");
  expect(input()).toHaveValue("");
  write("other study");
  await open(study);
  expect(input()).toHaveValue("private");
  runtime.session = { ...runtime.session, account: { ...runtime.session.account, id: "another" } };
  await open(study);
  expect(input()).toHaveValue("");
});

it("rolls a late failure back only on its original target, preserving whitespace", async () => {
  const { post } = await setup();
  let reject!: (error: Error) => void;
  post.mockReturnValueOnce(new Promise<never>((_, fail) => { reject = fail; }));
  write(" A failed ");
  send();
  select(b);
  write("keep B");
  await act(async () => reject(new Error("offline")));
  expect(input()).toHaveValue("keep B");
  expect(screen.queryByRole("alert")).toBeNull();
  select(a);
  expect(input()).toHaveValue(" A failed ");
  expect(screen.getByRole("alert")).toHaveTextContent("Could not add the comment");
  expect(post).toHaveBeenCalledWith(project, study, { body: "A failed", round_id: first, variant_id: a });
});

it.each(["success", "failure"])("keeps newer text during a late %s on the same variant", async result => {
  const { post, user, api } = await setup();
  let resolve!: (value: DesignCommentView) => void;
  let reject!: (error: Error) => void;
  post.mockReturnValueOnce(new Promise<DesignCommentView>((ok, fail) => { resolve = ok; reject = fail; }));
  write("sent");
  send();
  expect(input()).toBeEnabled();
  write("next");
  send();
  expect(post).toHaveBeenCalledTimes(1);
  await act(async () => {
    if (result === "failure") reject(new Error("offline"));
    else resolve(makeComment({ body: "sent", variant_id: a, round_id: first }));
  });
  expect(input()).toHaveValue("next");
  expect(screen.getByText("sent", { selector: "p" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Add comment" })).toBeEnabled();
  if (result === "failure") {
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(post).toHaveBeenNthCalledWith(2, project, study, { body: "sent", variant_id: a, round_id: first });
    expect(api.state.comments[study]?.[0]).toMatchObject({ body: "sent", variant_id: a });
    expect(input()).toHaveValue("next");
    expect(screen.queryByRole("alert")).toBeNull();
  }
});
