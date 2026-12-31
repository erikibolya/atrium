import { newIdempotencyKey } from "../../lib/api/idempotency";
import { isNotFoundError } from "./errors";
import { protectedPreview } from "./protected-preview";
import { sanitizeExternalUrl, sanitizePreviewUrl } from "./preview";
import {
  StudioApiError,
  type CreateBriefDesignStudyRequest,
  type CreateBriefDesignStudyResponse,
  type CreateDesignCommentRequest,
  type CreateDesignDecisionRequest,
  type CreateDesignHandoffRequest,
  type CreateDesignHandoffResponse,
  type CreateDesignStudyRequest,
  type CursorPage,
  type DesignCommentView,
  type DesignDecisionDetailView,
  type DesignDecisionResponse,
  type DesignGenerationJobView,
  type DesignGenerationResponse,
  type DesignRenderJobView,
  type DesignRoundView,
  type DesignStudioActivityView,
  type DesignStudyBriefLinkView,
  type DesignStudyDetailView,
  type DesignVariantDetailView,
  type RequestDesignGenerationRequest,
  type RequestDesignRenderRequest,
  type RequestDesignRenderResponse,
  type StudioApi,
  type StudioApiErrorShape,
  type StudioListStudiesQuery,
  type StudioLivePreviewStatusView,
  type StudioPreviewContext,
  type StudioPreviewDescriptor,
  type StudioProjectView,
  type StudioRebuildResponse,
  type StudioSessionView,
  type StudioStudySnapshot,
  type StudioTransport,
  type StudioTransportRequest,
  type StudioTransportResponse,
  type UpdateDesignBriefRequest,
  type VariantDecisionRequest,
} from "./types";

function encodeQuery(query: StudioTransportRequest["query"]): string {
  if (!query) return "";
  const params = new URLSearchParams();
  for (const [key, raw] of Object.entries(query)) {
    if (raw === undefined) continue;
    if (Array.isArray(raw)) {
      for (const value of raw) params.append(key, value);
    } else {
      params.append(key, String(raw));
    }
  }
  const encoded = params.toString();
  return encoded ? `?${encoded}` : "";
}

function errorFromResponse(response: StudioTransportResponse): StudioApiError {
  const body = response.body as { error?: Partial<StudioApiErrorShape> } | null | undefined;
  const error = body && typeof body === "object" ? body.error : undefined;
  if (error && typeof error === "object") {
    return new StudioApiError(response.status, error);
  }
  return new StudioApiError(response.status, null);
}

interface SendResult<T> {
  data: T;
  response: StudioTransportResponse;
}

async function send<T>(
  transport: StudioTransport,
  request: Omit<StudioTransportRequest, "method" | "path"> & {
    method: StudioTransportRequest["method"];
    path: string;
  },
): Promise<SendResult<T>> {
  let response: StudioTransportResponse;
  try {
    response = await transport(request);
  } catch (error) {
    if (error instanceof StudioApiError) throw error;
    throw new StudioApiError(0, {
      code: "network_error",
      message: error instanceof Error ? error.message : "Network request failed.",
      retryable: true,
    });
  }
  if (!response.ok || response.status < 200 || response.status >= 300) {
    throw errorFromResponse(response);
  }
  return { data: response.body as T, response };
}

async function collectPages<T>(
  transport: StudioTransport,
  path: string,
  query: NonNullable<StudioTransportRequest["query"]>,
  map: (body: unknown) => { items: T[]; has_more?: boolean; next_cursor?: string },
): Promise<T[]> {
  const items: T[] = [];
  let cursor: string | undefined;
  for (let pageIndex = 0; pageIndex < 20; pageIndex += 1) {
    const { data } = await send<unknown>(transport, {
      method: "GET",
      path,
      query: { ...query, ...(cursor ? { cursor } : {}) },
    });
    const page = map(data);
    items.push(...page.items);
    if (!page.has_more || !page.next_cursor) break;
    cursor = page.next_cursor;
  }
  return items;
}

function headerValue(response: StudioTransportResponse, name: string): string | undefined {
  const headers = response.headers;
  if (!headers) return undefined;
  const key = name.toLowerCase();
  if (typeof headers[key] === "string") return headers[key];
  for (const [candidate, value] of Object.entries(headers)) {
    if (candidate.toLowerCase() === key) return value;
  }
  return undefined;
}

function withBody<T extends object>(value: T): T | undefined {
  return Object.keys(value).length > 0 ? value : undefined;
}

function studySnapshot(study: DesignStudyDetailView, response: StudioTransportResponse): StudioStudySnapshot {
  const revision = typeof study.revision === "number" ? study.revision : 0;
  const etag = response.etag ?? headerValue(response, "etag");
  return {
    study,
    revision,
    ...(etag ? { etag } : {}),
  };
}

export interface StudioPreviewOptions {
  /**
   * Optional dedicated P4-07 preview origin (absolute http/https URL). Relative preview paths are
   * resolved against this origin; the app WebView origin is used when omitted. Invalid origins
   * disable preview URLs (fail closed).
   */
  baseUrl?: string;
  previewPath?: (ctx: StudioPreviewContext) => string | null;
  screenshotPath?: (ctx: StudioPreviewContext) => string | null;
  descriptorPath?: (ctx: StudioPreviewContext) => string | null;
  rebuildPath?: (ctx: StudioPreviewContext) => string | null;
  /** Set false to omit the optional P4-07 rebuild request method from the adapter. */
  enableRebuild?: boolean;
  /** Custom rebuild transport hook (e.g. Rust proxy command); overrides the default POST. */
  requestRebuild?: (
    ctx: StudioPreviewContext,
    transport: StudioTransport,
    options: { expectedRevision?: number; idempotencyKey: string },
  ) => Promise<StudioRebuildResponse>;
}

export interface StudioApiOptions {
  preview?: StudioPreviewOptions;
  /** Injectable idempotency key generator (tests pass deterministic keys). */
  idempotencyKey?: () => string;
}

/** P4-07 sanitized variant preview endpoint (opaque sandboxed iframe, strict CSP). */
const defaultPreviewPath = (ctx: StudioPreviewContext): string =>
  `/api/v1/design/variants/${encodeURIComponent(ctx.variantId)}/preview`;

/**
 * P4-07 serves verified raster previews/screenshots through the artifact preview endpoint; the
 * variant payload only carries the screenshot artifact id, so the URL is null until it exists.
 */
const defaultScreenshotPath = (ctx: StudioPreviewContext): string | null =>
  ctx.screenshotArtifactId
    ? `/api/v1/artifacts/${encodeURIComponent(ctx.screenshotArtifactId)}/preview`
    : null;

/** P4-07 preview descriptor endpoint (artifact health, preview origin, latest rebuild). */
const defaultDescriptorPath = (ctx: StudioPreviewContext): string =>
  `/api/v1/design/variants/${encodeURIComponent(ctx.variantId)}/preview/descriptor`;

/** P4-07 manual rebuild endpoint (POST, manager+ project role, Idempotency-Key/If-Match). */
const defaultRebuildPath = (ctx: StudioPreviewContext): string =>
  `/api/v1/projects/${encodeURIComponent(ctx.projectId)}/design/variants/${encodeURIComponent(
    ctx.variantId,
  )}/rebuild`;

function joinPreviewUrl(base: string, path: string | null): string | null {
  if (!path) return null;
  if (/^https?:\/\//i.test(path)) {
    return sanitizePreviewUrl(path);
  }
  if (!path.startsWith("/") || path.startsWith("//")) {
    return sanitizePreviewUrl(path);
  }
  if (!base) return sanitizePreviewUrl(path);
  const safeBase = sanitizeExternalUrl(base);
  if (!safeBase) return null;
  const trimmed = safeBase.replace(/\/+$/, "");
  return sanitizePreviewUrl(`${trimmed}${path}`);
}

/**
 * Creates the wire-accurate Studio API adapter over an injectable transport. Authentication/CSRF
 * headers are owned by the shell transport; this adapter never stores or logs credentials. It
 * preserves optimistic concurrency (`If-Match`/`expected_revision`), idempotency keys and typed
 * error envelopes, and computes P4-07 preview/screenshot URLs without ever fetching stored HTML.
 */
export function createStudioApi(
  transport: StudioTransport,
  options: StudioApiOptions = {},
): StudioApi {
  const preview = options.preview ?? {};
  const nextKey = options.idempotencyKey ?? newIdempotencyKey;
  const resolveKey = (explicit?: string) => explicit ?? nextKey();
  const base = `/api/v1/projects`;
  const studyBase = (projectId: string, studyId: string) =>
    `${base}/${encodeURIComponent(projectId)}/design/studies/${encodeURIComponent(studyId)}`;

  const previewBase = preview.baseUrl ?? "";
  const validPreviewBase =
    previewBase === ""
      ? ""
      : sanitizeExternalUrl(previewBase) !== null
        ? previewBase.replace(/\/+$/, "")
        : null;

  const previewUrl = (
    ctx: StudioPreviewContext,
    pathBuilder: (ctx: StudioPreviewContext) => string | null,
  ): string | null => {
    if (validPreviewBase === null) return null;
    return joinPreviewUrl(validPreviewBase, pathBuilder(ctx));
  };

  async function requestRebuild(
    projectId: string,
    studyId: string,
    variantId: string,
    expectedRevision?: number,
    idempotencyKey?: string,
  ): Promise<StudioRebuildResponse> {
    const ctx: StudioPreviewContext = { projectId, studyId, variantId };
    const key = resolveKey(idempotencyKey);
    if (preview.requestRebuild) {
      return preview.requestRebuild(ctx, transport, {
        ...(expectedRevision !== undefined ? { expectedRevision } : {}),
        idempotencyKey: key,
      });
    }
    const path = (preview.rebuildPath ?? defaultRebuildPath)(ctx);
    if (!path) {
      throw new StudioApiError(0, {
        code: "preview_unavailable",
        message: "Rebuild is not available in this build.",
      });
    }
    const { data, response } = await send<unknown>(transport, {
      method: "POST",
      path,
      body: {
        ...(expectedRevision !== undefined ? { expected_revision: expectedRevision } : {}),
      },
      ...(expectedRevision !== undefined ? { ifMatch: `W/"${expectedRevision}"` } : {}),
      idempotencyKey: key,
    });
    const record =
      data && typeof data === "object" ? (data as Record<string, unknown>) : undefined;
    const job =
      record && record.job && typeof record.job === "object"
        ? (record.job as Record<string, unknown>)
        : undefined;
    const rawStatus = job?.state ?? record?.status;
    const rawJobId = job?.id ?? record?.job_id ?? record?.jobId;
    const rawMessage = job?.failure_message ?? record?.message;
    const replayed =
      Boolean(record?.replayed) || headerValue(response, "x-atrium-idempotent-replay") === "true";
    return {
      requested: true,
      ...(typeof rawStatus === "string" ? { status: rawStatus } : { status: "requested" }),
      ...(typeof rawJobId === "string" ? { job_id: rawJobId } : {}),
      ...(typeof rawMessage === "string" ? { message: rawMessage } : {}),
      ...(replayed ? { replayed: true } : {}),
    };
  }

  const api: StudioApi = {
    allowLiveFrame: transport.allowLiveFrame !== false,
    ...(transport.loadPreview && !preview.baseUrl && !preview.previewPath && !preview.screenshotPath
      ? { loadPreview: transport.loadPreview } : {}),
    async getSession(): Promise<StudioSessionView> {
      const { data } = await send<StudioSessionView>(transport, {
        method: "GET",
        path: "/api/v1/auth/session",
      });
      return data;
    },

    async listProjects(): Promise<StudioProjectView[]> {
      const [active, archived] = await Promise.all([
        collectPages<StudioProjectView>(
          transport,
          "/api/v1/projects",
          { limit: 200, status: "active" },
          (body) => body as CursorPage<StudioProjectView>,
        ),
        collectPages<StudioProjectView>(
          transport,
          "/api/v1/projects",
          { limit: 200, status: "archived" },
          (body) => body as CursorPage<StudioProjectView>,
        ).catch(() => [] as StudioProjectView[]),
      ]);
      const seen = new Set<string>();
      return [...active, ...archived].filter((project) => {
        if (seen.has(project.id)) return false;
        seen.add(project.id);
        return true;
      });
    },

    async getActivity(projectId: string): Promise<DesignStudioActivityView> {
      const { data } = await send<DesignStudioActivityView>(transport, {
        method: "GET",
        path: `${base}/${encodeURIComponent(projectId)}/design/activity`,
      });
      return data;
    },

    async listStudies(
      projectId: string,
      query: StudioListStudiesQuery = {},
    ): Promise<CursorPage<DesignStudyDetailView>> {
      const { data } = await send<CursorPage<DesignStudyDetailView>>(transport, {
        method: "GET",
        path: `${base}/${encodeURIComponent(projectId)}/design/studies`,
        query: {
          limit: query.limit,
          cursor: query.cursor,
          status: query.status,
          q: query.q,
        },
      });
      return data;
    },

    async createStudy(
      projectId: string,
      input: CreateDesignStudyRequest,
      idempotencyKey?: string,
    ): Promise<StudioStudySnapshot> {
      // Server auto-approves the brief and queues deterministic automatic generation (2-3
      // variants); no DesignStudy task row is created.
      const { data, response } = await send<DesignStudyDetailView>(transport, {
        method: "POST",
        path: `${base}/${encodeURIComponent(projectId)}/design/studies`,
        body: withBody({
          title: input.title,
          brief: input.brief,
          ...(input.source_capture ? { source_capture: input.source_capture } : {}),
        })!,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      return studySnapshot(data, response);
    },

    async createStudyFromBrief(
      projectId: string,
      briefId: string,
      input: CreateBriefDesignStudyRequest,
      idempotencyKey?: string,
    ): Promise<CreateBriefDesignStudyResponse> {
      const body: Record<string, unknown> = {
        brief_revision: input.brief_revision,
        node_id: input.node_id,
        screen: input.screen ?? "brief_editor",
        state: input.state ?? {},
      };
      if (input.title !== undefined) body.title = input.title;
      if (input.brief !== undefined) body.brief = input.brief;
      const { data } = await send<CreateBriefDesignStudyResponse>(transport, {
        method: "POST",
        path: `${base}/${encodeURIComponent(projectId)}/briefs/${encodeURIComponent(
          briefId,
        )}/design-studies`,
        body,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      return data;
    },

    async getBriefLink(
      projectId: string,
      studyId: string,
    ): Promise<DesignStudyBriefLinkView | null> {
      try {
        const { data } = await send<DesignStudyBriefLinkView>(transport, {
          method: "GET",
          path: `${studyBase(projectId, studyId)}/brief-link`,
        });
        return data;
      } catch (error) {
        if (isNotFoundError(error)) return null;
        throw error;
      }
    },

    async getStudy(projectId: string, studyId: string): Promise<StudioStudySnapshot> {
      const { data, response } = await send<DesignStudyDetailView>(transport, {
        method: "GET",
        path: studyBase(projectId, studyId),
      });
      return studySnapshot(data, response);
    },

    async updateBrief(
      projectId: string,
      studyId: string,
      input: Pick<UpdateDesignBriefRequest, "title" | "brief">,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<StudioStudySnapshot> {
      const body: Record<string, unknown> = { expected_revision: expectedRevision };
      if (input.title !== undefined) body.title = input.title;
      if (input.brief !== undefined) body.brief = input.brief;
      const { data, response } = await send<DesignStudyDetailView>(transport, {
        method: "PATCH",
        path: studyBase(projectId, studyId),
        body,
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      return studySnapshot(data, response);
    },

    async listRounds(projectId: string, studyId: string): Promise<DesignRoundView[]> {
      const { data } = await send<CursorPage<DesignRoundView>>(transport, {
        method: "GET",
        path: `${studyBase(projectId, studyId)}/rounds`,
      });
      return data.items;
    },

    async listVariants(projectId: string, studyId: string): Promise<DesignVariantDetailView[]> {
      return collectPages<DesignVariantDetailView>(
        transport,
        `${studyBase(projectId, studyId)}/variants`,
        { limit: 200 },
        (body) => body as CursorPage<DesignVariantDetailView>,
      );
    },

    async listDecisions(projectId: string, studyId: string): Promise<DesignDecisionDetailView[]> {
      return collectPages<DesignDecisionDetailView>(
        transport,
        `${studyBase(projectId, studyId)}/decisions`,
        { limit: 200 },
        (body) => body as CursorPage<DesignDecisionDetailView>,
      );
    },

    async createDecision(
      projectId: string,
      studyId: string,
      input: CreateDesignDecisionRequest,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<DesignDecisionResponse> {
      const body: Record<string, unknown> = {
        decision: input.decision,
        expected_revision: expectedRevision,
      };
      if (input.variant_id !== undefined) body.variant_id = input.variant_id;
      if (input.expected_variant_revision !== undefined) body.expected_variant_revision = input.expected_variant_revision;
      if (input.feedback !== undefined) body.feedback = input.feedback;
      const { data } = await send<DesignDecisionResponse>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/decisions`,
        body,
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      return data;
    },

    async createVariantDecision(
      projectId: string,
      studyId: string,
      variantId: string,
      input: VariantDecisionRequest,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<DesignDecisionResponse> {
      const body: Record<string, unknown> = {
        decision: input.decision,
        expected_revision: expectedRevision,
      };
      if (input.expected_variant_revision !== undefined) body.expected_variant_revision = input.expected_variant_revision;
      if (input.feedback !== undefined) body.feedback = input.feedback;
      const { data } = await send<DesignDecisionResponse>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/variants/${encodeURIComponent(variantId)}/decisions`,
        body,
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      return data;
    },

    async listRenderJobs(projectId: string, studyId: string): Promise<DesignRenderJobView[]> {
      return collectPages<DesignRenderJobView>(
        transport,
        `${studyBase(projectId, studyId)}/renders`,
        { limit: 50 },
        (body) => body as CursorPage<DesignRenderJobView>,
      );
    },

    async getRenderJob(projectId: string, studyId: string, jobId: string): Promise<DesignRenderJobView> {
      const { data } = await send<DesignRenderJobView>(transport, {
        method: "GET",
        path: `${studyBase(projectId, studyId)}/renders/${encodeURIComponent(jobId)}`,
      });
      return data;
    },

    async listGenerationJobs(
      projectId: string,
      studyId: string,
    ): Promise<DesignGenerationJobView[]> {
      return collectPages<DesignGenerationJobView>(
        transport,
        `${studyBase(projectId, studyId)}/generations`,
        { limit: 50 },
        (body) => body as CursorPage<DesignGenerationJobView>,
      );
    },

    async getGenerationJob(
      projectId: string,
      studyId: string,
      jobId: string,
    ): Promise<DesignGenerationJobView> {
      const { data } = await send<DesignGenerationJobView>(transport, {
        method: "GET",
        path: `${studyBase(projectId, studyId)}/generations/${encodeURIComponent(jobId)}`,
      });
      return data;
    },

    async runOnlyGeneration(projectId, jobId, studyRevision, loopRevision) {
      const deadline = new Date(Date.now() + 15 * 60_000).toISOString();
      const { data } = await send<{
        project_id: string; only_generation_job_id: string; only_task_id?: string;
        revision: number; state: string; deadline_at: string;
      }>(transport, {
        method: "POST",
        path: `${base}/${encodeURIComponent(projectId)}/loop/resume`,
        ifMatch: `W/"${loopRevision}"`,
        body: {
          expected_revision: loopRevision, deadline_at: deadline,
          only_generation: { job_id: jobId, study_revision: studyRevision },
        },
      });
      if (data?.project_id !== projectId || data.only_generation_job_id !== jobId ||
          data.only_task_id != null || data.revision !== loopRevision + 1 ||
          data.state !== "active" || Date.parse(data.deadline_at) !== Date.parse(deadline)) {
        throw new StudioApiError(409, { code: "revision_conflict" });
      }
    },

    async requestGeneration(
      projectId: string,
      studyId: string,
      input: RequestDesignGenerationRequest,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<DesignGenerationResponse> {
      const body: Record<string, unknown> = { expected_revision: expectedRevision };
      if (input.variant_count !== undefined) body.variant_count = input.variant_count;
      const { data, response } = await send<DesignGenerationResponse>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/generations`,
        body,
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      const replayed =
        Boolean(data?.replayed) ||
        headerValue(response, "x-atrium-idempotent-replay") === "true";
      return { ...data, replayed };
    },

    async retryGeneration(
      projectId: string,
      studyId: string,
      jobId: string,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<DesignGenerationResponse> {
      const { data, response } = await send<DesignGenerationResponse>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/generations/${encodeURIComponent(jobId)}/retry`,
        body: { expected_revision: expectedRevision },
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      const replayed =
        Boolean(data?.replayed) ||
        headerValue(response, "x-atrium-idempotent-replay") === "true";
      return { ...data, replayed };
    },

    async requestRender(
      projectId: string,
      studyId: string,
      input: RequestDesignRenderRequest,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<RequestDesignRenderResponse> {
      const { data, response } = await send<RequestDesignRenderResponse>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/renders`,
        body: { ...input, expected_revision: expectedRevision },
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      const replayed =
        Boolean(data?.replayed) || headerValue(response, "x-atrium-idempotent-replay") === "true";
      return { ...data, replayed };
    },

    async retryRender(
      projectId: string,
      studyId: string,
      jobId: string,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<RequestDesignRenderResponse> {
      const { data, response } = await send<RequestDesignRenderResponse>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/renders/${encodeURIComponent(jobId)}/retry`,
        body: { expected_revision: expectedRevision },
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      const replayed =
        Boolean(data?.replayed) || headerValue(response, "x-atrium-idempotent-replay") === "true";
      return { ...data, replayed };
    },

    async listComments(projectId: string, studyId: string): Promise<DesignCommentView[]> {
      return collectPages<DesignCommentView>(
        transport,
        `${studyBase(projectId, studyId)}/comments`,
        { limit: 200 },
        (body) => body as CursorPage<DesignCommentView>,
      );
    },

    async createComment(
      projectId: string,
      studyId: string,
      input: CreateDesignCommentRequest,
      idempotencyKey?: string,
    ): Promise<DesignCommentView> {
      const body: Record<string, unknown> = { body: input.body };
      if (input.round_id !== undefined) body.round_id = input.round_id;
      if (input.variant_id !== undefined) body.variant_id = input.variant_id;
      const { data } = await send<DesignCommentView>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/comments`,
        body,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      return data;
    },

    async getHandoff(
      projectId: string,
      studyId: string,
    ): Promise<CreateDesignHandoffResponse | null> {
      try {
        const { data } = await send<CreateDesignHandoffResponse>(transport, {
          method: "GET",
          path: `${studyBase(projectId, studyId)}/decision-handoff`,
        });
        return data;
      } catch (error) {
        if (isNotFoundError(error)) return null;
        throw error;
      }
    },

    async createHandoff(
      projectId: string,
      studyId: string,
      input: CreateDesignHandoffRequest,
      expectedRevision: number,
      idempotencyKey?: string,
    ): Promise<CreateDesignHandoffResponse> {
      const body: Record<string, unknown> = { expected_revision: expectedRevision };
      if (input.variant_id !== undefined) body.variant_id = input.variant_id;
      if (input.decision_id !== undefined) body.decision_id = input.decision_id;
      if (input.title !== undefined) body.title = input.title;
      if (input.description !== undefined) body.description = input.description;
      if (input.acceptance_criteria !== undefined) {
        body.acceptance_criteria = input.acceptance_criteria;
      }
      const { data, response } = await send<CreateDesignHandoffResponse>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/decision-handoff`,
        body,
        ifMatch: `W/"${expectedRevision}"`,
        idempotencyKey: resolveKey(idempotencyKey),
      });
      const replayed =
        Boolean(data?.replayed) || headerValue(response, "x-atrium-idempotent-replay") === "true";
      return { ...data, replayed };
    },

    async getLivePreview(
      projectId: string,
      studyId: string,
    ): Promise<StudioLivePreviewStatusView> {
      const { data } = await send<StudioLivePreviewStatusView>(transport, {
        method: "GET",
        path: `${studyBase(projectId, studyId)}/live-preview`,
      });
      return data;
    },

    async startLivePreview(
      projectId: string,
      studyId: string,
      variantId: string,
    ): Promise<StudioLivePreviewStatusView> {
      const { data } = await send<StudioLivePreviewStatusView>(transport, {
        method: "POST",
        path: `${studyBase(projectId, studyId)}/live-preview`,
        body: { variant_id: variantId },
      });
      return data;
    },

    async stopLivePreview(
      projectId: string,
      studyId: string,
    ): Promise<StudioLivePreviewStatusView> {
      const { data } = await send<StudioLivePreviewStatusView>(transport, {
        method: "DELETE",
        path: `${studyBase(projectId, studyId)}/live-preview`,
      });
      return data;
    },

    variantPreviewUrl(ctx: StudioPreviewContext): string | null {
      return previewUrl(ctx, preview.previewPath ?? defaultPreviewPath);
    },

    variantScreenshotUrl(ctx: StudioPreviewContext): string | null {
      return previewUrl(ctx, preview.screenshotPath ?? defaultScreenshotPath);
    },

    async getPreviewDescriptor(
      projectId: string,
      studyId: string,
      variantId: string,
    ): Promise<StudioPreviewDescriptor | null> {
      const ctx: StudioPreviewContext = { projectId, studyId, variantId };
      const path = (preview.descriptorPath ?? defaultDescriptorPath)(ctx);
      if (!path) return null;
      try {
        const { data } = await send<StudioPreviewDescriptor>(transport, {
          method: "GET",
          path,
        });
        return data;
      } catch (error) {
        if (isNotFoundError(error)) return null;
        throw error;
      }
    },
  };

  if (preview.enableRebuild !== false) {
    api.requestRebuild = requestRebuild;
  }

  return api;
}

export interface StudioFetchTransportOptions {
  /** Server origin/profile URL (http/https); empty for same-origin. */
  baseUrl?: string;
  /** Injectable fetch for tests/custom runtimes (defaults to global fetch). */
  fetchImpl?: typeof fetch;
  /**
   * Supplies auth/CSRF headers from the shell's auth transport (e.g. `X-CSRF-Token`,
   * `Authorization`, or none with HttpOnly cookies). Called per request; never logged.
   */
  headers?: () => Record<string, string> | Promise<Record<string, string>>;
  credentials?: RequestCredentials;
}

/**
 * Default fetch-based transport. Auth/CSRF header injection is delegated to the shell-provided
 * `headers` callback; session cookies use `credentials: "include"`. Tokens are never placed in
 * URLs, cached or persisted by this module.
 */
export function createFetchTransport(options: StudioFetchTransportOptions = {}): StudioTransport {
  const baseUrl = (options.baseUrl ?? "").replace(/\/+$/, "");
  const transport: StudioTransport = async (request) => {
    const fetchImpl = options.fetchImpl ?? globalThis.fetch;
    if (!fetchImpl) {
      throw new StudioApiError(0, { code: "network_error", message: "fetch is unavailable" });
    }
    const headers: Record<string, string> = {
      Accept: "application/json",
      ...(request.body !== undefined ? { "Content-Type": "application/json" } : {}),
      ...(request.ifMatch ? { "If-Match": request.ifMatch } : {}),
      ...(request.idempotencyKey ? { "Idempotency-Key": request.idempotencyKey } : {}),
      ...(options.headers ? await options.headers() : {}),
      ...(request.headers ?? {}),
    };
    const url = `${baseUrl}${request.path}${encodeQuery(request.query)}`;
    const init: RequestInit = {
      method: request.method,
      headers,
      credentials: options.credentials ?? "include",
      ...(request.body !== undefined ? { body: JSON.stringify(request.body) } : {}),
      ...(request.signal ? { signal: request.signal } : {}),
    };
    const response = await fetchImpl(url, init);
    const text = await response.text();
    let body: unknown = null;
    if (text.length > 0) {
      try {
        body = JSON.parse(text) as unknown;
      } catch {
        body = null;
      }
    }
    const responseHeaders: Record<string, string> = {};
    response.headers.forEach((value, key) => {
      responseHeaders[key.toLowerCase()] = value;
    });
    const etag = response.headers.get("etag") ?? responseHeaders.etag;
    return {
      status: response.status,
      ok: response.ok,
      body,
      ...(etag ? { etag } : {}),
      headers: responseHeaders,
    };
  };
  transport.loadPreview = (path, mode, artifacts) => protectedPreview(async (url) => {
    const response = await (options.fetchImpl ?? globalThis.fetch)(`${baseUrl}${url}`, {
      method: "GET",
      credentials: options.credentials ?? "include",
      headers: await options.headers?.(),
      redirect: "error",
    });
    const content_type = response.headers.get("content-type");
    const preview_state = response.headers.get("x-atrium-preview-state");
    if (!response.ok || preview_state !== "available") throw new Error("Preview unavailable");
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (bytes.length > 16 * 1024 * 1024) throw new Error("Preview too large");
    let body = "";
    if (content_type?.startsWith("image/")) {
      for (let i = 0; i < bytes.length; i += 0x6000) {
        body += btoa(String.fromCharCode(...bytes.subarray(i, i + 0x6000)));
      }
    } else {
      body = new TextDecoder().decode(bytes);
    }
    return { status: response.status, body, content_type, preview_state };
  }, path, mode, artifacts);
  return transport;
}


