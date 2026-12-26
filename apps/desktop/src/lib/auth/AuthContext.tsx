import * as React from "react";

import {
  AtriumApiError,
  parseErrorEnvelope,
  toAtriumApiError,
} from "../api/errors";
import type {
  AuthInviteAccount,
  AuthSessionView,
  AuthStatusView,
  ConnectionTest,
  NativeBridge,
  Profile,
  ProfileInput,
  ProfilesView,
} from "../runtime/types";
import { SETTINGS_EVENTS } from "../runtime/types";

export type AuthPhase =
  | "loading"
  | "unconfigured"
  | "signed_out"
  | "authenticated"
  | "offline"
  | "keyring_unavailable";

export interface AuthState {
  phase: AuthPhase;
  profiles: Profile[];
  activeProfileId: string | null;
  profile: Profile | null;
  session: AuthSessionView | null;
  credentialKind: "pat" | "session" | null;
  logoutTicket?: string;
  keyring: string;
  errorCode: string | null;
  notice: "signed_out" | "revoked" | "revocation_unconfirmed" | null;
}

export interface AuthContextValue extends AuthState {
  refresh: () => Promise<void>;
  saveProfile: (input: ProfileInput) => Promise<ProfilesView>;
  removeProfile: (profileId: string) => Promise<ProfilesView>;
  setActiveProfile: (profileId: string) => Promise<void>;
  testServer: (serverUrl: string) => Promise<ConnectionTest>;
  loginPat: (profile: Profile, token: string) => Promise<void>;
  loginPassword: (profile: Profile, email: string, password: string) => Promise<void>;
  logout: (revoke?: boolean) => Promise<void>;
  requestPasswordReset: (profile: Profile, email: string) => Promise<void>;
  resetPassword: (profile: Profile, token: string, newPassword: string) => Promise<void>;
  acceptInvite: (
    profile: Profile,
    token: string,
    displayName: string,
    password: string,
  ) => Promise<AuthInviteAccount>;
  changePassword: (currentPassword: string, newPassword: string) => Promise<void>;
  markRevoked: (errorCode?: string) => void;
  clearNotice: () => void;
}

const AuthContext = React.createContext<AuthContextValue | null>(null);

function belongsToActiveAccount(event: unknown, state: AuthState): boolean {
  if (!event || typeof event !== "object") return true;
  return !(
    ("profile_id" in event && typeof event.profile_id === "string" && event.profile_id !== state.activeProfileId) ||
    ("server_url" in event && typeof event.server_url === "string" && event.server_url !== state.profile?.server_url) ||
    ("account_id" in event && typeof event.account_id === "string" && event.account_id !== state.session?.account.id)
  );
}

type AuthBridge = Pick<
  NativeBridge,
  | "authStatus"
  | "authLoginPat"
  | "authLoginPassword"
  | "authLogout"
  | "authRequestPasswordReset"
  | "authResetPassword"
  | "authAcceptInvite"
  | "apiRequest"
  | "profilesList"
  | "profileSave"
  | "profileRemove"
  | "profileSetActive"
  | "serverTest"
  | "onEvent"
>;

export interface AuthProviderProps {
  bridge: AuthBridge;
  /** Called when credentials are cleared/revoked so query caches and notifications reset. */
  onAuthCleared?: () => void;
  children: React.ReactNode;
}

function stateFromStatus(
  status: AuthStatusView,
  profiles: Profile[],
  activeProfileId: string | null,
  notice: AuthState["notice"] = null,
): AuthState {
  return {
    phase: status.status,
    profiles,
    activeProfileId,
    profile: status.profile ?? profiles.find((profile) => profile.id === activeProfileId) ?? null,
    session: status.session ?? null,
    credentialKind: status.credential_kind ?? null,
    logoutTicket: status.logout_ticket,
    keyring: status.keyring,
    errorCode: status.error?.code ?? null,
    notice,
  };
}

function statusMatches(view: ProfilesView, status: AuthStatusView): boolean {
  if (status.error?.code === "account_changed") return false;
  const active = view.profiles.find(p => p.id === view.active_profile_id);
  if (!active) return !view.active_profile_id && status.status === "unconfigured";
  return status.profile?.id === active.id && status.profile.server_url === active.server_url;
}

export function AuthProvider({ bridge, onAuthCleared, children }: AuthProviderProps) {
  const bridgeRef = React.useRef(bridge);
  bridgeRef.current = bridge;
  const clearedRef = React.useRef(onAuthCleared);
  clearedRef.current = onAuthCleared;

  const [state, setState] = React.useState<AuthState>({
    phase: "loading",
    profiles: [],
    activeProfileId: null,
    profile: null,
    session: null,
    credentialKind: null,
    keyring: "os_keyring",
    errorCode: null,
    notice: null,
  });
  const operationSeq = React.useRef(0);
  const stateRef = React.useRef(state);
  stateRef.current = state;

  const refresh = React.useCallback(async () => {
    const operation = ++operationSeq.current;
    try {
      // Another window can change the active origin between the two native reads.
      // Retry the reads once. Never expose a session alongside a stale profile list.
      for (let attempt = 0; attempt < 2; attempt++) {
        const view = await bridgeRef.current.profilesList();
        if (operationSeq.current !== operation) return;
        const status = await bridgeRef.current.authStatus(undefined);
        if (operationSeq.current !== operation) return;
        if (statusMatches(view, status)) {
          setState(previous => stateFromStatus(
            status, view.profiles, view.active_profile_id,
            status.status !== "signed_out" ? null
              : previous.phase === "authenticated" ? "signed_out" : previous.notice,
          ));
          return;
        }
        if (attempt === 0) clearedRef.current?.();
        setState(previous => ({
          ...previous, phase: attempt === 0 ? "loading" : "offline", session: null,
          credentialKind: null, logoutTicket: undefined, notice: null, errorCode: "account_changed",
        }));
      }
    } catch (error) {
      if (operationSeq.current !== operation) return;
      const typed = toAtriumApiError(error);
      setState((previous) => ({
        ...previous,
        phase: "offline",
        session: null, credentialKind: null, logoutTicket: undefined,
        errorCode: typed.code,
      }));
    }
  }, []);

  React.useEffect(() => {
    void refresh();
  }, [refresh]);

  React.useEffect(() => {
    const subscribe = bridgeRef.current.onEvent;
    let disposed = false;
    const cleanups: Array<() => void> = [];
    const register = (event: string, handler: (payload: unknown) => void) => {
      void subscribe
        .call(bridgeRef.current, event, (payload: unknown) => handler(payload))
        .then((unlisten) => {
          if (disposed) unlisten();
          else cleanups.push(unlisten);
        })
        .catch(() => undefined);
    };
    const hideWorkspace = () => {
      if (stateRef.current.phase !== "authenticated") return;
      clearedRef.current?.();
      setState(previous => ({
        ...previous, phase: "loading", session: null, credentialKind: null, notice: null,
      }));
    };
    register(SETTINGS_EVENTS.authChanged, (event) => {
      if (event && typeof event === "object" && "reason" in event && event.reason === "logout_failed") {
        if (!belongsToActiveAccount(event, stateRef.current)) return;
        hideWorkspace();
      } else if (event && typeof event === "object" && "status" in event && event.status === "signed_out") {
        if (!belongsToActiveAccount(event, stateRef.current)) return;
        clearedRef.current?.();
        setState((previous) => ({
          ...previous, phase: "signed_out", session: null, credentialKind: null, logoutTicket: undefined,
          notice: "reason" in event && event.reason === "revocation_unconfirmed"
            ? "revocation_unconfirmed" : "signed_out",
        }));
      } else if (event && typeof event === "object" && "reason" in event &&
          (event.reason === "login" || event.reason === "profile_switch")) {
        hideWorkspace();
      }
      void refresh();
    });
    register(SETTINGS_EVENTS.profilesChanged, (event) => {
      if (event && typeof event === "object" && "profiles" in event && Array.isArray(event.profiles)
        && "active_profile_id" in event) {
        const active = event.profiles.find((item: Profile) => item?.id === event.active_profile_id);
        const current = stateRef.current.profile;
        if (current?.id !== active?.id || current?.server_url !== active?.server_url) hideWorkspace();
      }
      void refresh();
    });
    register(SETTINGS_EVENTS.authRevoked, (event) => {
      if (!belongsToActiveAccount(event, stateRef.current)) return;
      operationSeq.current += 1;
      clearedRef.current?.();
      setState((previous) => ({
        ...previous,
        phase: "signed_out",
        session: null,
        credentialKind: null,
        errorCode: "invalid_token",
        notice: "revoked",
      }));
      void refresh();
    });
    return () => {
      disposed = true;
      for (const cleanup of cleanups) cleanup();
    };
  }, [refresh]);

  const applyProfiles = React.useCallback((view: ProfilesView) => {
    const profile = view.profiles.find((item) => item.id === view.active_profile_id) ?? null;
    setState((previous) => {
      // Never mount a workspace with a new profile and the previous account's session.
      const changed = previous.session && (previous.profile?.id !== profile?.id ||
        previous.profile?.server_url !== profile?.server_url);
      return {
        ...previous,
        ...(changed ? { phase: "loading" as const, session: null, credentialKind: null } : {}),
        profiles: view.profiles,
        activeProfileId: view.active_profile_id,
        keyring: view.keyring,
        profile,
      };
    });
  }, []);

  const saveProfile = React.useCallback(
    async (input: ProfileInput) => {
      const operation = ++operationSeq.current;
      const view = await bridgeRef.current.profileSave(input);
      if (operationSeq.current === operation) applyProfiles(view);
      return view;
    },
    [applyProfiles],
  );

  const removeProfile = React.useCallback(
    async (profileId: string) => {
      const operation = ++operationSeq.current;
      const view = await bridgeRef.current.profileRemove(profileId);
      if (operationSeq.current !== operation) return view;
      applyProfiles(view);
      if (profileId === stateRef.current.activeProfileId) clearedRef.current?.();
      await refresh();
      return view;
    },
    [applyProfiles, refresh],
  );

  const setActiveProfile = React.useCallback(
    async (profileId: string) => {
      const operation = ++operationSeq.current;
      const view = await bridgeRef.current.profileSetActive(profileId);
      if (operationSeq.current !== operation) return;
      clearedRef.current?.();
      applyProfiles(view);
      await refresh();
    },
    [applyProfiles, refresh],
  );

  const testServer = React.useCallback(async (serverUrl: string) => {
    return bridgeRef.current.serverTest(serverUrl);
  }, []);

  const loginPat = React.useCallback(
    async (profile: Profile, token: string) => {
      const operation = ++operationSeq.current;
      try {
        const status = await bridgeRef.current.authLoginPat(profile.id, token, profile.server_url);
        const view = await bridgeRef.current.profilesList().catch(() => null);
        if (operationSeq.current !== operation) return;
        if (!view || !statusMatches(view, status)) return refresh();
        setState(stateFromStatus(status, view.profiles, view.active_profile_id));
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [refresh],
  );

  const loginPassword = React.useCallback(
    async (profile: Profile, email: string, password: string) => {
      const operation = ++operationSeq.current;
      try {
        const status = await bridgeRef.current.authLoginPassword(profile.id, email, password, profile.server_url);
        const view = await bridgeRef.current.profilesList().catch(() => null);
        if (operationSeq.current !== operation) return;
        if (!view || !statusMatches(view, status)) return refresh();
        setState(stateFromStatus(status, view.profiles, view.active_profile_id));
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [refresh],
  );

  const logout = React.useCallback(
    async (revoke = false) => {
      const operation = ++operationSeq.current;
      clearedRef.current?.();
      setState(previous => ({ ...previous, phase: "loading", notice: null }));
      try {
        const status = await bridgeRef.current.authLogout(
          state.activeProfileId ?? undefined,
          revoke,
          state.profile && state.session ? {
            profileId: state.profile.id, serverUrl: state.profile.server_url, accountId: state.session.account.id,
          } : undefined,
          state.logoutTicket,
        );
        const view = await bridgeRef.current.profilesList().catch(() => null);
        if (operationSeq.current !== operation) return;
        if (view && !statusMatches(view, status)) return refresh();
        setState(
          stateFromStatus(
            status,
            view?.profiles ?? state.profiles,
            view?.active_profile_id ?? state.activeProfileId,
            status.error?.code === "revocation_unconfirmed" ? "revocation_unconfirmed" : "signed_out",
          ),
        );
      } catch (error) {
        if (operationSeq.current !== operation) return;
        if (toAtriumApiError(error).code === "account_changed") {
          await refresh();
          return;
        }
        clearedRef.current?.();
        setState((previous) => ({
          ...previous,
          phase: "keyring_unavailable",
          errorCode: "logout_failed",
          notice: null,
        }));
      }
    },
    [refresh, state.activeProfileId, state.profiles, state.profile, state.session, state.logoutTicket],
  );

  const requestPasswordReset = React.useCallback(
    async (profile: Profile, email: string) => {
      try {
        const result = await bridgeRef.current.authRequestPasswordReset(profile.id, email, profile.server_url);
        if (!result || result.accepted !== true) {
          throw new AtriumApiError({
            code: "invalid_server_response",
            message: "The server returned an unexpected authentication response.",
            status: null,
            retryable: false,
            request_id: null,
          });
        }
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [],
  );

  const resetPassword = React.useCallback(
    async (profile: Profile, token: string, newPassword: string) => {
      try {
        const result = await bridgeRef.current.authResetPassword(
          profile.id,
          token,
          newPassword,
          profile.server_url,
        );
        if (!result || result.ok !== true) {
          throw new AtriumApiError({
            code: "invalid_server_response",
            message: "The server returned an unexpected authentication response.",
            status: null,
            retryable: false,
            request_id: null,
          });
        }
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [],
  );

  const acceptInvite = React.useCallback(
    async (profile: Profile, token: string, displayName: string, password: string) => {
      try {
        const result = await bridgeRef.current.authAcceptInvite(
          profile.id,
          token,
          displayName,
          password,
          profile.server_url,
        );
        const account = result?.account;
        if (
          !account ||
          typeof account.email !== "string" ||
          !account.email.includes("@") ||
          typeof account.id !== "string" ||
          typeof account.display_name !== "string"
        ) {
          throw new AtriumApiError({
            code: "invalid_server_response",
            message: "The server returned an unexpected authentication response.",
            status: null,
            retryable: false,
            request_id: null,
          });
        }
        return account;
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [],
  );

  const changePassword = React.useCallback(
    async (currentPassword: string, newPassword: string) => {
      const profileId = state.activeProfileId;
      const accountId = state.session?.account.id;
      const serverUrl = state.profile?.server_url;
      if (!profileId || !accountId || !serverUrl) throw new Error("auth_required");
      try {
        const response = await bridgeRef.current.apiRequest(profileId, {
          method: "POST",
          path: "/api/v1/auth/change-password",
          body: {
            current_password: currentPassword,
            new_password: newPassword,
          },
        }, { profileId, accountId, serverUrl });
        if (response.status < 200 || response.status >= 300) {
          throw new AtriumApiError(
            parseErrorEnvelope(response.body, response.status, response.request_id),
          );
        }
        let nextSession: AuthSessionView | null = null;
        try {
          const parsed = JSON.parse(response.body) as Partial<AuthSessionView> | null;
          if (parsed && typeof parsed === "object" && parsed.account && parsed.principal) {
            nextSession = parsed as AuthSessionView;
          }
        } catch {
          nextSession = null;
        }
        if (nextSession) {
          const updated = nextSession;
          setState((previous) =>
            previous.phase === "authenticated" && previous.activeProfileId === profileId &&
              previous.profile?.server_url === serverUrl && previous.session?.account.id === accountId &&
              updated.account.id === accountId
              ? { ...previous, session: updated, errorCode: null }
              : previous,
          );
        } else {
          await refresh();
        }
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [refresh, state.activeProfileId, state.profile?.server_url, state.session?.account.id],
  );

  const markRevoked = React.useCallback((errorCode = "invalid_token") => {
    operationSeq.current += 1;
    clearedRef.current?.();
    setState((previous) => ({
      ...previous,
      phase: "signed_out",
      session: null,
      credentialKind: null,
      errorCode,
      notice: "revoked",
    }));
  }, []);

  const clearNotice = React.useCallback(() => {
    setState((previous) => (previous.notice ? { ...previous, notice: null } : previous));
  }, []);

  const value = React.useMemo<AuthContextValue>(
    () => ({
      ...state,
      refresh,
      saveProfile,
      removeProfile,
      setActiveProfile,
      testServer,
      loginPat,
      loginPassword,
      logout,
      requestPasswordReset,
      resetPassword,
      acceptInvite,
      changePassword,
      markRevoked,
      clearNotice,
    }),
    [
      state,
      refresh,
      saveProfile,
      removeProfile,
      setActiveProfile,
      testServer,
      loginPat,
      loginPassword,
      logout,
      requestPasswordReset,
      resetPassword,
      acceptInvite,
      changePassword,
      markRevoked,
      clearNotice,
    ],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const context = React.useContext(AuthContext);
  if (!context) {
    throw new Error("useAuth must be used within AuthProvider.");
  }
  return context;
}
