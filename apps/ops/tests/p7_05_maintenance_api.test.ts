import { describe, expect, it } from "vitest";
import { createOpsApi } from "../src/lib/api";
import type { OpsTransport, OpsTransportRequest } from "../src/lib/types";
import { fixtureDeployDrain } from "./fakes";

function createRecorder() {
  const requests: OpsTransportRequest[] = [];
  const transport: OpsTransport = async (request) => {
    requests.push(request);
    if (request.method === "POST") {
      return {
        ok: true,
        status: 200,
        headers: { "x-request-id": "req-drain-1" },
        body: fixtureDeployDrain({ active: true, revision: 2 }),
      };
    }
    return { ok: true, status: 200, body: fixtureDeployDrain() };
  };
  return { transport, requests };
}

describe("P7-05 maintenance drain API client", () => {
  it("maps GET drain and start/wait/resume/abort endpoints with bodies and options", async () => {
    const { transport, requests } = createRecorder();
    const api = createOpsApi(transport);

    await api.getDeployDrain();
    expect(requests[0]).toMatchObject({
      method: "GET",
      path: "/api/v1/ops/drain",
    });

    const started = await api.startDeployDrain(
      { reason: "planned deploy", timeout_ms: 30000 },
      { idempotencyKey: "drain-key-1", csrfToken: "TEST_CSRF", expectedRevision: 1 },
    );
    expect(requests[1]).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/drain/start",
      headers: {
        Accept: "application/json",
        "Content-Type": "application/json",
        "Idempotency-Key": "drain-key-1",
        "X-CSRF-Token": "TEST_CSRF",
        "If-Match": 'W/"1"',
      },
      body: { reason: "planned deploy", timeout_ms: 30000 },
    });
    expect(started.data).toMatchObject({ active: true, revision: 2 });
    expect(started.requestId).toBe("req-drain-1");
    expect(started.idempotentReplay).toBe(false);

    await api.waitDeployDrain({ timeout_ms: 1000 }, { idempotencyKey: "drain-key-2", expectedRevision: 2 });
    expect(requests[2]).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/drain/wait",
      headers: { "Idempotency-Key": "drain-key-2", "If-Match": 'W/"2"' },
      body: { timeout_ms: 1000 },
    });

    await api.resumeDeployDrain({ idempotencyKey: "drain-key-3", expectedRevision: 2 });
    expect(requests[3]).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/drain/resume",
      headers: { "Idempotency-Key": "drain-key-3", "If-Match": 'W/"2"' },
      body: {},
    });

    await api.abortDeployDrain({ idempotencyKey: "drain-key-4", expectedRevision: 5 });
    expect(requests[4]).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/drain/abort",
      headers: { "Idempotency-Key": "drain-key-4", "If-Match": 'W/"5"' },
      body: {},
    });
  });
});
