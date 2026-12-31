/**
 * Runtime adapters that wire the self-contained P6-03/P6-04/P5-05 modules into the P6-01 shell.
 *
 * All JSON traffic goes through the Rust authenticated proxy (`NativeBridge.apiRequest`); tokens,
 * cookies and CSRF secrets never enter the WebView or these adapters. Capture uploads/drafts/
 * intake use the P5-05 Rust capture commands through the injected Tauri invoke bridge.
 */
import type { AtriumApiClient } from "../../lib/api/client";
import { protectedPreview } from "../../modules/studio/protected-preview";
import { toAtriumApiError } from "../../lib/api/errors";
import type { AccountScope, DesktopRuntime } from "../../lib/runtime/types";
import type { ConnectionState } from "../../lib/events/client";
import {
  createTauriCaptureModuleDefaults,
  type CaptureModuleDefaults,
} from "../../modules/capture/tauri-native";
import { CaptureApiError } from "../../modules/capture/errors";
import { createMemoryDraftStorage } from "../../modules/capture/storage";
import { createUnavailableCaptureProvider } from "../../modules/capture/provider";
import type { CaptureApi } from "../../modules/capture/types";
import type { StudioTransport, StudioTransportRequest, StudioTransportResponse } from "../../modules/studio";
import type { HubTransport, HubTransportRequest, HubTransportResponse } from "../../modules/hub";
import type { BriefConnectionStatus } from "../../modules/brief";

type QueryValue = string | number | boolean | string[] | undefined;

function encodeQuery(query: Record<string, QueryValue> | undefined): string {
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

function parseBody(body: string): unknown {
  if (!body || body.trim() === "") return null;
  try {
    return JSON.parse(body) as unknown;
  } catch {
    return null;
  }
}

async function requestThroughProxy(
  apiClient: AtriumApiClient,
  request: {
    method: string;
    path: string;
    query?: Record<string, QueryValue>;
    body?: unknown;
    idempotencyKey?: string;
    ifMatch?: string;
  },
): Promise<StudioTransportResponse> {
  const path = `${request.path}${encodeQuery(request.query)}`;
  let revision: number | undefined;
  if (request.ifMatch !== undefined) {
    const digits = /^W\/"(0|[1-9]\d*)"$/.exec(request.ifMatch)?.[1];
    revision = Number(digits);
    if (!Number.isSafeInteger(revision)) {
      return { status: 400, ok: false, body: { error: { code: "malformed_request", message: "Invalid revision." } } };
    }
  }
  try {
    const response = await apiClient.raw(
      request.method,
      path,
      request.body,
      request.idempotencyKey,
      revision,
    );
    const etag = response.etag ?? undefined;
    return {
      status: response.status,
      ok: response.status >= 200 && response.status < 300,
      body: parseBody(response.body),
      ...(etag ? { etag } : {}),
      headers: etag ? { etag } : {},
    };
  } catch (error) {
    const typed = toAtriumApiError(error);
    const status = typed.status ?? 0;
    return {
      status,
      ok: false,
      body: {
        error: {
          code: typed.code,
          message: typed.message,
          request_id: typed.requestId,
          retryable: typed.retryable,
          ...(typed.details && { details: typed.details }),
        },
      },
    };
  }
}

/**
 * Hub requests can carry a numeric revision and an optional submission key.
 */
export function createHubBridgeTransport(apiClient: AtriumApiClient): HubTransport {
  return async (request: HubTransportRequest): Promise<HubTransportResponse> => {
    const response = await requestThroughProxy(apiClient, {
      method: request.method,
      path: request.path,
      query: request.query as Record<string, QueryValue> | undefined,
      body: request.body,
      ifMatch: request.ifMatch,
      idempotencyKey: request.idempotencyKey,
    });
    return response;
  };
}

/** Studio requests can carry both a revision and a bounded idempotency key. */
export function createStudioBridgeTransport(apiClient: AtriumApiClient): StudioTransport {
  const transport: StudioTransport = async (request: StudioTransportRequest): Promise<StudioTransportResponse> => {
    const response = await requestThroughProxy(apiClient, {
      method: request.method,
      path: request.path,
      query: request.query as Record<string, QueryValue> | undefined,
      body: request.body,
      ifMatch: request.ifMatch,
      idempotencyKey: request.idempotencyKey,
    });
    return response;
  };
  transport.loadPreview = (path, mode, artifacts) =>
    protectedPreview((url) => apiClient.raw("GET", url), path, mode, artifacts);
  // The packaged WebView restricts frame-src to local media and Brief prototypes.
  // Never send a signed URL to a blocked frame or include it in a CSP report.
  transport.allowLiveFrame = false;
  return transport;
}

/** Connection state mapping for the P5-05 Capture module context. */
export function captureConnectionState(state: ConnectionState): "online" | "offline" | "reconnecting" | "unknown" {
  if (state === "live" || state === "idle" || state === "closed") return "online";
  if (state === "reconnecting" || state === "connecting") return "reconnecting";
  if (state === "offline") return "offline";
  return "unknown";
}

/** Connection state mapping for the P6-06 Brief shell. */
export function briefConnectionState(state: ConnectionState): BriefConnectionStatus {
  if (state === "live" || state === "idle" || state === "closed") return "online";
  if (state === "reconnecting" || state === "connecting") return "reconnecting";
  if (state === "offline" || state === "revoked" || state === "error") return "offline";
  return "unknown";
}

function unavailableCaptureApi(): CaptureApi {
  const fail = async (): Promise<never> => {
    throw new CaptureApiError({
      code: "capture_backend_unavailable",
      message: "Screen capture is unavailable on this build.",
      status: null,
      retryable: false,
    });
  };
  return {
    uploadCapture: fail,
    createTaskFromCapture: fail,
    attachCapture: fail,
  };
}

/**
 * Resolves capture provider/API/storage defaults for the active runtime. Tauri runtimes use the
 * P5-05 Rust commands (`capture_*`) with keyring credential resolution; non-Tauri previews/tests
 * without an invoke bridge get a fail-closed provider and in-memory draft storage.
 */
export function createCaptureDefaultsForRuntime(
  runtime: DesktopRuntime,
  owner: AccountScope,
): CaptureModuleDefaults {
  if (typeof runtime.invoke === "function") {
    return createTauriCaptureModuleDefaults({
      invoke: runtime.invoke,
      owner,
    });
  }
  return {
    provider: createUnavailableCaptureProvider("capture_backend_unavailable"),
    api: unavailableCaptureApi(),
    storage: createMemoryDraftStorage(),
  };
}
