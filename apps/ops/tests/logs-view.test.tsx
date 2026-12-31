import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { OpsApp } from "../src/app/OpsApp";
import { createFakeApi, createPreferencesCache, fixtureLogs } from "./fakes";

it("windows overlapping pages, navigates the full result and exports unique sanitized entries", async () => {
  const user = userEvent.setup();
  const fixture = fixtureLogs();
  const firstSequence = 500;
  const api = createFakeApi({
    getLogs: async ({ cursor }) => {
      const page = Number(cursor ?? 0);
      return {
        ...fixture, has_more: page < 9, next_cursor: String(page + 1),
        items: Array.from({ length: 50 }, (_, index) => ({
          ...fixture.items[0]!, seq: firstSequence - page * 49 - index,
          unexpected: "private-value",
          fields: { nested: [{ authorization: "private-value", count: 42 }] },
        })),
      };
    },
  });
  render(<OpsApp api={api} initialView="logs" preferencesCache={createPreferencesCache()} />);
  const list = within(await screen.findByTestId("logs-list"));
  for (let page = 1; page <= 9; page++) {
    await user.click(await list.findByRole("button", { name: "Load older entries" }));
  }
  expect(list.getAllByRole("row").length).toBeLessThan(60);
  expect(list.getByRole("table")).toHaveAttribute("aria-rowcount", "492");
  expect(list.getByText("491 matching entries loaded")).toBeVisible();
  const region = list.getByRole("region");
  region.focus();
  await user.keyboard("{End}");
  const last = list.getByRole("button", { name: "Open log detail: #10" });
  expect(last).toHaveFocus();
  await user.keyboard("{Enter}");
  const dialog = within(await screen.findByRole("dialog"));
  await user.click(dialog.getByRole("button", { name: "Copy JSON" }));
  const copied = await navigator.clipboard.readText();
  expect(copied).not.toContain("private-value");
  expect(JSON.parse(copied).fields.nested[0]).toEqual({ authorization: "[REDACTED]", count: 42 });
  await user.keyboard("{Escape}");
  expect(last).toHaveFocus();
  await user.keyboard("{Home}");
  expect(list.getByRole("button", { name: `Open log detail: #${firstSequence}` })).toHaveFocus();

  const create = vi.fn((_blob: Blob | MediaSource) => "blob:logs");
  const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
  vi.stubGlobal("URL", class extends URL {
    static override createObjectURL = create;
    static override revokeObjectURL = vi.fn();
  });
  try {
    await user.click(screen.getByRole("button", { name: "Download current view" }));
    expect(click).toHaveBeenCalledOnce();
    const reader = new FileReader();
    const json = await new Promise<string>((resolve, reject) => {
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject;
      reader.readAsText(create.mock.calls[0]![0] as Blob);
    });
    expect(json).not.toContain("private-value");
    expect(JSON.parse(json).items.map(({ seq }: { seq: number }) => seq))
      .toEqual(Array.from({ length: 491 }, (_, index) => firstSequence - index));
  } finally {
    click.mockRestore();
    vi.unstubAllGlobals();
  }
});

it("closes stale details on refresh and ignores a late page from the previous result", async () => {
  const user = userEvent.setup();
  const fixture = fixtureLogs();
  let resolve!: (value: typeof fixture) => void;
  const pending = new Promise<typeof fixture>(done => { resolve = done; });
  let fresh = false;
  const api = createFakeApi({
    getLogs: async ({ cursor }) => {
      if (cursor) return pending;
      if (!fresh) return fixture;
      return { ...fixture, items: [{ ...fixture.items[0]!, message: "refreshed" }] };
    },
  });
  render(<OpsApp api={api} initialView="logs" preferencesCache={createPreferencesCache()} />);
  const refresh = await screen.findByRole("button", { name: "Refresh" });
  await user.click(await screen.findByRole("button", { name: "Load older entries" }));
  await user.click(screen.getByRole("button", { name: "Open log detail: #2" }));
  expect(screen.getByRole("dialog")).toHaveTextContent("request failed");
  fresh = true;
  fireEvent.click(refresh);
  await screen.findByText("refreshed");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await act(async () => resolve(fixture));
  expect(screen.queryByText("login succeeded")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Open log detail: #2" }));
  expect(screen.getByRole("dialog")).toHaveTextContent("refreshed");
});
