/** Minimal promise-based storage area abstraction so lib modules are testable under Node. */

export interface StorageAreaLike {
  get(keys: string | string[] | null): Promise<Record<string, unknown>>;
  set(values: Record<string, unknown>): Promise<void>;
  remove?(keys: string | string[]): Promise<void>;
}

function chromeGlobal(): typeof chrome | undefined {
  return (globalThis as { chrome?: typeof chrome }).chrome;
}

export function defaultLocalStorage(): StorageAreaLike {
  const area = chromeGlobal()?.storage?.local;
  if (!area) throw new Error("chrome.storage.local is unavailable.");
  return area as unknown as StorageAreaLike;
}

export function defaultSessionStorage(): StorageAreaLike {
  const area = chromeGlobal()?.storage?.session;
  if (!area) throw new Error("chrome.storage.session is unavailable.");
  return area as unknown as StorageAreaLike;
}

/** In-memory StorageAreaLike used by unit tests and as a defensive fallback. */
export function createMemoryStorage(initial: Record<string, unknown> = {}): StorageAreaLike {
  const data = new Map<string, unknown>(Object.entries(initial));
  return {
    async get(keys) {
      if (keys === null) return Object.fromEntries(data);
      const list = Array.isArray(keys) ? keys : [keys];
      const result: Record<string, unknown> = {};
      for (const key of list) {
        if (data.has(key)) result[key] = data.get(key);
      }
      return result;
    },
    async set(values) {
      for (const [key, value] of Object.entries(values)) data.set(key, value);
    },
    async remove(keys) {
      const list = Array.isArray(keys) ? keys : [keys];
      for (const key of list) data.delete(key);
    },
  };
}
