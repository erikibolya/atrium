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
  /** Atrium project backing this app (sub-project for multi-app products). */
  project_id?: string;
  project_slug?: string;
  /** Brief inside the app project that owns the app-scoped workspace. */
  brief_id?: string;
  route_base?: string;
  team?: string;
  note?: string;
}

export interface BriefWorkspaceSource {
  kind: string;
  label: string;
  url?: string;
  path?: string;
  note?: string;
}

export interface BriefWorkspaceOverview {
  summary?: string;
  apps?: BriefWorkspaceApp[];
  tech_stack?: string[];
  constraints?: string[];
  sources?: BriefWorkspaceSource[];
  open_questions?: string[];
  team_notes?: string[];
  overview_note?: string;
}

export type BriefSpecNodeKind =
  | "portfolio"
  | "app"
  | "shelf"
  | "book"
  | "page"
  | "module"
  | "feature"
  | "screen"
  | "action"
  | "rule"
  | "state"
  | "api"
  | "data"
  | "decision"
  | "external"
  | "integration"
  | string;

export interface BriefWorkspaceSourceRef {
  kind: string;
  label: string;
  url?: string;
  path?: string;
  note?: string;
}

export interface BriefSpecNode {
  /** Journey states link to their underlying screen; main is the ordered happy path. */
  reference?: string;
  main?: string[];
  frame?: number;
  frames?: { image: number; label: string; html_template?: string }[];
  rules?: string;
  questions?: string;
  fields?: string;
  review_note?: string;
  html_template?: string;
  id: string;
  parent_id?: string;
  app_key?: string;
  kind: BriefSpecNodeKind;
  title: string;
  summary?: string;
  detail?: string;
  route?: string;
  actor?: string;
  trigger?: string;
  outcome?: string;
  status?: string;
  source_refs?: BriefWorkspaceSourceRef[];
  screen_id?: string;
  element_id?: string;
  tags?: string[];
  order?: number;
}

export type BriefSpecEdgeKind =
  | "hierarchy"
  | "navigation"
  | "triggers"
  | "branches_to"
  | "reads"
  | "writes"
  | "requires"
  | "returns"
  | "cross_app"
  | "related"
  | string;

export interface BriefSpecEdge {
  spot?: number[];
  note?: string;
  frame?: number;
  id: string;
  from: string;
  to: string;
  kind?: BriefSpecEdgeKind;
  label?: string;
}

export type BriefWireframeLayout =
  | "admin_shell"
  | "business_shell"
  | "public_shell"
  | "public_home"
  | "search_modal"
  | "auth"
  | "detail"
  | "form"
  | "wizard"
  | "list"
  | "dashboard"
  | "settings"
  | "pricing"
  | "modal"
  | "help"
  | "generic"
  | string;

export interface BriefWireframeTable {
  headers?: string[];
  rows?: string[][];
}

export interface BriefWireframeSection {
  id: string;
  kind: string;
  title?: string;
  text?: string;
  items?: string[];
  fields?: string[];
  actions?: string[];
  highlight?: boolean;
  table?: BriefWireframeTable;
}

export interface BriefScreenSpec {
  id: string;
  app_key: string;
  route: string;
  title: string;
  summary?: string;
  layout: BriefWireframeLayout;
  book_slug?: string;
  page_slug?: string;
  sections: BriefWireframeSection[];
  actions?: string[];
  states?: string[];
  notes?: string;
  source_refs?: BriefWorkspaceSourceRef[];
  image_refs?: string[];
  nav_key?: string;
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

export type BriefWorkspaceCardinality = "one_to_one" | "one_to_many" | "many_to_many" | "many_to_one";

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
  /** Visual sign-off is scoped to the screen state, independent of formal brief approval. */
  journey_designs?: { node_id: string; frame: number; draft?: string; approved?: string }[];
  journey_images?: string[];
  /** Private attachment UUID by journey image index. Never contains original bytes. */
  journey_original_ids?: Record<string, string>;
  /** Server-assigned source UUIDs. Several sources can use one attachment. */
  journey_original_bindings?: Record<string, string>;
  /** Derived from the scoped attachment on the server. Never trust a filename alone. */
  journey_original_sha256?: Record<string, string>;
  journey_previews?: string[];
  schema_version?: number;
  mode?: BriefWorkspaceMode;
  app_scope?: string;
  overview?: BriefWorkspaceOverview;
  steps?: BriefWorkspaceStep[];
  diagrams?: BriefWorkspaceDiagram[];
  data_models?: BriefWorkspaceDataModel[];
  prototype?: BriefWorkspacePrototype | null;
  plan?: BriefWorkspacePlan | null;
  activity?: BriefWorkspaceActivity[];
  /** v2 functional map: hierarchical nodes, cross links and linked static wireframe specs. */
  spec_nodes?: BriefSpecNode[];
  spec_edges?: BriefSpecEdge[];
  screens?: BriefScreenSpec[];
  wireframe_version?: number;
  portfolio?: {
    parent_project_id?: string;
    parent_brief_id?: string;
    note?: string;
  };
}

export interface BriefContentView {
  title: string;
  description: string;
  graph: BriefGraphView;
  sketches: BriefSketchView[];
  workspace?: BriefWorkspaceView;
}

export interface BriefDocumentView {
  is_reference?: boolean;
  is_primary?: boolean;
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

export interface BriefImageRegionView {
  id: string;
  label: string;
  note: string;
  active: boolean;
  html_selector?: string;
  x: number;
  y: number;
  width: number;
  height: number;
  pixel_x: number;
  pixel_y: number;
  pixel_width: number;
  pixel_height: number;
}

export interface BriefImageRegionInput {
  label: string;
  note?: string;
  active?: boolean;
  html_selector?: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BriefImageView {
  id: string;
  brief_id: string;
  project_id: string;
  artifact_id: string;
  sha256: string;
  filename: string;
  mime: string;
  size_bytes: number;
  width: number;
  height: number;
  title: string;
  available: boolean;
  unavailable_reason?: string;
  preview_available: boolean;
  content_url: string;
  preview_url?: string;
  regions: BriefImageRegionView[];
  revision: number;
  created_by?: string;
  created_at: string;
  updated_at: string;
}

export interface BriefImageImportResponse {
  image: BriefImageView;
  deduplicated: boolean;
}

export interface UpdateBriefImageRequest {
  title?: string;
  regions?: BriefImageRegionInput[];
  expected_revision?: number;
}

export interface BriefImageUpload {
  file: Blob;
  filename: string;
  title?: string;
  regions?: BriefImageRegionInput[];
  preview?: { file: Blob; filename: string };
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

/** Persisted Brief selection state sent when creating a linked Design study. */
export interface BriefDesignStudyState {
  selected_node_ids?: string[];
  selected_sketch_id?: string | null;
  [key: string]: unknown;
}

/** Request for creating a Design study from an exact Brief revision step. */
export interface BriefDesignStudyRequest {
  idempotencyKey?: string;
  projectId: string;
  briefId: string;
  briefRevision: number;
  nodeId: string;
  screen: string;
  state: BriefDesignStudyState;
  title?: string;
  brief?: string;
}

/** Result returned after creating a Brief-linked Design study. */
export interface BriefDesignStudyResult {
  studyId: string;
  title: string;
  state: string;
  revision: number;
  briefId: string;
  briefRevision: number;
  nodeId: string;
  screen: string;
  variantId?: string;
  /** Persisted original Brief selection for lossless return from the study. */
  selection?: BriefDesignStudyState;
  deepLink: string;
}

export type BriefDesignStudyHandler = (
  request: BriefDesignStudyRequest,
) => Promise<BriefDesignStudyResult>;

/** Target used to return from a Design study to the exact Brief step or project fallback. */
export interface BriefNavigationTarget {
  projectId?: string;
  briefId?: string;
  revision?: number;
  nodeId?: string;
  screen?: string;
  studyId?: string;
  variantId?: string;
  /** Persisted original Brief selection restored when returning from a study. */
  state?: BriefDesignStudyState;
}

export interface BriefApiErrorShape {
  code?: string;
  message?: string;
  request_id?: string;
  retryable?: boolean;
  details?: Record<string, unknown>;
}

export interface BriefTransportRequest {
  signal?: AbortSignal;
  previewBytes?: number;
  method: "GET" | "POST" | "PATCH" | "DELETE";
  path: string;
  query?: Record<string, string | number | boolean | undefined>;
  body?: unknown;
  headers?: Record<string, string>;
  /** Binary image routes return same-origin data URLs so the Tauri WebView needs no remote CSP. */
  response?: "json" | "data_url";
}

export interface BriefTransportResponse {
  status: number;
  ok: boolean;
  body: unknown;
  etag?: string | null;
}

export type BriefTransport = (request: BriefTransportRequest) => Promise<BriefTransportResponse>;

/** Wire-accurate Brief API surface injected by the shell (or test fakes). */
export interface BriefIndexEntry extends Pick<BriefDocumentView, "id" | "title" | "revision" | "status" | "updated_at"> {
  app_scope?: string;
  has_journeys: boolean;
  is_primary: boolean;
  is_reference: boolean;
}

export interface BriefApi {
  getLinkPreview?(projectId: string, link: BriefLinkView, signal: AbortSignal): Promise<Blob>;
  resolveStudyLink?(projectId: string, studyId: string): Promise<import("../studio/types").DesignStudyBriefLinkView>;
  listBriefIndex?(projectId: string, cursor?: string): Promise<CursorPage<BriefIndexEntry>>;
  classifyBrief?(projectId: string, briefId: string, input: {
    expected_revision: number; is_primary: boolean; is_reference: boolean;
  }): Promise<BriefIndexEntry>;
  listBriefs(projectId: string, query?: { status?: BriefStatus; q?: string; include_archived?: boolean; cursor?: string; limit?: number }): Promise<CursorPage<BriefDocumentView>>;
  createBrief(projectId: string, input: CreateBriefRequest): Promise<BriefDocumentView>;
  getBrief(projectId: string, briefId: string): Promise<BriefDocumentView>;
  updateBrief(projectId: string, briefId: string, input: UpdateBriefRequest, expectedRevision: number): Promise<BriefDocumentView>;
  archiveBrief(projectId: string, briefId: string, expectedRevision: number): Promise<BriefDocumentView>;
  listRevisions(projectId: string, briefId: string, query?: { cursor?: string; limit?: number }): Promise<CursorPage<BriefRevisionView>>;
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
  listBriefImages?(projectId: string, briefId: string): Promise<CursorPage<BriefImageView>>;
  importBriefImage?(
    projectId: string,
    briefId: string,
    upload: BriefImageUpload,
  ): Promise<BriefImageImportResponse>;
  updateBriefImage?(
    projectId: string,
    briefId: string,
    imageId: string,
    input: UpdateBriefImageRequest,
    expectedRevision?: number,
  ): Promise<BriefImageView>;
  /** Authenticated on-demand bytes for the selected image (content or preserved preview). */
  loadBriefImageAsset?(
    projectId: string,
    briefId: string,
    imageId: string,
    kind: "content" | "preview",
  ): Promise<string>;
}
