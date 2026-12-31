import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StrictMode } from "react";
import { expect, it, vi } from "vitest";
import { deferredView } from "../src/app/runtime/deferred-view";
import { I18nProvider } from "../src/lib/i18n";

it("retries a failed import in Czech without disclosing the error or retaining old props", async () => {
  const Editor = ({ project }: { project: string }) => <h2>{project}</h2>;
  const load = vi.fn<() => Promise<typeof Editor>>()
    .mockRejectedValueOnce(new Error("private-path"))
    .mockResolvedValue(Editor);
  const View = deferredView(load);
  const view = (project: string) => (
    <StrictMode><I18nProvider locale="cs"><View project={project} /></I18nProvider></StrictMode>
  );
  const { rerender } = render(view("Former project"));
  expect(screen.getByRole("status")).toHaveTextContent("Načítám Atrium");
  expect(await screen.findByRole("alert")).toHaveTextContent("nepodařilo načíst");
  expect(document.body).not.toHaveTextContent("private-path");
  rerender(view("Current project"));
  await userEvent.click(screen.getByRole("button", { name: "Načíst modul znovu" }));
  expect(await screen.findByRole("heading")).toHaveTextContent("Current project");
  expect(load).toHaveBeenCalledTimes(2);
});

it("shares an in-flight import and never mounts a superseded project", async () => {
  const rendered: string[] = [];
  function Editor({ project }: { project: string }) {
    rendered.push(project);
    return <h2>{project}</h2>;
  }
  let release!: (editor: typeof Editor) => void;
  const load = vi.fn(() => new Promise<typeof Editor>(resolve => { release = resolve; }));
  const View = deferredView(load);
  const view = (project: string) => (
    <I18nProvider locale="en"><View key={project} project={project} /></I18nProvider>
  );
  const { rerender } = render(view("Former project"));
  rerender(view("Current project"));
  await act(async () => release(Editor));
  expect(screen.getByRole("heading")).toHaveTextContent("Current project");
  expect(rendered).not.toContain("Former project");
  rerender(view("Next project"));
  expect(screen.getByRole("heading")).toHaveTextContent("Next project");
  expect(load).toHaveBeenCalledOnce();
});
