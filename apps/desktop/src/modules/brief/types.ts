/** Atrium Brief shell types (P6-06). No brief domain models exist until P8-01. */

export type BriefLocale = "en" | "cs";

export type BriefAuthStatus =
  | "loading"
  | "authenticated"
  | "signed_out"
  | "offline"
  | "keyring_unavailable"
  | "unconfigured";

export type BriefConnectionStatus = "online" | "offline" | "reconnecting" | "unknown";

export interface BriefProjectContext {
  id: string;
  name: string;
}
