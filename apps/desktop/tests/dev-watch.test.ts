// @vitest-environment node
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { dirname, join, relative } from "node:path";
import { createServer } from "vite";
import { expect, it, vi } from "vitest";
import config from "../vite.config";

it("watches frontend edits without opening Cargo output locked by the Windows linker", async () => {
  const root = await mkdtemp(join(import.meta.dirname, "watch-fixture-"));
  try {
    for (const file of ["src/app.ts", "src-tauri/target/debug/build/fixture.dll"]) {
      const path = join(root, file);
      await mkdir(dirname(path), { recursive: true });
      await writeFile(path, "fixture");
    }
    const server = await createServer({
      configFile: false,
      root,
      server: { watch: config.server?.watch, middlewareMode: true, hmr: false },
      optimizeDeps: { noDiscovery: true },
    });
    try {
      const files = () => Object.entries(server.watcher.getWatched()).flatMap(([dir, names]) =>
        names.map(name => relative(root, join(dir, name)).replaceAll("\\", "/")));
      await vi.waitFor(() => expect(files()).toContain("src/app.ts"));
      expect(files().filter(path => path.startsWith("src-tauri/target/"))).toEqual([]);
    } finally {
      await server.close();
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
