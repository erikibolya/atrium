import path from "node:path";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const rootDir = path.dirname(fileURLToPath(import.meta.url));

// Tauri expects a fixed dev port and must not clear the terminal output.
// See docs/spikes/P0-07-feasibility.md §7.1.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  // Keep the test server's dependency cache and command lock separate from a running desktop.
  cacheDir: process.env.ATRIUM_E2E_DEV_SERVER === "1" ? "node_modules/.vite-e2e" : undefined,
  clearScreen: false,
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  resolve: {
    // @atrium/ui is linked from ../../packages/ui, which has its own dev
    // node_modules/react for component tests. Dedupe React so the desktop
    // bundle and tests share one React instance (no invalid hook calls).
    dedupe: ["react", "react-dom"],
    alias: [
      { find: /^@atrium\/ui$/, replacement: path.resolve(rootDir, "../../packages/ui/src/index.ts") },
      { find: /^react$/, replacement: path.resolve(rootDir, "node_modules/react") },
      { find: /^react-dom$/, replacement: path.resolve(rootDir, "node_modules/react-dom") },
    ],
  },
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    // Cargo replaces locked binaries while the desktop and Chrome suite are running.
    watch: { ignored: ["**/src-tauri/target/**"] },
  },
  build: {
    target: "esnext",
    outDir: "dist",
    emptyOutDir: true,
    modulePreload: { polyfill: false },
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
  },
});
