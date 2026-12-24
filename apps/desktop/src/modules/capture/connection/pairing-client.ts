/**
 * Desktop-side pairing client for the Atrium Capture extension.
 *
 * Decision (P6-05): use the existing session-authenticated P1-05 token API
 * (`POST /api/v1/me/tokens`, CSRF handled by the P6-01 Rust proxy) to create a least-privilege,
 * non-admin PAT scoped to capture/task/read scopes and an explicit project allowlist. No pairing
 * endpoint, pairing code or server contract change is added. The plaintext token is returned
 * once and exists only in component state for explicit copy; it is never logged or stored.
 */
import type { ApiResult, AtriumApiClient } from "../../../lib/api/client";
import { toAtriumApiError } from "../../../lib/api/errors";
import { isUuid, validatePatInput } from "../../../lib/auth/validation";
import type { CaptureProjectOption } from "../types";

/** Bounded scopes offered to the extension. Never includes ops/audit/token/worker or wildcards. */
export const CAPTURE_PAIRING_SCOPES = [
  "project:read",
  "task:read",
  "task:write",
  "events:read",
  "artifact:read",
  "capture:read",
  "capture:write",
] as const;

export type CapturePairingScope = (typeof CAPTURE_PAIRING_SCOPES)[number];

export const REQUIRED_CAPTURE_PAIRING_SCOPE: CapturePairingScope = "capture:write";
export const CAPTURE_TOKEN_NAME_PREFIX = "Atrium Capture on ";
export const MAX_PAIRING_TOKEN_NAME = 120;
const MAX_LISTED_TOKENS = 100;

export type PairingErrorCode =
  | "project_required"
  | "project_not_visible"
  | "forbidden_scope"
  | "validation_failed"
  | "invalid_response"
  | "invalid_token_id"
  | "auth_required"
  | "session_expired"
  | "invalid_token"
  | "forbidden"
  | "insufficient_scope"
  | "rate_limited"
  | "network_error"
  | "request_failed";

export class PairingClientError extends Error {
  readonly code: PairingErrorCode | string;
  readonly status: number | null;
  readonly retryable: boolean;

  constructor(input: {
    code: PairingErrorCode | string;
    message: string;
    status?: number | null;
    retryable?: boolean;
  }) {
    super(input.message);
    this.name = "PairingClientError";
    this.code = input.code;
    this.status = input.status ?? null;
    this.retryable = Boolean(input.retryable);
  }
}

export interface PairingTokenMeta {
  id: string;
  name: string;
  token_prefix: string;
  scopes: string[];
  project_ids: string[];
  read_only: boolean;
  created_at: string | null;
  last_used_at: string | null;
  revoked_at: string | null;
}

export interface CreatePairingTokenInput {
  name?: string;
  scopes?: readonly string[];
  projectIds: readonly string[];
  visibleProjects: readonly CaptureProjectOption[];
  profileName?: string;
}

export interface CreatedPairingToken {
  /** Plaintext PAT returned once by the server; never persist or log. */
  token: string;
  pat: PairingTokenMeta;
}

export interface PairingClient {
  createToken(input: CreatePairingTokenInput): Promise<CreatedPairingToken>;
  listTokens(): Promise<PairingTokenMeta[]>;
  revokeToken(tokenId: string): Promise<PairingTokenMeta>;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function invalidResponse(message = "The server returned an unexpected token response."): PairingClientError {
  return new PairingClientError({ code: "invalid_response", message });
}

/** Validates/normalizes requested scopes against the fixed pairing allowlist. */
export function normalizePairingScopes(scopes?: readonly string[]): CapturePairingScope[] {
  const requested = scopes === undefined ? [...CAPTURE_PAIRING_SCOPES] : [...scopes];
  for (const scope of requested) {
    if (typeof scope !== "string" || !(CAPTURE_PAIRING_SCOPES as readonly string[]).includes(scope)) {
      throw new PairingClientError({
        code: "forbidden_scope",
        message: "Pairing tokens only accept least-privilege capture scopes.",
      });
    }
  }
  const allowed = new Set(requested);
  allowed.add(REQUIRED_CAPTURE_PAIRING_SCOPE);
  return CAPTURE_PAIRING_SCOPES.filter((scope) => allowed.has(scope));
}

/** Validates the project allowlist against the projects visible to the active profile. */
export function normalizePairingProjectIds(
  projectIds: readonly string[],
  visibleProjects: readonly CaptureProjectOption[],
): string[] {
  if (!Array.isArray(projectIds) || projectIds.length === 0) {
    throw new PairingClientError({
      code: "project_required",
      message: "Select at least one project for the capture token.",
    });
  }
  const visibleIds = new Set(visibleProjects.map((project) => project.id));
  const unique: string[] = [];
  for (const id of projectIds) {
    if (typeof id !== "string" || !isUuid(id)) {
      throw new PairingClientError({
        code: "project_not_visible",
        message: "Only projects visible to this profile can be selected.",
      });
    }
    if (!visibleIds.has(id)) {
      throw new PairingClientError({
        code: "project_not_visible",
        message: "Only projects visible to this profile can be selected.",
      });
    }
    if (!unique.includes(id)) unique.push(id);
  }
  if (unique.length === 0) {
    throw new PairingClientError({
      code: "project_required",
      message: "Select at least one project for the capture token.",
    });
  }
  return unique;
}

/** Builds a bounded, printable token name; defaults to "Atrium Capture on <profile>". */
export function buildCaptureTokenName(raw: string | undefined, profileName?: string): string {
  const fallbackProfile =
    String(profileName ?? "")
      .replace(/[\u0000-\u001f\u007f]/g, " ")
      .trim()
      .slice(0, 80) || "Desktop";
  const fallback = `${CAPTURE_TOKEN_NAME_PREFIX}${fallbackProfile}`;
  const candidate = (raw === undefined ? fallback : String(raw))
    .replace(/[\u0000-\u001f\u007f]/g, " ")
    .trim()
    .slice(0, MAX_PAIRING_TOKEN_NAME);
  if (!candidate) {
    throw new PairingClientError({
      code: "validation_failed",
      message: "Enter a token name.",
    });
  }
  return candidate;
}

function parseStringArray(value: unknown, max = 64): string[] {
  if (!Array.isArray(value)) return [];
  return value
    .filter((item): item is string => typeof item === "string" && item.length > 0 && item.length <= 320)
    .slice(0, max);
}

function parseTokenMeta(raw: unknown): PairingTokenMeta {
  if (!isRecord(raw)) throw invalidResponse();
  const id = raw.id;
  const name = raw.name;
  const prefix = raw.token_prefix;
  if (typeof id !== "string" || !isUuid(id)) throw invalidResponse();
  if (typeof name !== "string" || name.trim() === "" || name.length > MAX_PAIRING_TOKEN_NAME) {
    throw invalidResponse();
  }
  if (typeof prefix !== "string" || prefix.trim() === "" || prefix.length > 64) {
    throw invalidResponse();
  }
  const scopes = parseStringArray(raw.scopes);
  if (scopes.length === 0) throw invalidResponse();
  const projectIds = parseStringArray(raw.project_ids);
  if (projectIds.length === 0 || projectIds.some((projectId) => !isUuid(projectId))) {
    throw invalidResponse();
  }
  if (typeof raw.read_only !== "boolean") throw invalidResponse();
  const optionalString = (value: unknown): string | null =>
    typeof value === "string" && value.trim() !== "" ? value : null;
  return {
    id,
    name: name.trim(),
    token_prefix: prefix,
    scopes,
    project_ids: projectIds,
    read_only: raw.read_only,
    created_at: optionalString(raw.created_at),
    last_used_at: optionalString(raw.last_used_at),
    revoked_at: optionalString(raw.revoked_at),
  };
}

/** Strict parser for `POST /api/v1/me/tokens` returning a scoped, non-admin capture PAT. */
export function parsePairingTokenResponse(
  body: unknown,
  expected: { projectIds: readonly string[]; scopes: readonly CapturePairingScope[] },
): CreatedPairingToken {
  if (!isRecord(body) || typeof body.token !== "string" || !isRecord(body.pat)) {
    throw invalidResponse();
  }
  const validated = validatePatInput(body.token);
  if (!validated.ok || !validated.value) {
    throw invalidResponse();
  }
  const token = validated.value;
  if (token.startsWith("atr_agt_")) throw invalidResponse();
  const pat = parseTokenMeta(body.pat);
  if (pat.read_only) {
    throw invalidResponse("The server returned a read-only token; capture pairing was refused.");
  }
  const allowed = new Set<string>(CAPTURE_PAIRING_SCOPES);
  if (pat.scopes.some((scope) => !allowed.has(scope))) {
    throw invalidResponse("The server returned scopes outside the pairing allowlist.");
  }
  if (!pat.scopes.includes(REQUIRED_CAPTURE_PAIRING_SCOPE)) {
    throw invalidResponse("The server returned a token without capture:write.");
  }
  const requestedProjects = new Set(expected.projectIds);
  if (pat.project_ids.some((projectId) => !requestedProjects.has(projectId))) {
    throw invalidResponse("The server returned projects outside the selected allowlist.");
  }
  for (const scope of expected.scopes) {
    if (!pat.scopes.includes(scope)) {
      throw invalidResponse("The server returned a token with fewer scopes than requested.");
    }
  }
  return { token, pat };
}

function mapApiError(error: unknown): PairingClientError {
  if (error instanceof PairingClientError) return error;
  const typed = toAtriumApiError(error);
  return new PairingClientError({
    code: typed.code,
    message: typed.message,
    status: typed.status,
    retryable: typed.retryable,
  });
}

/** Production pairing client backed by the P6-01 Rust API proxy (`api_request`). */
export function createDesktopPairingClient(api: AtriumApiClient): PairingClient {
  return {
    async createToken(input) {
      let scopes: CapturePairingScope[];
      let projectIds: string[];
      let name: string;
      try {
        scopes = normalizePairingScopes(input.scopes);
        projectIds = normalizePairingProjectIds(input.projectIds, input.visibleProjects);
        name = buildCaptureTokenName(input.name, input.profileName);
      } catch (error) {
        throw mapApiError(error);
      }
      // Only the fixed, validated fields are sent; never admin/owner/ops scopes.
      const body = {
        name,
        scopes,
        project_ids: projectIds,
        read_only: false,
      };
      let result: ApiResult<unknown>;
      try {
        result = await api.request<unknown>("POST", "/api/v1/me/tokens", { body });
      } catch (error) {
        throw mapApiError(error);
      }
      return parsePairingTokenResponse(result.data, { projectIds, scopes });
    },

    async listTokens() {
      let result: ApiResult<unknown>;
      try {
        result = await api.request<unknown>("GET", "/api/v1/me/tokens?limit=200");
      } catch (error) {
        throw mapApiError(error);
      }
      if (!isRecord(result.data) || !Array.isArray(result.data.items)) {
        throw invalidResponse("The server returned an unexpected token list response.");
      }
      const allowedScopes = new Set<string>(CAPTURE_PAIRING_SCOPES);
      const tokens: PairingTokenMeta[] = [];
      for (const item of result.data.items.slice(0, MAX_LISTED_TOKENS)) {
        try {
          const meta = parseTokenMeta(item);
          if (meta.revoked_at) continue;
          if (meta.read_only) continue;
          if (!meta.scopes.includes(REQUIRED_CAPTURE_PAIRING_SCOPE)) continue;
          if (meta.scopes.some((scope) => !allowedScopes.has(scope))) continue;
          tokens.push(meta);
        } catch {
          // Ignore malformed/unrelated rows; only safe metadata is displayed.
        }
      }
      return tokens;
    },

    async revokeToken(tokenId) {
      if (typeof tokenId !== "string" || !isUuid(tokenId)) {
        throw new PairingClientError({
          code: "invalid_token_id",
          message: "The token identifier is invalid.",
        });
      }
      let result: ApiResult<unknown>;
      try {
        result = await api.request<unknown>(
          "DELETE",
          `/api/v1/me/tokens/${encodeURIComponent(tokenId.toLowerCase())}`,
        );
      } catch (error) {
        throw mapApiError(error);
      }
      if (!isRecord(result.data) || !isRecord(result.data.pat)) {
        throw invalidResponse("The server returned an unexpected revoke response.");
      }
      return parseTokenMeta(result.data.pat);
    },
  };
}
