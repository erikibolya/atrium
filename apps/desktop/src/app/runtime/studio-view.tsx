import type { AtriumApiClient } from "../../lib/api/client";
import { StudioModule, StudioTaskProof, type StudioModuleProps } from "../../modules/studio";

export { parseStudioRouteParams } from "../../modules/studio";

export function StudioView({ proofClient, proofOwner, ...props }: StudioModuleProps & {
  proofClient: AtriumApiClient;
  proofOwner: string;
}) {
  return <StudioModule {...props} visualProofSlot={context => (
    <StudioTaskProof key={JSON.stringify([proofOwner, context.studyId])}
      client={proofClient} context={context} />
  )} />;
}
