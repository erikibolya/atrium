import * as React from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { CaptureDiscussion } from "../src/modules/capture/CaptureDiscussion";
import { CaptureI18nProvider } from "../src/modules/capture/i18n";
import type { CaptureApi, Conversation } from "../src/modules/capture/types";

const view = (project_id = "p", capture_id = "c"): Conversation => ({ project_id, capture_id, turns: [] });
const question = () => screen.getByRole("textbox") as HTMLTextAreaElement;
const type = (value: string) => fireEvent.change(question(), { target: { value } });
const send = () => screen.getByText("Send question").closest("button")!;
const retry = () => fireEvent.click(screen.getByText("Retry discussion"));

async function setup(history = view()) {
  const conversation = vi.fn<NonNullable<CaptureApi["conversation"]>>().mockResolvedValueOnce(history)
    .mockImplementation(async (p, c) => view(p, c));
  const api = { conversation } as unknown as CaptureApi;
  const noop = () => {};
  const panel = (project = "p", capture = "c") => <CaptureI18nProvider locale="en">
    <CaptureDiscussion {...{ project, capture, api }} projectName={project} image="thumb" onApprove={noop} onClose={noop} />
  </CaptureI18nProvider>;
  const { rerender } = render(panel());
  type(" A ");
  await waitFor(() => expect(send().disabled).toBe(false));
  return { conversation, switchTo: (p: string, c: string) => rerender(panel(p, c)) };
}

for (const mode of ["send", "network retry", "history retry", "edit back", "switch"]) {
  it(`protects the current question during ${mode}`, async () => {
    const history = view();
    if (mode === "history retry") history.turns.push({ turn_id: "1", status: "budget", question: "A", draft: true });
    const { conversation, switchTo } = await setup(history);
    if (mode === "network retry") {
      conversation.mockRejectedValueOnce(Error());
      fireEvent.click(send());
      await screen.findByText("Retry discussion");
      type(" B ");
    }
    let finish!: (result: Conversation) => void;
    conversation.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
    if (mode === "history retry") type(" B ");
    if (mode.includes("retry")) retry();
    else fireEvent.click(send());
    const request = conversation.mock.calls.at(-1)![2];
    expect(request).toEqual({ question: "A", draft: mode === "history retry", request_id: expect.any(String) });
    if (mode === "network retry") expect(request).toEqual(conversation.mock.calls[1]![2]);
    if (mode === "switch") {
      switchTo("other", "c");
      expect(question().value).toBe("");
    }
    type(" B ");
    if (mode === "edit back") type(" A ");
    await act(async () => finish({ ...view(), turns: [{ ...request!, turn_id: "2", status: "completed", answer: "Answer A" }] }));
    expect(screen.getByRole("log").textContent).toBe(mode === "switch" ? "" : "AAnswer A");
    const next = mode === "edit back" ? " A " : " B ";
    expect(question().value).toBe(next);
    await act(async () => { fireEvent.click(send()); });
    expect(conversation).toHaveBeenLastCalledWith(mode === "switch" ? "other" : "p", "c",
      { question: next.trim(), draft: false, request_id: expect.any(String) });
    expect(conversation.mock.calls.at(-1)![2]!.request_id).not.toBe(request!.request_id);
    expect(question().value).toBe("");
  });
}
