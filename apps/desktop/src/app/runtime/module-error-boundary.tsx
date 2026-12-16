import * as React from "react";
import { CircleAlert, RefreshCw } from "lucide-react";
import { Button, Panel, PanelBody, PanelHeader } from "@atrium/ui";

export interface ModuleErrorBoundaryProps {
  /** Module/product name shown in the fallback header. */
  title: string;
  titleLabel?: string;
  body?: string;
  retryLabel?: string;
  children: React.ReactNode;
}

interface ModuleErrorBoundaryState {
  error: Error | null;
}

/**
 * Error boundary around each desktop module. The fallback is intentionally value-free (no raw
 * error message, request data or tokens) so a module crash can never leak secrets into the DOM.
 */
export class ModuleErrorBoundary extends React.Component<
  ModuleErrorBoundaryProps,
  ModuleErrorBoundaryState
> {
  override state: ModuleErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ModuleErrorBoundaryState {
    return { error };
  }

  override componentDidCatch(): void {
    // Error details are deliberately not logged: module errors may contain request context.
  }

  private reset = () => {
    this.setState({ error: null });
  };

  override render() {
    if (!this.state.error) return this.props.children;
    const title = this.props.titleLabel ?? "Module error";
    const body =
      this.props.body ??
      "This module could not be displayed. Reload the module or switch to Hub. No tokens or request data are shown.";
    const retry = this.props.retryLabel ?? "Reload module";
    return (
      <div
        data-module-error={this.props.title}
        className="flex min-h-0 flex-1 items-center justify-center overflow-auto bg-canvas p-4"
      >
        <Panel bordered className="w-full max-w-md border-danger-border" data-testid="module-error-boundary">
          <PanelHeader title={`${this.props.title} · ${title}`} icon={<CircleAlert aria-hidden="true" />} />
          <PanelBody className="space-y-3 p-4">
            <p role="alert" className="text-xs leading-relaxed text-secondary">
              {body}
            </p>
            <Button variant="secondary" size="sm" onClick={this.reset}>
              <RefreshCw className="size-3.5" aria-hidden="true" />
              {retry}
            </Button>
          </PanelBody>
        </Panel>
      </div>
    );
  }
}
