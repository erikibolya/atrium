import type * as React from "react";

/**
 * Atrium Design (Studio) wire DTOs mirroring `crates/atrium-contracts/src/{design,renderer}.rs`
 * (snake_case wire fields preserved) plus the injectable `StudioApi` adapter surface. The shell
 * owns auth/CSRF/token injection inside the transport; this module never handles credentials and
 * never renders raw stored HTML.
 */

export type StudioLocale = "en" | "cs";
export type Metadata = Record<string, unknown>;

export interface CursorPage<T> {
  items: T[];
  next_cursor?: string;
  has_more: boolean;
}

export type GlobalRole = "owner" | "admin" | "member";
export type ProjectRole = "manager" | "member" | "viewer" | "tester";
export type ProjectStatus = "active" | "archived";
export type PrincipalKind = "session" | "pat" | "agent_token";

export interface StudioSessionView {
  account: {
    id: string;
    email: string;
    display_name: string;
    global_role: GlobalRole;
    status?: "active" | "disabled";
    revision?: number;
  };
  principal: {
    kind: PrincipalKind;
    account_id?: string;
    global_role?: GlobalRole;
    scopes: string[];
    project_ids: string[];
    read_only: boolean;
  };
  available_projects: Array<{
    id: string;
    name: string;
    slug?: string;
    status?: ProjectStatus;
    role?: ProjectRole;
  }>;
  csrf_token?: string;
  server_time?: string;
}

export interface StudioProjectView {
  id: string;
  name: string;
  slug?: string;
  description?: string;
  status: ProjectStatus;
  default_branch?: string;
  revision?: number;
  created_at?: string;
  updated_at?: string;
}

export type DesignStudyStatus =
  | "draft"
  | "brief_ready"
  | "generating"
  | "rendering"
  | "awaiting_decision"
  | "approved"
  | "rejected"
  | "failed";

export const DESIGN_STUDY_STATES = [
  "draft", "brief_approved", "generating", "rendering", "variants_ready",
  "revision_requested", "approved", "rejected", "generation_failed", "archived",
] as const;
export type DesignStudyState = (typeof DESIGN_STUDY_STATES)[number];

export type DesignRoundState =
  | "draft"
  | "brief_ready"
  | "render_requested"
  | "rendering"
  | "ready"
  | "failed"
  | "superseded";

export type DesignVariantStatus = "pending" | "ready" | "approved" | "rejected";

export type DesignVariantState = "pending" | "ready" | "approved" | "rejected" | "superseded";

export type DesignDecisionKind =
  | "approve_brief"
  | "approve_variant"
  | "reject_variant"
  | "request_revision";

export type DesignRenderJobState = "queued" | "running" | "succeeded" | "failed" | "cancelled";

export type DesignGenerationJobState =
  | "queued"
  | "running"
  | "succeeded"
  | "failed"
  | "cancelled";

export type RendererAdapter = "static-html" | "playwright-web" | "blazor-static";

/** Project snapshot on the study GET. Older servers and writes may omit it. */
export interface DesignRenderAvailability {
  adapters: RendererAdapter[];
  gate?: "loop_paused" | "outside_schedule" | "task_only" | "generation_only" | "project_inactive";
}

export type StudioFailureClass =
  | "infrastructure"
  | "task_attributable"
  | "review_rejection"
  | "configuration";

export type TaskKind = "implementation" | "design_study" | "audit" | "visual_task";
export type TaskStatus =
  | "backlog"
  | "ready"
  | "running"
  | "review"
  | "done"
  | "blocked"
  | "cancelled";

export interface Viewport {
  width: number;
  height: number;
  device_scale_factor: number;
}

export interface RenderVariantRequest {
  id: string;
  name: string;
  viewport: Viewport;
  route?: string;
  theme?: string;
}

export interface RenderLimits {
  wall_timeout_ms: number;
  cpu_seconds: number;
  memory_bytes: number;
  address_space_bytes: number;
  max_artifacts: number;
  max_artifact_bytes: number;
  max_total_artifact_bytes: number;
  max_output_bytes: number;
}

export interface AdapterDescriptor {
  name: RendererAdapter;
  version: string;
  protocol_version?: number;
}

export interface RenderArtifact {
  path?: string;
  kind?: string;
  mime?: string;
  sha256?: string;
  size_bytes?: number;
  variant_id?: string;
}

export interface RenderVariantManifest {
  id: string;
  name: string;
  viewport?: Viewport;
  route?: string;
  preview_path?: string;
  screenshot_path?: string;
  artifact_paths?: string[];
  warnings?: string[];
}

export interface RenderManifest {
  manifest_version?: number;
  request_id?: string;
  adapter?: AdapterDescriptor;
  source_commit?: string;
  generated_at?: string;
  variants?: RenderVariantManifest[];
  artifacts?: RenderArtifact[];
  warnings?: string[];
  metadata?: Metadata;
}

export interface DesignStudyDetailView {
  id: string;
  project_id: string;
  task_id?: string;
  title: string;
  brief?: string;
  status: DesignStudyStatus;
  state: DesignStudyState;
  selected_variant_id?: string;
  brief_approved_by?: string;
  brief_approved_at?: string;
  active_round_id?: string;
  /** Latest design generation job id. */
  generation_job_id?: string;
  /** Latest design generation job state. */
  generation_state?: DesignGenerationJobState;
  /** Latest generation failure class. */
  generation_failure_class?: StudioFailureClass;
  /** Latest generation failure code. */
  generation_failure_code?: string;
  /** Latest generation redacted failure message. */
  generation_failure_message?: string;
  /** True when the latest generation failure may be retried. */
  generation_retryable?: boolean;
  render_availability?: DesignRenderAvailability;
  created_by: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export type DesignBriefLinkTargetState =
  | "available"
  | "revision_changed"
  | "node_removed"
  | "target_missing";

/** Persisted/resolved origin link from a Design study back to an exact Brief step. */
export interface DesignStudyBriefLinkView {
  study_id: string;
  project_id: string;
  brief_id: string;
  brief_revision: number;
  node_id: string;
  screen: string;
  state: Metadata;
  variant_id?: string;
  current_brief_revision?: number;
  brief_title?: string;
  node_title?: string;
  revision_changed: boolean;
  node_present_at_revision: boolean;
  node_present_current: boolean;
  broken: boolean;
  target_available: boolean;
  target_state: DesignBriefLinkTargetState;
}

/** `POST .../briefs/{brief_id}/design-studies` body. */
export interface CreateBriefDesignStudyRequest {
  brief_revision: number;
  node_id: string;
  screen?: string;
  state?: Metadata;
  title?: string;
  brief?: string;
}

export interface CreateBriefDesignStudyResponse {
  study: DesignStudyDetailView;
  brief_link: DesignStudyBriefLinkView;
}

/** Navigation target used to return from a study to its Brief step (or project fallback). */
export interface StudioBriefNavigationTarget {
  projectId: string;
  briefId?: string;
  revision?: number;
  nodeId?: string;
  screen?: string;
  studyId?: string;
  variantId?: string;
  /** Persisted original Brief selection state restored on return. */
  state?: Metadata;
}

export interface DesignStudyActivityView {
  study_id: string;
  title: string;
  status: DesignStudyStatus;
  /** Includes decoupled lifecycle states `generating`/`generation_failed`. */
  state: DesignStudyState | "generating" | "generation_failed";
  revision: number;
  updated_at: string;
  active_round_id?: string;
  latest_job_id?: string;
  latest_job_state?: DesignRenderJobState;
  failure_code?: string;
  failure_class?: string;
  retryable: boolean;
  generating: boolean;
  rendering: boolean;
  awaiting_decision: boolean;
  failed: boolean;
  variant_count: number;
  new_variants_ready: number;
  pending_variants: number;
  approved_variants: number;
  rejected_variants: number;
}

export interface DesignStudioActivityCounts {
  total: number;
  brief_ready: number;
  generating: number;
  rendering: number;
  awaiting_decision: number;
  approved: number;
  rejected: number;
  failed: number;
  new_variants_ready: number;
}

export interface DesignStudioActivityView {
  project_id: string;
  generated_at: string;
  counts: DesignStudioActivityCounts;
  studies: DesignStudyActivityView[];
}

export interface DesignRoundView {
  id: string;
  study_id: string;
  round_number: number;
  previous_round_id?: string;
  brief_snapshot: string;
  adapter: RendererAdapter;
  adapter_config?: Metadata;
  source_ref?: string;
  source_commit?: string;
  state: DesignRoundState;
  created_at: string;
  updated_at: string;
}

export interface DesignVariantDetailView {
  id: string;
  /** Rebuilding a preview changes the variant independently of the study. */
  revision?: number;
  study_id: string;
  round_id: string;
  variant_key: string;
  name: string;
  viewport: Viewport;
  route?: string;
  theme?: string;
  position: number;
  status: DesignVariantStatus;
  state: DesignVariantState;
  manifest?: RenderManifest | null;
  renderer_adapter?: RendererAdapter | null;
  renderer_version?: string | null;
  manifest_artifact_id?: string | null;
  preview_artifact_id?: string | null;
  screenshot_artifact_id?: string | null;
  warnings: string[];
  metadata: Metadata;
  created_at: string;
  updated_at: string;
}

export interface DesignCommentView {
  id: string;
  study_id: string;
  round_id?: string;
  variant_id?: string;
  author_account_id: string;
  body: string;
  resolved: boolean;
  created_at: string;
  updated_at: string;
}

export interface DesignDecisionDetailView {
  id: string;
  study_id: string;
  round_id?: string;
  variant_id?: string;
  decision: DesignDecisionKind;
  verdict: string;
  decided_by: string;
  decided_via: string;
  feedback?: string;
  implementation_task_id?: string;
  policy_snapshot?: Metadata;
  created_at: string;
}

export interface DesignDecisionResponse {
  decision: DesignDecisionDetailView;
  study: DesignStudyDetailView;
  variant?: DesignVariantDetailView;
  implementation_task_id?: string;
}

export interface DesignRenderJobView {
  id: string;
  project_id: string;
  study_id: string;
  round_id: string;
  task_id: string;
  command_id?: string;
  idempotency_key: string;
  request_id: string;
  adapter: RendererAdapter;
  adapter_config?: Metadata;
  source_commit?: string;
  source_ref?: string;
  variants: RenderVariantRequest[];
  limits?: RenderLimits;
  output_prefix?: string;
  state: DesignRenderJobState;
  attempt: number;
  infrastructure_attempts: number;
  task_attempts: number;
  failure_class?: StudioFailureClass;
  failure_code?: string;
  failure_message?: string;
  retryable: boolean;
  result_manifest?: RenderManifest;
  warnings: string[];
  adapter_versions: Metadata[];
  artifact_refs: Metadata[];
  created_by: string;
  created_at: string;
  started_at?: string;
  finished_at?: string;
  updated_at: string;
}

export interface RequestDesignRenderResponse {
  job: DesignRenderJobView;
  study: DesignStudyDetailView;
  replayed: boolean;
}

/** Design generation job view (`/design/studies/{study_id}/generations...`). */
export interface DesignGenerationJobView {
  id: string;
  project_id: string;
  study_id: string;
  round_id: string;
  task_id?: string;
  command_id?: string;
  idempotency_key: string;
  plan_hash: string;
  request_id: string;
  source_ref?: string;
  source_commit?: string;
  isolated_ref?: string;
  isolated_commit?: string;
  variants: RenderVariantRequest[];
  limits?: RenderLimits;
  output_prefix?: string;
  state: DesignGenerationJobState;
  attempt: number;
  infrastructure_attempts: number;
  task_attempts: number;
  failure_class?: StudioFailureClass;
  failure_code?: string;
  failure_message?: string;
  retryable: boolean;
  result_manifest?: RenderManifest;
  warnings: string[];
  adapter_versions: Metadata[];
  artifact_refs: Metadata[];
  metadata: Metadata;
  created_by: string;
  created_at: string;
  started_at?: string;
  finished_at?: string;
  updated_at: string;
}

/** `POST .../design/studies/{study_id}/generations` body (2-3 candidate variants). */
export interface RequestDesignGenerationRequest {
  variant_count?: 2 | 3;
  expected_revision?: number;
}

/** Design generation request/retry/cancel response. */
export interface DesignGenerationResponse {
  job: DesignGenerationJobView;
  study: DesignStudyDetailView;
  replayed: boolean;
}

export interface DesignHandoffReferenceView {
  role: string;
  artifact_id: string;
  sha256: string;
  mime: string;
  size_bytes: number;
  kind?: string;
}

export interface DesignHandoffView {
  id: string;
  project_id: string;
  study_id: string;
  variant_id: string;
  decision_id: string;
  implementation_task_id: string;
  idempotency_key: string;
  pending_rebuild: boolean;
  references: DesignHandoffReferenceView[];
  created_by: string;
  created_at: string;
}

export interface StudioTaskView {
  id: string;
  project_id: string;
  pending_approver_id?: string | null;
  parent_id?: string;
  title: string;
  description?: string;
  kind: TaskKind;
  status: TaskStatus;
  priority: number;
  role_key?: string;
  acceptance_criteria?: string;
  retry_guidance?: string;
  attempts_used?: number;
  max_attempts?: number;
  infrastructure_attempts?: number;
  same_signature_streak?: number;
  needs_attention_reason?: string;
  branch_name?: string;
  created_by?: string;
  updated_by?: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface CreateDesignHandoffResponse {
  handoff: DesignHandoffView;
  implementation_task: StudioTaskView;
  replayed: boolean;
}

/**
 * `POST /api/v1/projects/{project_id}/design/studies` body. Creation auto-approves the brief
 * and queues deterministic automatic generation (2-3 candidate variants); no DesignStudy task
 * row is created and no manual Approve brief click is required.
 */
export interface CreateDesignStudyRequest {
  source_capture?: { capture_id: string; round_id: string };
  title: string;
  brief: string;
}

export interface UpdateDesignBriefRequest {
  title?: string;
  brief?: string | null;
  expected_revision?: number;
}

export interface RequestDesignRenderRequest {
  adapter: RendererAdapter;
  adapter_config?: Metadata;
  source_commit?: string;
  source_ref?: string;
  variants: RenderVariantRequest[];
  limits?: RenderLimits;
  output_prefix?: string;
  expected_revision?: number;
}

export interface CreateDesignDecisionRequest {
  decision: DesignDecisionKind;
  variant_id?: string;
  expected_variant_revision?: number;
  feedback?: string;
  expected_revision?: number;
}

export type VariantDecisionKind = Exclude<DesignDecisionKind, "approve_brief">;

export interface VariantDecisionRequest {
  decision: VariantDecisionKind;
  expected_variant_revision?: number;
  feedback?: string;
  expected_revision?: number;
}

export interface CreateDesignCommentRequest {
  round_id?: string;
  variant_id?: string;
  body: string;
}

export interface CreateDesignHandoffRequest {
  variant_id?: string;
  decision_id?: string;
  title?: string;
  description?: string;
  acceptance_criteria?: string;
  expected_revision?: number;
}

export interface StudioValidationIssue {
  location?: string;
  path?: string;
  code: string;
  message: string;
}

export interface StudioApiErrorShape {
  code: string;
  message: string;
  request_id?: string;
  retryable?: boolean;
  details?: unknown;
}

/** Typed API error matching the CONTRACTS §2 error envelope (never contains credentials). */
export class StudioApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId?: string;
  readonly retryable: boolean;
  readonly details?: unknown;

  constructor(status: number, error: Partial<StudioApiErrorShape> | null | undefined) {
    super(error?.message ?? `Request failed with status ${status}.`);
    this.name = "StudioApiError";
    this.status = status;
    this.code = error?.code ?? "unknown_error";
    this.requestId = error?.request_id;
    this.retryable = error?.retryable ?? (status === 429 || status >= 500 || status === 0);
    this.details = error?.details;
  }

  get issues(): StudioValidationIssue[] {
    const details = this.details;
    if (!details || typeof details !== "object") return [];
    const issues = (details as { issues?: unknown }).issues;
    if (!Array.isArray(issues)) return [];
    return issues.filter(
      (issue): issue is StudioValidationIssue =>
        Boolean(issue) && typeof issue === "object" && typeof (issue as { code?: unknown }).code === "string",
    );
  }

  /** Current server revision from `revision_conflict` details (`details.revision`). */
  get revision(): number | undefined {
    const details = this.details;
    if (!details || typeof details !== "object") return undefined;
    const revision = (details as { revision?: unknown }).revision;
    return typeof revision === "number" ? revision : undefined;
  }

  get retryAfterMs(): number | undefined {
    const details = this.details;
    if (!details || typeof details !== "object") return undefined;
    const retryAfter = (details as { retry_after_ms?: unknown }).retry_after_ms;
    return typeof retryAfter === "number" ? retryAfter : undefined;
  }
}

export type StudioHttpMethod = "GET" | "POST" | "PATCH" | "PUT" | "DELETE";

export interface StudioTransportRequest {
  method: StudioHttpMethod;
  path: string;
  query?: Record<string, string | number | boolean | string[] | undefined>;
  body?: unknown;
  ifMatch?: string;
  idempotencyKey?: string;
  headers?: Record<string, string>;
  signal?: AbortSignal;
}

export interface StudioTransportResponse {
  status: number;
  ok: boolean;
  body: unknown;
  etag?: string;
  headers?: Record<string, string>;
}

export type PreviewLoader = (path: string, mode: "preview" | "screenshot", artifacts?: unknown) => Promise<Blob>;

export interface StudioTransport {
  (request: StudioTransportRequest): Promise<StudioTransportResponse>;
  loadPreview?: PreviewLoader;
  /** A native shell with a restricted frame-src can still manage a server session. */
  allowLiveFrame?: boolean;
}

export interface StudioStudySnapshot {
  study: DesignStudyDetailView;
  revision: number;
  etag?: string;
}

export interface StudioPreviewContext {
  projectId: string;
  studyId: string;
  variantId: string;
  /** Optional preview artifact id (P4-07 descriptor linkage). */
  previewArtifactId?: string;
  /** Optional screenshot artifact id (served via `/api/v1/artifacts/{id}/preview`). */
  screenshotArtifactId?: string;
}

export interface StudioRebuildResponse {
  requested: boolean;
  status?: string;
  job_id?: string;
  message?: string;
  replayed?: boolean;
}

export interface StudioPreviewDescriptorArtifact {
  role?: string;
  artifact_id?: string;
  state?: string;
  mime?: string;
  preview_url?: string;
}

export interface StudioPreviewRebuildSummary {
  id?: string;
  state?: string;
  command_id?: string | null;
  design_render_job_id?: string | null;
  attempt?: number;
  max_attempts?: number;
  retryable?: boolean;
  failure_code?: string;
  failure_message?: string;
}

/** P4-07 preview descriptor (availability/health state + latest rebuild summary). */
export interface StudioPreviewDescriptor {
  state?: string;
  preview_url?: string;
  artifacts?: StudioPreviewDescriptorArtifact[];
  latest_rebuild?: StudioPreviewRebuildSummary | null;
  preview_origin?: string;
  handoff_pending_rebuild?: boolean;
}

export type StudioLivePreviewStatus =
  | "starting"
  | "ready"
  | "failed"
  | "stop_failed"
  | "stopped";

/** P9-10 bounded live-preview session metadata (never contains tokens or host paths). */
export interface StudioLivePreviewSession {
  id: string;
  study_id: string;
  variant_id: string;
  status: StudioLivePreviewStatus;
  started_at: string;
  expires_at: string;
  stopped_at?: string;
  last_error?: string;
  /** Per-session signed live-preview proxy URL when the proxy is enabled. */
  preview_url?: string;
}

/** P9-10 live-preview status (disabled by default; latest session history when present). */
export interface StudioLivePreviewStatusView {
  enabled: boolean;
  session?: StudioLivePreviewSession;
}

export interface StudioListStudiesQuery {
  limit?: number;
  cursor?: string;
  status?: DesignStudyStatus;
  q?: string;
}

export interface StudioApi {
  getSession(): Promise<StudioSessionView>;
  listProjects(): Promise<StudioProjectView[]>;
  /** Authoritative Design Studio activity rail projection for one project. */
  getActivity(projectId: string): Promise<DesignStudioActivityView>;
  listStudies(
    projectId: string,
    query?: StudioListStudiesQuery,
  ): Promise<CursorPage<DesignStudyDetailView>>;
  createStudy(
    projectId: string,
    input: CreateDesignStudyRequest,
    idempotencyKey?: string,
  ): Promise<StudioStudySnapshot>;
  /** Creates a study from an exact Brief revision node and persists the origin link. */
  createStudyFromBrief?(
    projectId: string,
    briefId: string,
    input: CreateBriefDesignStudyRequest,
    idempotencyKey?: string,
  ): Promise<CreateBriefDesignStudyResponse>;
  /** Resolves the persisted Brief origin link for a study (null when none/404). */
  getBriefLink?(
    projectId: string,
    studyId: string,
  ): Promise<DesignStudyBriefLinkView | null>;
  getStudy(projectId: string, studyId: string): Promise<StudioStudySnapshot>;
  updateBrief(
    projectId: string,
    studyId: string,
    input: Pick<UpdateDesignBriefRequest, "title" | "brief">,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<StudioStudySnapshot>;
  listRounds(projectId: string, studyId: string): Promise<DesignRoundView[]>;
  listVariants(projectId: string, studyId: string): Promise<DesignVariantDetailView[]>;
  listDecisions(projectId: string, studyId: string): Promise<DesignDecisionDetailView[]>;
  createDecision(
    projectId: string,
    studyId: string,
    input: CreateDesignDecisionRequest,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<DesignDecisionResponse>;
  createVariantDecision(
    projectId: string,
    studyId: string,
    variantId: string,
    input: VariantDecisionRequest,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<DesignDecisionResponse>;
  listRenderJobs(projectId: string, studyId: string): Promise<DesignRenderJobView[]>;
  getRenderJob(projectId: string, studyId: string, jobId: string): Promise<DesignRenderJobView>;
  /** Lists automatic/explicit AI generation jobs for a study (newest first). */
  listGenerationJobs(projectId: string, studyId: string): Promise<DesignGenerationJobView[]>;
  /** Authorize one queued preview for a bounded window without admitting any other work. */
  runOnlyGeneration(projectId: string, jobId: string, studyRevision: number, loopRevision: number): Promise<void>;
  /** Fetches one generation job snapshot. */
  getGenerationJob(
    projectId: string,
    studyId: string,
    jobId: string,
  ): Promise<DesignGenerationJobView>;
  /** Requests deterministic AI generation (2-3 candidate variants) for a study. */
  requestGeneration(
    projectId: string,
    studyId: string,
    input: RequestDesignGenerationRequest,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<DesignGenerationResponse>;
  /** Retries a retryable failed generation job. */
  retryGeneration(
    projectId: string,
    studyId: string,
    jobId: string,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<DesignGenerationResponse>;
  requestRender(
    projectId: string,
    studyId: string,
    input: RequestDesignRenderRequest,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<RequestDesignRenderResponse>;
  retryRender(
    projectId: string,
    studyId: string,
    jobId: string,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<RequestDesignRenderResponse>;
  listComments(projectId: string, studyId: string): Promise<DesignCommentView[]>;
  createComment(
    projectId: string,
    studyId: string,
    input: CreateDesignCommentRequest,
    idempotencyKey?: string,
  ): Promise<DesignCommentView>;
  getHandoff(projectId: string, studyId: string): Promise<CreateDesignHandoffResponse | null>;
  createHandoff(
    projectId: string,
    studyId: string,
    input: CreateDesignHandoffRequest,
    expectedRevision: number,
    idempotencyKey?: string,
  ): Promise<CreateDesignHandoffResponse>;
  /** P4-07 sanitized preview URL for the variant (never raw artifact HTML). */
  loadPreview?: PreviewLoader;
  variantPreviewUrl(ctx: StudioPreviewContext): string | null;
  /** P4-07 sanitized screenshot URL for the variant. */
  variantScreenshotUrl(ctx: StudioPreviewContext): string | null;
  /** Optional P4-07 rebuild/recovery request; absent when the shell disables the seam. */
  requestRebuild?(
    projectId: string,
    studyId: string,
    variantId: string,
    expectedRevision?: number,
    idempotencyKey?: string,
  ): Promise<StudioRebuildResponse>;
  /** Optional P4-07 preview descriptor probe for missing/corrupt/expired artifact states. */
  getPreviewDescriptor?(
    projectId: string,
    studyId: string,
    variantId: string,
  ): Promise<StudioPreviewDescriptor | null>;
  allowLiveFrame?: boolean;
  /** Optional P9-10 bounded live-preview status/control surface. */
  getLivePreview?(
    projectId: string,
    studyId: string,
  ): Promise<StudioLivePreviewStatusView>;
  startLivePreview?(
    projectId: string,
    studyId: string,
    variantId: string,
  ): Promise<StudioLivePreviewStatusView>;
  stopLivePreview?(
    projectId: string,
    studyId: string,
  ): Promise<StudioLivePreviewStatusView>;
}

/** Injected shell runtime context (navigation, session/projects, theme-agnostic). */
export interface StudioRuntimeContext {
  /** The enclosing window already provides project selection and protects unsaved work. */
  projectSelectionInShell?: boolean;
  /** Opens this project's role settings in place. Null means the account cannot manage roles. */
  configureDesigner?: (() => void) | null;
  onSelectProject?: (projectId: string) => void;
  /** The shell asks before discarding an unfinished study during navigation. */
  onDraftDirtyChange?: (dirty: boolean) => void;
  /** Preloaded session; when omitted the module loads `/api/v1/auth/session` via the API. */
  session?: StudioSessionView | null;
  /** Preloaded visible projects; when omitted the module loads `/api/v1/projects`. */
  projects?: StudioProjectView[];
  locale?: StudioLocale;
  /** Open a task in Hub (task detail / implementation handoff link). */
  openTask?: (taskId: string, projectId?: string) => void;
  /** Return to the exact originating Brief step or safe project content fallback. */
  openBrief?: (target: StudioBriefNavigationTarget) => void;
  /** Navigate shell/window module (e.g. `hub` or `design`). */
  openModule?: (
    module: "hub" | "design",
    context?: { projectId?: string; taskId?: string },
  ) => void;
  /** Open an http/https URL in the system browser after scheme validation. */
  openExternal?: (url: string) => void;
  /**
   * Optional live event subscription bridged from the shell SSE/reconciliation client.
   * Design events matching the open study refresh authoritative snapshots silently.
   */
  subscribeEvents?: (listener: (event: StudioRealtimeEvent) => void) => () => void;
  connectionSlot?: React.ReactNode;
}

/** Minimal realtime event shape consumed by Studio (mirrors the project/account event envelope). */
export interface StudioRealtimeEvent {
  id?: string;
  type: string;
  project_id?: string | null;
  occurred_at?: string;
  resource?: {
    kind: string;
    id: string;
    revision?: number;
  };
  payload?: Record<string, unknown>;
}

/** Injectable theme wrapper for the Studio subtree. */
export interface StudioThemeContext {
  /** Controlled theme preference (built-in id, custom theme id, or `"system"`). */
  preference?: string;
  customThemes?: readonly unknown[];
  /** Custom provider injected by the shell (takes precedence over `preference`). */
  provider?: React.ComponentType<{ children: React.ReactNode }>;
}

/** Props passed to an injected P5-06 `VisualProofCompare` component. */
export interface StudioVisualProofContext {
  projectId: string;
  studyId: string;
  taskId?: string;
  variantId?: string;
  implementationTaskId?: string;
  implementationTaskRevision?: number;
  locale: StudioLocale;
  onOpenTask?: (taskId: string, projectId?: string) => void;
}

export type StudioVisualProofComponent = React.ComponentType<StudioVisualProofContext>;
