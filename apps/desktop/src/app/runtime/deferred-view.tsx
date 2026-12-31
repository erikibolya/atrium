import * as React from "react";
import { Button } from "@atrium/ui";
import { useI18n } from "../../lib/i18n";

// Cache only code. A late import never carries account, project or navigation
// state; the mounted view always receives the current render's props.
export function deferredView<P extends object>(
  load: () => Promise<React.ComponentType<P>>,
  Exit?: React.ComponentType,
) {
  let ready: React.ComponentType<P> | undefined;
  let pending: Promise<void> | undefined;
  function loadOnce() {
    return pending ??= load().then(component => {
      ready = component;
    }, () => {
      pending = undefined;
    });
  }

  function View(props: P) {
    const { t } = useI18n();
    const [attempt, retry] = React.useReducer(n => n + 1, 0);
    const [completed, setCompleted] = React.useState(-1);
    const Component = ready;
    React.useEffect(() => {
      if (Component) return;
      let active = true;
      void loadOnce().then(() => {
        if (active) setCompleted(attempt);
      });
      return () => { active = false; };
    }, [attempt, Component]);
    if (Component) return <Component {...props} />;
    if (completed !== attempt) {
      return <p role="status" className="p-4 text-sm text-secondary">{t("app.loading")}</p>;
    }
    return (
      <div className="space-y-2 p-4">
        <p role="alert" className="text-sm text-primary">{t("shell.module.loadFailed")}</p>
        <Button onClick={retry}>{t("shell.module.error.retry")}</Button>
        {Exit && <Exit />}
      </div>
    );
  }
  return View;
}
