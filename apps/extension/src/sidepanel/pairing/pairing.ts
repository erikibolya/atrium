/**
 * Extension-side pairing/connection flow (P6-05).
 *
 * The extension accepts a server URL + scoped PAT created by Atrium Desktop Capture's
 * "Connect extension" wizard. This module owns input validation, the origin-scoped host permission
 * request, and persistence through the existing `saveConfig` adapter (chrome.storage.local only).
 * Tokens are never logged, placed in URLs, echoed in errors or persisted anywhere else.
 */
import {
  ConfigError,
  configForDisplay,
  requestOriginPermission,
  saveConfig,
  type ConnectionConfig,
  type PermissionsLike,
} from "../../lib/config.ts";
import type { StorageAreaLike } from "../../lib/storage.ts";
import { t, type Language, type MessageKey } from "../../lib/i18n.ts";
import { validateConnectInput } from "../../lib/sidepanel-model.ts";

export interface PairingInput {
  serverUrl: string;
  token: string;
  savedToken?: string;
  savedServerUrl?: string;
  /** Panel's connection snapshot at the time of the click, before the native prompt. */
  expected?: ConnectionConfig;
}

export interface AcceptPairingDeps {
  storage?: StorageAreaLike;
  permissions?: PermissionsLike;
  /** Injectable permission requester for tests; defaults to origin-scoped chrome.permissions. */
  requestPermission?: (serverUrl: string) => Promise<boolean>;
}

export type PairingState = "offline" | "unverified" | "connected";

export interface PairingScreenModel {
  state: PairingState;
  text: string;
  tone: "neutral" | "warn" | "ok";
  host: string;
}

export interface AcceptedPairing {
  /** Saved connection config (token kept out of display/UI state). */
  config: ConnectionConfig;
  /** Safe view with no token material for rendering/tests. */
  display: ReturnType<typeof configForDisplay>;
  origin: string;
  granted: true;
}

const PAIRING_STEP_KEYS: readonly MessageKey[] = [
  "pair.step1",
  "pair.step2",
  "pair.step3",
  "pair.step4",
];

function safeOrigin(serverUrl: string): string {
  try {
    return new URL(serverUrl).origin;
  } catch {
    return "";
  }
}

/**
 * Validates the pairing input, requests host permission for the configured origin only, and
 * stores the connection in chrome.storage.local (connected=false until the background test
 * succeeds). `requestOriginPermission` is always the first await so Chrome keeps the user gesture.
 */
export async function acceptPairingConfig(
  input: PairingInput,
  deps: AcceptPairingDeps = {},
): Promise<AcceptedPairing> {
  const validated = validateConnectInput(input);
  const expected = input.expected;
  const origin = safeOrigin(validated.serverUrl);
  let granted = false;
  try {
    granted = deps.requestPermission
      ? await deps.requestPermission(validated.serverUrl)
      : await requestOriginPermission(validated.serverUrl, deps.permissions);
  } catch {
    throw new ConfigError(
      "permission_failed",
      `Host permission for ${origin} could not be requested.`,
    );
  }
  if (!granted) {
    throw new ConfigError(
      "host_permission_required",
      `Host permission for ${origin} is required to connect.`,
    );
  }
  const config = await saveConfig(
    {
      server_url: validated.serverUrl,
      token: validated.token,
      connected: false,
    },
    deps.storage,
    expected,
    { permissions: deps.permissions, recheck: Boolean(expected && !deps.requestPermission) },
  );
  return {
    config,
    display: configForDisplay(config),
    origin,
    granted: true,
  };
}

export function pairingInstructions(language: Language = "en"): string[] {
  return PAIRING_STEP_KEYS.map((key) => t(key, undefined, language));
}

export function pairingScreenModel(
  config: ConnectionConfig,
  language: Language = "en",
): PairingScreenModel {
  let host = config.server_url;
  try {
    host = new URL(config.server_url).host;
  } catch {
    // Keep the normalized stored URL text for malformed legacy values.
  }
  if (config.connected) {
    return {
      state: "connected",
      text: t("pair.status.connected", { host }, language),
      tone: "ok",
      host,
    };
  }
  if (config.token) {
    return {
      state: "unverified",
      text: t("pair.status.unverified", { host }, language),
      tone: "warn",
      host,
    };
  }
  return {
    state: "offline",
    text: t("pair.status.offline", undefined, language),
    tone: "neutral",
    host,
  };
}

/** Origin pattern helper kept local for tests/assertions (single-origin host permission). */
export function pairingOriginPattern(serverUrl: string): string {
  const origin = safeOrigin(serverUrl);
  if (!origin) throw new ConfigError("validation_failed", "Server URL is invalid.");
  return `${origin}/*`;
}
