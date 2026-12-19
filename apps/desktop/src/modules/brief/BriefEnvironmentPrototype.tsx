import * as React from "react";
import { Code2, Maximize2, Monitor, RefreshCw, Smartphone } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Panel,
  PanelBody,
  PanelHeader,
  Textarea,
  cn,
} from "@atrium/ui";

import type { BriefWorkspacePrototype } from "./types";
import {
  buildPrototypeFrameUrl,
  buildPrototypeSrcDoc,
  mutateWorkspace,
  prototypeHtmlBytes,
  PROTOTYPE_PREVIEW_MAX_BYTES,
  type WorkspaceSectionProps,
} from "./workspace";

export function BriefEnvironmentPrototype({
  workspace,
  t,
  disabled,
  onChange,
}: WorkspaceSectionProps) {
  const prototype = workspace.prototype ?? null;
  const [viewport, setViewport] = React.useState<"desktop" | "mobile">("desktop");
  const [reloadKey, setReloadKey] = React.useState(0);
  const [fullscreen, setFullscreen] = React.useState(false);
  const [editHtml, setEditHtml] = React.useState(false);
  const [selectedScreenId, setSelectedScreenId] = React.useState<string | null>(
    prototype?.screens?.[0]?.id ?? null,
  );

  const screens = prototype?.screens ?? [];
  const selectedScreen =
    screens.find((screen) => screen.id === selectedScreenId) ?? screens[0] ?? null;

  const updatePrototype = (mutator: (draft: BriefWorkspacePrototype) => void) => {
    if (!prototype) return;
    onChange(
      mutateWorkspace(workspace, (draft) => {
        if (draft.prototype) mutator(draft.prototype);
      }),
    );
  };

  if (!prototype) {
    return (
      <Panel bordered data-brief-prototype-empty="true">
        <PanelBody className="p-4 text-xs text-secondary">
          {t("brief.env.prototype.empty")}
        </PanelBody>
      </Panel>
    );
  }

  const srcDoc = buildPrototypeSrcDoc(prototype.html ?? "");
  const frameUrl =
    prototypeHtmlBytes(srcDoc) <= PROTOTYPE_PREVIEW_MAX_BYTES
      ? buildPrototypeFrameUrl(srcDoc)
      : null;

  const renderFrame = (frameKey: string, testId: string) =>
    frameUrl ? (
      <iframe
        key={frameKey}
        title={t("brief.env.prototype.frameTitle")}
        data-brief-prototype-frame={testId}
        sandbox="allow-scripts"
        src={frameUrl}
        className="h-full w-full border-0 bg-canvas"
      />
    ) : (
      <div
        key={frameKey}
        data-brief-prototype-too-large="true"
        className="flex h-full w-full items-center justify-center bg-canvas p-4 text-center text-xs text-secondary"
      >
        {t("brief.env.prototype.tooLarge")}
      </div>
    );

  return (
    <div className="space-y-3" data-brief-prototype={prototype.id}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <h2 className="text-sm font-semibold text-primary">
            {prototype.title || t("brief.env.prototype.title")}
          </h2>
          <p className="text-[11px] text-muted">{t("brief.env.prototype.sandboxNote")}</p>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <div
            role="group"
            aria-label={t("brief.env.prototype.viewport")}
            className="inline-flex rounded-sm border border-default bg-panel-raised p-0.5"
          >
            <button
              type="button"
              aria-pressed={viewport === "desktop"}
              data-brief-prototype-viewport-toggle="desktop"
              className={cn(
                "inline-flex items-center gap-1 rounded-sm px-2 py-1 text-[11px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                viewport === "desktop"
                  ? "bg-selected text-primary"
                  : "text-secondary hover:bg-hover",
              )}
              onClick={() => setViewport("desktop")}
            >
              <Monitor className="size-3" aria-hidden="true" />
              {t("brief.env.prototype.desktop")}
            </button>
            <button
              type="button"
              aria-pressed={viewport === "mobile"}
              data-brief-prototype-viewport-toggle="mobile"
              className={cn(
                "inline-flex items-center gap-1 rounded-sm px-2 py-1 text-[11px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                viewport === "mobile"
                  ? "bg-selected text-primary"
                  : "text-secondary hover:bg-hover",
              )}
              onClick={() => setViewport("mobile")}
            >
              <Smartphone className="size-3" aria-hidden="true" />
              {t("brief.env.prototype.mobile")}
            </button>
          </div>
          <Button
            size="xs"
            variant="secondary"
            onClick={() => setReloadKey((value) => value + 1)}
            data-brief-prototype-reload="true"
          >
            <RefreshCw className="size-3" aria-hidden="true" />
            {t("brief.env.prototype.reload")}
          </Button>
          <Button
            size="xs"
            variant="secondary"
            onClick={() => setFullscreen(true)}
            data-brief-prototype-fullscreen-open="true"
          >
            <Maximize2 className="size-3" aria-hidden="true" />
            {t("brief.env.prototype.fullscreen")}
          </Button>
          <Button
            size="xs"
            variant={editHtml ? "primary" : "secondary"}
            aria-expanded={editHtml}
            onClick={() => setEditHtml((value) => !value)}
            data-brief-prototype-edit-toggle="true"
          >
            <Code2 className="size-3" aria-hidden="true" />
            {t("brief.env.prototype.editHtml")}
          </Button>
        </div>
      </div>

      <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_280px]">
        <div className="space-y-3">
          <Panel bordered data-brief-prototype-preview="true">
            <PanelHeader
              title={t("brief.env.prototype.frameTitle")}
              actions={
                <Badge variant="outline">
                  {viewport === "mobile"
                    ? t("brief.env.prototype.mobile")
                    : t("brief.env.prototype.desktop")}
                </Badge>
              }
            />
            <PanelBody className="p-2">
              <div
                data-brief-prototype-viewport={viewport}
                className={cn(
                  "mx-auto h-[420px] overflow-hidden rounded-sm border border-subtle bg-canvas",
                  viewport === "mobile" ? "w-[375px] max-w-full" : "w-full",
                )}
              >
                {renderFrame(`inline-${reloadKey}`, "inline")}
              </div>
            </PanelBody>
          </Panel>

          {editHtml ? (
            <Panel bordered data-brief-prototype-html-editor="true">
              <PanelHeader title={t("brief.env.prototype.htmlLabel")} />
              <PanelBody className="space-y-2 p-3">
                <Textarea
                  aria-label={t("brief.env.prototype.htmlLabel")}
                  rows={12}
                  value={prototype.html ?? ""}
                  disabled={disabled}
                  className="font-mono text-[11px]"
                  onChange={(event) => {
                    const value = event.target.value;
                    updatePrototype((draft) => {
                      draft.html = value;
                    });
                  }}
                />
                <p className="text-[10px] text-muted">
                  {t("brief.env.prototype.sandboxNote")}
                </p>
              </PanelBody>
            </Panel>
          ) : null}
        </div>

        <div className="space-y-3">
          <Panel bordered data-brief-prototype-screens="true">
            <PanelHeader
              title={t("brief.env.prototype.screens")}
              actions={<Badge variant="outline">{screens.length}</Badge>}
            />
            <PanelBody className="space-y-1.5 p-2">
              {screens.length === 0 ? (
                <p className="p-1 text-[11px] text-muted">
                  {t("brief.env.prototype.screensEmpty")}
                </p>
              ) : (
                <ul role="list" className="space-y-1">
                  {screens.map((screen) => {
                    const isSelected = selectedScreen?.id === screen.id;
                    return (
                      <li key={screen.id}>
                        <button
                          type="button"
                          data-brief-prototype-screen={screen.id}
                          data-screen-selected={isSelected ? "true" : "false"}
                          aria-pressed={isSelected}
                          onClick={() => setSelectedScreenId(screen.id)}
                          className={cn(
                            "block w-full rounded-sm border px-2 py-1.5 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                            isSelected
                              ? "border-brand bg-selected"
                              : "border-subtle bg-panel-raised hover:bg-hover",
                          )}
                        >
                          <span className="block text-xs font-medium text-primary">
                            {screen.title || screen.id}
                          </span>
                          {screen.description ? (
                            <span className="mt-0.5 block text-[11px] leading-snug text-secondary">
                              {screen.description}
                            </span>
                          ) : null}
                        </button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </PanelBody>
          </Panel>

          {prototype.notes ? (
            <Panel bordered data-brief-prototype-notes="true">
              <PanelHeader title={t("brief.env.prototype.notes")} />
              <PanelBody className="p-3">
                <p className="whitespace-pre-wrap text-xs leading-relaxed text-secondary">
                  {prototype.notes}
                </p>
              </PanelBody>
            </Panel>
          ) : null}
        </div>
      </div>

      <Dialog open={fullscreen} onOpenChange={setFullscreen}>
        <DialogContent
          data-brief-prototype-fullscreen="true"
          className="max-w-5xl"
          closeLabel={t("brief.env.wizard.close")}
          showCloseButton={false}
        >
          <DialogHeader>
            <DialogTitle>{prototype.title || t("brief.env.prototype.title")}</DialogTitle>
            <DialogDescription>{t("brief.env.prototype.sandboxNote")}</DialogDescription>
          </DialogHeader>
          <div className="h-[70vh] overflow-hidden rounded-sm border border-subtle bg-canvas">
            {renderFrame(`fullscreen-${reloadKey}`, "fullscreen")}
          </div>
          <DialogFooter>
            <Button variant="secondary" size="sm" onClick={() => setFullscreen(false)}>
              {t("brief.env.wizard.close")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
