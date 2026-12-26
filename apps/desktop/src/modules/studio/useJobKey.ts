import { useCallback, useRef } from "react";
import { newIdempotencyKey } from "../../lib/api/idempotency";

/** Repeating a submission after a lost reply must recover the same job.
 * A changed plan, retry target or revision is a separate user action. */
export function useJobKey() {
  const last = useRef<{ input: string; key: string } | null>(null);
  return useCallback((project: string, study: string, revision: number, input: unknown) => {
    const signature = JSON.stringify([project, study, revision, input]);
    if (last.current?.input !== signature) {
      last.current = { input: signature, key: newIdempotencyKey() };
    }
    return last.current.key;
  }, []);
}
