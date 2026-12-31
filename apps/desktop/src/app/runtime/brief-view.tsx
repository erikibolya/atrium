import { useMemo } from "react";
import type { AtriumApiClient } from "../../lib/api/client";
import { BriefModule, createBriefApi, createProxyBriefTransport, type BriefModuleProps } from "../../modules/brief";

export { parseBriefRouteParams } from "../../modules/brief";

export function BriefView({ client, ...props }: Omit<BriefModuleProps, "api"> & { client: AtriumApiClient }) {
  const api = useMemo(() => createBriefApi(createProxyBriefTransport(client)), [client]);
  return <BriefModule {...props} api={api} />;
}
