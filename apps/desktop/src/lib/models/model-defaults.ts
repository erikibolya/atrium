/**
 * Instance-wide default role model client and pure helpers for Settings → AI Models.
 *
 * Wire shapes mirror `crates/atrium-contracts/src/model_defaults.rs` and the AT-S09 routes
 * `GET|PUT /api/v1/settings/model-defaults`. Credentials are never part of the document; only a
 * plain `provider/id` reference and an optional variant are stored per canonical role.
 */

import type { ApiResult, AtriumApiClient } from "../api/client";
import { AtriumApiError } from "../api/errors";
import type { AuthSessionView } from "../runtime/types";

export const MODEL_DEFAULT_ROLE_KEYS = [
  "orchestrator",
  "reviewer",
  "programmer",
  "qa",
] as const;

export type ModelDefaultRoleKey = (typeof MODEL_DEFAULT_ROLE_KEYS)[number];

export interface RoleModelDefault {
  model: string;
  variant: string | null;
}

export interface RoleModelDefaults {
  orchestrator: RoleModelDefault;
  reviewer: RoleModelDefault;
  programmer: RoleModelDefault;
  qa: RoleModelDefault;
}

export interface InstanceModelDefaultsView {
  schema_version: number;
  revision: number;
  updated_at: string;
  roles: RoleModelDefaults;
}

export interface UpdateInstanceModelDefaultsRequest {
  expected_revision: number;
  roles: RoleModelDefaults;
}

export interface ModelDefaultsApi {
  get(): Promise<InstanceModelDefaultsView>;
  update(input: UpdateInstanceModelDefaultsRequest): Promise<InstanceModelDefaultsView>;
}

export interface ModelProviderCatalogEntry {
  id: string;
  models: readonly string[];
}

/** Curated provider/model suggestions for the picker; custom identifiers stay allowed by contract. */
export const MODEL_PROVIDER_CATALOG: readonly ModelProviderCatalogEntry[] = [
  {
    id: "openai",
    models: ["gpt-6.3-astra", "gpt-6.3", "gpt-6.3-mini", "o4-mini"],
  },
  {
    id: "deepseek",
    models: ["deepseek-flash", "deepseek-reasoner", "deepseek-chat"],
  },
  {
    id: "anthropic",
    models: ["claude-sonnet-4-5", "claude-opus-4-1", "claude-haiku-4-5"],
  },
  {
    id: "google",
    models: ["gemini-2.5-pro", "gemini-2.5-flash"],
  },
  {
    id: "openrouter",
    models: ["openai/gpt-6.3-astra", "anthropic/claude-sonnet-4-5"],
  },
  {
    id: "ollama",
    models: ["llama3:latest", "qwen3:latest"],
  },
];

export const MODEL_VARIANT_SUGGESTIONS = [
  "minimal",
  "low",
  "medium",
  "high",
  "xhigh",
  "max",
] as const;

/** Sentinel option value that reveals a free-text input while preserving arbitrary stored ids. */
export const CUSTOM_MODEL_OPTION = "__custom__";

export function catalogModelsForProvider(provider: string): readonly string[] {
  return MODEL_PROVIDER_CATALOG.find((entry) => entry.id === provider)?.models ?? [];
}

export function parseModelReference(reference: string): { provider: string; modelId: string } {
  const slash = reference.indexOf("/");
  if (slash <= 0) return { provider: "", modelId: reference };
  return {
    provider: reference.slice(0, slash),
    modelId: reference.slice(slash + 1),
  };
}

export function composeModelReference(provider: string, modelId: string): string {
  const normalizedProvider = provider.trim();
  const normalizedModel = modelId.trim();
  if (!normalizedProvider) return normalizedModel;
  if (!normalizedModel) return normalizedProvider;
  return `${normalizedProvider}/${normalizedModel}`;
}

const PROVIDER_PATTERN = /^[A-Za-z0-9._-]+$/;
const MODEL_SEGMENT_PATTERN = /^[A-Za-z0-9._:-]+$/;
const VARIANT_PATTERN = /^[A-Za-z0-9._-]+$/;

export type RoleModelValidationError =
  | "model_required"
  | "model_invalid"
  | "provider_invalid"
  | "variant_invalid";

/**
 * Validates a provider id entered in the custom-provider field. Provider ids never contain `/`;
 * slash-separated segments belong to the model id (for example `openrouter/anthropic/...`).
 */
export function validateModelProviderId(provider: string): RoleModelValidationError | null {
  const trimmed = provider.trim();
  if (!trimmed) return "model_required";
  if (trimmed.length > 200) return "provider_invalid";
  if (trimmed === "." || trimmed === ".." || !PROVIDER_PATTERN.test(trimmed)) {
    return "provider_invalid";
  }
  return null;
}

/** Client-side mirror of the contract's strict model/variant syntax (server remains authoritative). */
export function validateRoleModelDefault(
  model: string,
  variant: string | null,
): RoleModelValidationError | null {
  const trimmedModel = model.trim();
  if (!trimmedModel) return "model_required";
  if (trimmedModel.length > 200) return "model_invalid";
  if (
    trimmedModel.includes("://") ||
    /[\s\u0000-\u001f\u007f@?&=%#]/.test(trimmedModel)
  ) {
    return "model_invalid";
  }
  const { provider, modelId } = parseModelReference(trimmedModel);
  if (
    !provider ||
    !modelId ||
    provider === "." ||
    provider === ".." ||
    !PROVIDER_PATTERN.test(provider)
  ) {
    return "model_invalid";
  }
  for (const segment of modelId.split("/")) {
    if (!segment || segment === "." || segment === ".." || !MODEL_SEGMENT_PATTERN.test(segment)) {
      return "model_invalid";
    }
  }
  if (variant !== null) {
    const trimmedVariant = variant.trim();
    if (
      !trimmedVariant ||
      trimmedVariant.length > 64 ||
      !VARIANT_PATTERN.test(trimmedVariant)
    ) {
      return "variant_invalid";
    }
  }
  return null;
}

export type ModelDefaultsPermissionReason =
  | "not_admin"
  | "missing_scope"
  | "read_only"
  | "unsupported_credential";

export interface ModelDefaultsPermission {
  canManage: boolean;
  reason: ModelDefaultsPermissionReason | null;
}

/**
 * Mirrors `require_model_defaults_admin` on the server: global owner/admin only, a password
 * session or a non-read-only PAT carrying `ops:admin`. All active accounts may still read.
 */
export function modelDefaultsPermission(
  session: AuthSessionView | null,
): ModelDefaultsPermission {
  if (!session) return { canManage: false, reason: "unsupported_credential" };
  const role = session.account.global_role;
  if (role !== "owner" && role !== "admin") {
    return { canManage: false, reason: "not_admin" };
  }
  const principal = session.principal;
  if (principal.kind === "session") {
    return { canManage: true, reason: null };
  }
  if (principal.kind === "pat") {
    if (!(principal.scopes ?? []).includes("ops:admin")) {
      return { canManage: false, reason: "missing_scope" };
    }
    if (principal.read_only) {
      return { canManage: false, reason: "read_only" };
    }
    return { canManage: true, reason: null };
  }
  return { canManage: false, reason: "unsupported_credential" };
}

function invalidResponse(status: number, requestId: string | null): AtriumApiError {
  return new AtriumApiError({
    code: "invalid_server_response",
    message: "The server returned an unexpected model defaults response.",
    status,
    retryable: false,
    request_id: requestId,
  });
}

function normalizeRoleDefault(value: unknown): RoleModelDefault | null {
  if (!value || typeof value !== "object") return null;
  const role = value as Record<string, unknown>;
  if (typeof role.model !== "string") return null;
  if (role.variant !== undefined && role.variant !== null && typeof role.variant !== "string") {
    return null;
  }
  return {
    model: role.model,
    variant: typeof role.variant === "string" ? role.variant : null,
  };
}

function normalizeModelDefaultsView(result: ApiResult<unknown>): InstanceModelDefaultsView {
  const data = result.data;
  if (!data || typeof data !== "object") throw invalidResponse(result.status, result.requestId);
  const value = data as Record<string, unknown>;
  if (
    typeof value.schema_version !== "number" ||
    typeof value.revision !== "number" ||
    !Number.isFinite(value.revision) ||
    typeof value.updated_at !== "string" ||
    !value.roles ||
    typeof value.roles !== "object"
  ) {
    throw invalidResponse(result.status, result.requestId);
  }
  const rolesRaw = value.roles as Record<string, unknown>;
  const normalized = {} as RoleModelDefaults;
  for (const roleKey of MODEL_DEFAULT_ROLE_KEYS) {
    const role = normalizeRoleDefault(rolesRaw[roleKey]);
    if (!role) throw invalidResponse(result.status, result.requestId);
    normalized[roleKey] = role;
  }
  return {
    schema_version: value.schema_version,
    revision: value.revision,
    updated_at: value.updated_at,
    roles: normalized,
  };
}

/** Creates the model defaults API client over the shared desktop proxy transport. */
export function createModelDefaultsApi(client: AtriumApiClient): ModelDefaultsApi {
  return {
    async get(): Promise<InstanceModelDefaultsView> {
      const result = await client.request<unknown>("GET", "/api/v1/settings/model-defaults");
      return normalizeModelDefaultsView(result);
    },
    async update(
      input: UpdateInstanceModelDefaultsRequest,
    ): Promise<InstanceModelDefaultsView> {
      const result = await client.request<unknown>(
        "PUT",
        "/api/v1/settings/model-defaults",
        { body: input },
      );
      return normalizeModelDefaultsView(result);
    },
  };
}
