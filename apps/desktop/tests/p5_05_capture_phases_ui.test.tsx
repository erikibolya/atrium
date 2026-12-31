import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { CaptureModule } from "../src/modules/capture";
import { apiError, createFakeApi, createFakeProvider, createFakeStorage, makeRuntime } from "./p5_05_fakes";

const labels = [
  { locale: "en", stop: "Stop recording", cancel: "Cancel recording", stopping: "Stopping recording…",
    cancelling: "Cancelling recording…", cancelled: "Recording cancelled." },
  { locale: "cs", stop: "Zastavit nahrávání", cancel: "Zrušit nahrávání", stopping: "Zastavování nahrávání…",
    cancelling: "Rušení nahrávání…", cancelled: "Nahrávání bylo zrušeno." },
] as const;

function setup(locale: "cs" | "en") {
  const provider = createFakeProvider();
  const storage = createFakeStorage();
  const user = userEvent.setup();
  render(<CaptureModule locale={locale} provider={provider} storage={storage}
    runtime={makeRuntime()} api={createFakeApi()} autoFlush={false} />);
  const start = async () => {
    await user.click(await screen.findByRole("checkbox"));
    await user.click(screen.getByTestId("capture-video-start"));
    await screen.findByTestId("capture-recording-indicator");
  };
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  return { provider, storage, user, start, pending, release };
}

const button = (name: string) => screen.getByRole("button", { name });

it.each(labels)("announces cancellation only after acknowledgement and returns focus ($locale)", async text => {
  const { provider, storage, user, start, pending, release } = setup(text.locale);
  vi.spyOn(provider, "cancelVideo").mockReturnValueOnce(pending);
  await start();
  expect(button(text.stop)).toHaveFocus();
  await user.click(button(text.cancel));
  expect(screen.getByTestId("capture-recording-status")).toHaveTextContent(text.cancelling);
  expect(button(text.stop)).toBeDisabled();
  expect(button(text.cancel)).toBeDisabled();
  expect(screen.queryByText(text.cancelled)).toBeNull();
  await act(async () => release());
  expect(screen.getByText(text.cancelled).closest('[role="status"]')).toBeInTheDocument();
  expect(screen.getByRole("checkbox")).toHaveFocus();
  expect(screen.getByRole("checkbox")).not.toBeChecked();
  expect(screen.getByTestId("capture-video-start")).toBeDisabled();
  expect(storage.snapshot()).toEqual([]);
  expect(provider.calls.stopVideo).toBe(0);
  await user.keyboard(" ");
  expect(screen.queryByText(text.cancelled)).toBeNull();
  expect(screen.getByTestId("capture-video-start")).toBeEnabled();
});

it.each(labels)("announces stopping while waiting for the clip ($locale)", async text => {
  const { provider, storage, user, start, pending, release } = setup(text.locale);
  const stop = provider.stopVideo;
  vi.spyOn(provider, "stopVideo").mockImplementationOnce(async id => {
    await pending;
    return stop(id);
  });
  await start();
  await user.click(button(text.stop));
  expect(screen.getByTestId("capture-recording-status")).toHaveTextContent(text.stopping);
  expect(button(text.stop)).toBeDisabled();
  expect(button(text.cancel)).toBeDisabled();
  expect(screen.queryByTestId("capture-editor")).toBeNull();
  await act(async () => release());
  await screen.findByTestId("capture-editor");
  expect(screen.queryByText(text.cancelled)).toBeNull();
  expect(provider.calls.stopVideo).toBe(1);
  expect(storage.snapshot()).toEqual([]);
});

it("restores keyboard control after an unconfirmed cancel without claiming success", async () => {
  const { provider, start, user } = setup("en");
  vi.spyOn(provider, "cancelVideo").mockRejectedValueOnce(apiError(0, "capture_timeout"));
  await start();
  await user.click(button("Cancel recording"));
  expect(await screen.findByTestId("capture-video-error")).toHaveTextContent(/could not confirm/i);
  expect(screen.queryByText("Recording cancelled.")).toBeNull();
  expect(button("Stop recording")).toHaveFocus();
  expect(button("Cancel recording")).toBeEnabled();
  await user.keyboard("{Tab}{Enter}");
  expect(await screen.findByText("Recording cancelled.")).toBeVisible();
});

it("does not repeat a past cancellation or move focus to consent when returning from the editor", async () => {
  const { start, user } = setup("en");
  await start();
  await user.click(button("Cancel recording"));
  await screen.findByText("Recording cancelled.");
  await user.click(button("Capture screen"));
  await screen.findByTestId("capture-editor");
  await user.click(button("New capture"));
  await user.click(await screen.findByRole("button", { name: "Discard changes" }));
  expect(await screen.findByRole("checkbox")).not.toHaveFocus();
  expect(screen.queryByText("Recording cancelled.")).toBeNull();
});
