/** Tray badge synchronization from the shared notification/needs-attention snapshot. */

import type { NativeBridge } from "../runtime/types";
import { badgeSummary } from "./quiet";

export interface TrayBadgeSyncer {
  /** Pushes bounded counts if they changed since the last successful push. */
  sync(unread: number, needsAttention: number): Promise<void>;
  /** Forces a clear (0, 0) push on logout/revocation/profile switch. */
  clear(): Promise<void>;
  /** Last pushed key (for tests/diagnostics). */
  lastPushed(): string | null;
}

export function createTrayBadgeSyncer(
  native: Pick<NativeBridge, "traySetBadge">,
): TrayBadgeSyncer {
  let lastPushedKey: string | null = null;
  let chain: Promise<void> = Promise.resolve();
  const push = (unread: number, needsAttention: number, force: boolean): Promise<void> => {
    const summary = badgeSummary(unread, needsAttention);
    const key = `${summary.unread}:${summary.needsAttention}`;
    if (!force && key === lastPushedKey) return chain;
    lastPushedKey = key;
    chain = chain
      .catch(() => undefined)
      .then(async () => {
        try {
          await native.traySetBadge(summary.unread, summary.needsAttention);
        } catch {
          if (lastPushedKey === key) lastPushedKey = null;
        }
      });
    return chain;
  };
  return {
    sync(unread, needsAttention) {
      return push(unread, needsAttention, false);
    },
    clear() {
      return push(0, 0, true);
    },
    lastPushed() {
      return lastPushedKey;
    },
  };
}
