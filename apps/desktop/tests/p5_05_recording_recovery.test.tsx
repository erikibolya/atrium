import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useCaptureRecording } from "../src/modules/capture/useCaptureRecording";
import { createFakeProvider, FIXED_NOW } from "./p5_05_fakes";

afterEach(() => {
  vi.useRealTimers();
});

async function recordingSession() {
  vi.useFakeTimers();
  const provider = createFakeProvider();
  const poll = vi.fn(async (_id: string) => false);
  provider.videoFinished = poll;
  const collect = vi.fn();
  const { result } = renderHook(() => useCaptureRecording(() => FIXED_NOW, collect));
  const source = { kind: "screen" as const, id: "screen:1", title: "Display 1" };
  const start = () => act(async () => {
    await result.current.start(provider, source, null, 10_000);
  });
  await start();
  return { provider, poll, collect, result, start };
}

const lost = { code: "video_not_recording", message: "This recording is no longer active." };
const advance = (ms: number) => act(async () => {
  await vi.advanceTimersByTimeAsync(ms);
});

it("unlocks and reports explicit loss of recording ownership without collecting media", async () => {
  const { provider, poll, collect, result } = await recordingSession();
  poll.mockRejectedValueOnce(lost);
  await advance(750);
  expect(result.current.locked).toBe(false);
  expect(result.current.recording).toBeNull();
  expect(result.current.error).toMatchObject({ code: lost.code });
  await advance(1500);
  expect(poll).toHaveBeenCalledTimes(1);
  expect(collect).not.toHaveBeenCalled();
  expect(provider.calls.stopVideo).toBe(0);
  expect(provider.calls.cancelVideo).toBe(0);
});

it("retries transient poll failures and collects a later native stop", async () => {
  const { poll, collect, result } = await recordingSession();
  poll.mockRejectedValueOnce(new Error("IPC unavailable")).mockResolvedValueOnce(true);
  await advance(750);
  expect(result.current).toMatchObject({ phase: "recording", locked: true, error: null });
  await advance(750);
  expect(collect).toHaveBeenCalledTimes(1);
});

it("ignores a late loss response for a cancelled session after a new start", async () => {
  const { poll, collect, result, start } = await recordingSession();
  let reject!: (reason: unknown) => void;
  poll.mockImplementationOnce(() => new Promise<boolean>((_, fail) => { reject = fail; }));
  await advance(750);
  await act(async () => { await result.current.finish(false); });
  expect(result.current).toMatchObject({ phase: "cancelled", locked: false, error: null, recording: null });
  await start();
  await act(async () => { reject(lost); });
  await advance(750);
  expect(poll).toHaveBeenCalledTimes(2);
  expect(poll.mock.calls[0]?.[0]).not.toBe(poll.mock.calls[1]?.[0]);
  expect(result.current).toMatchObject({ phase: "recording", locked: true, error: null });
  expect(collect).not.toHaveBeenCalled();
});

it.each([true, false])("freezes the clock while closing (keep=%s) and resumes against the original start", async keep => {
  const { provider, result } = await recordingSession();
  let reject!: (reason: unknown) => void;
  const pending = new Promise<never>((_, fail) => { reject = fail; });
  if (keep) vi.spyOn(provider, "stopVideo").mockReturnValueOnce(pending);
  else vi.spyOn(provider, "cancelVideo").mockReturnValueOnce(pending);
  await advance(500);
  let finish!: ReturnType<typeof result.current.finish>;
  act(() => { finish = result.current.finish(keep); });
  await advance(2000);
  expect(result.current).toMatchObject({
    phase: keep ? "stopping" : "cancelling", busy: true, locked: true, recording: { elapsedMs: 500 },
  });
  await act(async () => {
    reject(new Error("reply lost"));
    expect(await finish).toBeNull();
  });
  await advance(250);
  expect(result.current).toMatchObject({
    phase: "recording", busy: false, locked: true, recording: { elapsedMs: 2750 },
  });
  expect(result.current.error).toBeTruthy();
});

it("monitors ownership after an unconfirmed cancel without collecting a finished clip", async () => {
  const { provider, poll, collect, result } = await recordingSession();
  vi.spyOn(provider, "cancelVideo").mockRejectedValueOnce(new Error("reply lost"));
  poll.mockResolvedValueOnce(true).mockRejectedValueOnce(lost);
  await act(async () => { await result.current.finish(false); });
  await advance(750);
  expect(result.current.locked).toBe(true);
  await advance(750);
  expect(result.current).toMatchObject({ phase: "idle", locked: false, error: { code: lost.code } });
  expect(collect).not.toHaveBeenCalled();
  expect(provider.calls.stopVideo).toBe(0);
});
