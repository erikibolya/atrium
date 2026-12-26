import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import { BriefModule, createBriefApi, parseBriefRouteParams, type BriefDesignStudyRequest } from "../src/modules/brief";
import { StudioModule, parseStudioRouteParams, createStudioApi, type StudioTransport } from "../src/modules/studio";
import {
  briefStepDeepLink,
  designStudyDeepLink,
  normalizeBriefSelectionState,
} from "../src/lib/deep-links";
import { normalizeDeepLinkAction } from "../src/lib/auth/validation";
import { BRIEF_ID, PROJECT_ID, createFakeBriefApi, makeBrief } from "./p8_01_brief_fakes";
import {
  STUDIO_PROJECT_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  STUDIO_VARIANT_B_ID,
  createFakeStudioApi,
  makeRound,
  makeSecondVariant,
  makeStudy,
  makeVariant,
} from "./p6_04_fakes";

async function renderLoadedStudy(
  api: ReturnType<typeof createFakeStudioApi>,
  openBrief?: (target: unknown) => void,
) {
  const result = render(
    <StudioModule
      api={api}
      locale="en"
      initialProjectId={STUDIO_PROJECT_ID}
      initialStudyId={STUDIO_STUDY_ID}
      runtime={{
        session: api.state.session,
        projects: api.state.projects,
        ...(openBrief ? { openBrief } : {}),
      }}
    />,
  );
  await waitFor(() =>
    expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
  );
  return result;
}

describe("AT-S07 Design study Brief link and return to original selection", () => {
  it.each(["success", "failure"])("discards a late Brief study %s after changing the selected step", async (outcome) => {
    const user = userEvent.setup();
    const api = createFakeBriefApi();
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    const create = vi.fn(async (request: BriefDesignStudyRequest) => {
      await pending;
      if (outcome === "failure") throw new Error("Old step failed");
      return {
        ...request, studyId: STUDIO_STUDY_ID, title: "Order summary", state: "generating",
        revision: 1, deepLink: designStudyDeepLink({ projectId: PROJECT_ID, studyId: STUDIO_STUDY_ID }),
      };
    });
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="task" initialScreen="brief_editor" onCreateDesignStudy={create} /></ThemeProvider>);
    await user.click(await screen.findByRole("button", { name: "Create design study" }));
    expect(create).toHaveBeenCalledOnce();
    const select = (id: string) => user.click(document.querySelector(`[data-node-id="${id}"]`) as SVGGElement);
    await select("goal");
    if (outcome === "success") await select("task");
    await act(async () => { finish(); await pending; });
    expect(screen.queryByRole("link", { name: "Open design study" })).toBeNull();
    expect(screen.queryByText("Old step failed")).toBeNull();
    expect(screen.getByRole("button", { name: "Create design study" })).toBeEnabled();
  });

  it("reuses the Brief creation key after a lost response and resets it after success", async () => {
    const user = userEvent.setup();
    const api = createFakeBriefApi();
    const create = vi.fn(async (request: BriefDesignStudyRequest) => ({
      ...request, studyId: STUDIO_STUDY_ID, title: "Order summary", state: "generating",
      revision: 1, deepLink: designStudyDeepLink({ projectId: PROJECT_ID, studyId: STUDIO_STUDY_ID }),
    })).mockRejectedValueOnce(new Error("Connection interrupted"));
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="task" initialScreen="brief_editor" onCreateDesignStudy={create} /></ThemeProvider>);
    const button = await screen.findByRole("button", { name: "Create design study" });
    await user.click(button);
    await waitFor(() => expect(button).toBeEnabled());
    expect(screen.queryByRole("link", { name: "Open design study" })).toBeNull();
    for (let i = 0; i < 2; i++) {
      await user.click(button);
      expect(await screen.findByRole("link", { name: "Open design study" })).toBeVisible();
    }
    const keys = create.mock.calls.map(([request]) => request.idempotencyKey);
    expect(keys).toEqual([expect.any(String), keys[0], expect.any(String)]);
    expect(keys[2]).not.toBe(keys[0]);
    expect(api.state.updateCalls).toBe(0);
  });

  it.each(["restore","save"])("resolves the pinned frame against revision 3 after classic %s", async action => {
    const user = userEvent.setup();
    const frames = [{image:0,label:"Payment"},{image:1,label:"Cart"}];
    const workspace = (reverse: boolean) => ({
      schema_version:2,
      spec_nodes:[{id:"flow",kind:"journey",title:"Flow",main:["item"]},
        {id:"item",kind:"screen",title:"Form",frames:reverse?[...frames].reverse():frames}],
      journey_images:["pay.png","cart.png"],journey_previews:["UklGRg==","UklGRw=="],
      journey_original_ids:{0:STUDIO_VARIANT_A_ID,1:STUDIO_VARIANT_B_ID},
    });
    const api = createFakeBriefApi({workspace:workspace(false)});
    await api.updateBrief(PROJECT_ID,BRIEF_ID,{workspace:workspace(true)},1);
    const load = vi.fn(async () => "data:image/png;base64,AA==");
    const resolve = vi.fn(async () => ({study_id:STUDIO_STUDY_ID,project_id:PROJECT_ID,brief_id:BRIEF_ID,
      brief_revision:2,current_brief_revision:api.state.briefs.get(BRIEF_ID)?.revision,node_id:"item",
      screen:action==="restore"?"journeys:0":"journeys:1",target_available:true}));
    Object.assign(api,{loadBriefImageAsset:load,resolveStudyLink:resolve});
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={2}
      initialNodeId="item" initialScreen="journeys:1" initialStudyId={STUDIO_STUDY_ID} /></ThemeProvider>);
    await waitFor(() => expect(screen.getByAltText("Payment")).toHaveAttribute("src","data:image/png;base64,AA=="));
    expect(screen.getByLabelText("Screen state")).toHaveValue("1");
    await user.click(screen.getByRole("button",{name:"Classic graph editor"}));
    load.mockClear();
    if (action==="restore") {
      await user.click(document.querySelector<HTMLButtonElement>('[data-revision-row="1"] button')!);
    } else {
      await user.type(screen.getByLabelText("Title")," edited");
      await user.click(screen.getByRole("button",{name:"Save"}));
    }
    await waitFor(() => expect(api.state.briefs.get(BRIEF_ID)?.revision).toBe(3));
    expect(api.state.briefs.get(BRIEF_ID)?.workspace).toEqual(workspace(action==="save"));
    await user.click(await screen.findByRole("button",{name:"Brief workspace"}));
    await waitFor(() => expect(screen.getByAltText("Payment")).toHaveAttribute("src","data:image/png;base64,AA=="));
    expect(screen.getByLabelText("Screen state")).toHaveValue(action==="restore"?"0":"1");
    expect(load).toHaveBeenCalledWith(PROJECT_ID,BRIEF_ID,STUDIO_VARIANT_A_ID,"content");
    expect(load).not.toHaveBeenCalledWith(PROJECT_ID,BRIEF_ID,STUDIO_VARIANT_B_ID,"content");
    expect(resolve).toHaveBeenCalledWith(PROJECT_ID,STUDIO_STUDY_ID);
  });

  it("keeps the second node's detail when two nodes share a sketch", async () => {
    const brief = makeBrief();
    brief.graph.nodes.push({...brief.graph.nodes[2]!, id:"second", title:"Second sketch node"});
    const api = createFakeBriefApi(brief);
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="second" initialScreen="brief_editor" initialStudyId={STUDIO_STUDY_ID}
      initialSelection={{selected_node_ids:["second"], selected_sketch_id:"sketch-1"}} /></ThemeProvider>);
    const canvas = await screen.findByLabelText("Brief graph canvas");
    await waitFor(() => expect(canvas.querySelector('[data-node-id="second"]')).toHaveAttribute("data-selected","true"));
    expect(canvas.querySelector('[data-node-id="sk"]')).toHaveAttribute("data-selected","false");
    expect(screen.getByDisplayValue("Second sketch node")).toBeVisible();
    expect(api.state.updateCalls).toBe(0);
  });

  it("opens Steps even when a V2 Journey uses the same ID", async () => {
    const api = createFakeBriefApi({workspace:{schema_version:2,
      spec_nodes:[{id:"flow",kind:"journey",title:"Flow",main:["item"]},{id:"item",kind:"state",title:"Wrong"}],
      steps:[{id:"first",title:"First"},{id:"item",title:"Plan step"}]}});
    const create = vi.fn();
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="item" initialScreen="steps" onCreateDesignStudy={create} /></ThemeProvider>);
    const button = await screen.findByRole("button",{name:"Create design study"});
    expect(button.closest('[data-brief-step-editor="item"]')).toBeVisible();
    await userEvent.setup().click(button);
    expect(create).toHaveBeenCalledWith(expect.objectContaining({nodeId:"item",screen:"steps"}));
  });

  it.each(["moved","removed","raced"])("rechecks a stale journey URL before displaying any frame: %s", async outcome => {
    const api = createFakeBriefApi({revision:2,workspace:{schema_version:2,
      spec_nodes:[{id:"flow",kind:"journey",title:"Flow",main:["item"]},
        {id:"item",kind:"screen",title:"Form",frames:[{image:0,label:"Renamed"},{image:1,label:"Wrong"}]}],
      journey_images:["new.png","other.png"],journey_previews:["UklGRg==","UklGRw=="],
      journey_original_ids:{0:STUDIO_VARIANT_A_ID,1:STUDIO_VARIANT_B_ID}}});
    const load = vi.fn(async () => "data:image/png;base64,AA==");
    const resolve = vi.fn(async () => ({status:200,ok:true,body:{study_id:STUDIO_STUDY_ID,project_id:PROJECT_ID,brief_id:BRIEF_ID,
      brief_revision:1,current_brief_revision:outcome==="raced"?3:2,node_id:"item",screen:"journeys:0",
      target_available:outcome!=="removed",variant_id:STUDIO_VARIANT_B_ID}}));
    Object.assign(api,{loadBriefImageAsset:load, resolveStudyLink:createBriefApi(resolve).resolveStudyLink});
    const open = vi.fn();
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="item" initialScreen="journeys:1" initialStudyId={STUDIO_STUDY_ID}
      initialVariantId={STUDIO_VARIANT_B_ID} onOpenDesignStudy={open} /></ThemeProvider>);
    await waitFor(() => expect(resolve).toHaveBeenCalledWith({
      method:"GET",path:`/api/v1/projects/${PROJECT_ID}/design/studies/${STUDIO_STUDY_ID}/brief-link`,
    }));
    if (outcome==="moved") {
      // The original replaces the keyed preview image, which has the same accessible name.
      await waitFor(() => {
        const image = screen.getByAltText("Renamed");
        expect(image).toHaveAttribute("src", "data:image/png;base64,AA==");
        expect(image).toBeVisible();
      });
      expect(load).toHaveBeenCalledWith(PROJECT_ID,BRIEF_ID,STUDIO_VARIANT_A_ID,"content");
      await userEvent.setup().click(screen.getByRole("link",{name:"Open design study"}));
      expect(open).toHaveBeenCalledWith(expect.objectContaining({variantId:STUDIO_VARIANT_B_ID}));
    } else {
      expect(await screen.findByText("The linked Brief step no longer exists.")).toBeVisible();
      expect(load).not.toHaveBeenCalled();
    }
    expect(screen.queryByAltText("Wrong")).toBeNull();
    expect(load).not.toHaveBeenCalledWith(PROJECT_ID,BRIEF_ID,STUDIO_VARIANT_B_ID,"content");
  });

  it("restores an older round and its exact variant from a Studio deep link, then allows round changes", async () => {
    const user = userEvent.setup();
    const openBrief = vi.fn();
    const older = makeRound();
    const latest = makeRound({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fac", round_number: 2 });
    const latestVariantId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fad";
    const api = createFakeStudioApi({
      study: makeStudy({ active_round_id: latest.id }),
      briefLink: {
        project_id: STUDIO_PROJECT_ID, study_id: STUDIO_STUDY_ID, brief_id: BRIEF_ID,
        brief_revision: 1, node_id: "task", screen: "brief_editor", state: {},
        node_title: "Build checkout", variant_id: STUDIO_VARIANT_A_ID,
        revision_changed: false, node_present_at_revision: true, node_present_current: true,
        broken: false, target_available: true, target_state: "available",
      },
      rounds: [older, latest],
      variants: [makeVariant(), makeSecondVariant(), makeVariant({
        id: latestVariantId, round_id: latest.id, name: "Latest desktop",
      })],
    });
    const url = designStudyDeepLink({projectId: STUDIO_PROJECT_ID, studyId: STUDIO_STUDY_ID, variantId: STUDIO_VARIANT_B_ID});
    const route = parseStudioRouteParams(new URL(url).search);
    render(<StudioModule api={api} locale="en" initialProjectId={route.projectId}
      initialStudyId={route.studyId} initialVariantId={route.variantId}
      runtime={{ session: api.state.session, projects: api.state.projects, openBrief }} />);
    const round = (id: string) => document.querySelector<HTMLElement>(`[data-round-history] [data-round-id="${id}"]`)!;
    await waitFor(() => expect(round(older.id)).toHaveAttribute("data-round-selected", "true"));
    expect(document.querySelector(`[data-variant-id="${STUDIO_VARIANT_B_ID}"]`)).toHaveAttribute("data-variant-selected", "true");
    const back = await screen.findByRole("link", { name: /Back to Brief step: Build checkout/ });
    expect(new URL(back.getAttribute("href")!).searchParams.get("variant_id")).toBe(STUDIO_VARIANT_B_ID);
    await user.click(round(latest.id));
    expect(round(latest.id)).toHaveAttribute("data-round-selected", "true");
    expect(document.querySelector(`[data-variant-id="${STUDIO_VARIANT_B_ID}"]`)).toBeNull();
    expect(new URL(back.getAttribute("href")!).searchParams.get("variant_id")).toBe(latestVariantId);
    await user.click(back);
    expect(openBrief).toHaveBeenCalledWith(expect.objectContaining({
      projectId: STUDIO_PROJECT_ID, briefId: BRIEF_ID, nodeId: "task", variantId: latestVariantId,
    }));
  });

  it("rejects a foreign persisted link without rendering its title or opening that project", async () => {
    const api = createFakeStudioApi({briefLink: {
      project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fac", study_id: STUDIO_STUDY_ID,
      brief_id: BRIEF_ID, brief_revision: 1, node_id: "private", screen: "brief_editor",
      state: {}, node_title: "Foreign selection", revision_changed: false, node_present_at_revision: true,
      node_present_current: true, broken: false, target_available: true, target_state: "available",
    }});
    const open = vi.fn();
    await renderLoadedStudy(api, open);
    expect(screen.queryByText(/Foreign selection/)).toBeNull();
    await userEvent.setup().click(screen.getByRole("link", { name: "Return to project content" }));
    expect(open).toHaveBeenCalledWith({projectId: STUDIO_PROJECT_ID});
  });

  it("restores a workspace journey frame and creates a study from the saved frame without switching to classic", async () => {
    const api = createFakeBriefApi({graph: {nodes: [], edges: []}, workspace: {
      schema_version: 2,
      spec_nodes: [
        { id: "flow", kind: "journey", title: "Flow", main: ["start"] },
        { id: "start", kind: "state", title: "Start", parent_id: "flow", reference: "screen" },
        { id: "screen", kind: "screen", title: "Form", frames: [
          { image: 0, label: "Empty form" }, { image: 1, label: "Filled form" },
        ] },
      ],
      journey_previews: ["UklGRg==", "UklGRw=="],
    }});
    const create = vi.fn(async (request: BriefDesignStudyRequest) => ({
      ...request, studyId: STUDIO_STUDY_ID, title: "Form", state: "generating", revision: 1,
      deepLink: designStudyDeepLink({ projectId: PROJECT_ID, studyId: STUDIO_STUDY_ID }),
    }));
    const open = vi.fn();
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="screen" initialScreen="journeys:1" initialStudyId={STUDIO_STUDY_ID}
      initialVariantId={STUDIO_VARIANT_B_ID} onCreateDesignStudy={create} onOpenDesignStudy={open} /></ThemeProvider>);
    const user = userEvent.setup();
    expect(await screen.findByAltText("Filled form")).toBeVisible();
    expect(screen.getByLabelText("Screen state")).toHaveValue("1");
    expect(screen.queryByLabelText("Brief graph canvas")).toBeNull();
    await user.click(screen.getByRole("link", { name: "Open design study" }));
    expect(open).toHaveBeenCalledWith(expect.objectContaining({variantId: STUDIO_VARIANT_B_ID}));
    await user.click(screen.getByRole("button", {name: "Create design study"}));
    expect(create).toHaveBeenCalledWith(expect.objectContaining({projectId: PROJECT_ID, briefId: BRIEF_ID,
      briefRevision: 1, nodeId: "screen", screen: "journeys:1", state: {selected_node_ids: ["screen"], selected_sketch_id: null}}));
    expect(api.state.updateCalls).toBe(0);
  });

  it.each(["steps", "catalog"])("reopens the second %s item and creates from that saved item", async screenId => {
    const nodes = [{id: "one", title: "First", kind: "screen"}, {id: "two", title: "Second", kind: "screen"}];
    const api = createFakeBriefApi({graph: {nodes: [], edges: []}, workspace: screenId === "steps"
      ? { steps: nodes } : { schema_version: 2, spec_nodes: nodes }});
    const create = vi.fn(async (request: BriefDesignStudyRequest) => ({
      ...request, studyId: STUDIO_STUDY_ID, title: "Second", state: "generating", revision: 1,
      deepLink: designStudyDeepLink({ projectId: PROJECT_ID, studyId: STUDIO_STUDY_ID }),
    }));
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="two" initialScreen={screenId} onCreateDesignStudy={create} /></ThemeProvider>);
    const button = await screen.findByRole("button", {name: "Create design study"});
    expect(button.closest(screenId === "steps" ? '[data-brief-step-editor="two"]' : '[data-brief-catalog-detail="two"]')).toBeVisible();
    await userEvent.setup().click(button);
    expect(create).toHaveBeenCalledWith(expect.objectContaining({briefId: BRIEF_ID, briefRevision: 1,
      nodeId: "two", screen: screenId, state: {selected_node_ids: ["two"], selected_sketch_id: null}}));
    expect(await screen.findByRole("link", {name: "Open design study"})).toBeVisible();
    expect(api.state.updateCalls).toBe(0);
  });

  it("posts the saved workspace selection and resolves it again on a fresh Studio client", async () => {
    const base = `/api/v1/projects/${STUDIO_PROJECT_ID}`;
    const input = {brief_revision: 3, node_id: "screen", screen: "journeys:1",
      state: {selected_node_ids: ["screen"], selected_sketch_id: null}};
    const link = {project_id: STUDIO_PROJECT_ID, study_id: STUDIO_STUDY_ID, brief_id: BRIEF_ID, ...input};
    const transport = vi.fn<StudioTransport>(async request => ({status: 200, ok: true,
      body: request.method === "POST" ? { study: makeStudy(), brief_link: link } : link}));
    const created = await createStudioApi(transport).createStudyFromBrief!(STUDIO_PROJECT_ID, BRIEF_ID, input, "create-once");
    const resolved = await createStudioApi(transport).getBriefLink!(STUDIO_PROJECT_ID, created.study.id);
    expect(resolved).toEqual(link);
    expect(transport).toHaveBeenCalledTimes(2);
    expect(transport).toHaveBeenNthCalledWith(1, expect.objectContaining({method: "POST",
      path: `${base}/briefs/${BRIEF_ID}/design-studies`, body: input, idempotencyKey: "create-once"}));
    expect(transport).toHaveBeenNthCalledWith(2, expect.objectContaining({method: "GET",
      path: `${base}/design/studies/${STUDIO_STUDY_ID}/brief-link`}));
  });

  it("offers project contents if a journey frame disappeared, without creating a replacement", async () => {
    const api = createFakeBriefApi({workspace: {schema_version: 2, spec_nodes: [
      {id: "flow", kind: "journey", title: "Flow", main: ["step"]},
      {id: "step", kind: "screen", title: "Step", frames: [{image: 0, label: "Only frame"}]},
    ]}});
    const create = vi.fn();
    render(<ThemeProvider defaultTheme="atrium-dark"><BriefModule api={api} authStatus="authenticated"
      project={{id: PROJECT_ID, name: "Checkout"}} initialBriefId={BRIEF_ID} initialRevision={1}
      initialNodeId="step" initialScreen="journeys:1" onCreateDesignStudy={create} /></ThemeProvider>);
    expect(await screen.findByText("The linked Brief step no longer exists.")).toBeVisible();
    expect(screen.queryByRole("button", {name: "Create design study"})).toBeNull();
    await userEvent.setup().click(screen.getByRole("button", {name: "Return to project content"}));
    expect(await screen.findByRole("heading", {name: "Project contents"})).toBeVisible();
    expect(create).not.toHaveBeenCalled();
  });

  it("reopens a study at the exact Brief step and linked variant", async () => {
    const user = userEvent.setup();
    const openBrief = vi.fn();
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "variants_ready",
        status: "awaiting_decision",
        selected_variant_id: undefined,
      }),
      variants: [makeVariant(), makeSecondVariant()],
      briefLink: {
        study_id: STUDIO_STUDY_ID,
        project_id: STUDIO_PROJECT_ID,
        brief_id: BRIEF_ID,
        brief_revision: 1,
        node_id: "task",
        screen: "brief_editor",
        state: { selected_node_ids: ["task", "sk"], selected_sketch_id: "sketch-1" },
        variant_id: STUDIO_VARIANT_B_ID,
        current_brief_revision: 2,
        brief_title: "Checkout brief",
        node_title: "Build checkout",
        revision_changed: true,
        node_present_at_revision: true,
        node_present_current: true,
        broken: false,
        target_available: true,
        target_state: "revision_changed",
      },
    });
    await renderLoadedStudy(api, openBrief);

    const link = await screen.findByRole("link", {
      name: /Back to Brief step: Build checkout/,
    });
    const href = link.getAttribute("href") ?? "";
    expect(href).toContain(
      `atrium://open?window=brief&project_id=${STUDIO_PROJECT_ID}&brief_id=${BRIEF_ID}&brief_revision=1&node_id=task&screen=brief_editor&study_id=${STUDIO_STUDY_ID}&variant_id=${STUDIO_VARIANT_B_ID}`,
    );
    expect(href).toContain("selected_node_ids=task%2Csk");
    expect(href).toContain("selected_sketch_id=sketch-1");
    expect(
      screen.getByText(
        "Brief changed to revision 2; the link opens the latest revision.",
      ),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(
        document.querySelector(`[data-variant-id="${STUDIO_VARIANT_B_ID}"]`),
      ).toHaveAttribute("data-variant-selected", "true"),
    );

    await user.click(link);
    expect(openBrief).toHaveBeenCalledWith({
      projectId: STUDIO_PROJECT_ID,
      briefId: BRIEF_ID,
      revision: 1,
      nodeId: "task",
      screen: "brief_editor",
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_B_ID,
      state: { selected_node_ids: ["task", "sk"], selected_sketch_id: "sketch-1" },
    });
  });

  it("offers a safe project-content fallback when the Brief target disappeared", async () => {
    const user = userEvent.setup();
    const openBrief = vi.fn();
    const api = createFakeStudioApi({
      briefLink: {
        study_id: STUDIO_STUDY_ID,
        project_id: STUDIO_PROJECT_ID,
        brief_id: BRIEF_ID,
        brief_revision: 1,
        node_id: "task",
        screen: "brief_editor",
        state: {},
        variant_id: STUDIO_VARIANT_A_ID,
        current_brief_revision: 1,
        node_title: "Build checkout",
        revision_changed: false,
        node_present_at_revision: true,
        node_present_current: false,
        broken: true,
        target_available: false,
        target_state: "node_removed",
      },
    });
    await renderLoadedStudy(api, openBrief);

    expect(
      await screen.findByText("The linked Brief step is no longer available."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Back to Brief step/ })).toBeNull();
    const fallback = screen.getByRole("link", { name: "Return to project content" });
    expect(fallback).toHaveAttribute(
      "href",
      `atrium://open?window=brief&project_id=${STUDIO_PROJECT_ID}`,
    );
    await user.click(fallback);
    expect(openBrief).toHaveBeenCalledWith({ projectId: STUDIO_PROJECT_ID });
  });

  it("restores the original Brief step/revision and creates a linked study from the selection", async () => {
    const user = userEvent.setup();
    const api = createFakeBriefApi();
    const seeded = api.state.briefs.get(BRIEF_ID);
    expect(seeded).toBeTruthy();
    seeded!.revision = 2;
    const onClearTarget = vi.fn();
    const onOpenDesignStudy = vi.fn();
    const onCreateDesignStudy = vi.fn(async (request: BriefDesignStudyRequest) => ({
      studyId: STUDIO_STUDY_ID,
      title: "Build checkout",
      state: "generating",
      revision: 1,
      briefId: request.briefId,
      briefRevision: request.briefRevision,
      nodeId: request.nodeId,
      screen: request.screen,
      selection: request.state,
      deepLink: `atrium://open?window=studio&project_id=${PROJECT_ID}&study_id=${STUDIO_STUDY_ID}`,
    }));

    render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          api={api}
          authStatus="authenticated"
          connection="online"
          project={{ id: PROJECT_ID, name: "Checkout Revamp" }}
          locale="en"
          initialBriefId={BRIEF_ID}
          initialRevision={1}
          initialNodeId="task"
          initialScreen="brief_editor"
          onClearTarget={onClearTarget}
          onCreateDesignStudy={onCreateDesignStudy}
          onOpenDesignStudy={onOpenDesignStudy}
        />
      </ThemeProvider>,
    );

    const canvas = await screen.findByLabelText("Brief graph canvas");
    await waitFor(() =>
      expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute(
        "data-selected",
        "true",
      ),
    );
    const banner = document.querySelector('[data-brief-target-banner="revision_changed"]');
    expect(banner).not.toBeNull();
    expect(banner).toHaveTextContent("Brief changed from revision 1 to revision 2.");

    await user.click(screen.getByRole("button", { name: "Create design study" }));
    await waitFor(() => expect(onCreateDesignStudy).toHaveBeenCalledTimes(1));
    expect(onCreateDesignStudy).toHaveBeenCalledWith(
      expect.objectContaining({
        projectId: PROJECT_ID,
        briefId: BRIEF_ID,
        briefRevision: 2,
        nodeId: "task",
        screen: "brief_editor",
        state: {
          selected_node_ids: ["task"],
          selected_sketch_id: null,
        },
      }),
    );
    const createdLink = await screen.findByRole("link", { name: "Open design study" });
    expect(createdLink).toHaveAttribute(
      "href",
      `atrium://open?window=studio&project_id=${PROJECT_ID}&study_id=${STUDIO_STUDY_ID}`,
    );
    await user.click(createdLink);
    expect(onOpenDesignStudy).toHaveBeenCalledWith(
      expect.objectContaining({
        projectId: PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        briefId: BRIEF_ID,
        revision: 2,
        nodeId: "task",
        screen: "brief_editor",
        state: {
          selected_node_ids: ["task"],
          selected_sketch_id: null,
        },
      }),
    );

    // Selecting another Brief node drops the now-stale created-study link.
    await user.click(canvas.querySelector('[data-node-id="goal"]') as SVGGElement);
    expect(screen.queryByRole("link", { name: "Open design study" })).toBeNull();
    await user.click(canvas.querySelector('[data-node-id="task"]') as SVGGElement);
    expect(screen.queryByRole("link", { name: "Open design study" })).toBeNull();
  });

  it("restores the persisted Brief selection state (multiple nodes and sketch) on return", async () => {
    const api = createFakeBriefApi();
    render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          api={api}
          authStatus="authenticated"
          connection="online"
          project={{ id: PROJECT_ID, name: "Checkout Revamp" }}
          locale="en"
          initialBriefId={BRIEF_ID}
          initialRevision={1}
          initialNodeId="goal"
          initialScreen="brief_editor"
          initialStudyId={STUDIO_STUDY_ID}
          initialVariantId={STUDIO_VARIANT_A_ID}
          initialSelection={{
            selected_node_ids: ["task", "sk"],
            selected_sketch_id: "sketch-1",
          }}
        />
      </ThemeProvider>,
    );

    const canvas = await screen.findByLabelText("Brief graph canvas");
    await waitFor(() =>
      expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute(
        "data-selected",
        "true",
      ),
    );
    expect(canvas.querySelector('[data-node-id="sk"]')).toHaveAttribute("data-selected", "true");
    expect(canvas.querySelector('[data-node-id="goal"]')).toHaveAttribute("data-selected", "false");
    expect(screen.getByText("2 selected")).toBeInTheDocument();
    const editor = document.querySelector('[data-brief-workspace-view="editor"]');
    expect(editor).toHaveAttribute("data-brief-screen", "brief_editor");
    expect(editor).toHaveAttribute("data-brief-linked-study", STUDIO_STUDY_ID);
    expect(editor).toHaveAttribute("data-brief-linked-variant", STUDIO_VARIANT_A_ID);
  });

  it("does not show a stale created-study link after the Brief revision changes", async () => {
    const user = userEvent.setup();
    const api = createFakeBriefApi();
    const onCreateDesignStudy = vi.fn(async (request: BriefDesignStudyRequest) => ({
      studyId: STUDIO_STUDY_ID,
      title: "Build checkout",
      state: "generating",
      revision: 1,
      briefId: request.briefId,
      briefRevision: request.briefRevision,
      nodeId: request.nodeId,
      screen: request.screen,
      deepLink: `atrium://open?window=studio&project_id=${PROJECT_ID}&study_id=${STUDIO_STUDY_ID}`,
    }));
    render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          api={api}
          authStatus="authenticated"
          connection="online"
          project={{ id: PROJECT_ID, name: "Checkout Revamp" }}
          locale="en"
          initialBriefId={BRIEF_ID}
          onClearTarget={vi.fn()}
          onCreateDesignStudy={onCreateDesignStudy}
        />
      </ThemeProvider>,
    );
    const canvas = await screen.findByLabelText("Brief graph canvas");
    await user.click(canvas.querySelector('[data-node-id="task"]') as SVGGElement);
    await user.click(screen.getByRole("button", { name: "Create design study" }));
    expect(await screen.findByRole("link", { name: "Open design study" })).toBeInTheDocument();

    const titleInput = screen.getByLabelText("Title");
    await user.clear(titleInput);
    await user.type(titleInput, "Checkout brief v2");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(document.querySelector("[data-brief-revision]")).toHaveAttribute(
        "data-brief-revision",
        "2",
      ),
    );
    await user.click(canvas.querySelector('[data-node-id="task"]') as SVGGElement);
    expect(screen.queryByRole("link", { name: "Open design study" })).toBeNull();
  });

  it("round-trips the stored Brief selection through deep links, routes and validation", () => {
    const link = briefStepDeepLink({
      projectId: STUDIO_PROJECT_ID,
      briefId: BRIEF_ID,
      revision: 1,
      nodeId: "task",
      screen: "brief_editor",
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_B_ID,
      selectedNodeIds: ["task", "sk"],
      selectedSketchId: "sketch-1",
    });
    expect(parseBriefRouteParams(link.slice(link.indexOf("?")))).toEqual({
      projectId: STUDIO_PROJECT_ID,
      briefId: BRIEF_ID,
      revision: 1,
      nodeId: "task",
      screen: "brief_editor",
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_B_ID,
      state: { selected_node_ids: ["task", "sk"], selected_sketch_id: "sketch-1" },
    });
    expect(
      parseBriefRouteParams(
        "?window=brief&project_id=bad&brief_revision=0&node_id=bad%20id&selected_node_ids=ok,bad%20id&selected_sketch_id=../x",
      ),
    ).toEqual({ state: { selected_node_ids: ["ok"] } });
    expect(
      normalizeDeepLinkAction({
        window: "brief",
        selected_node_ids: ["task", "task", "sk"],
        selected_sketch_id: "sketch-1",
      }),
    ).toEqual({
      window: "brief",
      selected_node_ids: ["task", "sk"],
      selected_sketch_id: "sketch-1",
    });
    expect(
      normalizeDeepLinkAction({ window: "brief", selected_node_ids: ["bad id"] }),
    ).toBeNull();
    expect(
      normalizeDeepLinkAction({ window: "brief", selected_node_ids: ["ok"], selected_sketch_id: "../x" }),
    ).toBeNull();
    expect(
      parseBriefRouteParams(
        "?window=brief&selected_node_ids=bad%20id,..%2Fescape&selected_sketch_id=bad%20id",
      ),
    ).toEqual({});
    expect(
      normalizeBriefSelectionState({
        selected_node_ids: ["task", "bad id", 4, "task"],
        selected_sketch_id: "../escape",
        unexpected: "drop-me",
      }),
    ).toEqual({ selected_node_ids: ["task"] });
    expect(normalizeBriefSelectionState({ selected_node_ids: "not-an-array" })).toBeUndefined();

    // Every persisted selection accepted by the server/contracts (up to 32 ids of the full
    // 64-character bound plus one 64-character sketch id) must survive the deep-link builder,
    // native parser length bound, desktop action validation and Brief route parsing.
    const maxNodeIds = Array.from(
      { length: 32 },
      (_, index) => `${String(index).padStart(2, "0")}.a_${"n".repeat(59)}`,
    );
    const maxSketchId = `s._${"k".repeat(61)}`;
    const maxLink = briefStepDeepLink({
      projectId: STUDIO_PROJECT_ID,
      briefId: BRIEF_ID,
      revision: 1,
      nodeId: maxNodeIds[0]!,
      screen: "brief:editor",
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_B_ID,
      selectedNodeIds: maxNodeIds,
      selectedSketchId: maxSketchId,
    });
    expect(maxLink.length).toBeGreaterThan(2048);
    expect(maxLink.length).toBeLessThanOrEqual(4096);
    expect(normalizeDeepLinkAction({
      window: "brief",
      project_id: STUDIO_PROJECT_ID,
      brief_id: BRIEF_ID,
      brief_revision: 1,
      node_id: maxNodeIds[0]!,
      screen: "brief:editor",
      study_id: STUDIO_STUDY_ID,
      variant_id: STUDIO_VARIANT_B_ID,
      selected_node_ids: maxNodeIds,
      selected_sketch_id: maxSketchId,
    })).toEqual({
      window: "brief",
      project_id: STUDIO_PROJECT_ID,
      brief_id: BRIEF_ID,
      brief_revision: 1,
      node_id: maxNodeIds[0]!,
      screen: "brief:editor",
      study_id: STUDIO_STUDY_ID,
      variant_id: STUDIO_VARIANT_B_ID,
      selected_node_ids: maxNodeIds,
      selected_sketch_id: maxSketchId,
    });
    expect(parseBriefRouteParams(maxLink.slice(maxLink.indexOf("?")))).toEqual({
      projectId: STUDIO_PROJECT_ID,
      briefId: BRIEF_ID,
      revision: 1,
      nodeId: maxNodeIds[0]!,
      screen: "brief:editor",
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_B_ID,
      state: { selected_node_ids: maxNodeIds, selected_sketch_id: maxSketchId },
    });
    // Sketch-only and duplicate-id selections (also accepted persisted states) round-trip.
    const sketchOnlyLink = briefStepDeepLink({
      projectId: STUDIO_PROJECT_ID,
      selectedSketchId: maxSketchId,
    });
    expect(parseBriefRouteParams(sketchOnlyLink.slice(sketchOnlyLink.indexOf("?")))).toEqual({
      projectId: STUDIO_PROJECT_ID,
      state: { selected_sketch_id: maxSketchId },
    });
    expect(
      normalizeDeepLinkAction({
        window: "brief",
        selected_node_ids: ["task", "task"],
      }),
    ).toEqual({ window: "brief", selected_node_ids: ["task"] });
  });

  it("sanitizes invalid persisted Brief selection state and returns safely to the linked step", async () => {
    const user = userEvent.setup();
    const openBrief = vi.fn();
    const api = createFakeStudioApi({
      briefLink: {
        study_id: STUDIO_STUDY_ID,
        project_id: STUDIO_PROJECT_ID,
        brief_id: BRIEF_ID,
        brief_revision: 1,
        node_id: "task",
        screen: "brief_editor",
        state: {
          selected_node_ids: ["task", "bad id", 42],
          selected_sketch_id: "../escape",
          unexpected: "ignored",
        },
        variant_id: STUDIO_VARIANT_B_ID,
        current_brief_revision: 1,
        brief_title: "Checkout brief",
        node_title: "Build checkout",
        revision_changed: false,
        node_present_at_revision: true,
        node_present_current: true,
        broken: false,
        target_available: true,
        target_state: "available",
      },
    });
    await renderLoadedStudy(api, openBrief);

    const link = await screen.findByRole("link", {
      name: /Back to Brief step: Build checkout/,
    });
    const href = link.getAttribute("href") ?? "";
    expect(href).toContain("selected_node_ids=task");
    expect(href).not.toContain("bad");
    expect(href).not.toContain("selected_sketch_id");
    expect(href).not.toContain("unexpected");
    await user.click(link);
    expect(openBrief).toHaveBeenCalledWith({
      projectId: STUDIO_PROJECT_ID,
      briefId: BRIEF_ID,
      revision: 1,
      nodeId: "task",
      screen: "brief_editor",
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_B_ID,
      state: { selected_node_ids: ["task"] },
    });
  });

  it("falls back to the linked Brief step when the stored selection is unusable", async () => {
    const api = createFakeBriefApi();
    render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          api={api}
          authStatus="authenticated"
          connection="online"
          project={{ id: PROJECT_ID, name: "Checkout Revamp" }}
          locale="en"
          initialBriefId={BRIEF_ID}
          initialRevision={1}
          initialNodeId="task"
          initialScreen="brief_editor"
          initialStudyId={STUDIO_STUDY_ID}
          initialSelection={{
            selected_node_ids: "not-an-array" as unknown as string[],
            selected_sketch_id: 42 as unknown as string,
          }}
        />
      </ThemeProvider>,
    );

    const canvas = await screen.findByLabelText("Brief graph canvas");
    await waitFor(() =>
      expect(canvas.querySelector('[data-node-id="task"]')).toHaveAttribute(
        "data-selected",
        "true",
      ),
    );
    expect(canvas.querySelector('[data-node-id="goal"]')).toHaveAttribute("data-selected", "false");
    expect(screen.getByText("1 selected")).toBeInTheDocument();
  });

  it("shows safe project-content return when the linked Brief document no longer exists", async () => {
    const user = userEvent.setup();
    const api = createFakeBriefApi();
    const onClearTarget = vi.fn();
    render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          api={api}
          authStatus="authenticated"
          connection="online"
          project={{ id: PROJECT_ID, name: "Checkout Revamp" }}
          locale="en"
          initialBriefId="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fff"
          initialNodeId="task"
          onClearTarget={onClearTarget}
        />
      </ThemeProvider>,
    );
    expect(
      await screen.findByText("The linked Brief is no longer available."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Return to project content" }));
    expect(onClearTarget).toHaveBeenCalledTimes(1);
    expect(await screen.findByRole("heading", { name: "Project contents" })).toBeInTheDocument();
  });
});
