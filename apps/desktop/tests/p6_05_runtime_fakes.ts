/**
 * Shared fake runtime API server + capture invoke bridge for P6-05/P6-06 runtime integration
 * tests. Mirrors the documented wire contracts (no secrets; token fixtures are obvious fakes).
 */
import type { ApiResponse, AuthSessionView, ProxyRequest } from "../src/lib/runtime/types";
import type { DesktopRuntime } from "../src/lib/runtime/types";
import { createFakeRuntime, type FakeRuntime } from "./helpers/fake-runtime";
import type { DesktopCaptureDraft } from "../src/modules/capture/types";
import { createFakeStorage, defaultReceipt, makeDraft } from "./p5_05_fakes";
import { makeBrief } from "./p8_01_brief_fakes";

export const RUNTIME_ACCOUNT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02";
export const RUNTIME_PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
export const RUNTIME_PROJECT_ID_2 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11";
export const RUNTIME_TOKEN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e90";
export const RUNTIME_CREATED_TOKEN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e91";
export const RUNTIME_CREATED_TOKEN = `atr_pat_${"C".repeat(43)}`;
export const RUNTIME_TIME = "2026-12-16T10:00:00.000Z";
export const RUNTIME_STUDY_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01";
export const RUNTIME_STUDY_ROUND_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f10";
export const RUNTIME_GENERATION_JOB_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f32";

export const RUNTIME_PROJECTS = [
  {
    id: RUNTIME_PROJECT_ID,
    name: "Checkout Revamp",
    slug: "checkout",
    description: "Storefront checkout work.",
    status: "active",
    default_branch: "dev",
    review_policy: "human_approval",
    settings: {},
    created_by: RUNTIME_ACCOUNT_ID,
    revision: 1,
    created_at: RUNTIME_TIME,
    updated_at: RUNTIME_TIME,
  },
  {
    id: RUNTIME_PROJECT_ID_2,
    name: "Billing Portal",
    slug: "billing",
    description: "Billing self-service.",
    status: "active",
    default_branch: "dev",
    review_policy: "human_approval",
    settings: {},
    created_by: RUNTIME_ACCOUNT_ID,
    revision: 1,
    created_at: RUNTIME_TIME,
    updated_at: RUNTIME_TIME,
  },
] as const;

export function makeRuntimeSession(): AuthSessionView {
  return {
    account: {
      id: RUNTIME_ACCOUNT_ID,
      email: "erik@example.test",
      display_name: "Erik Bolya",
      global_role: "owner",
      status: "active",
      revision: 1,
    },
    principal: {
      kind: "session",
      account_id: RUNTIME_ACCOUNT_ID,
      global_role: "owner",
      scopes: [
        "project:read",
        "project:write",
        "task:read",
        "task:write",
        "task:queue",
        "task:review",
        "run:read",
        "run:cancel",
        "design:read",
        "design:write",
        "design:decide",
        "capture:write",
        "artifact:read",
        "events:read",
        "knowledge:propose",
      ],
      project_ids: [],
      read_only: false,
    },
    available_projects: RUNTIME_PROJECTS.map((project) => ({
      id: project.id,
      name: project.name,
      slug: project.slug,
      status: project.status,
      role: "manager",
    })),
    csrf_token: "csrf-runtime-test",
    server_time: RUNTIME_TIME,
  };
}

export interface RuntimeTokenMeta {
  id: string;
  account_id: string;
  name: string;
  token_prefix: string;
  scopes: string[];
  project_ids: string[];
  read_only: boolean;
  created_at: string;
  updated_at: string;
  revoked_at?: string;
}

export interface RuntimePairingState {
  tokens: RuntimeTokenMeta[];
  createRequests: Array<Record<string, unknown>>;
  revokedIds: string[];
  createdTokenValue: string;
}

function json(status: number, body: unknown, extra: Partial<ApiResponse> = {}): ApiResponse {
  return {
    status,
    body: JSON.stringify(body),
    content_type: "application/json",
    ...extra,
  };
}

function notFound(requestId = "req-runtime-test"): ApiResponse {
  return json(404, {
    error: {
      code: "not_found",
      message: "Not found.",
      request_id: requestId,
      retryable: false,
    },
  });
}

export function makeRuntimeServer(options: {
  tokens?: RuntimeTokenMeta[];
  preferencesLocale?: "en" | "cs";
  authSession?: AuthSessionView;
} = {}) {
  const state: RuntimePairingState = {
    tokens: options.tokens ? options.tokens.map((token) => ({ ...token })) : [],
    createRequests: [],
    revokedIds: [],
    createdTokenValue: RUNTIME_CREATED_TOKEN,
  };
  const session = options.authSession ?? makeRuntimeSession();
  const requestIds: string[] = [];
  const designStudies = new Map<string, Record<string, unknown>>();
  const designRounds = new Map<string, Record<string, unknown>[]>();
  const designGenerationJobs = new Map<string, Record<string, unknown>[]>();

  const handler = (request: ProxyRequest): ApiResponse => {
    requestIds.push(`${request.method} ${request.path}`);
    const url = new URL(request.path, "http://localhost");
    const pathname = url.pathname;
    const method = request.method.toUpperCase();
    if (method === "GET" && pathname === `/api/v1/projects/${RUNTIME_PROJECT_ID}/briefs`) {
      const brief = makeBrief({ project_id: RUNTIME_PROJECT_ID });
      return json(200, { items: [brief], has_more: false });
    }

    if (method === "GET" && pathname === "/api/v1/projects") {
      const status = url.searchParams.get("status");
      const items =
        status === "archived"
          ? []
          : RUNTIME_PROJECTS.map((project) => ({ ...project }));
      return json(200, { items, next_cursor: null, has_more: false });
    }
    if (method === "GET" && pathname === "/api/v1/auth/session") {
      return json(200, session);
    }
    if (method === "GET" && pathname === "/api/v1/me/preferences") {
      return json(
        200,
        {
          schema_version: 1,
          revision: 1,
          updated_at: RUNTIME_TIME,
          theme_id: "atrium-dark",
          density: "compact",
          locale: options.preferencesLocale ?? "en",
          layout: {},
          custom_themes: [],
        },
        { etag: 'W/"1"' },
      );
    }
    if (method === "PUT" && pathname === "/api/v1/me/preferences") {
      const body = (request.body ?? {}) as Record<string, unknown>;
      return json(
        200,
        {
          schema_version: 1,
          revision: 2,
          updated_at: RUNTIME_TIME,
          theme_id: typeof body.theme_id === "string" ? body.theme_id : "atrium-dark",
          density: typeof body.density === "string" ? body.density : "compact",
          locale: body.locale === "cs" ? "cs" : "en",
          layout: {},
          custom_themes: [],
        },
        { etag: 'W/"2"' },
      );
    }
    if (method === "GET" && pathname === "/api/v1/me/notifications") {
      return json(200, { items: [], next_cursor: null, has_more: false });
    }
    if (method === "GET" && pathname === "/api/v1/me/notifications/unread-count") {
      return json(200, { unread_count: 0 });
    }
    if (method === "GET" && /^\/api\/v1\/projects\/[^/]+\/needs-attention$/.test(pathname)) {
      const projectId = pathname.split("/")[4] ?? RUNTIME_PROJECT_ID;
      return json(200, {
        project_id: projectId,
        generated_at: RUNTIME_TIME,
        total: 0,
        counts: [],
        items: [],
        truncated: false,
      });
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/projects\/[^/]+\/board$/.test(pathname)
    ) {
      const projectId = pathname.split("/")[4] ?? RUNTIME_PROJECT_ID;
      return json(
        200,
        {
          project_id: projectId,
          revision: 1,
          as_of_seq: 0,
          server_time: RUNTIME_TIME,
          counts: { queued: 0, in_progress: 0, failed: 0, done: 0, cancelled: 0, total: 0 },
          total_count: 0,
          items: [],
          has_more: false,
        },
        { stream_seq: 0 },
      );
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/projects\/[^/]+\/design\/studies$/.test(pathname)
    ) {
      const projectId = pathname.split("/")[4] ?? RUNTIME_PROJECT_ID;
      const items = [...designStudies.values()].filter(
        (study) => study.project_id === projectId,
      );
      return json(200, { items, next_cursor: null, has_more: false });
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/projects\/[^/]+\/design\/studies$/.test(pathname)
    ) {
      const projectId = pathname.split("/")[4] ?? RUNTIME_PROJECT_ID;
      const body = (request.body ?? {}) as Record<string, unknown>;
      const title = typeof body.title === "string" ? body.title : "Design study";
      const brief = typeof body.brief === "string" ? body.brief : "";
      const created: Record<string, unknown> = {
        id: RUNTIME_STUDY_ID,
        project_id: projectId,
        title,
        brief,
        status: "brief_ready",
        state: "generating",
        brief_approved_by: RUNTIME_ACCOUNT_ID,
        brief_approved_at: RUNTIME_TIME,
        active_round_id: RUNTIME_STUDY_ROUND_ID,
        generation_job_id: RUNTIME_GENERATION_JOB_ID,
        generation_state: "queued",
        generation_retryable: false,
        created_by: RUNTIME_ACCOUNT_ID,
        revision: 1,
        created_at: RUNTIME_TIME,
        updated_at: RUNTIME_TIME,
      };
      designStudies.set(RUNTIME_STUDY_ID, created);
      designRounds.set(RUNTIME_STUDY_ID, [
        {
          id: RUNTIME_STUDY_ROUND_ID,
          study_id: RUNTIME_STUDY_ID,
          round_number: 1,
          brief_snapshot: brief,
          adapter: "static-html",
          adapter_config: {},
          source_ref: "dev",
          state: "brief_ready",
          created_at: RUNTIME_TIME,
          updated_at: RUNTIME_TIME,
        },
      ]);
      designGenerationJobs.set(RUNTIME_STUDY_ID, [
        {
          id: RUNTIME_GENERATION_JOB_ID,
          project_id: projectId,
          study_id: RUNTIME_STUDY_ID,
          round_id: RUNTIME_STUDY_ROUND_ID,
          idempotency_key: "design.generate:runtime",
          plan_hash: "sha256:runtimeplan",
          request_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f92",
          source_ref: "dev",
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
          state: "queued",
          attempt: 0,
          infrastructure_attempts: 0,
          task_attempts: 0,
          retryable: false,
          warnings: [],
          adapter_versions: [],
          artifact_refs: [],
          metadata: {},
          created_by: RUNTIME_ACCOUNT_ID,
          created_at: RUNTIME_TIME,
          updated_at: RUNTIME_TIME,
        },
      ]);
      return json(200, created, { etag: 'W/"1"' });
    }
    const studyMatch = /^\/api\/v1\/projects\/[^/]+\/design\/studies\/([^/]+)$/.exec(pathname);
    if (method === "GET" && studyMatch) {
      const study = designStudies.get(studyMatch[1] ?? "");
      if (!study) return notFound();
      return json(200, study, { etag: `W/"${String(study.revision ?? 1)}"` });
    }
    const roundsMatch = /^\/api\/v1\/projects\/[^/]+\/design\/studies\/([^/]+)\/rounds$/.exec(
      pathname,
    );
    if (method === "GET" && roundsMatch) {
      const studyId = roundsMatch[1] ?? "";
      if (!designStudies.has(studyId)) return notFound();
      return json(200, { items: designRounds.get(studyId) ?? [], has_more: false });
    }
    const generationsMatch =
      /^\/api\/v1\/projects\/[^/]+\/design\/studies\/([^/]+)\/generations$/.exec(pathname);
    if (method === "GET" && generationsMatch) {
      const studyId = generationsMatch[1] ?? "";
      if (!designStudies.has(studyId)) return notFound();
      return json(200, {
        items: designGenerationJobs.get(studyId) ?? [],
        has_more: false,
      });
    }
    const emptyCollections =
      /^\/api\/v1\/projects\/[^/]+\/design\/studies\/([^/]+)\/(variants|decisions|renders|comments)$/.exec(
        pathname,
      );
    if (method === "GET" && emptyCollections) {
      const studyId = emptyCollections[1] ?? "";
      if (!designStudies.has(studyId)) return notFound();
      return json(200, { items: [], has_more: false });
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/projects\/[^/]+\/design\/studies\/[^/]+\/decision-handoff$/.test(
        pathname,
      )
    ) {
      return notFound();
    }
    if (method === "GET" && pathname === "/api/v1/me/tokens") {
      return json(200, {
        items: state.tokens.map((token) => ({ ...token })),
        next_cursor: null,
        has_more: false,
      });
    }
    if (method === "POST" && pathname === "/api/v1/me/tokens") {
      const body = (request.body ?? {}) as Record<string, unknown>;
      state.createRequests.push(JSON.parse(JSON.stringify(body)) as Record<string, unknown>);
      const scopes = Array.isArray(body.scopes) ? body.scopes.map(String) : [];
      const projectIds = Array.isArray(body.project_ids)
        ? body.project_ids.map(String)
        : [];
      const name = typeof body.name === "string" ? body.name : "Atrium Capture on Desktop";
      const pat: RuntimeTokenMeta = {
        id: RUNTIME_CREATED_TOKEN_ID,
        account_id: RUNTIME_ACCOUNT_ID,
        name,
        token_prefix: "atr_pat_CCCCCCCC",
        scopes,
        project_ids: projectIds,
        read_only: body.read_only === true,
        created_at: RUNTIME_TIME,
        updated_at: RUNTIME_TIME,
      };
      state.tokens = [pat, ...state.tokens.filter((item) => item.id !== pat.id)];
      return json(200, { token: state.createdTokenValue, pat });
    }
    if (method === "DELETE" && /^\/api\/v1\/me\/tokens\/[^/]+$/.test(pathname)) {
      const tokenId = pathname.split("/").pop() ?? "";
      state.revokedIds.push(tokenId);
      const existing = state.tokens.find((token) => token.id === tokenId);
      const pat: RuntimeTokenMeta = {
        ...(existing ?? {
          id: tokenId,
          account_id: RUNTIME_ACCOUNT_ID,
          name: "Atrium Capture on Desktop",
          token_prefix: "atr_pat_CCCCCCCC",
          scopes: ["capture:write"],
          project_ids: [RUNTIME_PROJECT_ID],
          read_only: false,
          created_at: RUNTIME_TIME,
          updated_at: RUNTIME_TIME,
        }),
        revoked_at: RUNTIME_TIME,
      };
      state.tokens = state.tokens.filter((token) => token.id !== tokenId);
      return json(200, { pat });
    }
    return notFound();
  };

  return { handler, state, requestIds, designStudies, designGenerationJobs, session };
}

export function createRuntimeForTest(options: {
  server?: ReturnType<typeof makeRuntimeServer>;
  credentialKind?: "session" | "pat";
  locale?: "en" | "cs";
  initialLabel?: "hub" | "studio" | "capture" | "brief";
  withCaptureInvoke?: boolean;
  captureDraft?: DesktopCaptureDraft | null;
} = {}) {
  const server = options.server ?? makeRuntimeServer();
  const fake = createFakeRuntime({
    initialAuth: "authenticated",
    credentialKind: options.credentialKind ?? (server.session.principal.kind === "pat" ? "pat" : "session"),
    apiHandler: server.handler,
    session: {
      account: server.session.account,
      principal: server.session.principal,
      available_projects: server.session.available_projects,
    },
    settings: options.locale ? { locale: options.locale } : undefined,
  });
  const commands: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const drafts = createFakeStorage(options.captureDraft ? [options.captureDraft] : []);
  const invoke = async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
    commands.push({ command, args });
    switch (command) {
      case "capture_capabilities":
        return {
          screenshots: false,
          regions: false,
          windows: false,
          video: {
            available: false,
            max_duration_ms: 0,
            max_width: 0,
            max_height: 0,
            max_fps: 0,
            max_bytes: 0,
          },
          backend: "unavailable",
          platform: "test",
          unavailable_reason: "capture_backend_unavailable",
        };
      case "capture_list_sources":
        return [];
      case "capture_upload":
        return defaultReceipt();
      case "capture_draft_list":
        return drafts.list();
      case "capture_draft_load":
        return drafts.load(String(args?.draftId));
      case "capture_draft_save":
        return drafts.save(args?.draft as DesktopCaptureDraft, args?.expectedRevision as string | null);
      case "capture_draft_study":
        return drafts.studyRequest(String(args?.draftId), String(args?.captureId), String(args?.expectedRevision),
          args?.operation as Parameters<typeof drafts.studyRequest>[3]);
      case "capture_draft_delete":
        return drafts.delete(String(args?.draftId), String(args?.expectedRevision));
      case "capture_hotkey_unregister":
        return null;
      default:
        throw {
          code: "capture_backend_unavailable",
          message: "Capture command is unavailable in this test.",
          status: null,
          retryable: false,
        };
    }
  };
  const runtime: DesktopRuntime = options.withCaptureInvoke
    ? { ...fake.runtime, invoke }
    : fake.runtime;
  return { fake, runtime, server, commands };
}

export function failedCaptureDraft(overrides: Partial<DesktopCaptureDraft> = {}) {
  return makeDraft({
    page_title: "Display 1",
    upload_state: "failed",
    last_error: {
      code: "network_error",
      message: "The server is unreachable.",
      status: null,
      retryable: true,
    },
    ...overrides,
  });
}

export type RuntimeFake = FakeRuntime;
