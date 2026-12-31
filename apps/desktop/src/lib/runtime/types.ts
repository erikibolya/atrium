/**
 * Shared desktop runtime contract between the React WebView and the Rust Tauri core.
 *
 * Wire DTOs keep the contracts' snake_case field names (docs/CONTRACTS.md §1.3). Credentials,
 * tokens and session cookies never appear in any type in this module.
 */

import { DEFAULT_THEME_ID, getBuiltInTheme } from "@atrium/tokens";
import type { WindowLabel } from "../../app/window";

const defaultTheme = getBuiltInTheme(DEFAULT_THEME_ID)!;

export type LocaleSetting = "en" | "cs";
export type ThemeAppearance = "dark" | "light" | "high-contrast";

export interface Profile {
  id: string;
  name: string;
  server_url: string;
}

/** Expected account for a desktop operation. Rust verifies it against the native session. */
export interface AccountScope {
  readonly profileId: string;
  readonly serverUrl: string;
  readonly accountId: string;
}

export interface ProfileInput {
  id?: string;
  name: string;
  server_url: string;
}

export interface WindowBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface NotificationPreferences {
  enabled: boolean;
  muted: boolean;
  do_not_disturb: boolean;
  quiet_hours_enabled: boolean;
  quiet_hours_start: string;
  quiet_hours_end: string;
}

export interface DesktopSettings {
  version: number;
  active_profile_id: string | null;
  profiles: Profile[];
  theme_preference: string;
  theme_appearance: string;
  theme_background: string;
  locale: LocaleSetting;
  window_bounds: Record<string, WindowBounds>;
  notifications: NotificationPreferences;
  autostart: boolean;
}

export interface SettingsPatch {
  locale?: LocaleSetting;
  theme_preference?: string;
  theme_appearance?: ThemeAppearance;
  theme_background?: string;
  notifications?: NotificationPreferences;
  autostart?: boolean;
}

export interface ApiErrorPayload {
  code: string;
  message: string;
  status?: number | null;
  retryable?: boolean;
  request_id?: string | null;
  details?: { reason_code?: string; revision?: number };
}

export interface ProxyMultipartField {
  name: string;
  value: string;
}

export interface ProxyMultipartFile {
  name: string;
  filename: string;
  content_type?: string | null;
  data_base64: string;
}

export interface ProxyMultipart {
  fields: ProxyMultipartField[];
  files: ProxyMultipartFile[];
}

export interface ProxyRequest {
  idempotency_key?: string;
  if_match_revision?: number;
  method: string;
  path: string;
  body?: unknown;
  multipart?: ProxyMultipart;
  response_binary?: boolean;
}

export interface ApiResponse {
  status: number;
  body: string;
  body_base64?: string | null;
  content_type?: string | null;
  preview_state?: string | null;
  etag?: string | null;
  stream_seq?: number | null;
  request_id?: string | null;
  retry_after_ms?: number | null;
}

export interface SseOpenRequest {
  stream_id: string;
  profile_id: string;
  path: string;
  last_event_id?: number | null;
}

export type SseStreamMessage =
  | { kind: "opened"; status: number }
  | { kind: "chunk"; data: string }
  | { kind: "closed"; status: number }
  | { kind: "error"; error: ApiErrorPayload };

export interface AccountView {
  id: string;
  email: string;
  display_name: string;
  global_role: string;
  status: string;
  revision?: number;
  created_at?: string;
  updated_at?: string;
}

export interface PrincipalView {
  kind: "session" | "pat" | "agent_token" | string;
  account_id?: string | null;
  global_role?: string | null;
  scopes?: string[];
  project_ids?: string[];
  read_only?: boolean;
  token_id?: string | null;
}

export interface ProjectAccessView {
  id: string;
  name: string;
  slug: string;
  status: string;
  role?: string | null;
}

export interface AuthSessionView {
  account: AccountView;
  principal: PrincipalView;
  csrf_token?: string | null;
  available_projects?: ProjectAccessView[];
  session_id?: string | null;
  expires_at?: string | null;
  server_time?: string;
}

export type AuthLifecycleStatus =
  | "unconfigured"
  | "signed_out"
  | "authenticated"
  | "offline"
  | "keyring_unavailable";

export interface AuthStatusView {
  profile?: Profile;
  status: AuthLifecycleStatus;
  /** Opaque, local-only handle for forgetting a credential while the server is offline. */
  logout_ticket?: string;
  session?: AuthSessionView;
  credential_kind?: "pat" | "session";
  error?: ApiErrorPayload;
  keyring: string;
}

export interface ProfilesView {
  profiles: Profile[];
  active_profile_id: string | null;
  keyring: string;
}

export interface ConnectionTest {
  ok: boolean;
  status: number;
  server_url: string;
}

/** Enumeration-safe response for `POST /api/v1/auth/password/forgot`. */
export interface AuthPasswordForgotResult {
  accepted: boolean;
}

/** Response for `POST /api/v1/auth/password/reset`. */
export interface AuthPasswordResetResult {
  ok: boolean;
}

/** Minimal account returned by `POST /api/v1/auth/invite/accept`. */
export interface AuthInviteAccount {
  id: string;
  email: string;
  display_name: string;
}

/** Response for `POST /api/v1/auth/invite/accept`. */
export interface AuthInviteAcceptResult {
  account: AuthInviteAccount;
}

export interface NativeThemeRequest {
  appearance: ThemeAppearance;
  background: string;
  theme_id?: string;
}

export interface UpdaterStatus {
  configured: boolean;
  /** Enabled only by a supported native installation with an authenticated channel. */
  check_on_startup?: boolean;
  channel: string;
  current_version: string;
  status: string;
}

export interface DesktopUpdateCheck extends UpdaterStatus {
  /** Opaque native handle. The WebView cannot choose the artifact or signing key. */
  offer: { id: string; version: string; notes: string; size_bytes: number } | null;
}

/** A terminal outcome for this window's single-use offer. No request until preparation. */
export interface DesktopInstallResult {
  offer_id: string;
  request_id: string | null;
  code: string;
}

export interface DeepLinkAction {
  window: WindowLabel;
  task_id?: string;
  run_id?: string;
  round_id?: string;
  project_id?: string;
  /** Design study reference (Studio study detail deep link). */
  study_id?: string;
  /** Optional Brief document reference for Brief-originated design studies. */
  brief_id?: string;
  /** Pinned Brief revision selected by the study origin link. */
  brief_revision?: number;
  /** Brief graph node/step selected by the study origin link. */
  node_id?: string;
  /** Origin screen identifier (e.g. `brief_editor`). */
  screen?: string;
  /** Selected/approved design variant reference. */
  variant_id?: string;
  /** Persisted original Brief selection node ids (ordered, bounded). */
  selected_node_ids?: string[];
  /** Persisted original Brief sketch id when a sketch node was selected. */
  selected_sketch_id?: string;
}

export type WindowControlAction = "minimize" | "maximize" | "close";

/** Narrow native IPC bridge implemented by Tauri (production) and fakes (tests). */
export interface NativeBridge {
  settingsGet(): Promise<DesktopSettings>;
  settingsUpdate(patch: SettingsPatch): Promise<DesktopSettings>;
  profilesList(): Promise<ProfilesView>;
  profileSave(input: ProfileInput): Promise<ProfilesView>;
  profileRemove(profileId: string): Promise<ProfilesView>;
  profileSetActive(profileId: string): Promise<ProfilesView>;
  serverTest(serverUrl: string): Promise<ConnectionTest>;
  authStatus(profileId?: string): Promise<AuthStatusView>;
  authLoginPat(profileId: string, token: string, serverUrl: string): Promise<AuthStatusView>;
  authLoginPassword(profileId: string, email: string, password: string, serverUrl: string): Promise<AuthStatusView>;
  authLogout(profileId: string | undefined, revoke: boolean, owner?: AccountScope, logoutTicket?: string): Promise<AuthStatusView>;
  authRequestPasswordReset(profileId: string, email: string, serverUrl: string): Promise<AuthPasswordForgotResult>;
  authResetPassword(
    profileId: string,
    token: string,
    newPassword: string,
    serverUrl: string,
  ): Promise<AuthPasswordResetResult>;
  authAcceptInvite(
    profileId: string,
    token: string,
    displayName: string,
    password: string,
    serverUrl: string,
  ): Promise<AuthInviteAcceptResult>;
  apiRequest(profileId: string | undefined, request: ProxyRequest, owner?: AccountScope): Promise<ApiResponse>;
  eventsOpen(request: SseOpenRequest, onMessage: (message: SseStreamMessage) => void, owner: AccountScope): Promise<() => void>;
  eventsCloseAll(owner: AccountScope): Promise<number>;
  windowSetTheme(request: NativeThemeRequest): Promise<void>;
  windowOpen(label: WindowLabel): Promise<void>;
  windowControl(action: WindowControlAction, label: WindowLabel): Promise<void>;
  deepLinkOpen(raw: string): Promise<DeepLinkAction>;
  externalOpen(url: string): Promise<void>;
  notificationPermission(): Promise<"granted" | "denied" | "prompt" | "unavailable">;
  notificationShow(request: { title: string; body: string }): Promise<{ title: string; body: string }>;
  traySetBadge(
    unread: number,
    needsAttention: number,
  ): Promise<{ unread: number; needs_attention: number }>;
  updaterStatus(): Promise<UpdaterStatus>;
  updaterCheck(startup?: boolean): Promise<DesktopUpdateCheck>;
  updaterInstall(offerId: string): Promise<void>;
  updaterInstallResult(offerId: string): Promise<DesktopInstallResult | null>;
  updaterReady(requestId: string, ready: boolean): Promise<void>;
  onEvent<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
}

/** Desktop runtime supplied to the React app. Preview mode keeps the offline mock shell. */
export interface DesktopRuntime {
  mode: "tauri" | "test";
  native: NativeBridge;
  now?: () => Date;
  /**
   * Optional raw Tauri invoke for P5-05 capture commands (`capture_*`). Never used for
   * credentials; capture uploads resolve the keyring credential inside Rust. Fakes/tests may
   * inject a deterministic implementation; non-Tauri previews omit it (fail-closed fallback).
   */
  invoke?: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
}

export const SETTINGS_EVENTS = {
  authChanged: "atrium://auth-changed",
  authRevoked: "atrium://auth-revoked",
  profilesChanged: "atrium://profiles-changed",
  settingsChanged: "atrium://settings-changed",
  deepLink: "atrium://deep-link",
  activateCapture: "atrium://activate-capture",
  checkUpdates: "atrium://check-updates",
  prepareUpdate: "atrium://prepare-update",
  finishUpdate: "atrium://finish-update",
} as const;

export const DEFAULT_NOTIFICATION_PREFERENCES: NotificationPreferences = {
  enabled: false,
  muted: false,
  do_not_disturb: false,
  quiet_hours_enabled: false,
  quiet_hours_start: "22:00",
  quiet_hours_end: "07:00",
};

export const DEFAULT_SETTINGS: DesktopSettings = {
  version: 1,
  active_profile_id: null,
  profiles: [],
  theme_preference: "atrium-dark",
  theme_appearance: "dark",
  theme_background: defaultTheme.tokens.surfaces["bg-window"],
  locale: "en",
  window_bounds: {},
  notifications: { ...DEFAULT_NOTIFICATION_PREFERENCES },
  autostart: false,
};
