import * as React from "react";
import { createRoot } from "react-dom/client";
import { OpsApp } from "./app/OpsApp";
import { createFetchTransport, createOpsApi } from "./lib/api";
import { opsActionRenderer } from "./features/actions";
import type { OpsApi, OpsInitialCredentials } from "./lib/types";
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
            <h1 className="text-sm font-semibold text-primary">Atrium Ops could not start</h1>
            <p className="mt-1 text-xs text-secondary">
              Reload the page. No tokens or secrets are shown here.
            </p>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}

function bootstrap() {
  // Credentials live in this module's closure for the lifetime of the tab only. Session auth uses
  // HttpOnly cookies + the CSRF token returned by the server; an optional read-only PAT is sent as
  // a Bearer header from memory and is never written to localStorage/sessionStorage.
  let credentials: OpsInitialCredentials = {};
  const transport = createFetchTransport({ auth: () => credentials });
  const baseApi = createOpsApi(transport);
  const api: OpsApi = {
    ...baseApi,
    setCredentials(next) {
      credentials = { ...next };
    },
  };
  const container = document.getElementById("root");
  if (!container) {
    throw new Error("Atrium Ops root element was not found in index.html.");
  }
  createRoot(container).render(
    <React.StrictMode>
      <RootErrorBoundary>
        <OpsApp api={api} renderAction={opsActionRenderer} />
      </RootErrorBoundary>
    </React.StrictMode>,
  );
}

bootstrap();
