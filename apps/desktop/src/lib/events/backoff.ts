/** Reconnect backoff with jitter (bounded, deterministic when random is injected). */

export interface BackoffOptions {
  baseMs?: number;
  maxMs?: number;
  factor?: number;
  /** Jitter fraction in [0, 1] (equal jitter: delays in [(1-jitter)*cap, cap]). */
  jitter?: number;
  random?: () => number;
  /** Server-provided retry hint (`retry:` field) used as a floor when valid. */
  serverRetryMs?: number;
}

export const DEFAULT_BACKOFF_BASE_MS = 500;
export const DEFAULT_BACKOFF_MAX_MS = 30_000;
export const MIN_RETRY_MS = 100;
export const MAX_RETRY_MS = 60_000;

export function clampServerRetry(value: number | null | undefined): number | undefined {
  if (typeof value !== "number" || !Number.isFinite(value)) return undefined;
  return Math.min(MAX_RETRY_MS, Math.max(MIN_RETRY_MS, Math.round(value)));
}

/** Returns the delay before reconnect attempt `attempt` (0-based). */
export function computeReconnectDelay(attempt: number, options: BackoffOptions = {}): number {
  const base = Math.max(1, options.baseMs ?? DEFAULT_BACKOFF_BASE_MS);
  const max = Math.max(base, options.maxMs ?? DEFAULT_BACKOFF_MAX_MS);
  const factor = Math.max(1, options.factor ?? 2);
  const jitter = Math.min(1, Math.max(0, options.jitter ?? 0.2));
  const safeAttempt = Math.max(0, Math.min(30, Math.floor(attempt)));
  const rawCap = Math.min(max, base * factor ** safeAttempt);
  const random = Math.min(1, Math.max(0, options.random ? options.random() : Math.random()));
  const min = rawCap * (1 - jitter);
  const jittered = Math.round(min + (rawCap - min) * random);
  const floor = clampServerRetry(options.serverRetryMs) ?? 0;
  return Math.min(MAX_RETRY_MS, Math.max(jittered, floor, 1));
}
