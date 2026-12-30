import * as React from "react";
import { Button } from "@atrium/ui";
import { useOpsI18n } from "../lib/i18n";

// A stale tab can request a fingerprint removed by deployment. Keep navigation
// and sign-out available, and let the user reload the no-store HTML explicitly.
export function ViewLoadError({ onSignOut, patMode }: { onSignOut?: () => void; patMode?: boolean }) {
  const { t } = useOpsI18n();
  return (
    <div role="alert" className="p-2 text-xs text-primary">
      <p>{t("app.viewLoadError")}</p>
      <Button onClick={() => window.location.reload()}>{t("app.reloadPage")}</Button>
      {onSignOut && (
        <Button onClick={onSignOut}>{patMode ? t("app.patClear") : t("app.signOut")}</Button>
      )}
    </div>
  );
}

export function lazyView<P extends object>(
  load: () => Promise<React.ComponentType<P>>,
  fallback: React.ComponentType<NoInfer<P>> = () => <ViewLoadError />,
) {
  return React.lazy<React.ComponentType<P>>(() => load().then(
    (component) => ({ default: component }),
    () => ({ default: fallback }),
  ));
}
