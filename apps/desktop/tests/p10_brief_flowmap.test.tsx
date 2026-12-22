import * as React from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import { BriefEnvironmentFlowMap } from "../src/modules/brief/BriefEnvironmentFlowMap";
import { BriefModule } from "../src/modules/brief/BriefModule";
import { parseJourney, readOriginals } from "../src/modules/brief/journeyImport";
import { createFakeBriefApi, PROJECT_ID } from "./p8_01_brief_fakes";
import { translateBrief } from "../src/modules/brief/catalog";
import {
  clearFlowMapLayoutCache,
  layoutFlowGraph,
} from "../src/modules/brief/flowmapLayout";
import type { BriefSpecNode, BriefWorkspaceView } from "../src/modules/brief/types";
import type { WorkspaceTranslate } from "../src/modules/brief/workspace";

const t: WorkspaceTranslate = (key, params) => translateBrief("en", key, params);

/* -------------------------------------------------------------------------------------------------
 * Local React Flow jsdom shims (do not edit tests/setup.ts from this test).
 * React Flow needs a ResizeObserver that reports after mount plus non-zero element measurements so
 * node handles get bounds and edges render. Restored after every test.
 * ----------------------------------------------------------------------------------------------- */

type ResizeObserverCtor = typeof ResizeObserver;

let savedWindowResizeObserver: PropertyDescriptor | undefined;
let savedGlobalResizeObserver: PropertyDescriptor | undefined;
let savedGetBoundingClientRect: typeof Element.prototype.getBoundingClientRect;
let savedOffsetWidth: PropertyDescriptor | undefined;
let savedOffsetHeight: PropertyDescriptor | undefined;

function makeRect(left: number, top: number, width: number, height: number): DOMRect {
  return {
    x: left,
    y: top,
    left,
    top,
    right: left + width,
    bottom: top + height,
    width,
    height,
    toJSON: () => ({}),
  } as DOMRect;
}

class DeferredResizeObserver {
  private readonly callback: ResizeObserverCallback;
  private readonly timers = new Set<ReturnType<typeof setTimeout>>();

  constructor(callback: ResizeObserverCallback) {
    this.callback = callback;
  }

  observe(target: Element): void {
    const rect = target.getBoundingClientRect();
    const timer = setTimeout(() => {
      this.timers.delete(timer);
      this.callback(
        [
          {
            target,
            contentRect: makeRect(0, 0, rect.width, rect.height),
          } as unknown as ResizeObserverEntry,
        ],
        this as unknown as ResizeObserver,
      );
    }, 0);
    this.timers.add(timer);
  }

  unobserve(): void {}

  disconnect(): void {
    for (const timer of this.timers) clearTimeout(timer);
    this.timers.clear();
  }
}

beforeEach(() => {
  savedWindowResizeObserver = Object.getOwnPropertyDescriptor(window, "ResizeObserver");
  savedGlobalResizeObserver = Object.getOwnPropertyDescriptor(globalThis, "ResizeObserver");
  savedGetBoundingClientRect = Element.prototype.getBoundingClientRect;
  savedOffsetWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetWidth");
  savedOffsetHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetHeight");

  const observer = DeferredResizeObserver as unknown as ResizeObserverCtor;
  Object.defineProperty(window, "ResizeObserver", {
    configurable: true,
    writable: true,
    value: observer,
  });
  Object.defineProperty(globalThis, "ResizeObserver", {
    configurable: true,
    writable: true,
    value: observer,
  });

  Element.prototype.getBoundingClientRect = function getBoundingClientRect(this: Element): DOMRect {
    const element = this as HTMLElement;
    if (element.classList?.contains("react-flow__node")) {
      const width = Number.parseFloat(element.style.width) || 228;
      const height = Number.parseFloat(element.style.height) || 92;
      return makeRect(0, 0, width, height);
    }
    if (element.classList?.contains("react-flow__handle")) {
      return makeRect(100, 60, 8, 8);
    }
    return makeRect(0, 0, 900, 600);
  };

  Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
    configurable: true,
    get(this: HTMLElement) {
      if (this.classList?.contains("react-flow__handle")) return 8;
      const width = Number.parseFloat(this.style?.width ?? "");
      return Number.isFinite(width) && width > 0 ? width : 900;
    },
  });
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
    configurable: true,
    get(this: HTMLElement) {
      if (this.classList?.contains("react-flow__handle")) return 8;
      const height = Number.parseFloat(this.style?.height ?? "");
      return Number.isFinite(height) && height > 0 ? height : 600;
    },
  });
});

afterEach(() => {
  if (savedWindowResizeObserver) {
    Object.defineProperty(window, "ResizeObserver", savedWindowResizeObserver);
  }
  if (savedGlobalResizeObserver) {
    Object.defineProperty(globalThis, "ResizeObserver", savedGlobalResizeObserver);
  }
  Element.prototype.getBoundingClientRect = savedGetBoundingClientRect;
  if (savedOffsetWidth) {
    Object.defineProperty(HTMLElement.prototype, "offsetWidth", savedOffsetWidth);
  }
  if (savedOffsetHeight) {
    Object.defineProperty(HTMLElement.prototype, "offsetHeight", savedOffsetHeight);
  }
});

/* -------------------------------------------------------------------------------------------------
 * Fixtures and helpers
 * ----------------------------------------------------------------------------------------------- */

function makeFlowWorkspace(): BriefWorkspaceView {
  return {
    schema_version: 2,
    mode: "mock",
    overview: {
      summary: "ActiJobs v2 functional map fixture.",
      apps: [
        { key: "business", name: "ActiJobs Business", purpose: "Employer portal" },
        { key: "public", name: "ActiJobs Public", purpose: "Candidate portal" },
      ],
      sources: [{ kind: "doc", label: "Brief source", url: "https://example.com/brief" }],
    },
    spec_nodes: [
      {
        id: "root",
        kind: "portfolio",
        title: "ActiJobs Portfolio",
        order: 0,
        summary: "All applications in the portfolio",
        detail: "Portfolio root node.",
        source_refs: [
          { kind: "doc", label: "Portfolio doc", url: "https://example.com/portfolio" },
        ],
      },
      {
        id: "app-business",
        parent_id: "root",
        app_key: "business",
        kind: "app",
        title: "Business Portal",
        order: 0,
        summary: "Employer portal",
        detail: "Manage job listings and candidates.",
        status: "in_progress",
        source_refs: [
          {
            kind: "bookstack",
            label: "BookStack: Business",
            url: "https://bookstack.example/business",
          },
          { kind: "legacy", label: "Legacy link", url: "javascript:alert(1)" },
        ],
      },
      {
        id: "book-jobs",
        parent_id: "app-business",
        app_key: "business",
        kind: "book",
        title: "Job Management",
        order: 0,
        status: "in_progress",
      },
      {
        id: "page-job-detail",
        parent_id: "book-jobs",
        app_key: "business",
        kind: "page",
        title: "Job Detail Page",
        order: 0,
        route: "/business/jobs/:id",
        screen_id: "screen-job-detail",
        summary: "Job detail screen",
        source_refs: [
          { kind: "repo", label: "JobsController.Show", path: "src/Controllers/JobsController.cs" },
        ],
      },
      {
        id: "action-publish",
        parent_id: "page-job-detail",
        app_key: "business",
        kind: "action",
        title: "Publish job",
        order: 0,
        route: "/business/jobs/:id/publish",
        status: "done",
        screen_id: "screen-job-detail",
        element_id: "publish-btn",
        summary: "Publishes the job listing",
        detail: "Sets status to Published and notifies the search index.",
        source_refs: [
          {
            kind: "bookstack",
            label: "BookStack: Job detail",
            url: "https://bookstack.example/jobs/job-detail",
            note: "Source of the publish action",
          },
        ],
      },
      {
        id: "rule-approval",
        parent_id: "page-job-detail",
        app_key: "business",
        kind: "rule",
        title: "Employer approval required",
        order: 1,
        status: "planned",
        screen_id: "screen-job-detail",
      },
      {
        id: "state-draft",
        parent_id: "page-job-detail",
        app_key: "business",
        kind: "state",
        title: "Draft state",
        order: 2,
        status: "draft",
      },
      {
        id: "app-public",
        parent_id: "root",
        app_key: "public",
        kind: "app",
        title: "Public Job Board",
        order: 1,
        summary: "Candidate facing portal",
      },
      {
        id: "book-search",
        parent_id: "app-public",
        app_key: "public",
        kind: "book",
        title: "Job Search",
        order: 0,
        status: "done",
      },
      {
        id: "page-results",
        parent_id: "book-search",
        app_key: "public",
        kind: "page",
        title: "Search Results Page",
        order: 0,
        route: "/jobs",
        screen_id: "screen-search",
      },
      {
        id: "action-apply",
        parent_id: "page-results",
        app_key: "public",
        kind: "action",
        title: "Apply for job",
        order: 0,
        status: "planned",
      },
    ],
    spec_edges: [
      { id: "edge-trigger", from: "action-publish", to: "state-draft", kind: "triggers", label: "moves to" },
      {
        id: "edge-cross",
        from: "book-search",
        to: "action-publish",
        kind: "cross_app",
        label: "Cross-app publish",
      },
      {
        id: "edge-nav",
        from: "page-results",
        to: "page-job-detail",
        kind: "navigation",
        label: "Opens job detail",
      },
    ],
    screens: [
      {
        id: "screen-job-detail",
        app_key: "business",
        route: "/business/jobs/:id",
        title: "Job Detail",
        summary: "Job detail wireframe",
        layout: "detail",
        sections: [
          { id: "sec-header", kind: "header", title: "Job header", text: "Job title and status" },
          {
            id: "publish-btn",
            kind: "actions",
            title: "Publish job",
            actions: ["Publish", "Preview"],
          },
        ],
        actions: ["Publish"],
        states: ["Draft", "Published"],
        source_refs: [
          {
            kind: "bookstack",
            label: "BookStack: Job detail",
            url: "https://bookstack.example/jobs/job-detail",
          },
        ],
      },
      {
        id: "screen-search",
        app_key: "public",
        route: "/jobs",
        title: "Job Search",
        layout: "list",
        sections: [
          {
            id: "sec-filters",
            kind: "filters",
            title: "Filters",
            fields: ["Query", "Location"],
            actions: ["Search"],
          },
        ],
      },
    ],
  };
}

function makeLargeWorkspace(childCount = 1500): BriefWorkspaceView {
  const nodes: BriefSpecNode[] = [
    {
      id: "root-large",
      kind: "portfolio",
      title: "Large Portfolio",
      order: 0,
    },
  ];
  for (let index = 0; index < childCount; index += 1) {
    nodes.push({
      id: `node-${index}`,
      parent_id: "root-large",
      app_key: index % 2 === 0 ? "business" : "public",
      kind: index % 3 === 0 ? "action" : "page",
      title: `Function ${index}`,
      order: index,
      status: index % 5 === 0 ? "done" : "planned",
    });
  }
  return {
    schema_version: 2,
    mode: "mock",
    overview: {
      apps: [
        { key: "business", name: "Business" },
        { key: "public", name: "Public" },
      ],
    },
    spec_nodes: nodes,
    spec_edges: [],
    screens: [],
  };
}

function renderMap(
  workspace: BriefWorkspaceView = makeFlowWorkspace(),
  translate: WorkspaceTranslate = t,
) {
  return render(
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefEnvironmentFlowMap workspace={workspace} t={translate} onChange={() => {}} />
    </ThemeProvider>,
  );
}

function must<T extends Element = HTMLElement>(root: ParentNode, selector: string): T {
  const found = root.querySelector<T>(selector);
  if (!found) throw new Error(`Expected element for selector: ${selector}`);
  return found;
}

function nodeEl(id: string): HTMLElement {
  return must<HTMLElement>(document, `[data-map-node-id="${id}"]`);
}

async function waitForNode(id: string): Promise<HTMLElement> {
  await waitFor(() => {
    expect(document.querySelector(`[data-map-node-id="${id}"]`)).not.toBeNull();
  });
  return nodeEl(id);
}

async function drillTo(container: HTMLElement, ids: string[]): Promise<void> {
  for (const id of ids) {
    const target = await waitForNode(id);
    fireEvent.doubleClick(target);
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", id);
    });
  }
}

describe("Brief journey import and visual review", () => {
  const data = {
    title:"Hiring", workspace:{
      schema_version:2,mode:"existing_project",overview:{apps:[{key:"public",name:"Public"}]},
      journey_images:["home.png"],journey_previews:["UklGRg=="],
      spec_nodes:[
        {id:"flow",title:"Apply",kind:"journey",main:["home","login"]},
        {id:"home",title:"Home",kind:"state",parent_id:"flow",reference:"screen",frame:0},
        {id:"login",title:"Login",kind:"state",parent_id:"flow",reference:"screen"},
        {id:"error",title:"Retry",kind:"state",parent_id:"flow"},
        {id:"screen",title:"Access",kind:"screen",frames:[{image:0,label:"Login screen"}],html_template:"<h1>Access</h1>"},
        {id:"route",title:"/login",kind:"route"},
        {id:"request",title:"POST /api/Login",kind:"api",detail:"LoginInputModel"},
      ],
      spec_edges:[
        {id:"a",from:"home",to:"login",kind:"navigation",label:"Sign in",spot:[10,20,30,40]},
        {id:"b",from:"login",to:"error",kind:"branches_to",label:"Failure"},
        {id:"c",from:"screen",to:"route",kind:"related"},
        {id:"d",from:"route",to:"request",kind:"triggers",label:"Submit"},
      ],
    },
  };
  it("loads the matching original, preserves hotspots at 1:1 and never saves image bytes", async () => {
    const user = userEvent.setup();
    const source = "data:image/png;base64,iVBORw0KGgo=";
    const invoke = vi.fn(async () => source);
    vi.stubGlobal("__TAURI_INTERNALS__", {invoke});
    try {
      const api = createFakeBriefApi(parseJourney(JSON.stringify(data)));
      const ui = render(<ThemeProvider defaultTheme="atrium-dark">
        <BriefModule api={api} authStatus="authenticated" connection="online" project={{id:PROJECT_ID,name:"Demo"}} />
      </ThemeProvider>);
      await user.click(await ui.findByRole("button",{name:/Open brief:/}));
      const image = await ui.findByAltText("Login screen");
      await waitFor(() => expect(image).toHaveAttribute("src",source));
      expect(invoke).toHaveBeenCalledWith("brief_original", expect.objectContaining({
        projectId: PROJECT_ID, briefId: [...api.state.briefs.keys()][0], imageKey:"home.png",preview:"UklGRg==",
      }), undefined);
      Object.defineProperties(image,{naturalWidth:{value:1161},naturalHeight:{value:1090}});
      fireEvent.load(image);
      expect(ui.getByText("1161 × 1090 px")).toBeVisible();
      await user.click(ui.getByRole("button",{name:"1:1"}));
      expect(image.parentElement).toHaveStyle({width:"1161px",maxWidth:"none"});
      expect(ui.getByRole("button",{name:"Sign in"})).toHaveStyle({left:"10%",width:"30%"});
      await user.click(ui.getByRole("button",{name:"Fit width"}));
      expect(image.parentElement).toHaveStyle({maxWidth:"100%"});
      await user.click(ui.getByRole("button",{name:"HTML draft"}));
      await user.click(ui.getByRole("button",{name:"Compare"}));
      expect(ui.getAllByAltText("Login screen").every(img=>img.getAttribute("src")===source)).toBe(true);
      expect(api.state.updateCalls).toBe(0);
    } finally { vi.unstubAllGlobals(); }
  });
  it("rejects dangling and cyclic references, and reads only literal images",async()=>{
    const invalid=structuredClone(data);
    invalid.workspace.spec_nodes[1]!.parent_id="home";
    expect(()=>parseJourney(JSON.stringify(invalid))).toThrow();
    invalid.workspace.spec_edges[0]!.to="missing";
    invalid.workspace.spec_nodes[1]!.parent_id="flow";
    expect(()=>parseJourney(JSON.stringify(invalid))).toThrow();
    const html=new File(['<script>throw Error()</script>\nimages["home.png"]="data:image/png;base64,AAAA";\r\n'],"index.html");
    expect((await readOriginals(html,["home.png"])).get("home.png")).toBe("data:image/png;base64,AAAA");
    await expect(readOriginals(html,["other.png"])).rejects.toThrow();
  });
  it("keeps all 30 portfolio entries readable and opens a scenario without mounting the graph",async()=>{
    const user=userEvent.setup();
    const workspace: BriefWorkspaceView={
      spec_nodes:[
        {id:"root",kind:"portfolio",title:"Portfolio"},
        ...["Public","Business","Admin","Brief"].map(title=>({id:title,title,kind:"app",parent_id:"root"})),
        ...Array.from({length:26},(_,i)=>({id:`link-${i}`,title:`Handoff ${i+1}`,kind:"integration",parent_id:"root",summary:`Evidence ${i+1}`})),
        {id:"apply",kind:"journey",title:"Apply",parent_id:"Public",main:["start","finish"]},
        {id:"start",kind:"state",title:"Start",parent_id:"apply",summary:"Choose a job",rules:"Active offers only"},
        {id:"finish",kind:"state",title:"Finish",parent_id:"apply",summary:"Application received"},
      ],spec_edges:[{id:"submit",from:"start",to:"finish",kind:"navigation",label:"Send application"}],
    };
    const api=createFakeBriefApi({title:"Portfolio test",workspace});
    const main=[...api.state.briefs.values()][0]!;
    const sources=["Public","Business","Admin","Architecture"].map((title,i)=>({
      ...main,id:`source-${i}`,title,revision:16,workspace:{app_scope:i===3?"cross":title.toLowerCase()}
    }));
    for (const source of sources) api.state.briefs.set(source.id,source);
    api.listBriefs=async(_,query)=>{
      const start=Number(query?.cursor??0);
      return {items:[...sources,main].slice(start,start+2),has_more:start<4,next_cursor:start<4?String(start+2):undefined};
    };
    const ui=render(<ThemeProvider defaultTheme="atrium-dark">
      <BriefModule api={api} authStatus="authenticated" connection="online" project={{id:PROJECT_ID,name:"Demo"}} locale="en"/>
    </ThemeProvider>);
    expect(await ui.findByRole("region",{name:"Applications"})).toBeVisible();
    expect(ui.getByText(/Choose an application to explore/)).toBeVisible();
    expect(ui.getByText("User journeys: 1 · Modules: 0")).toBeVisible();
    expect(ui.queryByText("P8-01")).toBeNull();
    await user.click(ui.getByRole("button",{name:"How to use Brief"}));
    expect(ui.getByRole("dialog")).toHaveTextContent("Each document has its own revision history");
    await user.keyboard("{Escape}");
    await user.click(ui.getByRole("button",{name:"Project contents"}));
    expect(await ui.findByText("Documents: 5")).toBeVisible();
    expect(ui.queryByText("Revision 5")).toBeNull();
    expect(ui.queryByRole("button",{name:"Show more"})).toBeNull();
    expect(ui.getByText("Architecture and integrations")).toBeVisible();
    expect(ui.getByText("Public · Screens and specifications")).toBeVisible();
    await user.click(ui.getByRole("button",{name:"Open brief: Portfolio test"}));
    expect(ui.container.querySelector(".react-flow")).toBeNull();
    const handoffs=ui.getByRole("region",{name:"Cross-app links"});
    expect(within(handoffs).getAllByRole("button")).toHaveLength(26);
    await user.click(within(handoffs).getByRole("button",{name:/Handoff 26/}));
    expect(ui.getByText("Evidence 26")).toBeVisible();
    await user.click(ui.getByRole("button",{name:"Previous selection"}));
    await user.click(within(ui.getByRole("region",{name:"Applications"})).getByRole("button",{name:/Public/}));
    await user.click(ui.getByRole("button",{name:/Apply/}));
    expect(ui.getByText("Choose a job")).toBeVisible();
    await user.click(ui.getByRole("button",{name:"Rules and fields"}));
    expect(ui.getByText("Active offers only")).toBeVisible();
    await user.click(ui.getByRole("button",{name:"Actions"}));
    await user.click(ui.getByRole("button",{name:/Send application/}));
    expect(ui.getByText("Application received")).toBeVisible();
    expect(ui.getByRole("button",{name:"2. Finish"})).toHaveAttribute("aria-current","step");
    await user.click(ui.getByRole("button",{name:"All applications"}));
    expect(ui.getByRole("region",{name:"Applications"})).toBeVisible();
    expect(api.state.updateCalls).toBe(0);
  });
  it("imports a separate brief, explores actual edges and saves an approved snapshot independently of subsequent edits",async()=>{
    const api=createFakeBriefApi();
    const user=userEvent.setup();
    const ui=render(<ThemeProvider defaultTheme="atrium-dark">
      <BriefModule api={api} authStatus="authenticated" connection="online" project={{id:PROJECT_ID,name:"Demo"}} locale="en"/>
    </ThemeProvider>);
    const file=new File([JSON.stringify(data)],"demo.atrium.json",{type:"application/json"});
    await user.click(await ui.findByText("Create or import a document"));
    await user.upload(await ui.findByLabelText(/Import a journey/),file);
    const create=await ui.findByRole("button",{name:"Create separate draft"});
    expect(api.state.createInputs).toHaveLength(0);
    await user.click(create);
    expect(await ui.findByAltText("Login screen")).toBeVisible();
    expect(ui.container.querySelector(".react-flow")).toBeNull();
    await user.click(ui.getByRole("button",{name:"Flow graph"}));
    await waitFor(()=>expect(ui.container.querySelector('[data-map-edge="a"] path')).not.toBeNull());
    expect(ui.container.querySelector('[data-map-node-id="error"]')).toBeNull();
    await user.click(ui.getByRole("button",{name:"All branches"}));
    await waitFor(()=>expect(ui.container.querySelector('[data-map-edge="b"] path')).not.toBeNull());
    fireEvent.click(ui.container.querySelector('[data-map-node-id="login"]')!);
    expect(ui.getByRole("heading",{name:"Login"})).toBeInTheDocument();
    await user.click(ui.getByRole("button",{name:"Previous selection"}));
    await user.click(ui.getByRole("button",{name:"Shared preview"}));
    const hotspot=ui.getByRole("button",{name:"Sign in"});
    expect(hotspot).toHaveStyle({left:"10%",top:"20%",width:"30%",height:"40%"});
    await user.click(hotspot);
    expect(ui.getByRole("heading",{name:"Login"})).toBeVisible();
    await user.click(ui.getByText("API · /login"));
    expect(ui.getByText(/POST \/api\/Login/)).toBeVisible();
    await user.click(ui.getByRole("button",{name:"HTML draft"}));
    await user.click(ui.getByRole("button",{name:"Compare"}));
    expect(ui.getAllByAltText("Login screen")).toHaveLength(2);
    const editor=ui.getByLabelText("Prototype HTML");
    fireEvent.change(editor,{target:{value:"<h1>V1</h1><script>alert(1)</script>"}});
    expect(ui.getByTitle("HTML draft")).toHaveAttribute("sandbox","");
    await user.click(ui.getByRole("button",{name:"Approve HTML for this specification"}));
    fireEvent.change(editor,{target:{value:"<h1>V2</h1>"}});
    await user.click(ui.getByRole("button",{name:"Save"}));
    await waitFor(()=>expect(api.state.updateCalls).toBe(1));
    const stored=[...api.state.briefs.values()].find(b=>b.title==="Hiring")!;
    const state=stored.workspace?.journey_designs?.[0];
    expect(state?.approved).toContain("<h1>V1</h1>");
    expect(state?.approved).not.toContain("script");
    expect(state?.draft).toBe("<h1>V2</h1>");
    expect(api.state.briefs.size).toBe(2);
    expect(api.state.committed).toBeNull();
    const all=[...api.state.briefs.values()];
    const history=api.state.revisions.get(stored.id)!;
    api.listRevisions=async(_,__,query)=>query?.cursor==="older"?
      {items:history.filter(r=>r.revision===1),has_more:false}:
      {items:history.filter(r=>r.revision===2),has_more:true,next_cursor:"older"};
    api.listBriefs=async(_,query)=>query?.cursor==="page2"?
      {items:[stored],has_more:false}:{items:all.slice(0,1),has_more:true,next_cursor:"page2"};
    await user.click(ui.getByRole("button",{name:"Project contents"}));
    await user.click(await ui.findByRole("button",{name:"Open brief: Hiring"}));
    await user.click(await ui.findByRole("button",{name:"HTML draft"}));
    expect(ui.getByLabelText("Prototype HTML")).toHaveValue("<h1>V2</h1>");
    await user.click(ui.getByRole("tab",{name:"Prototype"}));
    const frame=ui.getByTitle("Approved screens").getAttribute("src")!;
    const rendered=Buffer.from(frame.split("?p=")[1]!,"base64url").toString();
    expect(rendered).toContain("<h1>V1</h1>");
    expect(rendered).not.toContain("V2");
    await user.click(ui.getByRole("button",{name:"Classic graph editor"}));
    await user.click(await ui.findByRole("button",{name:"Show more"}));
    await waitFor(()=>expect(ui.container.querySelectorAll("[data-revision-row]")).toHaveLength(2));
  },15000);
});

describe("P10 Brief functional flow map", () => {
  it("lays out focus graphs deterministically with finite dagre coordinates", () => {
    const nodes = [{ id: "b" }, { id: "a" }, { id: "c" }];
    const edges = [
      { source: "a", target: "b" },
      { source: "a", target: "c" },
    ];
    const first = layoutFlowGraph(nodes, edges);
    clearFlowMapLayoutCache();
    const second = layoutFlowGraph([...nodes].reverse(), [...edges].reverse());
    expect([...second.positions.keys()]).toEqual([...first.positions.keys()]);
    expect(first.width).toBeGreaterThan(0);
    expect(first.height).toBeGreaterThan(0);
    for (const [id, position] of first.positions) {
      expect(Number.isFinite(position.x)).toBe(true);
      expect(Number.isFinite(position.y)).toBe(true);
      expect(second.positions.get(id)).toEqual(position);
    }
    clearFlowMapLayoutCache();
  });

  it("renders the focused hierarchy, custom kind nodes, breadcrumbs and mockup coverage", async () => {
    const { container } = renderMap();
    const map = must(container, '[data-brief-map="true"]');
    expect(map).toHaveAttribute("data-map-focus", "root");
    expect(container.querySelector('[data-brief-flowmap-empty="true"]')).toBeNull();

    await waitFor(() => {
      expect(container.querySelectorAll("[data-map-node-id]")).toHaveLength(3);
    });
    expect(nodeEl("root")).toHaveAttribute("data-map-node-role", "focus");
    expect(nodeEl("root")).toHaveTextContent("ActiJobs Portfolio");
    expect(nodeEl("root")).toHaveTextContent("Portfolio");
    expect(nodeEl("root")).toHaveTextContent("2 child nodes");
    expect(nodeEl("root")).toHaveAttribute("aria-label", expect.stringContaining("ActiJobs Portfolio"));
    expect(nodeEl("app-business")).toHaveAttribute("data-map-node-role", "child");
    expect(nodeEl("app-business")).toHaveAttribute("data-map-node-kind", "app");
    expect(nodeEl("app-business")).toHaveTextContent("Business Portal");
    expect(nodeEl("app-business")).toHaveTextContent("1 child nodes");
    expect(nodeEl("app-public")).toHaveTextContent("Public Job Board");
    expect(nodeEl("app-business")).toHaveAttribute("data-map-node-selected", "false");

    const breadcrumbs = [...container.querySelectorAll("[data-map-breadcrumb]")];
    expect(breadcrumbs).toHaveLength(1);
    expect(breadcrumbs[0]).toHaveAttribute("data-map-breadcrumb", "root");
    expect(breadcrumbs[0]).toHaveAttribute("aria-current", "page");
    expect(breadcrumbs[0]).toHaveTextContent("ActiJobs Portfolio");

    const coverage = must(container, '[data-map-coverage="true"]');
    expect(coverage).toHaveAttribute("data-coverage-linked", "4");
    expect(coverage).toHaveAttribute("data-coverage-total", "6");
    expect(coverage).toHaveAttribute("data-coverage-percent", "67");
    expect(coverage).toHaveTextContent("4 / 6 nodes with linked mockup");
    expect(coverage).toHaveTextContent("67%");
    expect(coverage).toHaveTextContent("11 Nodes");
    expect(coverage).toHaveTextContent("3 Edges");

    const up = must<HTMLButtonElement>(container, '[data-map-up="true"]');
    expect(up).toBeDisabled();
  });

  it("drills down on double-click, uses drill buttons, breadcrumbs and up one level", async () => {
    const user = userEvent.setup();
    const { container } = renderMap();

    const appBusiness = await waitForNode("app-business");
    fireEvent.doubleClick(appBusiness);
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "app-business");
    });
    await waitForNode("book-jobs");
    expect(container.querySelector('[data-map-node-id="app-public"]')).toBeNull();
    expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
      "data-map-inspector-node",
      "app-business",
    );
    expect(must(container, '[data-map-up="true"]')).not.toBeDisabled();
    expect([...container.querySelectorAll("[data-map-breadcrumb]")].map((el) => el.getAttribute("data-map-breadcrumb"))).toEqual([
      "root",
      "app-business",
    ]);

    // Drill one level deeper into the book, then use "Up one level".
    fireEvent.doubleClick(await waitForNode("book-jobs"));
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "book-jobs");
    });
    await waitForNode("page-job-detail");
    expect([...container.querySelectorAll("[data-map-breadcrumb]")].map((el) => el.getAttribute("data-map-breadcrumb"))).toEqual([
      "root",
      "app-business",
      "book-jobs",
    ]);

    await user.click(must<HTMLButtonElement>(container, '[data-map-up="true"]'));
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "app-business");
    });
    await waitForNode("book-jobs");

    // Breadcrumb jumps back to the portfolio root.
    await user.click(must<HTMLButtonElement>(container, '[data-map-breadcrumb="root"]'));
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "root");
    });
    await waitForNode("app-public");

    // Enter on a keyboard-focused React Flow node drills down as well.
    const reactFlowNode = must<HTMLElement>(container, '.react-flow__node[data-id="app-business"]');
    fireEvent.keyDown(reactFlowNode, { key: "Enter" });
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "app-business");
    });
    await waitForNode("book-jobs");
    await user.click(must<HTMLButtonElement>(container, '[data-map-breadcrumb="root"]'));
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "root");
    });
    await waitForNode("app-public");

    // The drill button on the node card works as an explicit drill-down control.
    const drillButton = must<HTMLButtonElement>(nodeEl("app-business"), '[data-map-drill="app-business"]');
    await user.click(drillButton);
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "app-business");
    });
    await waitForNode("book-jobs");
  });

  it("selects a node on click and shows sources, relations and the linked mockup iframe", async () => {
    const { container } = renderMap();
    await drillTo(container, ["app-business", "book-jobs", "page-job-detail"]);

    await waitFor(() => {
      expect(container.querySelectorAll('[data-map-node-role="child"]')).toHaveLength(3);
    });
    // The two cross-app edges from this focus show their other endpoints as external nodes.
    expect(container.querySelectorAll("[data-map-node-id]")).toHaveLength(6);
    expect(container.querySelectorAll('[data-map-node-role="external"]')).toHaveLength(2);
    expect(nodeEl("action-publish")).toHaveTextContent("Publish job");
    expect(nodeEl("rule-approval")).toHaveTextContent("Employer approval required");
    expect(nodeEl("state-draft")).toHaveTextContent("Draft state");

    // Trigger edge label and custom edge hook render when both endpoints are visible.
    await waitFor(() => {
      expect(container.querySelector('[data-map-edge="edge-trigger"]')).not.toBeNull();
    });
    expect(container.querySelector('[data-map-edge-label="edge-trigger"]')).toHaveTextContent("moves to");

    fireEvent.click(nodeEl("action-publish"));
    await waitFor(() => {
      expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
        "data-map-inspector-node",
        "action-publish",
      );
    });
    expect(nodeEl("action-publish")).toHaveAttribute("data-map-node-selected", "true");

    const inspector = must(container, '[data-map-inspector="true"]');
    expect(within(inspector).getByText("Publish job")).toBeInTheDocument();
    expect(inspector).toHaveTextContent("ActiJobs Business");
    expect(inspector).toHaveTextContent("Done");
    expect(inspector).toHaveTextContent("/business/jobs/:id/publish");
    expect(inspector).toHaveTextContent("Publishes the job listing");
    expect(inspector).toHaveTextContent("Sets status to Published and notifies the search index.");

    const sourceLink = must<HTMLAnchorElement>(inspector, '[data-map-source-link="true"]');
    expect(sourceLink).toHaveAttribute("href", "https://bookstack.example/jobs/job-detail");
    expect(sourceLink).toHaveAttribute("rel", "noopener noreferrer");
    expect(sourceLink).toHaveTextContent("https://bookstack.example/jobs/job-detail");
    expect(inspector).toHaveTextContent("BookStack: Job detail");

    expect(must(inspector, '[data-map-parent-link="page-job-detail"]')).toHaveTextContent(
      "Job Detail Page",
    );
    const outgoing = must(inspector, '[data-map-related="outgoing"] [data-map-edge-link="outgoing"]');
    expect(outgoing).toHaveAttribute("data-map-edge-target", "state-draft");
    expect(outgoing).toHaveTextContent("Draft state");
    expect(outgoing).toHaveTextContent("moves to");

    // Linked mockup iframe stays in the sandboxed atriumproto protocol pipeline.
    await waitFor(() => {
      expect(inspector.querySelector('[data-brief-mockup="true"]')).not.toBeNull();
    });
    expect(must(inspector, '[data-map-mockup="true"]')).toHaveAttribute(
      "data-map-mockup-screen",
      "screen-job-detail",
    );
    const frame = must<HTMLIFrameElement>(inspector, 'iframe[data-brief-mockup-frame="true"]');
    expect(frame).toHaveAttribute("sandbox", "allow-scripts");
    expect(frame.getAttribute("src") ?? "").toMatch(
      /^(atriumproto:\/\/|http:\/\/atriumproto\.localhost\/)/,
    );
    expect(frame.getAttribute("src") ?? "").toContain("atriumproto");
    expect(inspector.querySelector('[data-brief-mockup-highlight="action-publish"]')).not.toBeNull();

    // Clicking an outgoing edge link opens/selects the related node in the inspector.
    fireEvent.click(outgoing);
    await waitFor(() => {
      expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
        "data-map-inspector-node",
        "state-draft",
      );
    });

    // Unsafe source URLs stay plain text; only http(s) sources become links.
    fireEvent.click(must<HTMLButtonElement>(container, '[data-map-breadcrumb="root"]'));
    await waitForNode("app-business");
    fireEvent.click(nodeEl("app-business"));
    await waitFor(() => {
      expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
        "data-map-inspector-node",
        "app-business",
      );
    });
    const businessInspector = must(container, '[data-map-inspector="true"]');
    expect(
      must<HTMLAnchorElement>(businessInspector, '[data-map-source-link="true"]'),
    ).toHaveAttribute("href", "https://bookstack.example/business");
    expect(businessInspector.querySelector('a[href^="javascript"]')).toBeNull();
    expect(must(businessInspector, '[data-map-source-unsafe="true"]')).toHaveTextContent(
      "javascript:alert(1)",
    );
  });

  it("searches the full index, applies filters and opens the selected result", async () => {
    const { container } = renderMap();
    const searchInput = must<HTMLInputElement>(container, '[data-map-search="true"]');

    fireEvent.change(searchInput, { target: { value: "Publish job" } });
    await waitFor(() => {
      expect(container.querySelector('[data-map-search-results="true"]')).not.toBeNull();
    });
    const result = must<HTMLButtonElement>(container, '[data-map-result="action-publish"]');
    expect(result).toHaveTextContent("Publish job");
    expect(result).toHaveTextContent("Action");
    expect(result).toHaveTextContent("ActiJobs Business");
    expect(must(result, '[data-map-result-path="true"]')).toHaveTextContent(
      "ActiJobs Portfolio / Business Portal / Job Management / Job Detail Page / Publish job",
    );
    expect(must(container, "[data-map-result-count]")).toHaveAttribute(
      "data-map-result-count",
      "1",
    );

    fireEvent.click(result);
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute(
        "data-map-focus",
        "page-job-detail",
      );
    });
    await waitFor(() => {
      expect(nodeEl("action-publish")).toHaveAttribute("data-map-node-selected", "true");
    });
    expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
      "data-map-inspector-node",
      "action-publish",
    );
    expect(must(container, '[data-map-breadcrumb="page-job-detail"]')).toHaveAttribute(
      "aria-current",
      "page",
    );

    // Filters combine with the query over the full index.
    fireEvent.change(searchInput, { target: { value: "job" } });
    fireEvent.change(must<HTMLSelectElement>(container, '[data-map-filter="app"]'), {
      target: { value: "public" },
    });
    fireEvent.change(must<HTMLSelectElement>(container, '[data-map-filter="kind"]'), {
      target: { value: "action" },
    });
    fireEvent.change(must<HTMLSelectElement>(container, '[data-map-filter="status"]'), {
      target: { value: "planned" },
    });
    await waitFor(() => {
      const ids = [...container.querySelectorAll("[data-map-result]")].map((el) =>
        el.getAttribute("data-map-result"),
      );
      expect(ids).toEqual(["action-apply"]);
    });
    expect(must(container, '[data-map-result="action-apply"]')).toHaveTextContent("Apply for job");
    expect(
      must(container, '[data-map-result="action-apply"] [data-map-result-path="true"]'),
    ).toHaveTextContent("ActiJobs Portfolio / Public Job Board / Job Search / Search Results Page / Apply for job");

    fireEvent.change(searchInput, { target: { value: "no-such-function" } });
    await waitFor(() => {
      expect(container.querySelector('[data-map-no-results="true"]')).not.toBeNull();
    });
    expect(must(container, '[data-map-no-results="true"]')).toHaveTextContent(
      "No matching functions.",
    );
  });

  it("renders cross-app external nodes with dashed styling and no fake mockup", async () => {
    const { container } = renderMap();
    fireEvent.doubleClick(await waitForNode("app-public"));
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute("data-map-focus", "app-public");
    });
    await waitForNode("book-search");
    const external = await waitForNode("action-publish");

    expect(external).toHaveAttribute("data-map-node-role", "external");
    expect(external).toHaveAttribute("data-map-external", "true");
    expect(external).toHaveClass("border-dashed");
    expect(external).toHaveTextContent("Publish job");
    expect(external).toHaveTextContent("Cross-app link");

    await waitFor(() => {
      expect(container.querySelector('[data-map-edge="edge-cross"]')).not.toBeNull();
    });
    expect(container.querySelector('[data-map-edge="edge-cross"]')).toHaveAttribute(
      "data-map-edge-external",
      "true",
    );
    expect(container.querySelector('[data-map-edge-label="edge-cross"]')).toHaveTextContent(
      "Cross-app publish",
    );

    fireEvent.click(external);
    await waitFor(() => {
      expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
        "data-map-inspector-node",
        "action-publish",
      );
    });
    const inspector = must(container, '[data-map-inspector="true"]');
    expect(inspector).toHaveAttribute("data-map-inspector-external", "true");
    expect(must(inspector, '[data-map-external-note="true"]')).toHaveTextContent("Cross-app link");
    expect(inspector.querySelector('[data-brief-mockup]')).toBeNull();
    expect(inspector.querySelector('[data-map-mockup="true"]')).toBeNull();
    expect(inspector.querySelector("iframe")).toBeNull();
  });

  it("shows the empty state when the workspace has no spec nodes", () => {
    const { container } = renderMap({ schema_version: 2, mode: "mock" });
    const empty = must(container, '[data-brief-flowmap-empty="true"]');
    expect(empty).toHaveAttribute("data-brief-map", "true");
    expect(empty).toHaveTextContent("Functional map");
    expect(empty).toHaveTextContent(
      "Drill-down through apps, books, screens, actions, rules and states.",
    );
    expect(container.querySelector("[data-map-node-id]")).toBeNull();
  });

  it("keeps a 1500-node workspace bounded, shows hidden children and caps search results", async () => {
    const { container } = renderMap(makeLargeWorkspace(1500));
    await waitFor(() => {
      expect(container.querySelectorAll("[data-map-node-id]").length).toBeGreaterThan(0);
    });

    const renderedNodes = container.querySelectorAll("[data-map-node-id]");
    expect(renderedNodes.length).toBeLessThanOrEqual(80);
    expect(renderedNodes.length).toBe(37);
    expect(must(container, '[data-map-focus="root-large"]')).not.toBeNull();
    const hidden = must(container, '[data-map-hidden-children="1464"]');
    expect(hidden).toHaveTextContent("+1464 more nodes — drill in or use search");

    const searchInput = must<HTMLInputElement>(container, '[data-map-search="true"]');
    fireEvent.change(searchInput, { target: { value: "Function" } });
    await waitFor(() => {
      expect(container.querySelectorAll("[data-map-result]")).toHaveLength(50);
    });
    expect(must(container, "[data-map-result-count]")).toHaveAttribute(
      "data-map-result-count",
      "1500",
    );
    expect(must(container, '[data-map-search-results="true"]')).toHaveTextContent(
      "Showing 50 of 1500 nodes",
    );
    expect(container.querySelectorAll("[data-map-node-id]").length).toBe(37);

    // A deep node is found and selecting it focuses the node itself when its parent view is capped.
    fireEvent.change(searchInput, { target: { value: "Function 1499" } });
    await waitFor(() => {
      expect(container.querySelectorAll("[data-map-result]")).toHaveLength(1);
    });
    fireEvent.click(must<HTMLButtonElement>(container, '[data-map-result="node-1499"]'));
    await waitFor(() => {
      expect(must(container, '[data-brief-map="true"]')).toHaveAttribute(
        "data-map-focus",
        "node-1499",
      );
    });
    await waitForNode("node-1499");
    expect(nodeEl("node-1499")).toHaveAttribute("data-map-node-role", "focus");
    expect(nodeEl("node-1499")).toHaveAttribute("data-map-node-selected", "true");
    expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
      "data-map-inspector-node",
      "node-1499",
    );
    expect(must(container, '[data-map-inspector-title="true"]')).toHaveTextContent("Function 1499");
  });

  it("renders Czech inspector field labels for actor, trigger, outcome and tags", async () => {
    const csT: WorkspaceTranslate = (key, params) => translateBrief("cs", key, params);
    const workspace = makeFlowWorkspace();
    const publish = workspace.spec_nodes?.find((node) => node.id === "action-publish");
    if (publish) {
      publish.actor = "Zaměstnavatel";
      publish.trigger = "Kliknutí na Publikovat";
      publish.outcome = "Nabídka přejde do stavu Publikováno";
      publish.tags = ["nabídky", "publikace"];
    }
    const { container } = renderMap(workspace, csT);
    const searchInput = must<HTMLInputElement>(container, '[data-map-search="true"]');
    fireEvent.change(searchInput, { target: { value: "Publish job" } });
    await waitFor(() => {
      expect(container.querySelector('[data-map-result="action-publish"]')).not.toBeNull();
    });
    fireEvent.click(must<HTMLButtonElement>(container, '[data-map-result="action-publish"]'));
    await waitFor(() => {
      expect(must(container, '[data-map-inspector="true"]')).toHaveAttribute(
        "data-map-inspector-node",
        "action-publish",
      );
    });
    const inspector = must(container, '[data-map-inspector="true"]');
    expect(within(inspector).getByText("Aktor")).toBeInTheDocument();
    expect(within(inspector).getByText("Spouštěč")).toBeInTheDocument();
    expect(within(inspector).getByText("Výsledek")).toBeInTheDocument();
    expect(within(inspector).getByText("Štítky")).toBeInTheDocument();
    expect(within(inspector).queryByText("Actor")).toBeNull();
    expect(within(inspector).queryByText("Trigger")).toBeNull();
  });
});
