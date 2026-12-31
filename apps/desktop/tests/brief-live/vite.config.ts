import { mergeConfig } from "vite";
import studio from "../studio-live/vite.config.ts";

// Keep the filenames served by support/studio_browser.rs.
export default mergeConfig(studio, {
  build: { lib: { entry: "tests/brief-live/fixture.tsx" } },
});
