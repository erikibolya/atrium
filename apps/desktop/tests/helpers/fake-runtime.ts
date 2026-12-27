/**
 * In-memory fake of the desktop native bridge for Vitest/RTL tests.
 *
 * Mirrors the Rust command contracts without touching Tauri, OS keyring or network. Tokens passed
 * to login methods are recorded only as a boolean/kind in `calls.logins` so tests can assert the
 * UI never echoes them and no credential is stored in settings/localStorage.
 */

import type {
  ApiResponse,
  AuthSessionView,
  AuthStatusView,
  ConnectionTest,
  DeepLinkAction,
  DesktopRuntime,
  DesktopSettings,
  NativeBridge,
  NativeThemeRequest,
  Profile,
  ProfileInput,
  ProfilesView,
  ProxyRequest,
  SettingsPatch,
  SseOpenRequest,
  SseStreamMessage,
  WindowControlAction,
} from "../../src/lib/runtime/types";
import { DEFAULT_SETTINGS } from "../../src/lib/runtime/types";
import type { WindowLabel } from "../../src/app/window";
import { normalizeServerUrl } from "../../src/lib/auth/validation";

export interface FakeRuntimeOptions {
  settings?: Partial<DesktopSettings>;
  profiles?: Profile[];
  activeProfileId?: string | null;
  initialAuth?: "authenticated" | "signed_out" | "unconfigured" | "offline" | "keyring_unavailable";
  session?: Partial<AuthSessionView>;
  apiHandler?: (request: ProxyRequest, profileId: string | undefined) => ApiResponse | Promise<ApiResponse>;
  permission?: "granted" | "denied" | "prompt" | "unavailable";
  now?: () => Date;
  credentialKind?: "pat" | "session";
  inviteAccountEmail?: string;
}

export interface FakeRuntime {
  runtime: DesktopRuntime;
  bridge: NativeBridge;
  state: {
    settings: DesktopSettings;
    profiles: Profile[];
    activeProfileId: string | null;
    credentials: Set<string>;
  };
  calls: {
    api: ProxyRequest[];
    eventsOpen: SseOpenRequest[];
    eventsCloses: string[];
    eventsCloseAll: number;
    notifications: { title: string; body: string }[];
    tray: { unread: number; needsAttention: number }[];
    windowOpen: WindowLabel[];
    windowControl: { action: WindowControlAction; label: WindowLabel }[];
    windowTheme: NativeThemeRequest[];
    externalOpen: string[];
    deepLinkOpen: string[];
    settingsUpdates: SettingsPatch[];
    logins: { kind: "pat" | "password"; profileId: string; tokenLength?: number }[];
    logouts: { profileId: string | undefined; revoke: boolean }[];
    passwordResetRequests: { profileId: string; email: string }[];
    passwordResetCompletions: {
      profileId: string;
      tokenLength: number;
      passwordLength: number;
    }[];
    inviteAccepts: {
      profileId: string;
      tokenLength: number;
      displayName: string;
      passwordLength: number;
    }[];
  };
  /** Emits a Tauri-style event to subscribed listeners. */
  emit(event: string, payload: unknown): void;
  /** Pushes a stream message into an open SSE stream (by request path/stream id). */
  emitSse(streamIdOrPath: string, message: SseStreamMessage): void;
}

function jsonResponse(status: number, body: unknown, headers: Partial<ApiResponse> = {}): ApiResponse {
  return {
    status,
    body: JSON.stringify(body),
    content_type: "application/json",
    ...headers,
  };
}

function errorResponse(status: number, code: string, message: string): ApiResponse {
  return jsonResponse(status, {
    error: { code, message, request_id: "req-test", retryable: status >= 500 },
  });
}

export function createFakeSession(overrides: Partial<AuthSessionView> = {}): AuthSessionView {
  return {
    account: {
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
      email: "erik@example.test",
      display_name: "Erik Bolya",
      global_role: "owner",
      status: "active",
      revision: 1,
    },
    principal: {
      kind: "pat",
      account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
      global_role: "owner",
      scopes: ["project:read", "task:read", "events:read"],
      project_ids: [],
      read_only: false,
      token_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e90",
    },
    available_projects: [],
    server_time: "2026-12-16T10:00:00.000Z",
    ...overrides,
  };
}

export function createFakeRuntime(options: FakeRuntimeOptions = {}): FakeRuntime {
  const defaultProfile: Profile = {
    id: "profile-test",
    name: "Local server",
    server_url: "http://127.0.0.1:8080",
  };
  const initialAuth = options.initialAuth ?? "signed_out";
  const profiles =
    options.profiles ??
    (initialAuth === "unconfigured"
      ? []
      : [defaultProfile]);
  const activeProfileId =
    options.activeProfileId !== undefined
      ? options.activeProfileId
      : (profiles[0]?.id ?? null);
  const state = {
    settings: {
      ...DEFAULT_SETTINGS,
      ...options.settings,
      profiles,
      active_profile_id: activeProfileId,
      notifications: {
        ...DEFAULT_SETTINGS.notifications,
        ...(options.settings?.notifications ?? {}),
      },
    } as DesktopSettings,
    profiles: [...profiles],
    activeProfileId,
    credentials: new Set<string>(),
  };
  if (initialAuth === "authenticated" || initialAuth === "offline") {
    for (const profile of state.profiles) state.credentials.add(profile.id);
  }
  const session = createFakeSession(options.session);
  const eventHandlers = new Map<string, Set<(payload: unknown) => void>>();
  const sseHandlers = new Map<string, (message: SseStreamMessage) => void>();
  const calls: FakeRuntime["calls"] = {
    api: [],
    eventsOpen: [],
    eventsCloses: [],
    eventsCloseAll: 0,
    notifications: [],
    tray: [],
    windowOpen: [],
    windowControl: [],
    windowTheme: [],
    externalOpen: [],
    deepLinkOpen: [],
    settingsUpdates: [],
    logins: [],
    logouts: [],
    passwordResetRequests: [],
    passwordResetCompletions: [],
    inviteAccepts: [],
  };

  const emit = (event: string, payload: unknown) => {
    for (const handler of eventHandlers.get(event) ?? []) handler(payload);
  };

  const profilesView = (): ProfilesView => ({
    profiles: [...state.profiles],
    active_profile_id: state.activeProfileId,
    keyring: "os_keyring",
  });

  const authenticatedView = (profile: Profile, kind: "pat" | "session"): AuthStatusView => ({
    profile,
    status: "authenticated",
    session: {
      ...session,
      principal: { ...session.principal, kind },
    },
    credential_kind: kind,
    keyring: "os_keyring",
  });

  const signedOutView = (profile?: Profile, error?: AuthStatusView["error"]): AuthStatusView => ({
    ...(profile ? { profile } : {}),
    status: "signed_out",
    keyring: "os_keyring",
    ...(error ? { error } : {}),
  });

  const clearCredential = (profileId?: string) => {
    if (profileId) state.credentials.delete(profileId);
    else state.credentials.clear();
  };

  const bridge: NativeBridge = {
    async settingsGet() {
      return structuredClone(state.settings);
    },
    async settingsUpdate(patch: SettingsPatch) {
      calls.settingsUpdates.push(patch);
      const next: DesktopSettings = {
        ...state.settings,
        ...patch,
        notifications: patch.notifications
          ? { ...patch.notifications }
          : state.settings.notifications,
      };
      state.settings = next;
      emit("atrium://settings-changed", structuredClone(next));
      return structuredClone(next);
    },
    async profilesList() {
      return profilesView();
    },
    async profileSave(input: ProfileInput) {
      const url = normalizeServerUrl(input.server_url);
      if (!url.ok) {
        throw { code: url.code ?? "invalid_profile", message: "Invalid profile.", status: null, retryable: false };
      }
      if (!input.name.trim()) {
        throw { code: "invalid_profile", message: "Invalid profile.", status: null, retryable: false };
      }
      if (input.id) {
        const index = state.profiles.findIndex((profile) => profile.id === input.id);
        if (index === -1) {
          throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
        }
        state.profiles[index] = { id: input.id, name: input.name.trim(), server_url: url.value! };
      } else {
        const created: Profile = {
          id: `profile-${state.profiles.length + 1}`,
          name: input.name.trim(),
          server_url: url.value!,
        };
        state.profiles.push(created);
        if (!state.activeProfileId) state.activeProfileId = created.id;
      }
      state.settings = {
        ...state.settings,
        profiles: [...state.profiles],
        active_profile_id: state.activeProfileId,
      };
      const view = profilesView();
      emit("atrium://profiles-changed", view);
      return view;
    },
    async profileRemove(profileId: string) {
      const existed = state.profiles.some((profile) => profile.id === profileId);
      if (!existed) {
        throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
      }
      state.profiles = state.profiles.filter((profile) => profile.id !== profileId);
      state.credentials.delete(profileId);
      if (state.activeProfileId === profileId) {
        state.activeProfileId = state.profiles[0]?.id ?? null;
      }
      state.settings = {
        ...state.settings,
        profiles: [...state.profiles],
        active_profile_id: state.activeProfileId,
      };
      const view = profilesView();
      emit("atrium://profiles-changed", view);
      return view;
    },
    async profileSetActive(profileId: string) {
      if (!state.profiles.some((profile) => profile.id === profileId)) {
        throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
      }
      state.activeProfileId = profileId;
      state.settings = { ...state.settings, active_profile_id: profileId };
      emit("atrium://auth-changed", { profile_id: profileId, reason: "profile_switch" });
      return profilesView();
    },
    async serverTest(serverUrl: string) {
      const url = normalizeServerUrl(serverUrl);
      if (!url.ok) {
        throw { code: url.code ?? "invalid_url", message: "Invalid server URL.", status: null, retryable: false };
      }
      if (url.value!.includes("unreachable")) {
        throw { code: "network_error", message: "Unreachable.", status: null, retryable: true };
      }
      return { ok: true, status: 200, server_url: url.value! } satisfies ConnectionTest;
    },
    async authStatus(profileId?: string) {
      const id = profileId ?? state.activeProfileId;
      const profile = state.profiles.find((item) => item.id === id);
      if (!profile) {
        return {
          status: "unconfigured",
          keyring: "os_keyring",
        };
      }
      if (initialAuth === "keyring_unavailable") {
        return {
          profile,
          status: "keyring_unavailable",
          keyring: "os_keyring",
          error: { code: "keyring_unavailable", message: "Keyring unavailable.", status: null, retryable: false },
        };
      }
      if (initialAuth === "offline" && state.credentials.has(profile.id)) {
        return {
          profile,
          status: "offline",
          credential_kind: "pat",
          logout_ticket: "test-offline-ticket",
          keyring: "os_keyring",
          error: { code: "network_error", message: "Offline.", status: null, retryable: true },
        };
      }
      if (state.credentials.has(profile.id)) {
        return authenticatedView(profile, options.credentialKind ?? "pat");
      }
      return signedOutView(profile);
    },
    async authLoginPat(profileId: string, token: string) {
      const profile = state.profiles.find((item) => item.id === profileId);
      if (!profile) {
        throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
      }
      calls.logins.push({ kind: "pat", profileId, tokenLength: token.length });
      if (token.includes("invalid") || token.includes("REVOKED")) {
        throw {
          code: "invalid_token",
          message: "Token is invalid.",
          status: 401,
          retryable: false,
          request_id: "req-login",
        };
      }
      if (!token.startsWith("atr_pat_")) {
        throw {
          code: "invalid_token_format",
          message: "Invalid token format.",
          status: null,
          retryable: false,
        };
      }
      state.credentials.add(profileId);
      state.activeProfileId = profileId;
      state.settings = { ...state.settings, active_profile_id: profileId };
      const view = authenticatedView(profile, "pat");
      emit("atrium://auth-changed", { profile_id: profileId, status: "authenticated" });
      return view;
    },
    async authLoginPassword(profileId: string, email: string, password: string) {
      const profile = state.profiles.find((item) => item.id === profileId);
      if (!profile) {
        throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
      }
      calls.logins.push({ kind: "password", profileId, tokenLength: password.length });
      if (password === "wrong" || !email.includes("@")) {
        throw {
          code: "invalid_credentials",
          message: "Invalid email or password.",
          status: 401,
          retryable: false,
        };
      }
      state.credentials.add(profileId);
      state.activeProfileId = profileId;
      state.settings = { ...state.settings, active_profile_id: profileId };
      const view = authenticatedView(profile, "session");
      emit("atrium://auth-changed", { profile_id: profileId, status: "authenticated" });
      return view;
    },
    async authLogout(profileId: string | undefined, revoke: boolean) {
      calls.logouts.push({ profileId, revoke });
      const id = profileId ?? state.activeProfileId;
      clearCredential(id ?? undefined);
      const profile = state.profiles.find((item) => item.id === id);
      emit("atrium://auth-changed", { profile_id: id, status: "signed_out" });
      return signedOutView(profile);
    },
    async authRequestPasswordReset(profileId: string, email: string) {
      calls.passwordResetRequests.push({ profileId, email });
      const profile = state.profiles.find((item) => item.id === profileId);
      if (!profile) {
        throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
      }
      if (!email.includes("@")) {
        throw { code: "invalid_email", message: "Enter a valid email address.", status: null, retryable: false };
      }
      if (email.includes("ratelimit")) {
        throw {
          code: "rate_limited",
          message: "Too many requests.",
          status: 429,
          retryable: true,
          request_id: "req-forgot",
        };
      }
      return { accepted: true };
    },
    async authResetPassword(profileId: string, token: string, newPassword: string) {
      calls.passwordResetCompletions.push({
        profileId,
        tokenLength: token.length,
        passwordLength: newPassword.length,
      });
      const profile = state.profiles.find((item) => item.id === profileId);
      if (!profile) {
        throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
      }
      if (!token || token.includes("invalid") || newPassword.length < 12) {
        throw {
          code: "validation_failed",
          message: "Request validation failed.",
          status: 422,
          retryable: false,
          request_id: "req-reset",
        };
      }
      return { ok: true };
    },
    async authAcceptInvite(
      profileId: string,
      token: string,
      displayName: string,
      password: string,
    ) {
      calls.inviteAccepts.push({
        profileId,
        tokenLength: token.length,
        displayName,
        passwordLength: password.length,
      });
      const profile = state.profiles.find((item) => item.id === profileId);
      if (!profile) {
        throw { code: "profile_not_found", message: "Profile not found.", status: null, retryable: false };
      }
      if (!token || token.includes("invalid")) {
        throw {
          code: "validation_failed",
          message: "Request validation failed.",
          status: 422,
          retryable: false,
          request_id: "req-invite",
        };
      }
      if (displayName.includes("existing")) {
        throw {
          code: "conflict",
          message: "An account with this email already exists.",
          status: 409,
          retryable: false,
        };
      }
      const email = options.inviteAccountEmail ?? "invited@example.test";
      return {
        account: {
          id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
          email,
          display_name: displayName,
        },
      };
    },
    async apiRequest(profileId: string | undefined, request: ProxyRequest) {
      calls.api.push(request);
      if (options.apiHandler) {
        return await options.apiHandler(request, profileId ?? state.activeProfileId ?? undefined);
      }
      if (request.method === "GET" && request.path.startsWith("/api/v1/projects?")) {
        return jsonResponse(200, { items: [], next_cursor: null, has_more: false });
      }
      if (request.method === "GET" && request.path === "/api/v1/projects") {
        return jsonResponse(200, { items: [], next_cursor: null, has_more: false });
      }
      if (request.method === "GET" && request.path.startsWith("/api/v1/projects/") && request.path.endsWith("/board")) {
        return jsonResponse(200, { project_id: "p1", revision: 1, as_of_seq: 0 }, { stream_seq: 0 });
      }
      return errorResponse(404, "not_found", "Not found.");
    },
    async eventsOpen(request: SseOpenRequest, onMessage: (message: SseStreamMessage) => void) {
      calls.eventsOpen.push(request);
      sseHandlers.set(request.stream_id, onMessage);
      return () => {
        calls.eventsCloses.push(request.stream_id);
        sseHandlers.delete(request.stream_id);
      };
    },
    async eventsCloseAll() {
      calls.eventsCloseAll += 1;
      const ids = [...sseHandlers.keys()];
      for (const id of ids) {
        calls.eventsCloses.push(id);
        sseHandlers.delete(id);
      }
      return ids.length;
    },
    async windowSetTheme(request: NativeThemeRequest) {
      calls.windowTheme.push(request);
      state.settings = {
        ...state.settings,
        theme_appearance: request.appearance,
        theme_background: request.background,
      };
    },
    async windowOpen(label: WindowLabel) {
      calls.windowOpen.push(label);
    },
    async windowControl(action: WindowControlAction, label: WindowLabel) {
      calls.windowControl.push({ action, label });
    },
    async deepLinkOpen(raw: string) {
      calls.deepLinkOpen.push(raw);
      const parsed = new URL(raw);
      const window = (parsed.searchParams.get("window") ?? "hub") as WindowLabel;
      const action: DeepLinkAction = { window };
      for (const key of ["task_id", "run_id", "round_id", "project_id", "study_id"] as const) {
        const value = parsed.searchParams.get(key);
        if (value) action[key] = value;
      }
      return action;
    },
    async externalOpen(url: string) {
      calls.externalOpen.push(url);
    },
    async notificationPermission() {
      return options.permission ?? "granted";
    },
    async notificationShow(request: { title: string; body: string }) {
      calls.notifications.push(request);
      return request;
    },
    async traySetBadge(unread: number, needsAttention: number) {
      calls.tray.push({ unread, needsAttention });
      return { unread, needs_attention: needsAttention };
    },
    async updaterStatus() {
      return {
        configured: false,
        channel: "dev",
        current_version: "0.1.0",
        status: "updater_not_configured",
      };
    },
    async updaterCheck() {
      return { ...(await bridge.updaterStatus()), offer: null };
    },
    async updaterInstall() {
      throw { code: "update_unconfigured", message: "No test release configured." };
    },
    async updaterInstallResult() {
      return null;
    },
    async updaterReady() {},
    async onEvent<T>(event: string, handler: (payload: T) => void) {
      const handlers = eventHandlers.get(event) ?? new Set();
      const wrapped = (payload: unknown) => handler(payload as T);
      handlers.add(wrapped);
      eventHandlers.set(event, handlers);
      return () => {
        handlers.delete(wrapped);
      };
    },
  };

  return {
    runtime: { mode: "test", native: bridge, now: options.now },
    bridge,
    state,
    calls,
    emit,
    emitSse(streamIdOrPath, message) {
      if (sseHandlers.has(streamIdOrPath)) {
        sseHandlers.get(streamIdOrPath)!(message);
        return;
      }
      for (const request of calls.eventsOpen) {
        if (request.path === streamIdOrPath || request.stream_id === streamIdOrPath) {
          sseHandlers.get(request.stream_id)?.(message);
        }
      }
    },
  };
}
