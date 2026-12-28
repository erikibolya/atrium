/**
 * Tauri v2 implementation of the desktop runtime bridge.
 *
 * All commands are custom Rust commands validated in `src-tauri`; the WebView never invokes
 * plugin APIs directly (capabilities stay `core:default` only). Nested request structs use the
 * contracts' snake_case wire fields; command parameter names use Tauri's camelCase convention.
 */

import { Channel, invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";

import type { WindowLabel } from "../../app/window";
import { toAtriumApiError } from "../api/errors";
import type {
  AccountScope,
  ApiResponse,
  AuthInviteAcceptResult,
  AuthPasswordForgotResult,
  AuthPasswordResetResult,
  AuthStatusView,
  ConnectionTest,
  DeepLinkAction,
  DesktopInstallResult,
  DesktopRuntime,
  DesktopSettings,
  DesktopUpdateCheck,
  NativeBridge,
  NativeThemeRequest,
  ProfileInput,
  ProfilesView,
  ProxyRequest,
  SettingsPatch,
  SseOpenRequest,
  SseStreamMessage,
  UpdaterStatus,
  WindowControlAction,
} from "./types";

export interface TauriChannelLike<T> {
  onmessage: ((message: T) => void) | null;
}

export interface TauriDeps {
  invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
  listen: (event: string, handler: (event: { payload: unknown }) => void) => Promise<() => void>;
  createChannel: <T>() => TauriChannelLike<T>;
}

function defaultDeps(): TauriDeps {
  return {
    invoke: (command, args) => tauriInvoke(command, args),
    listen: (event, handler) =>
      tauriListen(event, (tauriEvent) => handler({ payload: tauriEvent.payload })),
    createChannel: <T,>() => new Channel<T>() as unknown as TauriChannelLike<T>,
  };
}

/** Creates the Tauri-backed native bridge with injectable dependencies for tests. */
export function createTauriNativeBridge(deps: TauriDeps = defaultDeps()): NativeBridge {
  const rawInvoke = deps.invoke;
  const invoke = async <T = unknown>(
    command: string,
    args?: Record<string, unknown>,
  ): Promise<T> => {
    try {
      return (await rawInvoke(command, args)) as T;
    } catch (error) {
      throw toAtriumApiError(error);
    }
  };
  return {
    async settingsGet() {
      return invoke<DesktopSettings>("settings_get");
    },
    async settingsUpdate(patch: SettingsPatch) {
      return invoke<DesktopSettings>("settings_update", { patch });
    },
    async profilesList() {
      return invoke<ProfilesView>("profiles_list");
    },
    async profileSave(input: ProfileInput) {
      return invoke<ProfilesView>("profile_save", { input });
    },
    async profileRemove(profileId: string) {
      return invoke<ProfilesView>("profile_remove", { profileId });
    },
    async profileSetActive(profileId: string) {
      return invoke<ProfilesView>("profile_set_active", { profileId });
    },
    async serverTest(serverUrl: string) {
      return invoke<ConnectionTest>("server_test", { serverUrl });
    },
    async authStatus(profileId?: string) {
      return invoke<AuthStatusView>("auth_status", {
        profileId: profileId ?? null,
      });
    },
    async authLoginPat(profileId, token, serverUrl) {
      return invoke<AuthStatusView>("auth_login_pat", { profileId, serverUrl, token });
    },
    async authLoginPassword(profileId, email, password, serverUrl) {
      return invoke<AuthStatusView>("auth_login_password", {
        profileId,
        serverUrl,
        email,
        password,
      });
    },
    async authLogout(profileId, revoke, owner, logoutTicket) {
      return invoke<AuthStatusView>("auth_logout", {
        profileId: profileId ?? null,
        ...(owner && { owner }),
        ...(logoutTicket && { logoutTicket }),
        revoke,
      });
    },
    async authRequestPasswordReset(profileId, email, serverUrl) {
      return invoke<AuthPasswordForgotResult>("auth_password_forgot", {
        profileId,
        serverUrl,
        email,
      });
    },
    async authResetPassword(profileId, token, newPassword, serverUrl) {
      return invoke<AuthPasswordResetResult>("auth_password_reset", {
        profileId,
        serverUrl,
        token,
        newPassword,
      });
    },
    async authAcceptInvite(profileId, token, displayName, password, serverUrl) {
      return invoke<AuthInviteAcceptResult>("auth_invite_accept", {
        profileId,
        serverUrl,
        token,
        displayName,
        password,
      });
    },
    async apiRequest(profileId: string | undefined, request: ProxyRequest, owner?: AccountScope) {
      return invoke<ApiResponse>("api_request", {
        profileId: profileId ?? null,
        ...(owner && { owner }),
        request: {
          method: request.method,
          path: request.path,
          ...(request.idempotency_key === undefined ? {} : { idempotency_key: request.idempotency_key }),
          ...(request.if_match_revision === undefined ? {} : { if_match_revision: request.if_match_revision }),
          ...(request.body === undefined ? {} : { body: request.body }),
          ...(request.multipart === undefined ? {} : { multipart: request.multipart }),
          ...(request.response_binary ? { response_binary: true } : {}),
        },
      });
    },
    async eventsOpen(
      request: SseOpenRequest,
      onMessage: (message: SseStreamMessage) => void,
      owner: AccountScope,
    ): Promise<() => void> {
      const channel = deps.createChannel<SseStreamMessage>();
      channel.onmessage = onMessage;
      const streamId = request.stream_id;
      let generation: number;
      try {
        generation = await invoke<number>("events_open", {
          owner,
          request: {
            stream_id: request.stream_id,
            profile_id: request.profile_id,
            path: request.path,
            last_event_id: request.last_event_id ?? null,
          },
          onEvent: channel,
        });
      } catch (error) {
        throw toAtriumApiError(error);
      }
      let closed = false;
      return () => {
        if (closed) return;
        closed = true;
        void invoke("events_close", { streamId, owner, generation }).catch(() => undefined);
      };
    },
    async eventsCloseAll(owner) {
      return invoke<number>("events_close_all", { owner });
    },
    async windowSetTheme(request: NativeThemeRequest) {
      await invoke("window_set_theme", {
        request: {
          appearance: request.appearance,
          background: request.background,
          ...(request.theme_id ? { theme_id: request.theme_id } : {}),
        },
      });
    },
    async windowOpen(label: WindowLabel) {
      await invoke("window_open", { label });
    },
    async windowControl(action: WindowControlAction, label: WindowLabel) {
      await invoke("window_control", { action, label });
    },
    async deepLinkOpen(raw: string) {
      return invoke<DeepLinkAction>("deep_link_open", { raw });
    },
    async externalOpen(url: string) {
      await invoke("external_open", { url });
    },
    async notificationPermission() {
      return invoke<"granted" | "denied" | "prompt" | "unavailable">("notification_permission");
    },
    async notificationShow(request: { title: string; body: string }) {
      return invoke<{ title: string; body: string }>("notification_show", { request });
    },
    async traySetBadge(unread: number, needsAttention: number) {
      return invoke<{ unread: number; needs_attention: number }>("tray_set_badge", {
        unread,
        needsAttention,
      });
    },
    async updaterStatus() {
      return invoke<UpdaterStatus>("updater_status");
    },
    updaterCheck(startup = false) {
      return invoke<DesktopUpdateCheck>("updater_check", startup ? { startup: true } : undefined);
    },
    updaterInstall(offerId: string) {
      return invoke<void>("updater_install", { offerId });
    },
    updaterInstallResult(offerId: string) {
      return invoke<DesktopInstallResult | null>("updater_install_result", { offerId });
    },
    updaterReady(requestId: string, ready: boolean) {
      return invoke<void>("updater_ready", { requestId, ready });
    },
    onEvent<T>(event: string, handler: (payload: T) => void) {
      return deps.listen(event, (tauriEvent) => handler(tauriEvent.payload as T));
    },
  };
}

/** True when running inside a Tauri WebView (the packaged desktop app). */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Creates the production Tauri runtime; only use in Tauri. */
export function createTauriRuntime(): DesktopRuntime {
  return {
    mode: "tauri",
    native: createTauriNativeBridge(),
    invoke: (command, args) => tauriInvoke(command, args),
  };
}
