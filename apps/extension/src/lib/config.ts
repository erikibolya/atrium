/**
 * Extension connection config: one Atrium server URL + scoped PAT (docs/CONTRACTS.md §3.2).
 * Stored only in chrome.storage.local (never sync, never exported). The token is never logged
 * or rendered back into the UI.
 */
import { defaultLocalStorage, type StorageAreaLike } from "./storage.ts";

export const CONFIG_STORAGE_KEY = "atrium.config.v1";
export const CONFIG_SCHEMA_VERSION = 1 as const;
/** Matches .env.example ATRIUM_BIND default; placeholder until the user enters their server. */
export const DEFAULT_SERVER_URL = "http://127.0.0.1:8080";

/** PAT format from docs/CONTRACTS.md §3.2: atr_pat_<43 base62/url-safe chars>. */
export const PAT_PATTERN = /^atr_pat_[A-Za-z0-9_-]{43}$/;

export interface ConnectionConfig {
  schema_version: typeof CONFIG_SCHEMA_VERSION;
  server_url: string;
  token: string;
  connected: boolean;
  connected_at: string | null;
  project_id: string | null;
}

export interface SaveConfigInput {
  server_url: string;
  token: string;
  connected: boolean;
  connected_at?: string | null;
  project_id?: string | null;
}

export const DEFAULT_CONFIG: Readonly<ConnectionConfig> = Object.freeze({
  schema_version: CONFIG_SCHEMA_VERSION,
  server_url: DEFAULT_SERVER_URL,
  token: "",
  connected: false,
  connected_at: null,
  project_id: null,
});

export function normalizeServerUrl(value: unknown): string {
  const text = String(value ?? "").trim();
  if (!text) throw new Error("Server URL is required.");
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    throw new Error("Server URL is invalid.");
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new Error("Server URL must use http or https.");
  }
  if (url.username || url.password) {
    throw new Error("Server URL must not contain credentials.");
  }
  if (url.search || url.hash) {
    throw new Error("Server URL must not contain a query string or fragment.");
  }
  const pathname = url.pathname.replace(/\/+$/, "");
  return `${url.origin}${pathname === "/" ? "" : pathname}`;
}

export function originPattern(serverUrl: string): string {
  const normalized = normalizeServerUrl(serverUrl);
  return `${new URL(normalized).origin}/*`;
}

export function validatePat(value: unknown): string {
  const token = String(value ?? "").trim();
  if (!token) throw new Error("A scoped personal access token is required.");
  if (!PAT_PATTERN.test(token)) {
    throw new Error("Token must be a scoped Atrium PAT (atr_pat_… with 43 URL-safe characters).");
  }
  return token;
}

export function maskToken(token: string): string {
  return token ? "atr_pat_…" : "";
}

function sanitizeConfig(raw: unknown): ConnectionConfig {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return { ...DEFAULT_CONFIG };
  const record = raw as Record<string, unknown>;
  let serverUrl = DEFAULT_CONFIG.server_url;
  if (typeof record.server_url === "string") {
    try {
      serverUrl = normalizeServerUrl(record.server_url);
    } catch {
      serverUrl = DEFAULT_CONFIG.server_url;
    }
  }
  const token = typeof record.token === "string" ? record.token.trim() : "";
  const hasValidToken = token !== "" && PAT_PATTERN.test(token);
  const connected = record.connected === true && hasValidToken;
  return {
    schema_version: CONFIG_SCHEMA_VERSION,
    server_url: serverUrl,
    token: hasValidToken ? token : "",
    connected,
    connected_at: connected && typeof record.connected_at === "string" ? record.connected_at : null,
    project_id: connected && typeof record.project_id === "string" ? record.project_id : null,
  };
}

export async function loadConfig(storage?: StorageAreaLike): Promise<ConnectionConfig> {
  const area = storage ?? defaultLocalStorage();
  const stored = await area.get(CONFIG_STORAGE_KEY);
  return sanitizeConfig(stored[CONFIG_STORAGE_KEY]);
}

async function persist(config: ConnectionConfig, storage?: StorageAreaLike): Promise<ConnectionConfig> {
  const area = storage ?? defaultLocalStorage();
  await area.set({ [CONFIG_STORAGE_KEY]: config });
  return config;
}

/** Validate and store server URL + PAT. `connected` starts false until a connection test passes. */
export async function saveConfig(
  input: SaveConfigInput,
  storage?: StorageAreaLike,
): Promise<ConnectionConfig> {
  const serverUrl = normalizeServerUrl(input.server_url);
  const token = validatePat(input.token);
  const connected = input.connected === true;
  const config: ConnectionConfig = {
    schema_version: CONFIG_SCHEMA_VERSION,
    server_url: serverUrl,
    token,
    connected,
    connected_at: connected ? (input.connected_at ?? new Date().toISOString()) : null,
    project_id: connected && typeof input.project_id === "string" ? input.project_id : null,
  };
  return persist(config, storage);
}

/** Update connection state after a connection test; keeps server URL + token. */
export async function setConnectionState(
  state: {
    connected: boolean;
    connected_at?: string | null;
    project_id?: string | null;
  },
  storage?: StorageAreaLike,
): Promise<ConnectionConfig> {
  const current = await loadConfig(storage);
  const connected = state.connected === true && current.token !== "";
  const next: ConnectionConfig = {
    ...current,
    connected,
    connected_at:
      connected && typeof state.connected_at === "string" ? state.connected_at : null,
    project_id:
      connected && typeof state.project_id === "string" ? state.project_id : null,
  };
  return persist(next, storage);
}

/** Clear token and connection state; keep the server URL for convenience. */
export async function disconnectConfig(storage?: StorageAreaLike): Promise<ConnectionConfig> {
  const current = await loadConfig(storage);
  const next: ConnectionConfig = {
    schema_version: CONFIG_SCHEMA_VERSION,
    server_url: current.server_url,
    token: "",
    connected: false,
    connected_at: null,
    project_id: null,
  };
  return persist(next, storage);
}

/** Safe view for UI/tests: never includes token material. */
export function configForDisplay(config: ConnectionConfig): {
  server_url: string;
  connected: boolean;
  has_token: boolean;
  connected_at: string | null;
  project_id: string | null;
} {
  return {
    server_url: config.server_url,
    connected: config.connected,
    has_token: config.token !== "",
    connected_at: config.connected_at,
    project_id: config.project_id,
  };
}

export interface PermissionsLike {
  contains(query: { origins: string[] }): Promise<boolean>;
  request(query: { origins: string[] }): Promise<boolean>;
  remove?(query: { origins: string[] }): Promise<boolean>;
}

function defaultPermissions(): PermissionsLike {
  const permissions = (globalThis as { chrome?: typeof chrome }).chrome?.permissions;
  if (!permissions) throw new Error("Browser permissions API is unavailable.");
  return permissions as unknown as PermissionsLike;
}

/** Whether the extension already holds the host permission for this Atrium origin. */
export async function hasOriginPermission(
  serverUrl: string,
  permissions: PermissionsLike = defaultPermissions(),
): Promise<boolean> {
  return permissions.contains({ origins: [originPattern(serverUrl)] });
}

/** Request host permission for the configured Atrium origin only (call from a user gesture). */
export async function requestOriginPermission(
  serverUrl: string,
  permissions: PermissionsLike = defaultPermissions(),
): Promise<boolean> {
  return permissions.request({ origins: [originPattern(serverUrl)] });
}

/** Best-effort removal of the origin permission on disconnect. */
export async function removeOriginPermission(
  serverUrl: string,
  permissions: PermissionsLike = defaultPermissions(),
): Promise<boolean> {
  if (!permissions.remove) return false;
  try {
    return await permissions.remove({ origins: [originPattern(serverUrl)] });
  } catch {
    return false;
  }
}
