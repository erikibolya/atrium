import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { OpsApp } from "../src/app/OpsApp";
import { opsActionRenderer } from "../src/features/actions";
import { createFakeApi, createPreferencesCache, fixtureRuns } from "./fakes";

it("invalidates retry confirmation when an overlapping page reports an active lease", async () => {
  const user = userEvent.setup();
  const first = fixtureRuns();
  const id = first.items[1]!.run_id;
  const next = fixtureRuns();
  next.items = [{ ...next.items[0]!, run_id: id }];
  next.has_more = false;
  next.as_of_seq++;
  let resolve!: (page: typeof next) => void;
  const pending = new Promise<typeof next>(done => { resolve = done; });
  const retryRun = vi.fn();
  const api = createFakeApi({ getRuns: async query => query.cursor ? pending : first, retryRun });
  render(<OpsApp api={api} preferencesCache={createPreferencesCache()} initialView="queue"
    renderAction={opsActionRenderer} />);
  const inspect = { name: `Inspect run: ${id}` };
  await user.click(await screen.findByRole("button", inspect));
  await user.click(screen.getByRole("button", { name: "Load older runs" }));
  await user.click(screen.getByRole("button", { name: "Retry run" }));
  expect(await screen.findByTestId("reasoned-action-dialog")).toBeInTheDocument();
  await act(async () => resolve(next));
  expect(screen.queryByTestId("reasoned-action-dialog")).toBeNull();
  expect(screen.getAllByRole("button", inspect)).toHaveLength(1);
  expect(screen.getByTestId("run-detail")).toHaveTextContent("verify");
  expect(screen.getByRole("button", { name: "Recover run" })).toBeDisabled();
  expect(retryRun).not.toHaveBeenCalled();
});

it("keeps the active lease lock when an older page repeats the run as failed", async () => {
  const user = userEvent.setup();
  const first = fixtureRuns();
  const id = first.items[0]!.run_id;
  const older = fixtureRuns();
  older.as_of_seq--;
  older.items = [{ ...older.items[1]!, run_id: id }];
  older.has_more = false;
  const api = createFakeApi({ getRuns: async query => query.cursor ? older : first });
  render(<OpsApp api={api} preferencesCache={createPreferencesCache()} initialView="queue"
    renderAction={opsActionRenderer} />);
  const inspect = { name: `Inspect run: ${id}` };
  await user.click(await screen.findByRole("button", inspect));
  await user.click(screen.getByRole("button", { name: "Load older runs" }));
  await screen.findByText("End of results");
  expect(screen.getAllByRole("button", inspect)).toHaveLength(1);
  expect(screen.getByRole("button", { name: "Recover run" })).toBeDisabled();
  expect(screen.queryByRole("button", { name: "Retry run" })).toBeNull();
});
