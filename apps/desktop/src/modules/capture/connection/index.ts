export { PairingConnection } from "./PairingConnection";
export type { PairingConnectionProps } from "./PairingConnection";
export {
  CAPTURE_PAIRING_SCOPES,
  CAPTURE_TOKEN_NAME_PREFIX,
  REQUIRED_CAPTURE_PAIRING_SCOPE,
  PairingClientError,
  buildCaptureTokenName,
  createDesktopPairingClient,
  normalizePairingProjectIds,
  normalizePairingScopes,
  parsePairingTokenResponse,
} from "./pairing-client";
export type {
  CapturePairingScope,
  CreatePairingTokenInput,
  CreatedPairingToken,
  PairingClient,
  PairingErrorCode,
  PairingTokenMeta,
} from "./pairing-client";
export {
  PAIRING_CATALOGS,
  interpolatePairing,
  translatePairing,
} from "./catalog";
export type {
  PairingMessageKey,
  PairingMessageParams,
} from "./catalog";
export {
  CAPTURE_STATUS_IDS,
  captureStatusLabel,
  captureStatusTone,
} from "./status";
export type { CaptureStatusId, CaptureStatusTone } from "./status";
