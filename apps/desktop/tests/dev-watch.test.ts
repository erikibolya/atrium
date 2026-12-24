// @vitest-environment node
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { createServer } from "vite";
import { expect, it, vi } from "vitest";
import config from "../vite.config";
import fixture from "./studio-live/vite.config";

it("keeps the Studio browser fixture outside both the desktop build and the NSIS input", async () => {
  const desktop = resolve(import.meta.dirname, "..");
  const tauri = JSON.parse(await readFile(join(desktop, "src-tauri/tauri.conf.json"), "utf8"));
  const studio = resolve(desktop, fixture.build?.outDir ?? "dist");
  for (const dir of [
    resolve(desktop, config.build?.outDir ?? "dist"),
    resolve(desktop, "src-tauri", tauri.build.frontendDist),
  ]) {
    for (const path of [relative(dir, studio), relative(studio, dir)]) {
      expect(isAbsolute(path) || path.startsWith(`..${sep}`)).toBe(true);
    }
  }
});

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
