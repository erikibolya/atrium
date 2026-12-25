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
  keyring: string;
  errorCode: string | null;
  notice: "signed_out" | "revoked" | null;
}

export interface AuthContextValue extends AuthState {
  refresh: () => Promise<void>;
  saveProfile: (input: ProfileInput) => Promise<ProfilesView>;
  removeProfile: (profileId: string) => Promise<ProfilesView>;
  setActiveProfile: (profileId: string) => Promise<void>;
  testServer: (serverUrl: string) => Promise<ConnectionTest>;
  loginPat: (profileId: string, token: string) => Promise<void>;
  loginPassword: (profileId: string, email: string, password: string) => Promise<void>;
  logout: (revoke?: boolean) => Promise<void>;
  requestPasswordReset: (profileId: string, email: string) => Promise<void>;
  resetPassword: (profileId: string, token: string, newPassword: string) => Promise<void>;
  acceptInvite: (
    profileId: string,
    token: string,
    displayName: string,
    password: string,
  ) => Promise<AuthInviteAccount>;
  changePassword: (currentPassword: string, newPassword: string) => Promise<void>;
  markRevoked: (errorCode?: string) => void;
  clearNotice: () => void;
}

const AuthContext = React.createContext<AuthContextValue | null>(null);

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
    keyring: status.keyring,
    errorCode: status.error?.code ?? null,
    notice,
  };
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

  const refresh = React.useCallback(async () => {
    const operation = ++operationSeq.current;
    try {
      const profilesView = await bridgeRef.current.profilesList();
      const status = await bridgeRef.current.authStatus(undefined);
      if (operationSeq.current !== operation) return;
      setState((previous) =>
        stateFromStatus(
          status,
          profilesView.profiles,
          profilesView.active_profile_id,
          status.status === "signed_out" && previous.phase === "authenticated"
            ? "signed_out"
            : previous.notice,
        ),
      );
    } catch (error) {
      if (operationSeq.current !== operation) return;
      const typed = toAtriumApiError(error);
      setState((previous) => ({
        ...previous,
        phase: previous.profiles.length > 0 ? "offline" : "unconfigured",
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
    register(SETTINGS_EVENTS.authChanged, () => {
      // The Rust core emits auth-changed after login/logout/profile switch. A short deferred
      // refresh lets the initiating command's own state update land first; operationSeq keeps
      // older responses from overwriting newer state.
      void refresh();
    });
    register(SETTINGS_EVENTS.profilesChanged, () => {
      void refresh();
    });
    register(SETTINGS_EVENTS.authRevoked, () => {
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
    setState((previous) => ({
      ...previous,
      profiles: view.profiles,
      activeProfileId: view.active_profile_id,
      keyring: view.keyring,
      profile:
        view.profiles.find((profile) => profile.id === view.active_profile_id) ??
        previous.profile,
    }));
  }, []);

  const saveProfile = React.useCallback(
    async (input: ProfileInput) => {
      const view = await bridgeRef.current.profileSave(input);
      applyProfiles(view);
      return view;
    },
    [applyProfiles],
  );

  const removeProfile = React.useCallback(
    async (profileId: string) => {
      const view = await bridgeRef.current.profileRemove(profileId);
      applyProfiles(view);
      clearedRef.current?.();
      const status = await bridgeRef.current.authStatus(undefined);
      setState((previous) => stateFromStatus(status, view.profiles, view.active_profile_id, previous.notice));
      return view;
    },
    [applyProfiles],
  );

  const setActiveProfile = React.useCallback(
    async (profileId: string) => {
      const operation = ++operationSeq.current;
      clearedRef.current?.();
      const view = await bridgeRef.current.profileSetActive(profileId);
      applyProfiles(view);
      const status = await bridgeRef.current.authStatus(undefined);
      if (operationSeq.current !== operation) return;
      setState(stateFromStatus(status, view.profiles, view.active_profile_id, null));
    },
    [applyProfiles],
  );

  const testServer = React.useCallback(async (serverUrl: string) => {
    return bridgeRef.current.serverTest(serverUrl);
  }, []);

  const loginPat = React.useCallback(
    async (profileId: string, token: string) => {
      const operation = ++operationSeq.current;
      try {
        const status = await bridgeRef.current.authLoginPat(profileId, token);
        const view = await bridgeRef.current.profilesList().catch(() => null);
        if (operationSeq.current !== operation) return;
        const profiles = view?.profiles ?? [];
        const activeProfileId = view?.active_profile_id ?? profileId;
        setState(stateFromStatus(status, profiles, activeProfileId, null));
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [],
  );

  const loginPassword = React.useCallback(
    async (profileId: string, email: string, password: string) => {
      const operation = ++operationSeq.current;
      try {
        const status = await bridgeRef.current.authLoginPassword(profileId, email, password);
        const view = await bridgeRef.current.profilesList().catch(() => null);
        if (operationSeq.current !== operation) return;
        const profiles = view?.profiles ?? [];
        const activeProfileId = view?.active_profile_id ?? profileId;
        setState(stateFromStatus(status, profiles, activeProfileId, null));
      } catch (error) {
        throw toAtriumApiError(error) as AtriumApiError;
      }
    },
    [],
  );

  const logout = React.useCallback(
    async (revoke = false) => {
      try {
        const status = await bridgeRef.current.authLogout(
          state.activeProfileId ?? undefined,
          revoke,
        );
        clearedRef.current?.();
        const view = await bridgeRef.current.profilesList().catch(() => null);
        setState(
          stateFromStatus(
            status,
            view?.profiles ?? state.profiles,
            view?.active_profile_id ?? state.activeProfileId,
            "signed_out",
          ),
        );
      } catch {
        clearedRef.current?.();
        setState((previous) => ({
          ...previous,
          phase: "signed_out",
          session: null,
          credentialKind: null,
          notice: "signed_out",
        }));
      }
    },
    [state.activeProfileId, state.profiles],
  );

  const requestPasswordReset = React.useCallback(
    async (profileId: string, email: string) => {
      try {
        const result = await bridgeRef.current.authRequestPasswordReset(profileId, email);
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
    async (profileId: string, token: string, newPassword: string) => {
      try {
        const result = await bridgeRef.current.authResetPassword(
          profileId,
          token,
          newPassword,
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
    async (profileId: string, token: string, displayName: string, password: string) => {
      try {
        const result = await bridgeRef.current.authAcceptInvite(
          profileId,
          token,
          displayName,
          password,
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
      const profileId = state.activeProfileId ?? undefined;
      try {
        const response = await bridgeRef.current.apiRequest(profileId, {
          method: "POST",
          path: "/api/v1/auth/change-password",
          body: {
            current_password: currentPassword,
            new_password: newPassword,
          },
        });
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
            previous.phase === "authenticated"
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
    [refresh, state.activeProfileId],
  );

  const markRevoked = React.useCallback((errorCode = "invalid_token") => {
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
