import { createRoot } from "react-dom/client";
import { ThemeProvider } from "@atrium/ui";
import { BriefModule } from "../../src/modules/brief";
import type { BriefWorkspaceView } from "../../src/modules/brief/types";
import { BRIEF_ID, PROJECT_ID, createFakeBriefApi } from "../p8_01_brief_fakes";
import "../../src/styles.css";

const canvas = document.createElement("canvas");
canvas.width = 320;
canvas.height = 180;
const context = canvas.getContext("2d")!;
const workspace: BriefWorkspaceView = {
  schema_version: 2,
  mode: "mock",
  journey_images: Array.from({ length: 1200 }, (_, i) => `screen-${i}`),
  journey_previews: Array.from({ length: 1200 }, (_, i) => {
    context.clearRect(0, 0, canvas.width, canvas.height);
    context.fillText(`Synthetic preview ${i}`, 30, 60);
    return canvas.toDataURL("image/webp").split(",")[1]!;
  }),
  spec_nodes: [
    { id: "home", kind: "portfolio", title: "Synthetic portfolio" },
    { id: "route", parent_id: "home", kind: "journey", title: "Checkout path",
      main: Array.from({length: 12}, (_, i) => `state-${i}`) },
    ...Array.from({ length: 2998 }, (_, i) => ({
      id: `state-${i}`, kind: "state", parent_id: "route", order: i,
      title: `Screen ${i}`, status: i % 2 ? "draft" : "approved",
      summary: "Synthetic checkout and return flow", tags: ["checkout", "order"],
      frames: [0, 1].map(f => ({ image: (i * 2 + f) % 1200, label: `Preview ${i}.${f}` })),
    })),
  ],
  spec_edges: Array.from({length: 2997}, (_, i) => ({
    id: `edge-${i}`, from: `state-${i}`, to: `state-${i+1}`, kind: "navigation", label: "Continue",
  })),
};
const api = createFakeBriefApi({ workspace });
const requests: string[] = [];
Object.assign(window, {
  __TAURI_INTERNALS__: {
    invoke: async (name: string, args: { imageKey: string }) => {
      if (name !== "brief_original") throw new Error(name);
      requests.push(args.imageKey);
      return null;
    },
  },
  inspectBrief() {
    const saved = api.state.briefs.get(BRIEF_ID)!;
    const expected = structuredClone(workspace);
    expected.spec_nodes!.at(-1)!.review_note = "Keep this change";
    return { requests, revision: saved.revision, intact: JSON.stringify(expected) === JSON.stringify(saved.workspace) };
  },
});
const root = createRoot(document.getElementById("root")!);
performance.mark("open");
const observer = new MutationObserver(() => {
  const heading = document.querySelector("[data-journeys] aside h3");
  if (!heading) return;
  heading.getBoundingClientRect();
  performance.measure("opened", "open");
  observer.disconnect();
});
observer.observe(document.body, {subtree:true, childList:true});
root.render(<ThemeProvider defaultTheme="atrium-dark">
  <main className="flex h-screen min-w-0 flex-col">
    <BriefModule api={api} authStatus="authenticated" connection="online" project={{id:PROJECT_ID,name:"Synthetic"}} />
  </main>
</ThemeProvider>);
