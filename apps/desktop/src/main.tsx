import * as React from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { createTauriRuntime, isTauriRuntime } from "./lib/runtime/tauri";
import type { DesktopRuntime, DesktopSettings } from "./lib/runtime/types";
import { bootstrapThemeBeforePaint } from "./lib/theme/native";
import "./styles.css";

class RootErrorBoundary extends React.Component<
  { children: React.ReactNode },
  { error: Error | null }
> {
  override state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error): { error: Error } {
    return { error };
  }

  override render() {
    if (this.state.error) {
      return (
        <div className="flex h-screen w-screen items-center justify-center bg-window p-6 text-primary">
          <div className="w-full max-w-md rounded-md border border-danger-border bg-panel p-4">
            <h1 className="text-sm font-semibold text-primary">Atrium could not start</h1>
            <p className="mt-1 text-xs text-secondary">
              Reload the window or check the desktop logs. No tokens or secrets are shown here.
            </p>
            <pre className="mt-3 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-[11px] text-danger">
              {this.state.error.message}
            </pre>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}

async function bootstrap() {
  let runtime: DesktopRuntime | undefined;
  let initialSettings: DesktopSettings | undefined;
  if (isTauriRuntime()) {
    runtime = createTauriRuntime();
    try {
      initialSettings = await runtime.native.settingsGet();
    } catch {
      initialSettings = undefined;
    }
  }
  // Apply the cached theme before React paints to avoid a light/dark flash. Only non-secret
  // theme preference/colors are read from the Rust settings store (never credentials).
  try {
    bootstrapThemeBeforePaint(initialSettings ?? null);
  } catch {
    // Ignore bootstrap theme failures; ThemeProvider will apply the resolved theme.
  }
  const container = document.getElementById("root");
  if (!container) {
    throw new Error("Atrium root element was not found in index.html.");
  }
  createRoot(container).render(
    <React.StrictMode>
      <RootErrorBoundary>
        <App runtime={runtime} initialSettings={initialSettings} />
      </RootErrorBoundary>
    </React.StrictMode>,
  );
}

void bootstrap();
