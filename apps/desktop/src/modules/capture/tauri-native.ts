/**
 * Production defaults for the P6-05 shell mount. Passes the Tauri `invoke` function to the
 * capture provider/API/storage adapters; tokens remain in the Rust keyring (never in JS).
 */
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { createTauriCaptureApi } from "./api";
import { createTauriCaptureProvider } from "./provider";
import { createTauriDraftStorage, type CaptureInvoke } from "./storage";
import type { CaptureApi, CaptureProvider, CaptureDraftStorage } from "./types";

export interface CaptureModuleDefaultsOptions {
  invoke?: CaptureInvoke;
  /** Returns the active profile id for Rust credential resolution (or null for active). */
  getProfileId?: () => string | null | undefined;
}

export interface CaptureModuleDefaults {
  provider: CaptureProvider;
  api: CaptureApi;
  storage: CaptureDraftStorage;
}

export function createTauriCaptureModuleDefaults(
  options: CaptureModuleDefaultsOptions = {},
): CaptureModuleDefaults {
  const invoke: CaptureInvoke =
    options.invoke ?? ((command, args) => tauriInvoke(command, args));
  const getProfileId = options.getProfileId ?? (() => null);
  return {
    provider: createTauriCaptureProvider(invoke),
    api: createTauriCaptureApi(invoke, getProfileId),
    storage: createTauriDraftStorage(invoke),
  };
}
