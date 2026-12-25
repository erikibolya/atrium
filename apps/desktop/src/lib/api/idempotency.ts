/** Generate once for a user action. Pass the same key when retrying that action. */
export function newIdempotencyKey(): string {
  if (typeof globalThis.crypto?.randomUUID === "function") return globalThis.crypto.randomUUID();
  return `desktop-${Date.now().toString(16)}-${Math.random().toString(16).slice(2)}`;
}
