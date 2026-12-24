import * as React from "react";
import { Button } from "@atrium/ui";
import { newIdempotencyKey } from "../../lib/api/idempotency";
import { designStudyDeepLink } from "../../lib/deep-links";
import type { BriefMessageKey } from "./catalog";
import type {
  BriefDesignStudyHandler,
  BriefDesignStudyRequest,
  BriefDesignStudyResult,
  BriefNavigationTarget,
} from "./types";

interface Props {
  source: BriefDesignStudyRequest;
  original?: BriefNavigationTarget;
  retry: React.MutableRefObject<{ scope: string; key: string } | null>;
  dirty: boolean;
  disabled: boolean;
  onCreate?: BriefDesignStudyHandler;
  onOpen?: (target: BriefNavigationTarget) => void;
  openOnCreate?: boolean;
  t: (key: BriefMessageKey) => string;
}

/** Mount one action per saved selection. An earlier response must never move a
 * different editor or attach its result to a later selection of the same step. */
export function BriefStudyAction({
  source, original, retry, dirty, disabled, onCreate, onOpen, openOnCreate, t,
}: Props) {
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [created, setCreated] = React.useState<BriefDesignStudyResult | null>(null);
  const pending = React.useRef(false);
  React.useLayoutEffect(() => () => { pending.current = false; }, []);

  const targetFor = (result: BriefDesignStudyResult): BriefNavigationTarget => ({
    projectId: source.projectId, briefId: source.briefId, revision: source.briefRevision,
    nodeId: source.nodeId, screen: source.screen, studyId: result.studyId,
    variantId: result.variantId, state: result.selection ?? source.state,
  });
  const create = async () => {
    if (!onCreate || dirty || disabled || pending.current) return;
    const scope = JSON.stringify(source);
    if (retry.current?.scope !== scope) retry.current = { scope, key: newIdempotencyKey() };
    pending.current = true;
    setBusy(true);
    setCreated(null);
    setError(null);
    try {
      const result = await onCreate({ ...source, idempotencyKey: retry.current.key });
      if (!pending.current) return;
      if (!result.studyId || result.briefId !== source.briefId || result.briefRevision !== source.briefRevision ||
          result.nodeId !== source.nodeId || result.screen !== source.screen) {
        throw new Error(t("brief.designStudy.error"));
      }
      retry.current = null;
      setCreated(result);
      if (openOnCreate) onOpen?.(targetFor(result));
    } catch (failure) {
      if (pending.current) {
        setError(failure instanceof Error && failure.message ? failure.message : t("brief.designStudy.error"));
      }
    } finally {
      if (pending.current) {
        pending.current = false;
        setBusy(false);
      }
    }
  };
  const target = created ? targetFor(created) : original;
  return (
    <div data-brief-design-study="true" data-update-pending={busy || undefined}
      className="flex flex-wrap items-center gap-1.5">
      {onCreate && <Button size="xs" variant="secondary" data-brief-create-design-study="true"
        disabled={dirty || disabled || busy} title={dirty ? t("brief.designStudy.saveFirst") : undefined}
        onClick={() => void create()}>
        {t(busy ? "brief.designStudy.creating" : "brief.designStudy.create")}
      </Button>}
      {error && <span role="alert" className="text-xs text-danger">{error}</span>}
      {created && <span role="status" className="text-xs text-success">{t("brief.designStudy.created")}</span>}
      {target?.studyId && <a data-brief-design-study-link="true" className="text-xs text-link hover:underline"
        href={designStudyDeepLink({ projectId: source.projectId, studyId: target.studyId, variantId: target.variantId })}
        onClick={event => {
          if (!onOpen) return;
          event.preventDefault();
          onOpen(target);
        }}>{t("brief.designStudy.open")}</a>}
    </div>
  );
}
