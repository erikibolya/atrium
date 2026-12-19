/** Atrium Brief shell + authoring types (P6-06 shell compat, P8-01 authoring, P8-02 links/review). */

export type BriefLocale = "en" | "cs";

export type BriefAuthStatus =
  | "loading"
  | "authenticated"
  | "signed_out"
  | "offline"
  | "keyring_unavailable"
  | "unconfigured";

export type BriefConnectionStatus = "online" | "offline" | "reconnecting" | "unknown";

export interface BriefProjectContext {
  id: string;
  name: string;
}

export type BriefNodeKind =
  | "flowchart"
  | "dependency"
  | "machine_graph"
  | "task"
  | "goal"
  | "note"
  | "decision"
  | "sketch";

export type BriefEdgeKind = "flow" | "dependency" | "transition";

export type BriefStatus = "draft" | "in_review" | "approved" | "changes_requested";

export type TaskKind = "implementation" | "design_study" | "audit" | "visual_task";

export type SketchShapeKind = "rectangle" | "ellipse" | "line" | "arrow" | "text";

export interface SketchShapeView {
  id: string;
  kind: SketchShapeKind;
  x: number;
  y: number;
  width: number;
  height: number;
  to_x?: number;
  to_y?: number;
  label: string;
}

export interface BriefSketchView {
  id: string;
  title: string;
  canvas_width: number;
  canvas_height: number;
  shapes: SketchShapeView[];
}

export interface BriefNodeView {
  id: string;
  kind: BriefNodeKind;
  title: string;
  text: string;
  x: number;
  y: number;
  acceptance_criteria: string[];
  dependencies: string[];
  parent_node_id?: string;
  sketch_id?: string;
}

export interface BriefEdgeView {
  id: string;
  from: string;
  to: string;
  kind: BriefEdgeKind;
  label: string;
}

export interface BriefGraphView {
  nodes: BriefNodeView[];
  edges: BriefEdgeView[];
}

export type BriefWorkspaceMode = "new_project" | "existing_project" | "mock";

export interface BriefWorkspaceApp {
  key: string;
  name: string;
  purpose?: string;
  tech?: string;
}

export interface BriefWorkspaceSource {
  kind: string;
  label: string;
  url?: string;
  note?: string;
}

export interface BriefWorkspaceOverview {
  summary?: string;
  apps?: BriefWorkspaceApp[];
  tech_stack?: string[];
  constraints?: string[];
  sources?: BriefWorkspaceSource[];
}

export type BriefWorkspaceStepStatus =
  | "todo"
  | "in_progress"
  | "done"
  | "partial"
  | "needs_decision";

export interface BriefWorkspaceStep {
  id: string;
  app_key?: string;
  parent_id?: string;
  title: string;
  summary?: string;
  detail?: string;
  status?: BriefWorkspaceStepStatus;
  open_questions?: string[];
  diagram_ids?: string[];
  screen_ids?: string[];
}

export type BriefWorkspaceDiagramKind =
  | "application_flow"
  | "algorithm"
  | "state_machine"
  | "dependency";

export interface BriefWorkspaceDiagramNode {
  id: string;
  kind?: string;
  title: string;
  text?: string;
  x?: number;
  y?: number;
  group?: string;
}

export interface BriefWorkspaceDiagramEdge {
  id: string;
  from: string;
  to: string;
  kind?: string;
  label?: string;
}

export interface BriefWorkspaceDiagram {
  id: string;
  title: string;
  kind?: BriefWorkspaceDiagramKind;
  description?: string;
  nodes?: BriefWorkspaceDiagramNode[];
  edges?: BriefWorkspaceDiagramEdge[];
}

export interface BriefWorkspaceColumn {
  id: string;
  name: string;
  data_type?: string;
  nullable?: boolean;
  primary_key?: boolean;
  unique?: boolean;
  default?: string | null;
  notes?: string;
}

export interface BriefWorkspaceEntity {
  id: string;
  name: string;
  description?: string;
  columns?: BriefWorkspaceColumn[];
}

export type BriefWorkspaceCardinality = "one_to_one" | "one_to_many" | "many_to_many";

export interface BriefWorkspaceRelation {
  id: string;
  from_entity: string;
  from_columns?: string[];
  to_entity: string;
  to_columns?: string[];
  cardinality?: BriefWorkspaceCardinality;
  label?: string;
}

export interface BriefWorkspaceDataModel {
  id: string;
  title: string;
  description?: string;
  entities?: BriefWorkspaceEntity[];
  relations?: BriefWorkspaceRelation[];
}

export interface BriefWorkspacePrototypeScreen {
  id: string;
  title: string;
  description?: string;
}

export interface BriefWorkspacePrototype {
  id: string;
  title: string;
  html: string;
  screens?: BriefWorkspacePrototypeScreen[];
  notes?: string;
  updated_at?: string | null;
}

export interface BriefWorkspaceMilestone {
  id: string;
  title: string;
  description?: string;
  status?: string;
  wave_ids?: string[];
}

export interface BriefWorkspaceWave {
  id: string;
  milestone_id?: string;
  title: string;
  sequence?: number;
  state?: string;
}

export interface BriefWorkspacePlanTask {
  id: string;
  wave_id: string;
  title: string;
  description?: string;
  role_key?: string;
  kind?: string;
  priority?: number;
  acceptance_criteria?: string[];
  dependency_ids?: string[];
  state?: string;
  materialized_task_id?: string | null;
}

export interface BriefWorkspacePlan {
  status?: string;
  milestones?: BriefWorkspaceMilestone[];
  waves?: BriefWorkspaceWave[];
  tasks?: BriefWorkspacePlanTask[];
}

export interface BriefWorkspaceActivity {
  id: string;
  at?: string;
  actor?: string;
  action: string;
  detail?: string;
}

/** Optional briefing/prototyping environment document stored on a Brief. */
export interface BriefWorkspaceView {
  schema_version?: number;
  mode?: BriefWorkspaceMode;
  overview?: BriefWorkspaceOverview;
  steps?: BriefWorkspaceStep[];
  diagrams?: BriefWorkspaceDiagram[];
  data_models?: BriefWorkspaceDataModel[];
  prototype?: BriefWorkspacePrototype | null;
  plan?: BriefWorkspacePlan | null;
  activity?: BriefWorkspaceActivity[];
}

export interface BriefContentView {
  title: string;
  description: string;
  graph: BriefGraphView;
  sketches: BriefSketchView[];
  workspace?: BriefWorkspaceView;
}

export interface BriefDocumentView {
  id: string;
  project_id: string;
  title: string;
  description: string;
  schema_version: number;
  revision: number;
  status: BriefStatus;
  graph: BriefGraphView;
  sketches: BriefSketchView[];
  workspace?: BriefWorkspaceView;
  created_by?: string;
  updated_by?: string;
  created_at: string;
  updated_at: string;
  approved_revision?: number;
  approved_by?: string;
  approved_at?: string;
  archived_at?: string;
}

export interface BriefRevisionView {
  brief_id: string;
  project_id: string;
  revision: number;
  schema_version: number;
  status: BriefStatus;
  content: BriefContentView;
  created_by?: string;
  created_at: string;
}

export interface CreateBriefRequest {
  title: string;
  description?: string;
  graph?: BriefGraphView;
  sketches?: BriefSketchView[];
  workspace?: BriefWorkspaceView;
}

export interface UpdateBriefRequest {
  title?: string;
  description?: string;
  graph?: BriefGraphView;
  sketches?: BriefSketchView[];
  workspace?: BriefWorkspaceView;
  expected_revision?: number;
}

export interface ConversionDraftView {
  node_id: string;
  title: string;
  description: string;
  kind: TaskKind;
  priority: number;
  role_key?: string;
  acceptance_criteria: string[];
  dependency_node_ids: string[];
  parent_node_id?: string;
  is_goal: boolean;
}

export interface ConversionPreviewResponse {
  brief_id: string;
  revision: number;
  drafts: ConversionDraftView[];
}

export interface TaskView {
  id: string;
  project_id: string;
  parent_id?: string;
  title: string;
  description?: string;
  kind: TaskKind;
  status: string;
  priority: number;
  role_key?: string;
  acceptance_criteria?: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface BriefNodeLinkView {
  id: string;
  brief_id: string;
  revision: number;
  node_id: string;
  task_id: string;
  parent_task_id?: string;
  created_at: string;
}

export interface ConversionCommitResponse {
  brief_id: string;
  revision: number;
  links: BriefNodeLinkView[];
  tasks: TaskView[];
  replayed: boolean;
}

export type BriefLinkKindView = "knowledge_document" | "capture" | "round";

export interface BriefLinkView {
  id: string;
  brief_id: string;
  revision: number;
  kind: BriefLinkKindView;
  target_id: string;
  target_status?: "proposed" | "active" | "superseded" | "rejected";
  target_title?: string;
  target_excerpt?: string;
  target_revision?: number;
  broken: boolean;
  created_by?: string;
  created_at: string;
}

export type BriefReviewActionView =
  | "submitted"
  | "approved"
  | "changes_requested"
  | "new_revision";

export interface BriefReviewView {
  id: string;
  brief_id: string;
  project_id: string;
  revision: number;
  action: BriefReviewActionView;
  feedback?: string;
  actor_account_id?: string;
  created_at: string;
}

export interface CursorPage<T> {
  items: T[];
  next_cursor?: string;
  has_more: boolean;
}

export interface BriefApiErrorShape {
  code?: string;
  message?: string;
  request_id?: string;
  retryable?: boolean;
  details?: Record<string, unknown>;
}

export interface BriefTransportRequest {
  method: "GET" | "POST" | "PATCH" | "DELETE";
  path: string;
  query?: Record<string, string | number | boolean | undefined>;
  body?: unknown;
  headers?: Record<string, string>;
}

export interface BriefTransportResponse {
  status: number;
  ok: boolean;
  body: unknown;
  etag?: string | null;
}

export type BriefTransport = (request: BriefTransportRequest) => Promise<BriefTransportResponse>;

/** Wire-accurate Brief API surface injected by the shell (or test fakes). */
export interface BriefApi {
  listBriefs(projectId: string, query?: { status?: BriefStatus; q?: string; include_archived?: boolean }): Promise<CursorPage<BriefDocumentView>>;
  createBrief(projectId: string, input: CreateBriefRequest): Promise<BriefDocumentView>;
  getBrief(projectId: string, briefId: string): Promise<BriefDocumentView>;
  updateBrief(projectId: string, briefId: string, input: UpdateBriefRequest, expectedRevision: number): Promise<BriefDocumentView>;
  archiveBrief(projectId: string, briefId: string, expectedRevision: number): Promise<BriefDocumentView>;
  listRevisions(projectId: string, briefId: string): Promise<CursorPage<BriefRevisionView>>;
  restoreRevision(projectId: string, briefId: string, revision: number, expectedRevision: number): Promise<BriefDocumentView>;
  previewConversion(projectId: string, briefId: string, nodeIds: string[]): Promise<ConversionPreviewResponse>;
  commitConversion(
    projectId: string,
    briefId: string,
    drafts: ConversionDraftView[],
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<ConversionCommitResponse>;
  listLinks(projectId: string, briefId: string): Promise<CursorPage<BriefLinkView>>;
  addLink(projectId: string, briefId: string, kind: BriefLinkKindView, targetId: string, expectedRevision: number): Promise<BriefLinkView>;
  removeLink(projectId: string, briefId: string, linkId: string): Promise<void>;
  submitReview(projectId: string, briefId: string, expectedRevision: number, note?: string): Promise<BriefDocumentView>;
  approveBrief(projectId: string, briefId: string, expectedRevision: number, feedback?: string): Promise<BriefDocumentView>;
  requestChanges(projectId: string, briefId: string, expectedRevision: number, feedback: string): Promise<BriefDocumentView>;
  listReviews(projectId: string, briefId: string): Promise<CursorPage<BriefReviewView>>;
}
