import { ancestorsOf, childrenOf, type BriefSpecIndex } from "./spec";
import type { BriefSpecEdge, BriefSpecNode } from "./types";

export type JourneyMode = "focus" | "path" | "all";

/** Navigation is explicit: sibling order alone never implies a user transition. */
export function journeyGraph(index: BriefSpecIndex, selected: BriefSpecNode, mode: JourneyMode) {
  const journey = ancestorsOf(index, selected.id).find(n => n.kind === "journey");
  const visible = new Set<string>();
  const edges: BriefSpecEdge[] = [];
  const path = journey && Array.isArray(journey.main) ? journey.main : [];
  const pathMode = !!journey && mode !== "focus";
  if (pathMode) {
    const sequence = mode === "path" ? path : childrenOf(index, journey.id).map(n => n.id);
    // Keep both neighbours for long paths and retain the whole path for numbering.
    const start = Math.max(0, Math.min(sequence.indexOf(selected.id) - 32, sequence.length - 64));
    const ids = sequence.slice(start, start + 64);
    for (const id of ids) if (index.byId.has(id)) visible.add(id);
    if (mode === "path") {
      for (let i = 1; i < ids.length; i++) {
        const from = ids[i - 1]!, to = ids[i]!;
        const match = index.outgoing.get(from)?.find(e => e.to === to);
        edges.push(match ?? { id: `next:${start+i}`, from, to, kind: "navigation" });
      }
    } else {
      for (const id of ids) {
        for (const edge of index.outgoing.get(id) ?? []) {
          if (edge.kind !== "navigation" && edge.kind !== "branches_to") continue;
          if (visible.size < 70) visible.add(edge.to);
          if (visible.has(edge.to)) edges.push(edge);
        }
      }
    }
  } else {
    visible.add(selected.id);
    for (const e of [...(index.outgoing.get(selected.id) ?? []), ...(index.incoming.get(selected.id) ?? [])]) {
      if (visible.size >= 15) break;
      if (!index.byId.has(e.from) || !index.byId.has(e.to)) continue;
      visible.add(e.from);
      visible.add(e.to);
      edges.push(e);
    }
    for (const child of childrenOf(index, selected.id)) {
      if (visible.size >= 22) break;
      if (visible.has(child.id)) continue;
      visible.add(child.id);
      edges.push({ id: `child:${child.id}`, from: selected.id, to: child.id, kind: "hierarchy" });
    }
    if (selected.parent_id && !visible.has(selected.parent_id)) {
      visible.add(selected.parent_id);
      edges.push({ id: `parent:${selected.id}`, from: selected.parent_id, to: selected.id, kind: "hierarchy" });
    }
  }
  const nodes = [...visible].map(id => index.byId.get(id)).filter((n): n is BriefSpecNode => !!n);
  return { journey, nodes, edges: edges.filter(e => index.byId.has(e.from) && index.byId.has(e.to)), path };
}
