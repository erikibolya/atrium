import {
  BriefApiError,
  type BriefApi,
  type BriefDocumentView,
  type BriefLinkView,
  type BriefReviewView,
  type BriefRevisionView,
  type ConversionDraftView,
  type CreateBriefRequest,
  type CursorPage,
  type TaskView,
  type UpdateBriefRequest,
} from "../src/modules/brief";

export const PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
export const BRIEF_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
export const ACTIVE_KNOWLEDGE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20";
export const PROPOSED_KNOWLEDGE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21";
export const CAPTURE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30";

export function makeBrief(overrides: Partial<BriefDocumentView> = {}): BriefDocumentView {
  return {
    id: BRIEF_ID,
    project_id: PROJECT_ID,
    title: "Checkout brief",
    description: "# Checkout\n- keep <script>alert(1)</script> as text",
    schema_version: 1,
    revision: 1,
    status: "draft",
    graph: {
      nodes: [
        {
          id: "goal",
          kind: "goal",
          title: "Goal: checkout",
          text: "Parent goal",
          x: 0.2,
          y: 0.2,
          acceptance_criteria: [],
          dependencies: [],
        },
        {
          id: "task",
          kind: "task",
          title: "Build checkout",
          text: "Do work\n- [ ] works at 1440",
          x: 0.4,
          y: 0.5,
          acceptance_criteria: [],
          dependencies: ["goal"],
          parent_node_id: "goal",
        },
        {
          id: "sk",
          kind: "sketch",
          title: "Sketch node",
          text: "",
          x: 0.65,
          y: 0.35,
          acceptance_criteria: [],
          dependencies: [],
          sketch_id: "sketch-1",
        },
      ],
      edges: [{ id: "e1", from: "task", to: "goal", kind: "dependency", label: "" }],
    },
    sketches: [
      {
        id: "sketch-1",
        title: "Proposal sketch",
        canvas_width: 640,
        canvas_height: 480,
        shapes: [
          {
            id: "s1",
            kind: "rectangle",
            x: 0.1,
            y: 0.1,
            width: 0.3,
            height: 0.2,
            label: "Button <img src=x onerror=alert(1)>",
          },
        ],
      },
    ],
    created_at: "2026-12-15T10:00:00.000Z",
    updated_at: "2026-12-15T10:05:00.000Z",
    ...overrides,
  };
}

export function makeLinks(): BriefLinkView[] {
  return [
    {
      id: "link-active",
      brief_id: BRIEF_ID,
      revision: 1,
      kind: "knowledge_document",
      target_id: ACTIVE_KNOWLEDGE_ID,
      target_status: "active",
      target_title: "Active totals rule",
      target_excerpt: "Totals must match invoice lines",
      target_revision: 1,
      broken: false,
      created_at: "2026-12-15T10:01:00.000Z",
    },
    {
      id: "link-proposed",
      brief_id: BRIEF_ID,
      revision: 1,
      kind: "knowledge_document",
      target_id: PROPOSED_KNOWLEDGE_ID,
      target_status: "proposed",
      target_title: "Proposed guidance",
      target_excerpt: "Draft rule awaiting human approval",
      target_revision: 1,
      broken: false,
      created_at: "2026-12-15T10:02:00.000Z",
    },
    {
      id: "link-broken",
      brief_id: BRIEF_ID,
      revision: 1,
      kind: "capture",
      target_id: CAPTURE_ID,
      broken: true,
      created_at: "2026-12-15T10:03:00.000Z",
    },
  ];
}

export interface FakeBriefApi extends BriefApi {
  state: {
    briefs: Map<string, BriefDocumentView>;
    revisions: Map<string, BriefRevisionView[]>;
    links: Map<string, BriefLinkView[]>;
    reviews: Map<string, BriefReviewView[]>;
    committed: { drafts: ConversionDraftView[]; tasks: TaskView[] } | null;
    failNextUpdateConflict: boolean;
    updateCalls: number;
    addLinkCalls: string[];
    updateInputs: UpdateBriefRequest[];
    createInputs: CreateBriefRequest[];
  };
}

export function createFakeBriefApi(seed?: Partial<BriefDocumentView>): FakeBriefApi {
  const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value)) as T;
  const initial = makeBrief(seed);
  const briefs = new Map<string, BriefDocumentView>([[initial.id, initial]]);
  const revisions = new Map<string, BriefRevisionView[]>([
    [
      initial.id,
      [
        {
          brief_id: initial.id,
          project_id: PROJECT_ID,
          revision: 1,
          schema_version: 1,
          status: "draft",
          content: {
            title: initial.title,
            description: initial.description,
            graph: initial.graph,
            sketches: initial.sketches,
            ...(initial.workspace !== undefined
              ? { workspace: clone(initial.workspace) }
              : {}),
          },
          created_at: initial.created_at,
        },
      ],
    ],
  ]);
  const links = new Map<string, BriefLinkView[]>([[initial.id, makeLinks()]]);
  const reviews = new Map<string, BriefReviewView[]>([[initial.id, []]]);
  const state: FakeBriefApi["state"] = {
    briefs,
    revisions,
    links,
    reviews,
    committed: null,
    failNextUpdateConflict: false,
    updateCalls: 0,
    addLinkCalls: [],
    updateInputs: [],
    createInputs: [],
  };

  const recordRevision = (brief: BriefDocumentView) => {
    const list = revisions.get(brief.id) ?? [];
    if (!list.some((item) => item.revision === brief.revision)) {
      list.unshift({
        brief_id: brief.id,
        project_id: brief.project_id,
        revision: brief.revision,
        schema_version: brief.schema_version,
        status: brief.status,
        content: {
          title: brief.title,
          description: brief.description,
          graph: brief.graph,
          sketches: brief.sketches,
          ...(brief.workspace !== undefined
            ? { workspace: clone(brief.workspace) }
            : {}),
        },
        created_at: brief.updated_at,
      });
      revisions.set(brief.id, list);
    }
  };

  const api: FakeBriefApi = {
    state,
    async listBriefs() {
      return { items: [...briefs.values()].map(clone), has_more: false } satisfies CursorPage<BriefDocumentView>;
    },
    async createBrief(_projectId, input) {
      state.createInputs.push(clone(input));
      const id = `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${String(briefs.size + 60)}`;
      const created = makeBrief({
        id,
        title: input.title,
        description: input.description ?? "",
        graph: input.graph ?? { nodes: [], edges: [] },
        sketches: input.sketches ?? [],
        ...(input.workspace !== undefined
          ? { workspace: clone(input.workspace) }
          : {}),
        revision: 1,
        status: "draft",
      });
      briefs.set(id, created);
      recordRevision(created);
      links.set(id, []);
      reviews.set(id, []);
      return clone(created);
    },
    async getBrief(_projectId, briefId) {
      const brief = briefs.get(briefId);
      if (!brief) throw new BriefApiError(404, { code: "not_found", message: "Not found." });
      return clone(brief);
    },
    async updateBrief(_projectId, briefId, input, expectedRevision) {
      state.updateCalls += 1;
      state.updateInputs.push(clone(input));
      const brief = briefs.get(briefId);
      if (!brief) throw new BriefApiError(404, { code: "not_found", message: "Not found." });
      if (state.failNextUpdateConflict) {
        state.failNextUpdateConflict = false;
        throw new BriefApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: brief.revision + 1 },
        });
      }
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, {
          code: "revision_conflict",
          message: "Resource revision does not match.",
          details: { revision: brief.revision },
        });
      }
      const updated: BriefDocumentView = {
        ...brief,
        title: input.title ?? brief.title,
        description: input.description ?? brief.description,
        graph: input.graph ?? brief.graph,
        sketches: input.sketches ?? brief.sketches,
        ...(input.workspace !== undefined
          ? { workspace: clone(input.workspace) }
          : {}),
        revision: brief.revision + 1,
        status: brief.status === "approved" ? "draft" : brief.status,
        updated_at: "2026-12-15T11:00:00.000Z",
      };
      briefs.set(briefId, updated);
      recordRevision(updated);
      return clone(updated);
    },
    async archiveBrief(_projectId, briefId, expectedRevision) {
      const brief = briefs.get(briefId);
      if (!brief) throw new BriefApiError(404, { code: "not_found", message: "Not found." });
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, { code: "revision_conflict", message: "Conflict." });
      }
      const updated = { ...brief, archived_at: "2026-12-15T12:00:00.000Z" };
      briefs.set(briefId, updated);
      return clone(updated);
    },
    async listRevisions(_projectId, briefId) {
      return {
        items: clone(revisions.get(briefId) ?? []),
        has_more: false,
      };
    },
    async restoreRevision(_projectId, briefId, revision, expectedRevision) {
      const brief = briefs.get(briefId);
      const snapshot = (revisions.get(briefId) ?? []).find((item) => item.revision === revision);
      if (!brief || !snapshot) throw new BriefApiError(404, { code: "not_found", message: "Not found." });
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, { code: "revision_conflict", message: "Conflict." });
      }
      const updated: BriefDocumentView = {
        ...brief,
        title: snapshot.content.title,
        description: snapshot.content.description,
        graph: snapshot.content.graph,
        sketches: snapshot.content.sketches,
        ...(snapshot.content.workspace !== undefined
          ? { workspace: clone(snapshot.content.workspace) }
          : {}),
        status: "draft",
        revision: brief.revision + 1,
      };
      briefs.set(briefId, updated);
      recordRevision(updated);
      return clone(updated);
    },
    async previewConversion(_projectId, briefId, nodeIds) {
      const brief = briefs.get(briefId);
      if (!brief) throw new BriefApiError(404, { code: "not_found", message: "Not found." });
      const drafts: ConversionDraftView[] = nodeIds.map((nodeId) => {
        const node = brief.graph.nodes.find((item) => item.id === nodeId);
        return {
          node_id: nodeId,
          title: node?.title ?? nodeId,
          description: node?.text ?? "",
          kind: node?.kind === "sketch" ? "visual_task" : "implementation",
          priority: node?.kind === "goal" ? 10 : 0,
          acceptance_criteria: (node?.text ?? "")
            .split("\n")
            .filter((line) => line.startsWith("- [ ]"))
            .map((line) => line.replace("- [ ]", "").trim()),
          dependency_node_ids: node?.dependencies.filter((dep) => nodeIds.includes(dep)) ?? [],
          parent_node_id:
            node?.parent_node_id && nodeIds.includes(node.parent_node_id)
              ? node.parent_node_id
              : undefined,
          is_goal: node?.kind === "goal",
        };
      });
      return { brief_id: briefId, revision: brief.revision, drafts };
    },
    async commitConversion(_projectId, briefId, drafts, expectedRevision, idempotencyKey) {
      const brief = briefs.get(briefId);
      if (!brief) throw new BriefApiError(404, { code: "not_found", message: "Not found." });
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, { code: "revision_conflict", message: "Conflict." });
      }
      if (state.committed && idempotencyKey) {
        return {
          brief_id: briefId,
          revision: brief.revision,
          links: drafts.map((draft, index) => ({
            id: `nlink-${index}`,
            brief_id: briefId,
            revision: brief.revision,
            node_id: draft.node_id,
            task_id: state.committed!.tasks[index]?.id ?? `task-${index}`,
            created_at: "2026-12-15T11:30:00.000Z",
          })),
          tasks: state.committed.tasks,
          replayed: true,
        };
      }
      const tasks: TaskView[] = drafts.map((draft, index) => ({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f${String(index + 10)}`,
        project_id: PROJECT_ID,
        title: draft.title,
        description: draft.description,
        kind: draft.kind,
        status: "backlog",
        priority: draft.priority,
        revision: 1,
        created_at: "2026-12-15T11:30:00.000Z",
        updated_at: "2026-12-15T11:30:00.000Z",
      }));
      state.committed = { drafts: clone(drafts), tasks: clone(tasks) };
      return {
        brief_id: briefId,
        revision: brief.revision,
        links: drafts.map((draft, index) => ({
          id: `nlink-${index}`,
          brief_id: briefId,
          revision: brief.revision,
          node_id: draft.node_id,
          task_id: tasks[index]!.id,
          parent_task_id:
            draft.parent_node_id
              ? tasks[drafts.findIndex((item) => item.node_id === draft.parent_node_id)]?.id
              : undefined,
          created_at: "2026-12-15T11:30:00.000Z",
        })),
        tasks,
        replayed: false,
      };
    },
    async listLinks(_projectId, briefId) {
      return { items: clone(links.get(briefId) ?? []), has_more: false };
    },
    async addLink(_projectId, briefId, kind, targetId, expectedRevision) {
      const brief = briefs.get(briefId);
      if (!brief) throw new BriefApiError(404, { code: "not_found", message: "Not found." });
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, { code: "revision_conflict", message: "Conflict." });
      }
      state.addLinkCalls.push(`${kind}:${targetId}`);
      const link: BriefLinkView = {
        id: `link-new-${(links.get(briefId)?.length ?? 0) + 1}`,
        brief_id: briefId,
        revision: brief.revision,
        kind,
        target_id: targetId,
        target_status: kind === "knowledge_document" ? "proposed" : undefined,
        target_title: kind === "knowledge_document" ? "Newly linked proposal" : "Checkout capture",
        target_excerpt: "Linked excerpt",
        broken: false,
        created_at: "2026-12-15T11:40:00.000Z",
      };
      links.set(briefId, [...(links.get(briefId) ?? []), link]);
      return link;
    },
    async removeLink(_projectId, briefId, linkId) {
      links.set(
        briefId,
        (links.get(briefId) ?? []).filter((link) => link.id !== linkId),
      );
    },
    async submitReview(_projectId, briefId, expectedRevision, note) {
      const brief = briefs.get(briefId)!;
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, { code: "revision_conflict", message: "Conflict." });
      }
      const updated: BriefDocumentView = {
        ...brief,
        status: "in_review",
        revision: brief.revision + 1,
      };
      briefs.set(briefId, updated);
      recordRevision(updated);
      const review: BriefReviewView = {
        id: `review-${(reviews.get(briefId)?.length ?? 0) + 1}`,
        brief_id: briefId,
        project_id: brief.project_id,
        revision: updated.revision,
        action: "submitted",
        feedback: note,
        actor_account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
        created_at: "2026-12-15T11:45:00.000Z",
      };
      reviews.set(briefId, [...(reviews.get(briefId) ?? []), review]);
      return clone(updated);
    },
    async approveBrief(_projectId, briefId, expectedRevision, feedback) {
      const brief = briefs.get(briefId)!;
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, { code: "revision_conflict", message: "Conflict." });
      }
      if (brief.status !== "in_review") {
        throw new BriefApiError(409, { code: "conflict", message: "Brief must be in review." });
      }
      const updated: BriefDocumentView = {
        ...brief,
        status: "approved",
        revision: brief.revision + 1,
        approved_revision: brief.revision + 1,
        approved_at: "2026-12-15T11:50:00.000Z",
      };
      briefs.set(briefId, updated);
      recordRevision(updated);
      reviews.set(briefId, [
        ...(reviews.get(briefId) ?? []),
        {
          id: `review-${(reviews.get(briefId)?.length ?? 0) + 1}`,
          brief_id: briefId,
          project_id: brief.project_id,
          revision: updated.revision,
          action: "approved",
          feedback,
          actor_account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          created_at: "2026-12-15T11:50:00.000Z",
        },
      ]);
      return clone(updated);
    },
    async requestChanges(_projectId, briefId, expectedRevision, feedback) {
      const brief = briefs.get(briefId)!;
      if (expectedRevision !== brief.revision) {
        throw new BriefApiError(409, { code: "revision_conflict", message: "Conflict." });
      }
      const updated: BriefDocumentView = {
        ...brief,
        status: "changes_requested",
        revision: brief.revision + 1,
      };
      briefs.set(briefId, updated);
      recordRevision(updated);
      reviews.set(briefId, [
        ...(reviews.get(briefId) ?? []),
        {
          id: `review-${(reviews.get(briefId)?.length ?? 0) + 1}`,
          brief_id: briefId,
          project_id: brief.project_id,
          revision: updated.revision,
          action: "changes_requested",
          feedback,
          actor_account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          created_at: "2026-12-15T11:55:00.000Z",
        },
      ]);
      return clone(updated);
    },
    async listReviews(_projectId, briefId) {
      return { items: clone(reviews.get(briefId) ?? []), has_more: false };
    },
  };
  return api;
}
