import {
  StudioApiError,
  type CreateDesignCommentRequest,
  type CreateDesignDecisionRequest,
  type CreateDesignHandoffRequest,
  type CreateDesignHandoffResponse,
  type CreateBriefDesignStudyResponse,
  type CreateDesignStudyRequest,
  type CursorPage,
  type DesignStudyBriefLinkView,
  type DesignCommentView,
  type DesignDecisionDetailView,
  type DesignDecisionResponse,
  type DesignGenerationJobView,
  type DesignGenerationResponse,
  type DesignHandoffView,
  type DesignRenderJobView,
  type DesignRoundView,
  type DesignStudyDetailView,
  type DesignVariantDetailView,
  type RequestDesignGenerationRequest,
  type RequestDesignRenderRequest,
  type RequestDesignRenderResponse,
  type StudioApi,
  type StudioListStudiesQuery,
  type StudioLivePreviewStatusView,
  type StudioPreviewContext,
  type StudioProjectView,
  type StudioRebuildResponse,
  type StudioSessionView,
  type StudioStudySnapshot,
  type StudioTaskView,
  type UpdateDesignBriefRequest,
  type VariantDecisionRequest,
} from "../src/modules/studio/types";

export const STUDIO_PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
export const STUDIO_STUDY_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01";
export const STUDIO_TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
export const STUDIO_ROUND1_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f10";
export const STUDIO_ROUND2_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f11";
export const STUDIO_VARIANT_A_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f20";
export const STUDIO_VARIANT_B_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f21";
export const STUDIO_VARIANT_C_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f22";
export const STUDIO_JOB_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f30";
export const STUDIO_JOB2_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f31";
export const STUDIO_GENERATION_JOB_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f32";
export const STUDIO_DECISION_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f40";
export const STUDIO_COMMENT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f50";
export const STUDIO_HANDOFF_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f60";
export const STUDIO_IMPL_TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f61";
export const STUDIO_ACCOUNT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99";
export const STUDIO_PREVIEW_ARTIFACT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f70";
export const STUDIO_SCREENSHOT_ARTIFACT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f71";
export const STUDIO_MANIFEST_ARTIFACT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f72";

const FIXED_NOW = "2026-12-16T10:00:00.000Z";

export function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function makeStudioSession(overrides: Partial<StudioSessionView> = {}): StudioSessionView {
  const base: StudioSessionView = {
    account: {
      id: STUDIO_ACCOUNT_ID,
      email: "erik@example.test",
      display_name: "Erik Tester",
      global_role: "member",
      status: "active",
      revision: 1,
    },
    principal: {
      kind: "session",
      account_id: STUDIO_ACCOUNT_ID,
      global_role: "member",
      scopes: [],
      project_ids: [],
      read_only: false,
    },
    available_projects: [
      {
        id: STUDIO_PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "member",
      },
    ],
    csrf_token: "csrf-studio-token",
    server_time: FIXED_NOW,
  };
  return {
    ...base,
    ...overrides,
    account: { ...base.account, ...(overrides.account ?? {}) },
    principal: { ...base.principal, ...(overrides.principal ?? {}) },
    available_projects: overrides.available_projects ?? base.available_projects,
  };
}

export function makeStudioProject(overrides: Partial<StudioProjectView> = {}): StudioProjectView {
  return {
    id: STUDIO_PROJECT_ID,
    name: "Checkout Revamp",
    slug: "checkout-revamp",
    description: "Storefront checkout work.",
    status: "active",
    default_branch: "dev",
    revision: 3,
    created_at: "2026-12-15T10:00:00.000Z",
    updated_at: "2026-12-15T11:00:00.000Z",
    ...overrides,
  };
}

export function makeStudy(overrides: Partial<DesignStudyDetailView> = {}): DesignStudyDetailView {
  return {
    id: STUDIO_STUDY_ID,
    project_id: STUDIO_PROJECT_ID,
    title: "Checkout redesign",
    brief: "Clarify order totals and simplify the payment step.",
    status: "awaiting_decision",
    state: "variants_ready",
    brief_approved_by: STUDIO_ACCOUNT_ID,
    brief_approved_at: "2026-12-15T12:00:00.000Z",
    active_round_id: STUDIO_ROUND1_ID,
    created_by: STUDIO_ACCOUNT_ID,
    revision: 5,
    created_at: "2026-12-15T11:00:00.000Z",
    updated_at: "2026-12-15T13:00:00.000Z",
    ...overrides,
  };
}

export function makeRound(overrides: Partial<DesignRoundView> = {}): DesignRoundView {
  return {
    id: STUDIO_ROUND1_ID,
    study_id: STUDIO_STUDY_ID,
    round_number: 1,
    brief_snapshot: "Clarify order totals and simplify the payment step.",
    adapter: "playwright-web",
    adapter_config: {},
    source_ref: "dev",
    source_commit: "abcdef1234567890abcdef1234567890abcdef12",
    state: "ready",
    created_at: "2026-12-15T11:00:00.000Z",
    updated_at: "2026-12-15T13:00:00.000Z",
    ...overrides,
  };
}

export function makeVariant(overrides: Partial<DesignVariantDetailView> = {}): DesignVariantDetailView {
  return {
    id: STUDIO_VARIANT_A_ID,
    study_id: STUDIO_STUDY_ID,
    round_id: STUDIO_ROUND1_ID,
    variant_key: "desktop",
    name: "Desktop 1440",
    viewport: { width: 1440, height: 900, device_scale_factor: 1 },
    route: "/",
    theme: "light",
    position: 0,
    status: "ready",
    state: "ready",
    manifest: {
      manifest_version: 1,
      request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f80",
      adapter: { name: "playwright-web", version: "1.2.0", protocol_version: 1 },
      source_commit: "abcdef1234567890abcdef1234567890abcdef12",
      generated_at: "2026-12-15T12:30:00.000Z",
      variants: [],
      artifacts: [],
      warnings: [],
      metadata: {},
    },
    renderer_adapter: "playwright-web",
    renderer_version: "1.2.0",
    manifest_artifact_id: STUDIO_MANIFEST_ARTIFACT_ID,
    preview_artifact_id: STUDIO_PREVIEW_ARTIFACT_ID,
    screenshot_artifact_id: STUDIO_SCREENSHOT_ARTIFACT_ID,
    warnings: [],
    metadata: {
      artifacts: [
        {
          role: "preview",
          artifact_id: STUDIO_PREVIEW_ARTIFACT_ID,
          sha256: `sha256:${"a".repeat(64)}`,
          mime: "text/html",
          size_bytes: 1024,
        },
      ],
    },
    created_at: "2026-12-15T12:30:00.000Z",
    updated_at: "2026-12-15T12:30:00.000Z",
    ...overrides,
  };
}

export function makeSecondVariant(
  overrides: Partial<DesignVariantDetailView> = {},
): DesignVariantDetailView {
  return makeVariant({
    id: STUDIO_VARIANT_B_ID,
    variant_key: "tablet",
    name: "Tablet 768",
    viewport: { width: 768, height: 1024, device_scale_factor: 1 },
    theme: "dark",
    position: 1,
    ...overrides,
  });
}

export function makeJob(overrides: Partial<DesignRenderJobView> = {}): DesignRenderJobView {
  return {
    id: STUDIO_JOB_ID,
    project_id: STUDIO_PROJECT_ID,
    study_id: STUDIO_STUDY_ID,
    round_id: STUDIO_ROUND1_ID,
    task_id: STUDIO_TASK_ID,
    command_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f90",
    idempotency_key: "design.render:test",
    request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f91",
    adapter: "playwright-web",
    adapter_config: {},
    source_ref: "dev",
    variants: [
      {
        id: "desktop",
        name: "Desktop 1440",
        viewport: { width: 1440, height: 900, device_scale_factor: 1 },
        route: "/",
      },
    ],
    state: "succeeded",
    attempt: 1,
    infrastructure_attempts: 0,
    task_attempts: 0,
    retryable: false,
    warnings: [],
    adapter_versions: [],
    artifact_refs: [],
    created_by: STUDIO_ACCOUNT_ID,
    created_at: "2026-12-15T12:00:00.000Z",
    updated_at: "2026-12-15T12:30:00.000Z",
    ...overrides,
  };
}

export function makeGenerationJob(
  overrides: Partial<DesignGenerationJobView> = {},
): DesignGenerationJobView {
  return {
    id: STUDIO_GENERATION_JOB_ID,
    project_id: STUDIO_PROJECT_ID,
    study_id: STUDIO_STUDY_ID,
    round_id: STUDIO_ROUND1_ID,
    idempotency_key: "design.generate:test",
    plan_hash: "sha256:generationplan",
    request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f92",
    source_ref: "dev",
    source_commit: "abcdef1234567890abcdef1234567890abcdef12",
    isolated_ref: "refs/heads/atrium/design/study-1/job-1",
    isolated_commit: "1234567890abcdef1234567890abcdef12345678",
    variants: [
      {
        id: "concept_a",
        name: "Concept A — Balanced",
        viewport: { width: 1440, height: 900, device_scale_factor: 1 },
        route: "/",
        theme: "balanced",
      },
      {
        id: "concept_b",
        name: "Concept B — Bold",
        viewport: { width: 1440, height: 900, device_scale_factor: 1 },
        route: "/",
        theme: "bold",
      },
      {
        id: "concept_c",
        name: "Concept C — Compact",
        viewport: { width: 1440, height: 900, device_scale_factor: 1 },
        route: "/",
        theme: "compact",
      },
    ],
    limits: {
      wall_timeout_ms: 60000,
      cpu_seconds: 30,
      memory_bytes: 536870912,
      address_space_bytes: 1073741824,
      max_artifacts: 16,
      max_artifact_bytes: 1048576,
      max_total_artifact_bytes: 4194304,
      max_output_bytes: 1048576,
    },
    output_prefix: "design/study/job",
    state: "queued",
    attempt: 0,
    infrastructure_attempts: 0,
    task_attempts: 0,
    retryable: false,
    warnings: [],
    adapter_versions: [],
    artifact_refs: [],
    metadata: {},
    created_by: STUDIO_ACCOUNT_ID,
    created_at: "2026-12-15T12:00:00.000Z",
    updated_at: "2026-12-15T12:00:00.000Z",
    ...overrides,
  };
}

export function makeComment(overrides: Partial<DesignCommentView> = {}): DesignCommentView {
  return {
    id: STUDIO_COMMENT_ID,
    study_id: STUDIO_STUDY_ID,
    round_id: STUDIO_ROUND1_ID,
    variant_id: STUDIO_VARIANT_A_ID,
    author_account_id: STUDIO_ACCOUNT_ID,
    body: "The totals row looks clearer here.",
    resolved: false,
    created_at: "2026-12-15T13:10:00.000Z",
    updated_at: "2026-12-15T13:10:00.000Z",
    ...overrides,
  };
}

export function makeDecision(
  overrides: Partial<DesignDecisionDetailView> = {},
): DesignDecisionDetailView {
  return {
    id: STUDIO_DECISION_ID,
    study_id: STUDIO_STUDY_ID,
    round_id: STUDIO_ROUND1_ID,
    decision: "approve_brief",
    verdict: "approved",
    decided_by: STUDIO_ACCOUNT_ID,
    decided_via: "session",
    feedback: "Looks good.",
    policy_snapshot: { human_only: true },
    created_at: "2026-12-15T12:05:00.000Z",
    ...overrides,
  };
}

export function makeImportedTask(
  overrides: Partial<StudioTaskView> = {},
): StudioTaskView {
  return {
    id: STUDIO_IMPL_TASK_ID,
    project_id: STUDIO_PROJECT_ID,
    title: "Implement Desktop 1440 checkout redesign",
    description: "Implement the approved variant.",
    kind: "implementation",
    status: "ready",
    priority: 0,
    acceptance_criteria: "Implementation matches the approved design reference.",
    attempts_used: 0,
    max_attempts: 3,
    infrastructure_attempts: 0,
    same_signature_streak: 0,
    revision: 1,
    created_at: "2026-12-15T14:00:00.000Z",
    updated_at: "2026-12-15T14:00:00.000Z",
    ...overrides,
  };
}

export function makeHandoff(
  overrides: Partial<CreateDesignHandoffResponse> = {},
  handoffOverrides: Partial<DesignHandoffView> = {},
): CreateDesignHandoffResponse {
  return {
    handoff: {
      id: STUDIO_HANDOFF_ID,
      project_id: STUDIO_PROJECT_ID,
      study_id: STUDIO_STUDY_ID,
      variant_id: STUDIO_VARIANT_A_ID,
      decision_id: STUDIO_DECISION_ID,
      implementation_task_id: STUDIO_IMPL_TASK_ID,
      idempotency_key: "design.handoff:test",
      pending_rebuild: false,
      references: [
        {
          role: "preview",
          artifact_id: STUDIO_PREVIEW_ARTIFACT_ID,
          sha256: `sha256:${"a".repeat(64)}`,
          mime: "text/html",
          size_bytes: 1024,
          kind: "preview_html",
        },
        {
          role: "screenshot",
          artifact_id: STUDIO_SCREENSHOT_ARTIFACT_ID,
          sha256: `sha256:${"b".repeat(64)}`,
          mime: "image/png",
          size_bytes: 2048,
          kind: "screenshot",
        },
      ],
      created_by: STUDIO_ACCOUNT_ID,
      created_at: "2026-12-15T14:00:00.000Z",
      ...handoffOverrides,
    },
    implementation_task: makeImportedTask(),
    replayed: false,
    ...overrides,
  };
}

export interface FakeStudioState {
  session: StudioSessionView;
  projects: StudioProjectView[];
  studies: Record<string, DesignStudyDetailView>;
  rounds: Record<string, DesignRoundView[]>;
  variants: Record<string, DesignVariantDetailView[]>;
  jobs: Record<string, DesignRenderJobView[]>;
  generationJobs: Record<string, DesignGenerationJobView[]>;
  comments: Record<string, DesignCommentView[]>;
  decisions: Record<string, DesignDecisionDetailView[]>;
  handoffs: Record<string, CreateDesignHandoffResponse | null>;
  briefLinks: Record<string, DesignStudyBriefLinkView | null>;
  livePreview: StudioLivePreviewStatusView;
}

export interface FakeStudioOptions {
  session?: StudioSessionView;
  projects?: StudioProjectView[];
  study?: DesignStudyDetailView;
  rounds?: DesignRoundView[];
  variants?: DesignVariantDetailView[];
  jobs?: DesignRenderJobView[];
  generationJobs?: DesignGenerationJobView[];
  comments?: DesignCommentView[];
  decisions?: DesignDecisionDetailView[];
  handoff?: CreateDesignHandoffResponse | null;
  briefLink?: DesignStudyBriefLinkView | null;
  livePreview?: StudioLivePreviewStatusView;
  previewUrls?: {
    preview?: (ctx: StudioPreviewContext) => string | null;
    screenshot?: (ctx: StudioPreviewContext) => string | null;
  };
  disableRebuild?: boolean;
}

export interface FakeStudioApi extends StudioApi {
  state: FakeStudioState;
  calls: Array<{ method: string; args: unknown[] }>;
  failNext: Partial<Record<keyof StudioApi, unknown>>;
  sessionError: unknown;
  projectsError: unknown;
  rebuildCalls: Array<{ projectId: string; studyId: string; variantId: string }>;
  rebuildResult: StudioRebuildResponse;
}

let idCounter = 0;
function fakeId(suffix: string): string {
  idCounter += 1;
  const hexPrefix = Array.from(suffix)
    .map((char) => char.charCodeAt(0).toString(16))
    .join("")
    .replace(/[^0-9a-f]/g, "")
    .slice(0, 2)
    .padEnd(2, "0");
  return `0193b7a2-5c1e-7f30-9a44-${hexPrefix}${idCounter.toString(16).padStart(10, "0")}`;
}

function nowIso(): string {
  return new Date().toISOString();
}

function notFound(): StudioApiError {
  return new StudioApiError(404, { code: "not_found", message: "Resource not found." });
}

function validationError(path: string, message: string): StudioApiError {
  return new StudioApiError(422, {
    code: "validation_failed",
    message: "Request validation failed.",
    details: { issues: [{ location: "body", path, code: "required", message }] },
  });
}

function conflictError(message: string, revision?: number): StudioApiError {
  if (revision !== undefined) {
    return new StudioApiError(409, {
      code: "revision_conflict",
      message: "Resource revision does not match.",
      details: { revision },
    });
  }
  return new StudioApiError(409, { code: "conflict", message });
}

export function createFakeStudioApi(options: FakeStudioOptions = {}): FakeStudioApi {
  const session = options.session ?? makeStudioSession();
  const projects = options.projects ?? [makeStudioProject()];
  const study = options.study ?? makeStudy();
  const rounds = options.rounds ?? [makeRound()];
  const variants =
    options.variants ?? [makeVariant(), makeSecondVariant()];
  const state: FakeStudioState = {
    session,
    projects,
    studies: { [study.id]: study },
    rounds: { [study.id]: rounds },
    variants: { [study.id]: variants },
    jobs: { [study.id]: options.jobs ?? [] },
    generationJobs: { [study.id]: options.generationJobs ?? [] },
    comments: { [study.id]: options.comments ?? [] },
    decisions: { [study.id]: options.decisions ?? [] },
    handoffs: { [study.id]: options.handoff ?? null },
    briefLinks: { [study.id]: options.briefLink ?? null },
    livePreview: options.livePreview ?? { enabled: false },
  };
  const calls: Array<{ method: string; args: unknown[] }> = [];
  const rebuildCalls: FakeStudioApi["rebuildCalls"] = [];
  const failNext: FakeStudioApi["failNext"] = {};

  const guard = (method: keyof StudioApi) => {
    if (failNext[method] !== undefined) {
      const error = failNext[method];
      delete failNext[method];
      throw error;
    }
  };

  const record = (method: string, args: unknown[]) => {
    calls.push({ method, args: clone(args) });
  };

  const requireStudy = (projectId: string, studyId: string): DesignStudyDetailView => {
    const found = state.studies[studyId];
    if (!found || found.project_id !== projectId) throw notFound();
    return found;
  };

  const snapshot = (view: DesignStudyDetailView): StudioStudySnapshot => ({
    study: clone(view),
    revision: view.revision,
    etag: `W/"${view.revision}"`,
  });

  const pushDecision = (
    view: DesignStudyDetailView,
    input: {
      decision: CreateDesignDecisionRequest["decision"];
      variantId?: string;
      feedback?: string;
      roundId?: string;
    },
  ): DesignDecisionDetailView => {
    const decision: DesignDecisionDetailView = {
      id: fakeId("d"),
      study_id: view.id,
      ...(input.roundId ? { round_id: input.roundId } : {}),
      ...(input.variantId ? { variant_id: input.variantId } : {}),
      decision: input.decision,
      verdict:
        input.decision === "approve_brief" || input.decision === "approve_variant"
          ? "approved"
          : input.decision === "reject_variant"
            ? "rejected"
            : "revision_requested",
      decided_by: session.account.id,
      decided_via: session.principal.kind === "pat" ? "pat" : "session",
      ...(input.feedback ? { feedback: input.feedback } : {}),
      policy_snapshot: { human_only: true },
      created_at: nowIso(),
    };
    state.decisions[view.id] = [decision, ...(state.decisions[view.id] ?? [])];
    return decision;
  };

  const createNextRound = (
    view: DesignStudyDetailView,
    roundId: string | undefined,
  ): DesignRoundView => {
    const existing = state.rounds[view.id] ?? [];
    const previous = existing.find((round) => round.id === roundId) ?? existing.at(-1);
    for (const round of existing) {
      if (round.state !== "superseded") round.state = "superseded";
    }
    const nextNumber = (existing.at(-1)?.round_number ?? 0) + 1;
    const next: DesignRoundView = {
      id: fakeId("r"),
      study_id: view.id,
      round_number: nextNumber,
      ...(previous ? { previous_round_id: previous.id } : {}),
      brief_snapshot: view.brief ?? "",
      adapter: previous?.adapter ?? "static-html",
      adapter_config: {},
      ...(previous?.source_ref ? { source_ref: previous.source_ref } : {}),
      ...(previous?.source_commit ? { source_commit: previous.source_commit } : {}),
      state: view.brief_approved_by && view.brief?.trim() ? "brief_ready" : "draft",
      created_at: nowIso(),
      updated_at: nowIso(),
    };
    state.rounds[view.id] = [...existing, next];
    return next;
  };

  const ensureHandoff = (
    view: DesignStudyDetailView,
    variant: DesignVariantDetailView,
    decisionId?: string,
  ): CreateDesignHandoffResponse => {
    const existing = state.handoffs[view.id];
    if (existing && existing.handoff.variant_id === variant.id) {
      return { ...clone(existing), replayed: true };
    }
    const decision =
      decisionId ??
      (state.decisions[view.id] ?? []).find(
        (item) => item.decision === "approve_variant" && item.variant_id === variant.id,
      )?.id ??
      STUDIO_DECISION_ID;
    const taskId = fakeId("m");
    const handoffId = fakeId("h");
    const response: CreateDesignHandoffResponse = {
      handoff: {
        id: handoffId,
        project_id: view.project_id,
        study_id: view.id,
        variant_id: variant.id,
        decision_id: decision,
        implementation_task_id: taskId,
        idempotency_key: "design.handoff:test",
        pending_rebuild: false,
        references: [
          {
            role: "preview",
            artifact_id: variant.preview_artifact_id ?? STUDIO_PREVIEW_ARTIFACT_ID,
            sha256: `sha256:${"a".repeat(64)}`,
            mime: "text/html",
            size_bytes: 1024,
            kind: "preview_html",
          },
        ],
        created_by: session.account.id,
        created_at: nowIso(),
      },
      implementation_task: makeImportedTask({
        id: taskId,
        title: `Implement ${variant.name} checkout redesign`,
        status: "ready",
        created_at: nowIso(),
        updated_at: nowIso(),
      }),
      replayed: false,
    };
    state.handoffs[view.id] = response;
    return clone(response);
  };

  const withApprovalHandoff = (
    response: DesignDecisionResponse,
    variantId?: string,
  ): DesignDecisionResponse => {
    if (response.decision.decision !== "approve_variant") return response;
    const targetVariantId = variantId ?? response.decision.variant_id;
    if (!targetVariantId) return response;
    const view = requireStudy(response.study.project_id, response.study.id);
    const variant = (state.variants[view.id] ?? []).find((item) => item.id === targetVariantId);
    if (!variant) return response;
    const handoff = ensureHandoff(view, variant, response.decision.id);
    return { ...response, implementation_task_id: handoff.implementation_task.id };
  };

  const applyDecision = (
    view: DesignStudyDetailView,
    input: { decision: CreateDesignDecisionRequest["decision"]; variantId?: string; feedback?: string },
    expectedRevision: number,
  ): DesignDecisionResponse => {
    if (view.revision !== expectedRevision) throw conflictError("stale", view.revision);
    if (input.decision === "request_revision" && !(input.feedback ?? "").trim()) {
      throw validationError("/feedback", "Revision requests require feedback.");
    }
    if (input.decision === "approve_brief") {
      if (view.state !== "draft") {
        throw conflictError("Study state does not allow this action.");
      }
      if (!view.brief?.trim()) throw validationError("/brief", "A non-empty brief is required.");
      view.state = "brief_approved";
      view.status = "brief_ready";
      view.brief_approved_by = session.account.id;
      view.brief_approved_at = nowIso();
      view.revision += 1;
      view.updated_at = nowIso();
      const list = state.rounds[view.id] ?? [];
      const latest = list.at(-1);
      if (latest && (latest.state === "draft" || latest.state === "brief_ready")) {
        latest.state = "brief_ready";
        latest.brief_snapshot = view.brief ?? "";
      }
      const decision = pushDecision(view, { decision: "approve_brief" });
      return { decision, study: clone(view) };
    }
    if (input.decision === "request_revision") {
      if (view.state === "draft") {
        view.state = "draft";
        view.status = "draft";
        view.brief_approved_by = undefined;
        view.brief_approved_at = undefined;
        view.revision += 1;
        view.updated_at = nowIso();
        const decision = pushDecision(view, {
          decision: "request_revision",
          ...(input.feedback ? { feedback: input.feedback } : {}),
        });
        return { decision, study: clone(view) };
      }
      const previous = state.rounds[view.id]?.at(-1);
      const next = createNextRound(view, previous?.id);
      for (const variant of state.variants[view.id] ?? []) {
        if (variant.state === "pending" || variant.state === "ready") {
          variant.state = "superseded";
          variant.status = "rejected";
          variant.updated_at = nowIso();
        }
      }
      view.state = "revision_requested";
      view.status = "brief_ready";
      view.selected_variant_id = undefined;
      view.active_round_id = next.id;
      view.revision += 1;
      view.updated_at = nowIso();
      const decision = pushDecision(view, {
        decision: "request_revision",
        ...(input.variantId ? { variantId: input.variantId } : {}),
        roundId: previous?.id,
        ...(input.feedback ? { feedback: input.feedback } : {}),
      });
      return { decision, study: clone(view) };
    }
    const variantList = state.variants[view.id] ?? [];
    const variant = variantList.find((item) => item.id === input.variantId);
    if (!variant) throw notFound();
    if (view.state !== "variants_ready") throw conflictError("No ready variant is available.");
    if (variant.state !== "ready") throw conflictError("Variant is not ready for a decision.");
    let updatedVariant: DesignVariantDetailView | undefined;
    if (input.decision === "approve_variant") {
      variant.state = "approved";
      variant.status = "approved";
      variant.updated_at = nowIso();
      for (const other of variantList) {
        if (other.id !== variant.id && other.state === "ready") {
          other.state = "superseded";
          other.status = "rejected";
          other.updated_at = nowIso();
        }
      }
      view.state = "approved";
      view.status = "approved";
      view.selected_variant_id = variant.id;
      view.revision += 1;
      view.updated_at = nowIso();
      const link = state.briefLinks[view.id];
      if (link) link.variant_id = variant.id;
      updatedVariant = clone(variant);
    } else if (input.decision === "reject_variant") {
      variant.state = "rejected";
      variant.status = "rejected";
      variant.updated_at = nowIso();
      const otherReady = variantList.some(
        (other) =>
          other.id !== variant.id &&
          other.round_id === variant.round_id &&
          other.state === "ready",
      );
      view.state = otherReady ? "variants_ready" : "rejected";
      view.status = otherReady ? "awaiting_decision" : "rejected";
      view.revision += 1;
      view.updated_at = nowIso();
      updatedVariant = clone(variant);
    }
    const decision = pushDecision(view, {
      decision: input.decision,
      variantId: variant.id,
      roundId: variant.round_id,
      ...(input.feedback ? { feedback: input.feedback } : {}),
    });
    return {
      decision,
      study: clone(view),
      ...(updatedVariant ? { variant: updatedVariant } : {}),
    };
  };

  const api: FakeStudioApi = {
    state,
    calls,
    failNext,
    sessionError: null,
    projectsError: null,
    rebuildCalls,
    rebuildResult: { requested: true, status: "requested" },

    async getSession() {
      record("getSession", []);
      if (api.sessionError) throw api.sessionError;
      guard("getSession");
      return clone(state.session);
    },
    async listProjects() {
      record("listProjects", []);
      if (api.projectsError) throw api.projectsError;
      guard("listProjects");
      return clone(state.projects);
    },
    async getActivity(projectId: string) {
      record("getActivity", [projectId]);
      guard("getActivity");
      const studies = Object.values(state.studies).filter(
        (item) => item.project_id === projectId,
      );
      const countState = (values: string[]) =>
        studies.filter((item) => values.includes(item.state)).length;
      return {
        project_id: projectId,
        generated_at: nowIso(),
        counts: {
          total: studies.length,
          brief_ready: countState(["brief_approved"]),
          generating: countState(["generating"]),
          rendering: countState(["rendering"]),
          awaiting_decision: countState(["variants_ready"]),
          approved: countState(["approved"]),
          rejected: countState(["rejected"]),
          failed: countState(["generation_failed", "rejected"]),
          new_variants_ready: studies
            .filter((item) => item.state === "variants_ready")
            .reduce(
              (sum, item) =>
                sum +
                (state.variants[item.id] ?? []).filter((variant) => variant.state === "ready")
                  .length,
              0,
            ),
        },
        studies: [],
      };
    },
    async listStudies(projectId: string, query: StudioListStudiesQuery = {}) {
      record("listStudies", [projectId, query]);
      guard("listStudies");
      let items = Object.values(state.studies).filter((item) => item.project_id === projectId);
      if (query.status) items = items.filter((item) => item.status === query.status);
      if (query.q) {
        const q = query.q.toLowerCase();
        items = items.filter(
          (item) =>
            item.title.toLowerCase().includes(q) ||
            (item.brief ?? "").toLowerCase().includes(q),
        );
      }
      items.sort((a, b) => b.created_at.localeCompare(a.created_at));
      const offset = query.cursor ? Number(query.cursor) || 0 : 0;
      const limit = query.limit ?? 50;
      const slice = items.slice(offset, offset + limit);
      const nextOffset = offset + slice.length;
      const page: CursorPage<DesignStudyDetailView> = {
        items: clone(slice),
        ...(nextOffset < items.length
          ? { next_cursor: String(nextOffset), has_more: true }
          : { has_more: false }),
      };
      return page;
    },
    async createStudy(projectId: string, input: CreateDesignStudyRequest) {
      record("createStudy", [projectId, input]);
      guard("createStudy");
      if (!input.title.trim()) throw validationError("/title", "Title must not be empty.");
      if (!input.brief.trim()) throw validationError("/brief", "A non-empty brief is required.");
      const now = nowIso();
      const studyId = fakeId("s");
      const roundId = fakeId("r");
      const generationJobId = fakeId("g");
      const created: DesignStudyDetailView = {
        id: studyId,
        project_id: projectId,
        title: input.title.trim(),
        brief: input.brief.trim(),
        status: "brief_ready",
        state: "generating",
        brief_approved_by: session.account.id,
        brief_approved_at: now,
        active_round_id: roundId,
        generation_job_id: generationJobId,
        generation_state: "queued",
        generation_retryable: false,
        created_by: session.account.id,
        revision: 1,
        created_at: now,
        updated_at: now,
      };
      const round: DesignRoundView = {
        id: roundId,
        study_id: studyId,
        round_number: 1,
        brief_snapshot: input.brief.trim(),
        adapter: "static-html",
        adapter_config: {},
        state: "brief_ready",
        created_at: now,
        updated_at: now,
      };
      const generationJob = makeGenerationJob({
        id: generationJobId,
        project_id: projectId,
        study_id: studyId,
        round_id: roundId,
        source_ref: "dev",
        source_commit: undefined,
        isolated_ref: undefined,
        isolated_commit: undefined,
        state: "queued",
        created_at: now,
        updated_at: now,
      });
      state.studies[studyId] = created;
      state.rounds[studyId] = [round];
      state.variants[studyId] = [];
      state.jobs[studyId] = [];
      state.generationJobs[studyId] = [generationJob];
      state.comments[studyId] = [];
      state.decisions[studyId] = [];
      state.handoffs[studyId] = null;
      return snapshot(created);
    },
    async createStudyFromBrief(
      projectId: string,
      briefId: string,
      input: {
        brief_revision: number;
        node_id: string;
        screen?: string;
        state?: Record<string, unknown>;
        title?: string;
        brief?: string;
      },
    ): Promise<CreateBriefDesignStudyResponse> {
      record("createStudyFromBrief", [projectId, briefId, input]);
      guard("createStudyFromBrief");
      const created = await api.createStudy(projectId, {
        title: input.title ?? `Design ${input.node_id}`,
        brief: input.brief ?? `Brief step ${input.node_id}`,
      });
      const study = created.study;
      const link: DesignStudyBriefLinkView = {
        study_id: study.id,
        project_id: projectId,
        brief_id: briefId,
        brief_revision: input.brief_revision,
        node_id: input.node_id,
        screen: input.screen ?? "brief_editor",
        state: input.state ?? {},
        revision_changed: false,
        node_present_at_revision: true,
        node_present_current: true,
        broken: false,
        target_available: true,
        target_state: "available",
      };
      state.briefLinks[study.id] = link;
      return { study, brief_link: link };
    },
    async getBriefLink(projectId: string, studyId: string) {
      record("getBriefLink", [projectId, studyId]);
      guard("getBriefLink");
      const study = requireStudy(projectId, studyId);
      const link = state.briefLinks[studyId] ?? null;
      return link ? clone(link) : null;
    },
    async getStudy(projectId: string, studyId: string) {
      record("getStudy", [projectId, studyId]);
      guard("getStudy");
      return snapshot(requireStudy(projectId, studyId));
    },
    async updateBrief(
      projectId: string,
      studyId: string,
      input: Pick<UpdateDesignBriefRequest, "title" | "brief">,
      expectedRevision: number,
    ) {
      record("updateBrief", [projectId, studyId, input, expectedRevision]);
      guard("updateBrief");
      const view = requireStudy(projectId, studyId);
      if (view.revision !== expectedRevision) throw conflictError("stale", view.revision);
      if (input.title !== undefined) {
        if (!input.title.trim()) throw validationError("/title", "Title must not be empty.");
        view.title = input.title.trim();
      }
      if (input.brief !== undefined) {
        view.brief = input.brief === null ? undefined : input.brief;
      }
      const hadApproval = Boolean(view.brief_approved_by);
      if (hadApproval) {
        view.brief_approved_by = undefined;
        view.brief_approved_at = undefined;
      }
      for (const job of state.generationJobs[view.id] ?? []) {
        if (job.state === "queued" || job.state === "running") {
          job.state = "cancelled";
          job.failure_class = "infrastructure";
          job.failure_code = "cancelled";
          job.failure_message = "Automatic generation was superseded.";
          job.updated_at = nowIso();
        }
      }
      view.state = "draft";
      view.status = "draft";
      view.generation_state = undefined;
      view.generation_failure_class = undefined;
      view.generation_failure_code = undefined;
      view.generation_failure_message = undefined;
      view.generation_retryable = false;
      view.revision += 1;
      view.updated_at = nowIso();
      const roundsList = state.rounds[view.id] ?? [];
      const latest = roundsList.at(-1);
      if (latest && (latest.state === "draft" || latest.state === "brief_ready")) {
        latest.brief_snapshot = view.brief ?? "";
        latest.state = "draft";
        latest.updated_at = nowIso();
      }
      return snapshot(view);
    },
    async listRounds(projectId: string, studyId: string) {
      record("listRounds", [projectId, studyId]);
      guard("listRounds");
      requireStudy(projectId, studyId);
      return clone(
        [...(state.rounds[studyId] ?? [])].sort((a, b) => a.round_number - b.round_number),
      );
    },
    async listVariants(projectId: string, studyId: string) {
      record("listVariants", [projectId, studyId]);
      guard("listVariants");
      requireStudy(projectId, studyId);
      return clone(state.variants[studyId] ?? []);
    },
    async listDecisions(projectId: string, studyId: string) {
      record("listDecisions", [projectId, studyId]);
      guard("listDecisions");
      requireStudy(projectId, studyId);
      return clone(state.decisions[studyId] ?? []);
    },
    async createDecision(
      projectId: string,
      studyId: string,
      input: CreateDesignDecisionRequest,
      expectedRevision: number,
    ) {
      record("createDecision", [projectId, studyId, input, expectedRevision]);
      guard("createDecision");
      const view = requireStudy(projectId, studyId);
      if (input.variant_id) {
        return withApprovalHandoff(
          applyDecision(
            view,
            { decision: input.decision, variantId: input.variant_id, ...(input.feedback ? { feedback: input.feedback } : {}) },
            expectedRevision,
          ),
          input.variant_id,
        );
      }
      return applyDecision(
        view,
        { decision: input.decision, ...(input.feedback ? { feedback: input.feedback } : {}) },
        expectedRevision,
      );
    },
    async createVariantDecision(
      projectId: string,
      studyId: string,
      variantId: string,
      input: VariantDecisionRequest,
      expectedRevision: number,
    ) {
      record("createVariantDecision", [projectId, studyId, variantId, input, expectedRevision]);
      guard("createVariantDecision");
      const view = requireStudy(projectId, studyId);
      return withApprovalHandoff(
        applyDecision(
          view,
          {
            decision: input.decision,
            variantId,
            ...(input.feedback ? { feedback: input.feedback } : {}),
          },
          expectedRevision,
        ),
        variantId,
      );
    },
    async listRenderJobs(projectId: string, studyId: string) {
      record("listRenderJobs", [projectId, studyId]);
      guard("listRenderJobs");
      requireStudy(projectId, studyId);
      return clone(state.jobs[studyId] ?? []);
    },
    async runOnlyGeneration(projectId, jobId, studyRevision, loopRevision) {
      record("runOnlyGeneration", [projectId, jobId, studyRevision, loopRevision]);
      guard("runOnlyGeneration");
      const job = Object.values(state.generationJobs).flat().find(item => item.id === jobId);
      if (!job || job.project_id !== projectId) throw notFound();
      const study = requireStudy(projectId, job.study_id);
      const snapshot = job.metadata.availability as { loop_revision?: number } | undefined;
      if (study.revision !== studyRevision || study.generation_job_id !== jobId ||
        job.state !== "queued" || snapshot?.loop_revision !== loopRevision) {
        throw conflictError("Reload the job.", study.revision);
      }
      job.metadata.availability = { generation: "awaiting_claim", selected: true };
    },
    async listGenerationJobs(projectId: string, studyId: string) {
      record("listGenerationJobs", [projectId, studyId]);
      guard("listGenerationJobs");
      requireStudy(projectId, studyId);
      return clone(
        [...(state.generationJobs[studyId] ?? [])].sort(
          (a, b) =>
            new Date(b.created_at).getTime() - new Date(a.created_at).getTime() ||
            b.id.localeCompare(a.id),
        ),
      );
    },
    async getGenerationJob(projectId: string, studyId: string, jobId: string) {
      record("getGenerationJob", [projectId, studyId, jobId]);
      guard("getGenerationJob");
      requireStudy(projectId, studyId);
      const job = (state.generationJobs[studyId] ?? []).find((item) => item.id === jobId);
      if (!job) throw notFound();
      return clone(job);
    },
    async requestGeneration(
      projectId: string,
      studyId: string,
      input: RequestDesignGenerationRequest,
      expectedRevision: number,
    ): Promise<DesignGenerationResponse> {
      record("requestGeneration", [projectId, studyId, input, expectedRevision]);
      guard("requestGeneration");
      const view = requireStudy(projectId, studyId);
      if (view.revision !== expectedRevision) throw conflictError("stale", view.revision);
      if (input.variant_count !== undefined && input.variant_count !== 2 && input.variant_count !== 3) {
        throw validationError("/variant_count", "Must be 2 or 3.");
      }
      const active = (state.generationJobs[studyId] ?? []).find(
        (job) => job.state === "queued" || job.state === "running",
      );
      if (active) {
        return { job: clone(active), study: clone(view), replayed: true };
      }
      const now = nowIso();
      if (view.state === "variants_ready") {
        const previous = state.rounds[studyId] ?? [];
        for (const round of previous) {
          if (round.state !== "superseded") round.state = "superseded";
        }
        const nextRound: DesignRoundView = {
          id: fakeId("r"),
          study_id: studyId,
          round_number: (previous.at(-1)?.round_number ?? 0) + 1,
          previous_round_id: previous.at(-1)?.id,
          brief_snapshot: view.brief ?? "",
          adapter: "static-html",
          adapter_config: {},
          state: "render_requested",
          created_at: now,
          updated_at: now,
        };
        state.rounds[studyId] = [...previous, nextRound];
        for (const variant of state.variants[studyId] ?? []) {
          if (variant.state === "pending" || variant.state === "ready") {
            variant.state = "superseded";
            variant.status = "rejected";
            variant.updated_at = now;
          }
        }
        view.active_round_id = nextRound.id;
      }
      const job = makeGenerationJob({
        id: fakeId("g"),
        project_id: projectId,
        study_id: studyId,
        round_id:
          view.active_round_id ??
          state.rounds[studyId]?.[0]?.id ??
          STUDIO_ROUND1_ID,
        variants: makeGenerationJob().variants.slice(0, input.variant_count ?? 3),
        state: "queued",
        created_at: now,
        updated_at: now,
      });
      state.generationJobs[studyId] = [job, ...(state.generationJobs[studyId] ?? [])];
      view.state = "generating";
      view.status = "brief_ready";
      view.generation_job_id = job.id;
      view.generation_state = "queued";
      view.generation_failure_class = undefined;
      view.generation_failure_code = undefined;
      view.generation_failure_message = undefined;
      view.generation_retryable = false;
      view.selected_variant_id = undefined;
      view.revision += 1;
      view.updated_at = now;
      return { job: clone(job), study: clone(view), replayed: false };
    },
    async retryGeneration(
      projectId: string,
      studyId: string,
      jobId: string,
      expectedRevision: number,
    ): Promise<DesignGenerationResponse> {
      record("retryGeneration", [projectId, studyId, jobId, expectedRevision]);
      guard("retryGeneration");
      const view = requireStudy(projectId, studyId);
      if (view.revision !== expectedRevision) throw conflictError("stale", view.revision);
      const job = (state.generationJobs[studyId] ?? []).find((item) => item.id === jobId);
      if (!job) throw notFound();
      if (job.state !== "failed" || !job.retryable) {
        throw conflictError("Generation job cannot be retried.");
      }
      const now = nowIso();
      job.state = "queued";
      job.attempt += 1;
      job.failure_class = undefined;
      job.failure_code = undefined;
      job.failure_message = undefined;
      job.retryable = false;
      job.updated_at = now;
      const round = (state.rounds[studyId] ?? []).find((item) => item.id === job.round_id);
      if (round) round.state = "render_requested";
      view.state = "generating";
      view.status = "brief_ready";
      view.generation_job_id = job.id;
      view.generation_state = "queued";
      view.generation_failure_class = undefined;
      view.generation_failure_code = undefined;
      view.generation_failure_message = undefined;
      view.generation_retryable = false;
      view.revision += 1;
      view.updated_at = now;
      return { job: clone(job), study: clone(view), replayed: false };
    },
    async getRenderJob(projectId: string, studyId: string, jobId: string) {
      record("getRenderJob", [projectId, studyId, jobId]);
      guard("getRenderJob");
      requireStudy(projectId, studyId);
      const job = (state.jobs[studyId] ?? []).find((item) => item.id === jobId);
      if (!job) throw notFound();
      return clone(job);
    },
    async requestRender(
      projectId: string,
      studyId: string,
      input: RequestDesignRenderRequest,
      expectedRevision: number,
    ) {
      record("requestRender", [projectId, studyId, input, expectedRevision]);
      guard("requestRender");
      const view = requireStudy(projectId, studyId);
      if (view.revision !== expectedRevision) throw conflictError("stale", view.revision);
      const existingActive = (state.jobs[studyId] ?? []).find(
        (job) => job.state === "queued" || job.state === "running",
      );
      if (existingActive) {
        return {
          job: clone(existingActive),
          study: clone(view),
          replayed: true,
        } satisfies RequestDesignRenderResponse;
      }
      if (input.variants.length === 0) throw validationError("/variants", "At least one variant is required.");
      if (!input.source_ref && !input.source_commit) {
        throw validationError("/source_commit", "Provide source_commit or source_ref.");
      }
      const now = nowIso();
      const round =
        (state.rounds[studyId] ?? []).find((item) => item.id === view.active_round_id) ??
        (state.rounds[studyId] ?? [])[0];
      const job: DesignRenderJobView = makeJob({
        id: fakeId("j"),
        round_id: round?.id ?? STUDIO_ROUND1_ID,
        adapter: input.adapter,
        source_ref: input.source_ref,
        source_commit: input.source_commit,
        variants: clone(input.variants),
        state: "queued",
        attempt: 0,
        retryable: false,
        failure_class: undefined,
        failure_code: undefined,
        failure_message: undefined,
        created_at: now,
        updated_at: now,
        started_at: undefined,
        finished_at: undefined,
      });
      state.jobs[studyId] = [job, ...(state.jobs[studyId] ?? [])];
      if (round) {
        round.state = "render_requested";
        round.updated_at = now;
      }
      view.state = "rendering";
      view.status = "rendering";
      view.revision += 1;
      view.updated_at = now;
      return {
        job: clone(job),
        study: clone(view),
        replayed: false,
      } satisfies RequestDesignRenderResponse;
    },
    async retryRender(
      projectId: string,
      studyId: string,
      jobId: string,
      expectedRevision: number,
    ) {
      record("retryRender", [projectId, studyId, jobId, expectedRevision]);
      guard("retryRender");
      const view = requireStudy(projectId, studyId);
      if (view.revision !== expectedRevision) throw conflictError("stale", view.revision);
      const job = (state.jobs[studyId] ?? []).find((item) => item.id === jobId);
      if (!job) throw notFound();
      if (job.state !== "failed" || !job.retryable) {
        throw conflictError("Render job cannot be retried.");
      }
      const now = nowIso();
      job.state = "queued";
      job.attempt += 1;
      job.failure_class = undefined;
      job.failure_code = undefined;
      job.failure_message = undefined;
      job.retryable = false;
      job.updated_at = now;
      const round = (state.rounds[studyId] ?? []).find((item) => item.id === job.round_id);
      if (round) round.state = "render_requested";
      view.state = "rendering";
      view.status = "rendering";
      view.revision += 1;
      view.updated_at = now;
      return {
        job: clone(job),
        study: clone(view),
        replayed: false,
      } satisfies RequestDesignRenderResponse;
    },
    async listComments(projectId: string, studyId: string) {
      record("listComments", [projectId, studyId]);
      guard("listComments");
      requireStudy(projectId, studyId);
      return clone(state.comments[studyId] ?? []);
    },
    async createComment(projectId: string, studyId: string, input: CreateDesignCommentRequest) {
      record("createComment", [projectId, studyId, input]);
      guard("createComment");
      const view = requireStudy(projectId, studyId);
      if (!input.body.trim()) throw validationError("/body", "Comment body must not be empty.");
      const now = nowIso();
      const comment: DesignCommentView = {
        id: fakeId("c"),
        study_id: view.id,
        ...(input.round_id ? { round_id: input.round_id } : {}),
        ...(input.variant_id ? { variant_id: input.variant_id } : {}),
        author_account_id: session.account.id,
        body: input.body.trim(),
        resolved: false,
        created_at: now,
        updated_at: now,
      };
      state.comments[studyId] = [comment, ...(state.comments[studyId] ?? [])];
      return clone(comment);
    },
    async getHandoff(projectId: string, studyId: string) {
      record("getHandoff", [projectId, studyId]);
      guard("getHandoff");
      requireStudy(projectId, studyId);
      const value = state.handoffs[studyId] ?? null;
      return value ? clone(value) : null;
    },
    async createHandoff(
      projectId: string,
      studyId: string,
      input: CreateDesignHandoffRequest,
      expectedRevision: number,
    ) {
      record("createHandoff", [projectId, studyId, input, expectedRevision]);
      guard("createHandoff");
      const view = requireStudy(projectId, studyId);
      if (view.revision !== expectedRevision) throw conflictError("stale", view.revision);
      if (view.state !== "approved") {
        throw conflictError("Study is not approved for handoff.");
      }
      const variantsList = state.variants[studyId] ?? [];
      const variant =
        variantsList.find(
          (item) => item.id === (input.variant_id ?? view.selected_variant_id),
        ) ?? variantsList.find((item) => item.state === "approved");
      if (!variant || variant.state !== "approved") {
        throw conflictError("Variant is not approved for handoff.");
      }
      return ensureHandoff(view, variant, input.decision_id);
    },
    async getLivePreview(projectId: string, studyId: string) {
      record("getLivePreview", [projectId, studyId]);
      guard("getLivePreview");
      requireStudy(projectId, studyId);
      return clone(state.livePreview);
    },
    async startLivePreview(projectId: string, studyId: string, variantId: string) {
      record("startLivePreview", [projectId, studyId, variantId]);
      guard("startLivePreview");
      requireStudy(projectId, studyId);
      const variant = (state.variants[studyId] ?? []).find((item) => item.id === variantId);
      if (!variant) throw notFound();
      if (variant.state !== "ready" && variant.state !== "approved") {
        throw conflictError("The design variant is not rendered yet.");
      }
      const startedAt = nowIso();
      const sessionId = fakeId("lp");
      state.livePreview = {
        enabled: true,
        session: {
          id: sessionId,
          study_id: studyId,
          variant_id: variantId,
          status: "ready",
          started_at: startedAt,
          expires_at: new Date(Date.now() + 60 * 60 * 1000).toISOString(),
          preview_url:
            `https://preview.example.test/api/v1/preview/live/${sessionId}/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef`,
        },
      };
      return clone(state.livePreview);
    },
    async stopLivePreview(projectId: string, studyId: string) {
      record("stopLivePreview", [projectId, studyId]);
      guard("stopLivePreview");
      requireStudy(projectId, studyId);
      if (state.livePreview.session) {
        state.livePreview = {
          ...state.livePreview,
          session: {
            ...state.livePreview.session,
            status: "stopped",
            stopped_at: nowIso(),
          },
        };
      }
      return clone(state.livePreview);
    },
    variantPreviewUrl(ctx: StudioPreviewContext) {
      if (options.previewUrls?.preview) return options.previewUrls.preview(ctx);
      return `/api/v1/design/variants/${encodeURIComponent(ctx.variantId)}/preview`;
    },
    variantScreenshotUrl(ctx: StudioPreviewContext) {
      if (options.previewUrls?.screenshot) return options.previewUrls.screenshot(ctx);
      const artifactId =
        ctx.screenshotArtifactId ??
        state.variants[ctx.studyId]?.find((variant) => variant.id === ctx.variantId)
          ?.screenshot_artifact_id;
      return artifactId
        ? `/api/v1/artifacts/${encodeURIComponent(artifactId)}/preview`
        : null;
    },
    async requestRebuild(
      projectId: string,
      studyId: string,
      variantId: string,
      expectedRevision?: number,
    ) {
      record("requestRebuild", [projectId, studyId, variantId, expectedRevision]);
      guard("requestRebuild");
      rebuildCalls.push({ projectId, studyId, variantId });
      return clone(api.rebuildResult);
    },
  };

  if (options.disableRebuild) {
    delete (api as { requestRebuild?: unknown }).requestRebuild;
  }
  if (state.livePreview.enabled) {
    api.getPreviewDescriptor = async () => ({ preview_origin: "https://preview.example.test" });
  }

  return api;
}

export const STUDIO_FIXED_NOW = FIXED_NOW;
