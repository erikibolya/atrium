import { z } from "zod";
import type { CreateBriefRequest } from "./types";

const id = z.string().min(1).max(200);
const title = z.string().trim().min(1).max(600);
const text = z.string().max(32000).optional();
const frame = z.number().int().nonnegative().optional();
const node = z.object({
  id, title, kind: z.string().min(1).max(80), parent_id: id.optional(), app_key: id.optional(),
  order: frame, actor: text, summary: text, detail: text, trigger: text, reference: id.optional(),
  route: text, rules: text, fields: text, questions: text, review_note: text, html_template: text,
  main: z.array(id).max(64).optional(), frame,
  frames: z.array(z.object({ image: z.number().int().nonnegative(), label: title, html_template: text })).optional(),
  source_refs: z.array(z.object({ kind: id, label: title, url: z.string().url().startsWith("https://") })).optional(),
});
const dataModel = z.object({
  id, title,
  entities: z.array(z.object({
    id, name: title, description: text,
    columns: z.array(z.object({ id, name: title, data_type: text, primary_key: z.boolean().optional() })),
  })),
  relations: z.array(z.object({
    id, from_entity: id, to_entity: id, label: text, from_columns: z.array(id), to_columns: z.array(id).optional(),
    cardinality: z.enum(["one_to_one", "many_to_one", "many_to_many", "one_to_many"]),
  })),
});
// Allow only non-executable journey fields. Never import tasks, project IDs or HTML.
const bundle = z.object({
  title: title.max(200),
  workspace: z.object({
    schema_version: z.literal(2), mode: z.literal("existing_project"),
    overview: z.object({ summary: text, apps: z.array(z.object({ key: id, name: title })) }),
    spec_nodes: z.array(node).min(1).max(20000),
    spec_edges: z.array(z.object({ id, from: id, to: id, kind: id.max(80), label: z.string().max(600).optional(), note: text, frame,
      spot: z.array(z.number().min(0).max(100)).length(4).optional() })).max(50000),
    data_models: z.array(dataModel).optional(),
    journey_images: z.array(z.string().max(1000)),
    journey_previews: z.array(z.string().max(200000).regex(/^UklGR[A-Za-z0-9+/]+=*$/)),
  }),
});

export function parseJourney(text: string): CreateBriefRequest {
  const parsed = bundle.parse(JSON.parse(text));
  const w = parsed.workspace;
  const nodes = new Map(w.spec_nodes.map(n => [n.id, n]));
  const invalid = () => { throw new Error("Invalid journey references"); };
  if (new TextEncoder().encode(JSON.stringify(w)).length > 7 * 1024 ** 2 ||
    nodes.size !== w.spec_nodes.length || w.journey_images.length !== w.journey_previews.length ||
    new Set(w.spec_edges.map(e => e.id)).size !== w.spec_edges.length) invalid();
  for (const n of w.spec_nodes) {
    if ((n.reference && !nodes.has(n.reference)) || n.frames?.some(f => f.image >= w.journey_images.length) ||
      n.main?.some(k => nodes.get(k)?.parent_id !== n.id)) invalid();
    let parent = n.parent_id;
    for (let depth = 0; parent; depth++) {
      if (depth > 64 || !nodes.has(parent)) invalid();
      parent = nodes.get(parent)?.parent_id;
    }
  }
  for (const e of w.spec_edges) if (!nodes.has(e.from) || !nodes.has(e.to)) invalid();
  return { ...parsed, graph: { nodes: [], edges: [] }, sketches: [] };
}

/** Read the lab's literal PNG/JPEG assignments only. No HTML parser, script execution or network. */
export async function readOriginals(file: File, paths: string[]) {
  if (file.size > 200 * 1024 ** 2) throw new Error("Too large");
  const originals = new Map<string, string>();
  const allowed = new Set(paths);
  const source = await file.text();
  for (const match of source.matchAll(/^images\["([^"\r\n]+)"\]="(data:image\/(?:jpeg|png);base64,[A-Za-z0-9+/]+=*)";\r?$/gm)) {
    if (match[1] && match[2] && allowed.has(match[1])) originals.set(match[1], match[2]);
  }
  if (!paths.length || originals.size !== allowed.size) throw new Error("Wrong image set");
  return originals;
}
