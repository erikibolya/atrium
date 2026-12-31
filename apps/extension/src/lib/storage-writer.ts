import type { StorageAreaLike } from "./storage.ts";

// The MV3 service worker is the single writer for drafts, receipts and the queue.
// Keep each read/modify/write together, never hold the turn across a network request
// or an offscreen message whose reply may require another write.
const tails = new WeakMap<StorageAreaLike, Promise<void>>();

export function serializedStorageWrite<T>(
  storage: StorageAreaLike,
  action: () => Promise<T>,
): Promise<T> {
  const result = (tails.get(storage) ?? Promise.resolve()).then(action);
  const release = () => {
    if (tails.get(storage) === tail) tails.delete(storage);
  };
  const tail = result.then(release, release);
  tails.set(storage, tail);
  return result;
}
