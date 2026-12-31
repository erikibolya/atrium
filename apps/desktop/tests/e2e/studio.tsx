import { useState } from "react";
import { createRoot } from "react-dom/client";
import { VariantStage } from "../../src/modules/studio/VariantStage";
import { StudioI18nProvider } from "../../src/modules/studio/i18n";
import { deriveStudioPermissions } from "../../src/modules/studio/permissions";
import { createFakeStudioApi, makeRound, makeSecondVariant, makeStudy, makeVariant } from "../p6_04_fakes";
import "../../src/styles.css";

const query = new URLSearchParams(location.search);
const study = makeStudy();
const round = makeRound();
const variant = makeVariant();
const api = createFakeStudioApi({
  study, rounds: [round], livePreview: { enabled: query.has("live") },
});
const permissions = deriveStudioPermissions(api.state.session, api.state.projects[0]);
const locale = query.get("locale") === "cs" ? "cs" : "en";
const root = createRoot(document.getElementById("root")!);

function Stage({ width }: { width: number }) {
  const [selected, select] = useState(variant.id);
  const variants = [{ ...variant, viewport: { ...variant.viewport, width } }];
  if (query.has("second")) variants.push(makeSecondVariant());
  return (
    <StudioI18nProvider locale={locale}>
      <VariantStage
        api={api} study={study} studyId={study.id} projectId={study.project_id} permissions={permissions}
        rounds={[round]} selectedRoundId={round.id} onSelectRound={() => select(variant.id)}
        variants={variants} selectedVariantId={selected} onSelectVariant={select}
      />
    </StudioI18nProvider>
  );
}

root.render(<Stage width={1440} />);
window.addEventListener("refresh-variant", () => root.render(<Stage width={820} />));
