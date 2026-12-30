import path from "node:path";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const rootDir = path.dirname(fileURLToPath(import.meta.url));

// Atrium Ops is served by the server under `/ops/` (strict same-origin CSP, no inline scripts).
// `base: "/ops/"` makes Vite emit `/ops/assets/<fingerprint>` URLs. Source maps stay disabled so
// raw sources are never served from the static directory.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  base: "/ops/",
  clearScreen: false,
  envPrefix: ["VITE_"],
  resolve: {
    // `@atrium/ui` is linked from ../../packages/ui, which has its own dev node_modules/react.
    // Dedupe React so the Ops bundle and tests share one React instance.
    dedupe: ["react", "react-dom"],
    alias: [
      // Keep the workspace UI's public barrel tree-shakeable across lazy views.
      // Its prebundled distribution folds otherwise unused Radix modules together.
      { find: /^@atrium\/ui$/, replacement: path.resolve(rootDir, "../../packages/ui/src/index.ts") },
      { find: /^react$/, replacement: path.resolve(rootDir, "node_modules/react") },
      { find: /^react-dom$/, replacement: path.resolve(rootDir, "node_modules/react-dom") },
    ],
  },
  server: {
    port: 5174,
    strictPort: true,
    host: "127.0.0.1",
    proxy: {
      "/api": "http://127.0.0.1:8080",
      "/health": "http://127.0.0.1:8080",
    },
  },
  build: {
    target: "esnext",
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
    modulePreload: { polyfill: false },
  },
});
