import { defineConfig, mergeConfig } from "vite";
import base from "../../vite.config.ts";

// Separate from the desktop bundle. Served only by the loopback integration test.
export default mergeConfig(base, defineConfig({
  build: {
    outDir: "target/studio-test",
    lib: {
      entry: "tests/studio-live/fixture.tsx",
      formats: ["es"],
      fileName: () => "studio.js",
      cssFileName: "studio",
    },
  },
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
}));
