import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ThemeProvider } from "@atrium/ui";
import { BriefModule } from "../src/modules/brief";
import { BRIEF_ID, PROJECT_ID, createFakeBriefApi } from "./p8_01_brief_fakes";

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

async function open(api = createFakeBriefApi(), accountId = "alice", projectId = PROJECT_ID) {
  const view = render(
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule accountId={accountId} api={api} authStatus="authenticated" connection="online"
        project={{ id: projectId, name: "Checkout" }} />
    </ThemeProvider>,
  );
  fireEvent.click(await screen.findByRole("button", { name: /Open brief: / }));
  return view;
}

function edit() {
  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Local work" } });
  fireEvent.click(screen.getByRole("button", { name: "Add node" }));
}

it("recovers a review note when unchanged journey nodes exceed local draft capacity", async () => {
  const api = createFakeBriefApi({workspace:{spec_nodes:[
    {id:"root",kind:"portfolio",title:"Portfolio"},
    {id:"app",kind:"app",parent_id:"root",title:"Public"},
    {id:"apply",kind:"journey",title:"Apply",parent_id:"app",main:["start"]},
    {id:"start",kind:"state",title:"Start",parent_id:"apply"},
    {id:"other",kind:"state",title:"Other",parent_id:"apply",detail:"x".repeat(2_100_000)},
  ]}});
  const mount = () => render(<ThemeProvider defaultTheme="atrium-dark">
    <BriefModule accountId="alice" api={api} authStatus="authenticated" connection="online"
      project={{id:PROJECT_ID,name:"Demo"}} />
  </ThemeProvider>);
  const note = async () => {
    fireEvent.click(await screen.findByRole("button",{name:/Public/}));
    fireEvent.click(screen.getByRole("button",{name:"Apply"}));
    fireEvent.click(screen.getByRole("button",{name:"Review"}));
    return screen.getByLabelText(/Review note/);
  };
  const view = mount();
  fireEvent.change(await note(),{target:{value:"Please verify"}});
  view.unmount();
  expect(JSON.stringify(localStorage)).toContain("Please verify");
  expect(JSON.stringify(localStorage).length).toBeLessThan(4000);
  mount();
  fireEvent.click(await screen.findByRole("button",{name:"Recover edits"}));
  expect(await note()).toHaveValue("Please verify");
});

it("flushes pending edits on logout and offers recovery only after signing back in", async () => {
  const api = createFakeBriefApi();
  const view = await open(api);
  edit();
  view.rerender(
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule api={api} authStatus="signed_out" connection="online" />
    </ThemeProvider>,
  );
  expect(screen.queryByDisplayValue("Local work")).toBeNull();
  expect(JSON.stringify(localStorage)).toContain("Local work");
  view.unmount();
  await open(api);
  fireEvent.click(screen.getByRole("button", { name: "Recover edits" }));
  expect(screen.getByLabelText("Title")).toHaveValue("Local work");
  expect(api.state.updateCalls).toBe(0);
});

it("recovers only the same account, project and document after unmount, then clears on save", async () => {
  const api = createFakeBriefApi();
  const first = await open(api);
  edit();
  first.unmount();
  for (const other of [
    () => open(api, "bob"),
    () => open(createFakeBriefApi({ project_id: "other" }), "alice", "other"),
    () => open(createFakeBriefApi({ id: "another" })),
    () => open(api, ""),
  ]) {
    const view = await other();
    expect(screen.getByLabelText("Title")).toHaveValue("Checkout brief");
    expect(screen.queryByText("Recover edits")).toBeNull();
    view.unmount();
  }
  const reopened = await open(api);
  fireEvent.click(screen.getByRole("button", { name: "Recover edits" }));
  expect(screen.getByLabelText("Title")).toHaveValue("Local work");
  expect(document.querySelectorAll("[data-node-id]")).toHaveLength(4);
  expect(document.querySelector("[data-dirty=true]")).toBeInTheDocument();
  expect(api.state.updateCalls).toBe(0);
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(api.state.briefs.get(BRIEF_ID)?.title).toBe("Local work"));
  reopened.unmount();
  await open(api);
  expect(screen.getByLabelText("Title")).toHaveValue("Local work");
  expect(screen.queryByText(/local edits/i)).toBeNull();
});

it("keeps stale edits available for copying without applying them to a newer revision", async () => {
  const view = await open();
  edit();
  fireEvent(window, new Event("pagehide"));
  expect(JSON.stringify(localStorage)).toContain("Local work");
  view.unmount();
  const api = createFakeBriefApi({ revision: 2, title: "Remote work" });
  await open(api);
  expect(screen.getByRole("alert")).toHaveTextContent(/revision 1.*revision 2/i);
  expect(screen.queryByText("Recover edits")).toBeNull();
  expect((screen.getByLabelText("Local edits") as HTMLTextAreaElement).value).toContain("Local work");
  fireEvent.click(screen.getByRole("button", { name: "Discard local edits" }));
  expect(screen.getByLabelText("Title")).toHaveValue("Remote work");
  expect(api.state.updateCalls).toBe(0);
  expect(JSON.stringify(localStorage)).not.toContain("Local work");
});

it.each(["draft", "in_review"] as const)("locks reference actions and keyboard deletion in %s", async status => {
  const api = createFakeBriefApi({ status, revision: 2 });
  api.listBriefIndex = async () => ({ items: [{ ...api.state.briefs.get(BRIEF_ID)!,
    is_reference: true, is_primary: false, has_journeys: false }], has_more: false });
  await open(api);
  expect(await screen.findByText(/reference document.*read-only/i)).toBeInTheDocument();
  expect(screen.getByLabelText("Title")).toBeDisabled();
  const node = document.querySelector('[data-node-id="goal"]')!;
  fireEvent.click(node);
  fireEvent.keyDown(node, { key: "Delete" });
  expect(node).toBeInTheDocument();
  expect(document.querySelector("[data-dirty=true]")).toBeNull();
  for (const name of ["Save", "Archive brief", "Convert selected", "Restore",
    ...(status === "draft" ? ["Submit for review"] : ["Approve brief", "Request changes"])]) {
    expect(await screen.findByRole("button", { name })).toBeDisabled();
  }
});

it("recovers workspace edits without duplicating large unchanged media", async () => {
  const api = createFakeBriefApi({ workspace: {
    overview: { summary: "Old" }, journey_images: ["x".repeat(2_100_000)],
  } });
  const view = await open(api);
  fireEvent.change(screen.getByLabelText("Summary / vision"), { target: { value: "New vision" } });
  view.unmount();
  expect(JSON.stringify(localStorage)).toContain("New vision");
  expect(JSON.stringify(localStorage).length).toBeLessThan(2000);
  await open(api);
  fireEvent.click(screen.getByRole("button", { name: "Recover edits" }));
  expect(screen.getByLabelText("Summary / vision")).toHaveValue("New vision");
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(api.state.briefs.get(BRIEF_ID)?.workspace?.overview?.summary).toBe("New vision"));
  expect(api.state.briefs.get(BRIEF_ID)?.workspace?.journey_images?.[0]).toHaveLength(2_100_000);
});

it("flushes on close but cancels pending writes on confirmed discard", async () => {
  const view = await open();
  edit();
  fireEvent(window, new Event("pagehide"));
  expect(JSON.stringify(localStorage)).toContain("Local work");
  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Another edit" } });
  fireEvent.click(screen.getByRole("button", { name: "Project contents" }));
  fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
  view.unmount();
  await open();
  expect(screen.getByLabelText("Title")).toHaveValue("Checkout brief");
  expect(JSON.stringify(localStorage)).not.toMatch(/Another edit|Local work/);
});

it("warns when storage is full and still allows server save", async () => {
  await open();
  const write = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
    throw new DOMException("Quota", "QuotaExceededError");
  });
  edit();
  fireEvent(window, new Event("pagehide"));
  expect(screen.getByRole("alert")).toHaveTextContent(/save before closing/i);
  write.mockRestore();
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.queryByText(/save before closing/i)).toBeNull());
});
