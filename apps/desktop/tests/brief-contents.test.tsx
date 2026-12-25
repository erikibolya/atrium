import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ThemeProvider } from "@atrium/ui";
import { BriefModule, createBriefApi } from "../src/modules/brief";
import { createFakeBriefApi, makeBrief, PROJECT_ID } from "./p8_01_brief_fakes";
import * as workspace from "../src/modules/brief/workspace";
import * as spec from "../src/modules/brief/spec";

it("clones the journey workspace only once when opening a document", async () => {
  const api = createFakeBriefApi({workspace: {schema_version:2, spec_nodes:[
    {kind:"portfolio", id:"root", title:"Map root"},
    {kind:"journey", id:"path", title:"Path", parent_id:"root"},
  ]}});
  const clone = vi.spyOn(workspace, "cloneWorkspace");
  const index = vi.spyOn(spec, "buildSpecIndex");
  render(<ThemeProvider defaultTheme="atrium-dark">
    <BriefModule api={api} authStatus="authenticated" connection="online" project={{id:PROJECT_ID,name:"Demo"}} />
  </ThemeProvider>);
  expect(await screen.findByRole("heading",{name:"Map root"})).toBeVisible();
  expect(clone).toHaveBeenCalledTimes(1);
  await userEvent.setup().click(screen.getByRole("tab",{name:"Functional map"}));
  expect(screen.getByRole("searchbox")).toBeVisible();
  expect(index).toHaveBeenCalledTimes(1);
});

it("loads ten summaries, opens only the primary, and persists classification through the API", async () => {
  const user = userEvent.setup();
  const docs = Array.from({ length: 10 }, (_, i) => makeBrief({id:`doc-${i}`,title:`Document ${i}`}));
  const api = createFakeBriefApi();
  const fetched: string[] = [];
  const entries = docs.map(({id,title,revision,status,updated_at}, i) => ({
    id,title,revision,status,updated_at,has_journeys:false,is_primary:i===8,is_reference:false,
  }));
  const transport = vi.fn(async (request: {method:string;path:string;body?:unknown;query?:{cursor?:unknown}}) => {
    const base = `/api/v1/projects/${PROJECT_ID}/briefs`;
    if (request.path === `${base}/index`) {
      return {ok:true,status:200,body:request.query?.cursor === "next"
        ? {items:entries.slice(5),has_more:false}
        : {items:entries.slice(0,5),next_cursor:"next",has_more:true}};
    }
    if (request.method === "PATCH" && request.path === `${base}/doc-0/classification`) {
      const body = request.body as {is_reference:boolean;is_primary:boolean;expected_revision:number};
      entries[0]!.is_reference = body.is_reference;
      return {ok:true,status:200,body:entries[0]};
    }
    throw new Error("Unexpected request");
  });
  const client = createBriefApi(transport);
  Object.assign(api, {
    listBriefIndex:client.listBriefIndex, classifyBrief:client.classifyBrief,
    getBrief: async (_:string,id:string) => {
      fetched.push(id);
      return docs.find(d => d.id===id)!;
    },
  });
  const view = render(<ThemeProvider defaultTheme="atrium-dark">
    <BriefModule api={api} authStatus="authenticated" connection="online" project={{id:PROJECT_ID,name:"Demo"}} canManageDocuments />
  </ThemeProvider>);
  await screen.findByLabelText("Brief graph canvas");
  expect(fetched).toEqual(["doc-8"]);
  await user.click(screen.getByRole("button",{name:"Project contents"}));
  expect(await screen.findByText("Documents: 10")).toBeVisible();
  await user.click(screen.getByRole("button",{name:"Manage documents"}));
  expect(screen.getByRole("button",{name:"Unset main document"})).toBeVisible();
  const first = within(view.container.querySelector('[data-brief-id="doc-0"]') as HTMLElement);
  await user.click(first.getByRole("button",{name:"Make reference"}));
  expect(await screen.findByText("Reference · read-only")).toBeVisible();
  expect(entries[0]!.is_reference).toBe(true);
  expect(transport).toHaveBeenCalledWith(expect.objectContaining({
    method:"PATCH",body:{expected_revision:docs[0]!.revision,is_primary:false,is_reference:true},
  }));
  await user.click(screen.getByRole("button",{name:"Open brief: Document 0"}));
  await screen.findByLabelText("Brief graph canvas");
  expect(fetched).toEqual(["doc-8","doc-0"]);
  expect(screen.getByRole("button",{name:"Save"})).toBeDisabled();
});

it("retries an interrupted index without opening a partial selection or downgrading", async () => {
  const user = userEvent.setup();
  const api = createFakeBriefApi();
  const legacy = vi.spyOn(api,"listBriefs");
  const get = vi.spyOn(api,"getBrief");
  let failed = true;
  const client = createBriefApi(async request => {
    const second = !!request.query?.cursor;
    if (second && failed) return {status:404,ok:false,body:null};
    return {status:200,ok:true,body:{
      items:[{...makeBrief(),id:second?"b":"a",title:second?"Second":"First",has_journeys:true}],
      has_more:!second,next_cursor:second?undefined:"second",
    }};
  });
  Object.assign(api,{listBriefIndex:client.listBriefIndex});
  render(<ThemeProvider defaultTheme="atrium-dark">
    <BriefModule api={api} authStatus="authenticated" connection="online" project={{id:PROJECT_ID,name:"Demo"}} />
  </ThemeProvider>);
  const retry = await screen.findByRole("button",{name:"Retry"});
  failed = false;
  await user.click(retry);
  expect(await screen.findByText("Documents: 2")).toBeVisible();
  expect(screen.getAllByRole("button",{name:/^Open brief:/})).toHaveLength(2);
  expect(get).not.toHaveBeenCalled();
  expect(legacy).not.toHaveBeenCalled();
});
