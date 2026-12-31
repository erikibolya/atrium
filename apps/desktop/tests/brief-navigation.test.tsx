import { act, render, screen, waitFor, within } from "@testing-library/react";
import { flushSync } from "react-dom";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { App } from "../src/app/App";
import { settleWorkspaceImports } from "./helpers/workspace";
import * as brief from "../src/modules/brief";
import { createRuntimeForTest, RUNTIME_PROJECT_ID } from "./p6_05_runtime_fakes";
import { BRIEF_ID, CAPTURE_ID, createFakeBriefApi } from "./p8_01_brief_fakes";

afterEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});

async function openBrief(seed: Partial<brief.BriefDocumentView> = {}) {
  const user = userEvent.setup();
  const api = createFakeBriefApi({ project_id: RUNTIME_PROJECT_ID, ...seed });
  vi.spyOn(brief, "createBriefApi").mockReturnValue(api);
  const { fake, runtime } = createRuntimeForTest();
  const ready = vi.spyOn(fake.bridge, "updaterReady");
  const { unmount } = render(<App runtime={runtime} initialSettings={fake.state.settings} initialLabel="brief" />);
  await settleWorkspaceImports();
  await screen.findByText("Live updates");
  const click = (name: string) => user.click(screen.getByRole("button", { name }));
  const review = async (name: string) => {
    await click(name);
    const dialog = within(screen.getByRole("dialog"));
    expect(api.state.reviews.get(BRIEF_ID)).toHaveLength(0);
    await user.click(dialog.getByRole("button", { name }));
  };
  await user.click(await screen.findByRole("button", { name: "Open brief: Checkout brief" }));

  const checkHidden = async (id: string, allowed: boolean, deepLink = false) => {
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    // Hub downloads in another window. Brief can still receive a link before native preparation.
    if (deepLink) {
      await act(async () => flushSync(() => fake.emit("atrium://deep-link", { window: "brief" })));
    }
    await act(async () => flushSync(() => fake.emit("atrium://prepare-update", id)));
    expect(ready).toHaveBeenCalledWith(id, allowed);
    expect(ready).not.toHaveBeenCalledWith(id, !allowed);
    await act(async () => flushSync(() => fake.emit("atrium://finish-update", id)));
    hidden.mockRestore();
    visibility.mockRestore();
    expect(document.querySelector('[data-brief-module] [data-update-pending="true"]') !== null).toBe(!allowed);
  };
  return { api, user, click, review, checkHidden, unmount };
}

it("keeps hidden feedback when a Brief deep link arrives before restart preparation", async () => {
  const { api, user, click, review, checkHidden } = await openBrief({ status: "in_review" });
  const feedback = "Recheck the invoice";
  await user.type(await screen.findByLabelText(/Feedback \(required/), feedback);
  await user.tab();
  await checkHidden("during-download", false, true);
  await click("Keep editing");
  expect(screen.getByDisplayValue(feedback)).toBeVisible();
  expect(JSON.stringify(localStorage)).not.toContain(feedback);
  await click("Project contents");
  await click("Keep editing");
  expect(screen.getByDisplayValue(feedback)).toBeVisible();
  expect(api.state.reviews.get(BRIEF_ID)).toHaveLength(0);
  await review("Request changes");
  await waitFor(() => expect(document.querySelector("[data-review-action]")).toHaveTextContent(feedback));
  expect(api.state.reviews.get(BRIEF_ID)).toEqual([expect.objectContaining({ feedback })]);
  await checkHidden("sent", true);
  await click("Project contents");
  expect(screen.getByRole("heading", { name: "Project contents" })).toBeVisible();
});

it("guards a new Brief title across project navigation, failed creation and retry", async () => {
  const { api, user, click, checkHidden } = await openBrief();
  await click("Project contents");
  await user.click(screen.getByText("Create or import a document"));
  const title = screen.getByLabelText("Brief title");
  await user.type(title, "Returns");
  await checkHidden("uncreated", false);
  await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
  await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
  await click("Keep editing");
  expect(title).toHaveValue("Returns");
  await user.clear(title);
  await checkHidden("cleared", true);
  await user.type(title, "Returns");
  vi.spyOn(api, "createBrief").mockRejectedValueOnce(new Error("Creation failed"));
  await click("Create brief");
  expect(await screen.findByText("Creation failed")).toBeVisible();
  await checkHidden("retry", false);
  await click("Create brief");
  expect(await screen.findByLabelText("Title")).toHaveValue("Returns");
  expect(api.state.createInputs).toEqual([expect.objectContaining({ title: "Returns" })]);
  await checkHidden("created", true);
});

function journeyFile() {
  return new File([JSON.stringify({ title: "Journey", workspace: {
    schema_version: 2, mode: "existing_project", overview: { apps: [] },
    spec_nodes: [{ id: "step", title: "Start", kind: "state" }], spec_edges: [],
    journey_images: [], journey_previews: [],
  } })], "journey.atrium.json", { type: "application/json" });
}

it("prevents a delayed creation from replacing review feedback while opening a document", async () => {
  const { api, user, click, review } = await openBrief({ status: "in_review" });
  api.listBriefIndex = async () => ({ items: [{ ...api.state.briefs.get(BRIEF_ID)!,
    is_primary: false, is_reference: false, has_journeys: false }], has_more: false });
  await click("Project contents");
  await click("Refresh");
  await user.click(screen.getByText("Create or import a document"));
  await user.upload(screen.getByLabelText(/Import a journey/), journeyFile());
  const draft = await screen.findByRole("button", { name: "Create separate draft" });
  const title = screen.getByLabelText("Brief title");
  await user.type(title, "Returns");
  const create = screen.getByRole("button", { name: "Create brief" });
  let openNow!: () => void;
  let createNow!: () => void;
  const opening = new Promise<void>(resolve => { openNow = resolve; });
  const creating = new Promise<void>(resolve => { createNow = resolve; });
  const getBrief = api.getBrief;
  const createBrief = api.createBrief;
  const open = vi.spyOn(api, "getBrief").mockImplementationOnce(async (...args) => {
    await opening;
    return getBrief(...args);
  });
  vi.spyOn(api, "createBrief").mockImplementation(async (...args) => {
    await creating;
    return createBrief(...args);
  });
  await click("Open brief: Checkout brief");
  expect(open).toHaveBeenCalledWith(RUNTIME_PROJECT_ID, BRIEF_ID);
  await user.click(title);
  await user.keyboard("{Enter}");
  await user.click(create);
  await user.click(draft);
  const blocked = create.hasAttribute("disabled") && draft.hasAttribute("disabled");
  await act(async () => openNow());
  await user.type(await screen.findByLabelText(/Feedback \(required/), "Check the refund");
  await act(async () => createNow());
  expect(screen.getByDisplayValue("Check the refund")).toBeVisible();
  expect(blocked).toBe(true);
  expect(api.state.createInputs).toHaveLength(0);
  await review("Request changes");
  await waitFor(() => expect(api.state.reviews.get(BRIEF_ID)?.[0]?.feedback).toBe("Check the refund"));
  await click("Project contents");
  await user.click(screen.getByText("Create or import a document"));
  expect(screen.getByDisplayValue("Returns")).toBeVisible();
  expect(screen.getByRole("button", { name: "Create separate draft" })).toBeEnabled();
  await click("Create brief");
  expect(await screen.findByLabelText("Title")).toHaveValue("Returns");
  expect(api.state.createInputs).toEqual([expect.objectContaining({ title: "Returns" })]);
});

it("preserves staged input while browsing other documents and clears only the submitted form", async () => {
  const { api, user, click, checkHidden } = await openBrief();
  await click("Project contents");
  await user.click(screen.getByText("Create or import a document"));
  const file = journeyFile();
  await user.upload(screen.getByLabelText(/Import a journey/), file);
  await screen.findByRole("button", { name: "Create separate draft" });
  await checkHidden("import", false);
  await click("Clear import");
  expect(screen.queryByRole("button", { name: "Create separate draft" })).toBeNull();
  await checkHidden("cancel-import", true);
  await user.upload(screen.getByLabelText(/Import a journey/), file);
  await screen.findByRole("button", { name: "Create separate draft" });
  await user.type(screen.getByLabelText("Brief title"), "Returns");
  await click("Open brief: Checkout brief");
  await checkHidden("browsing", false);
  await click("Project contents");
  await user.click(screen.getByText("Create or import a document"));
  await click("Create separate draft");
  expect(api.state.createInputs[0]?.title).toBe("Journey");
  await checkHidden("title", false);
  await click("Project contents");
  await user.click(screen.getByText("Create or import a document"));
  await user.clear(screen.getByDisplayValue("Returns"));
  await checkHidden("cleared", true);
});

it("clears the navigation guard after a confirmed discard and starts the next project clean", async () => {
  const { api, user, click, checkHidden } = await openBrief();
  await user.type(screen.getByLabelText("Submission note (optional)"), "Private draft");
  await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
  await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
  await click("Discard changes");
  expect(await screen.findByRole("button", { name: /Switch project .*Billing Portal/ })).toBeVisible();
  expect(screen.queryByDisplayValue("Private draft")).toBeNull();
  expect(api.state.reviews.get(BRIEF_ID)).toHaveLength(0);
  expect(JSON.stringify(localStorage)).not.toContain("Private draft");
  await checkHidden("other-project", true);
});

it("discards a new title without deleting another document's unopened recovery copy", async () => {
  const first = await openBrief();
  await first.user.type(screen.getByLabelText("Title"), " v2");
  first.unmount();
  const recovery = () => Object.entries(localStorage).find(([key]) => key.startsWith("atrium.brief.draft.v1:"));
  const original = recovery();
  expect(original?.[1]).toContain("Checkout brief v2");
  const { user, click, checkHidden } = await openBrief();
  await click("Project contents");
  await user.click(screen.getByText("Create or import a document"));
  await user.type(screen.getByLabelText("Brief title"), "Returns");
  await click("Open brief: Checkout brief");
  expect(screen.getByRole("button", { name: "Recover edits" })).toBeVisible();
  await checkHidden("recovery", false, true);
  await click("Discard changes");
  expect(await screen.findByRole("heading", { name: "Project contents" })).toBeVisible();
  expect(recovery()).toEqual(original);
});

it("stays on Project contents when a review finishes after confirmed Back", async () => {
  const { api, user, click, review, checkHidden } = await openBrief();
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  const submit = api.submitReview;
  vi.spyOn(api, "submitReview").mockImplementationOnce(async (...args) => {
    await pending;
    return submit(...args);
  });
  await user.type(screen.getByLabelText("Submission note (optional)"), "Check totals");
  await review("Submit for review");
  await waitFor(() => expect(api.submitReview).toHaveBeenCalledOnce());
  await click("Project contents");
  await click("Discard changes");
  await act(async () => release());
  expect(api.state.reviews.get(BRIEF_ID)?.[0]?.feedback).toBe("Check totals");
  expect(screen.getByRole("heading", { name: "Project contents" })).toBeVisible();
  expect(screen.getByText("In review")).toBeVisible();
  await checkHidden("left", true);
});

it("preserves edited conversion inputs when a deep link targets the same Brief window", async () => {
  const { api, user, click, checkHidden } = await openBrief();
  await user.click(screen.getByLabelText("Brief graph canvas").querySelector('[data-node-id="task"]')!);
  await click("Convert selected");
  const title = await screen.findByLabelText("Task title task");
  await user.clear(title);
  await user.type(title, "Review invoice");
  await checkHidden("conversion", false, true);
  await click("Keep editing");
  expect(screen.getByLabelText("Task title task")).toHaveValue("Review invoice");
  await click("Create Backlog tasks");
  expect(await screen.findByText("Linked tasks")).toBeVisible();
  expect(api.state.committed?.tasks[0]?.title).toBe("Review invoice");
  await user.keyboard("{Escape}");
  await checkHidden("converted", true);
});

it("keeps link and review drafts separate from document saves and from each other", async () => {
  const { api, user, click, review, checkHidden } = await openBrief({ workspace: { overview: { summary: "Order" } } });
  await click("Classic graph editor");
  await user.selectOptions(screen.getByLabelText("Link target kind"), "capture");
  await user.type(screen.getByLabelText("Target id"), CAPTURE_ID);
  await click("Brief workspace");
  await checkHidden("link", false);
  await click("Project contents");
  await click("Keep editing");
  await click("Classic graph editor");
  expect(screen.getByLabelText("Target id")).toHaveValue(CAPTURE_ID);
  expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  await user.type(screen.getByLabelText("Submission note (optional)"), "Check totals");
  await user.type(screen.getByLabelText("Title"), " v2");
  await click("Save");
  expect(await screen.findByText("Saved")).toBeVisible();
  expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Checkout brief v2");
  expect(JSON.stringify(api.state.updateInputs)).not.toContain("Check totals");
  await click("Add link");
  expect(await screen.findByText("Checkout capture")).toBeVisible();
  expect(api.state.links.get(BRIEF_ID)?.at(-1)?.target_id).toBe(CAPTURE_ID);
  expect(screen.getByLabelText("Target id")).toHaveValue("");
  await checkHidden("note", false);
  await click("Project contents");
  await click("Keep editing");
  await review("Submit for review");
  expect(await screen.findByLabelText(/Feedback \(required/)).toBeVisible();
  expect(api.state.reviews.get(BRIEF_ID)?.[0]?.feedback).toBe("Check totals");
  await checkHidden("submitted", true);
});

it("retains a pending edge on its own diagram until added, then protects the document until saved", async () => {
  const { api, user, click, checkHidden } = await openBrief({ workspace: {
    diagrams: [
      { id: "flow", title: "Flow", nodes: [{ id: "a", title: "A" }, { id: "b", title: "B" }] },
      { id: "other", title: "Other" },
    ],
  } });
  const diagrams = () => user.click(screen.getByRole("tab", { name: "Flows & algorithms" }));
  await diagrams();
  await user.type(screen.getByLabelText("Edge label"), "Retry");
  await checkHidden("edge", false);
  expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  await user.selectOptions(screen.getByLabelText("Diagram"), "other");
  expect(screen.getByLabelText("Edge label")).toHaveValue("");
  await click("Classic graph editor");
  await click("Project contents");
  await click("Keep editing");
  await click("Brief workspace");
  await diagrams();
  expect(screen.getByLabelText("Edge label")).toHaveValue("Retry");
  await click("Add edge");
  expect(screen.getByLabelText("Edge label")).toHaveValue("");
  expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
  await click("Save");
  expect(await screen.findByText("Saved")).toBeVisible();
  expect(api.state.briefs.get(BRIEF_ID)?.workspace?.diagrams?.[0]?.edges).toEqual([
    expect.objectContaining({ from: "a", to: "b", label: "Retry" }),
  ]);
  await checkHidden("saved", true);
});

it("guards dismissed wizard inputs across tabs and clears the guard when both are empty", async () => {
  const { user, click, checkHidden } = await openBrief({ workspace: { overview: { summary: "Order" } } });
  await click("New project");
  await user.type(screen.getByLabelText("Project prompt"), "Plan refunds");
  await click("Close");
  await click("Adopt existing project");
  await user.type(screen.getByLabelText("Repository URL"), "https://example.test/repo");
  await click("Close");
  await checkHidden("wizard", false);
  await user.click(screen.getByRole("tab", { name: "Logical steps" }));
  await user.click(screen.getByRole("tab", { name: "Overview" }));
  await click("New project");
  await user.clear(screen.getByDisplayValue("Plan refunds"));
  await click("Close");
  await checkHidden("repository", false);
  await click("Adopt existing project");
  await user.clear(screen.getByDisplayValue("https://example.test/repo"));
  await click("Close");
  await checkHidden("empty", true);
});
