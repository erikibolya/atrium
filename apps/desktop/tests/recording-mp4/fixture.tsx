import { createRoot } from "react-dom/client";
import { CaptureModule } from "../../src/modules/capture";
import { createTauriCaptureProvider } from "../../src/modules/capture/provider";
import { createTauriDraftStorage, type CaptureInvoke } from "../../src/modules/capture/storage";
import { createFakeApi, createFakeProvider, makeRuntime } from "../p5_05_fakes";
import "../../src/styles.css";

declare global {
  interface Window { syntheticInvoke: CaptureInvoke }
}

const fake = createFakeProvider({ sources: [] });
const provider = createTauriCaptureProvider(async (command, args) => {
  if (command === "capture_capabilities") {
    const caps = await fake.capabilities();
    return {
      ...caps, platform: "windows", backend: "windows-gdi",
      capture_page_id: "0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e32",
      video: { ...caps.video, source_picker: "windows" },
    };
  }
  if (command === "capture_list_sources") return fake.listSources();
  return window.syntheticInvoke(command, args);
});
const storage = createTauriDraftStorage(window.syntheticInvoke, {
  profileId: "profile-1", serverUrl: "https://atrium.example.test", accountId: "synthetic",
});
createRoot(document.getElementById("root")!).render(
  <CaptureModule locale="en" provider={provider} storage={storage}
    runtime={makeRuntime({ connection: "offline" })} api={createFakeApi()} />,
);
