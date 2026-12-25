/**
 * Canonical draft/upload status vocabulary shared in spirit with the P5-03/P5-05 capture
 * surfaces and the extension side panel. Kept framework-free so both the pairing panel and
 * tests can assert the same status semantics.
 */
import type { CaptureLocale } from "../types";
import { translatePairing, type PairingMessageKey } from "./catalog";

export const CAPTURE_STATUS_IDS = [
  "local",
  "queued",
  "uploading",
  "retry_wait",
  "failed",
  "sent",
] as const;

export type CaptureStatusId = (typeof CAPTURE_STATUS_IDS)[number];

const STATUS_KEYS: Record<CaptureStatusId, PairingMessageKey> = {
  local: "pairing.status.local",
  queued: "pairing.status.queued",
  uploading: "pairing.status.uploading",
  retry_wait: "pairing.status.retry_wait",
  failed: "pairing.status.failed",
  sent: "pairing.status.sent",
};

export type CaptureStatusTone = "neutral" | "info" | "warning" | "danger" | "success";

const STATUS_TONES: Record<CaptureStatusId, CaptureStatusTone> = {
  local: "neutral",
  queued: "info",
  uploading: "info",
  retry_wait: "warning",
  failed: "danger",
  sent: "success",
};

export function captureStatusLabel(locale: CaptureLocale, status: CaptureStatusId): string {
  return translatePairing(locale, STATUS_KEYS[status]);
}

export function captureStatusTone(status: CaptureStatusId): CaptureStatusTone {
  return STATUS_TONES[status];
}
