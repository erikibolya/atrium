import { describe, expect, it } from "vitest";

import { createApiClient } from "../src/lib/api/client";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";
import {
  CAPTURE_PAIRING_SCOPES,
  PairingClientError,
  buildCaptureTokenName,
  createDesktopPairingClient,
  normalizePairingProjectIds,
  normalizePairingScopes,
  parsePairingTokenResponse,
} from "../src/modules/capture/connection";
import type { CaptureProjectOption } from "../src/modules/capture/types";

const ACCOUNT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02";
const PROJECT_A = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
const PROJECT_B = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11";
const HIDDEN_PROJECT = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99";
const TOKEN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e90";
const PAT = `atr_pat_${"C".repeat(43)}`;
const NOW = "2026-12-16T10:00:00.000Z";

const VISIBLE: CaptureProjectOption[] = [
  { id: PROJECT_A, name: "Checkout Revamp", slug: "checkout" },
  { id: PROJECT_B, name: "Billing Portal", slug: "billing", archived: true },
];

function jsonResponse(body: unknown, status = 200): ApiResponse {
  return {
    status,
    body: JSON.stringify(body),
    content_type: "application/json",
  };
}

function makeMeta(overrides: Record<string, unknown> = {}) {
  return {
    id: TOKEN_ID,
    account_id: ACCOUNT_ID,
    name: "Atrium Capture on Work",
    token_prefix: "atr_pat_CCCCCCCC",
    scopes: [...CAPTURE_PAIRING_SCOPES],
    project_ids: [PROJECT_A],
    read_only: false,
    created_at: NOW,
    updated_at: NOW,
    ...overrides,
  };
}

function makeClient(
  handler: (request: ProxyRequest) => ApiResponse | Promise<ApiResponse>,
) {
  const requests: ProxyRequest[] = [];
  const api = createApiClient(
    {
      apiRequest: async (_profileId, request) => {
        requests.push(request);
        return await handler(request);
      },
    },
    () => "profile-work",
  );
  return { client: createDesktopPairingClient(api), requests };
}

describe("P6-05 capture pairing client (scoped non-admin PAT via existing token API)", () => {
  it("creates a token with only the bounded allowlist scopes, explicit project allowlist and read_only=false", async () => {
    const { client, requests } = makeClient(() =>
      jsonResponse({ token: PAT, pat: makeMeta() }),
    );
    const created = await client.createToken({
      projectIds: [PROJECT_A],
      visibleProjects: VISIBLE,
      profileName: "Work",
    });

    expect(requests).toHaveLength(1);
    const request = requests[0]!;
    expect(request.method).toBe("POST");
    expect(request.path).toBe("/api/v1/me/tokens");
    expect(request.path).not.toContain("atr_pat_");
    const body = request.body as Record<string, unknown>;
    expect(Object.keys(body).sort()).toEqual(["name", "project_ids", "read_only", "scopes"]);
    expect(body.name).toBe("Atrium Capture on Work");
    expect(body.project_ids).toEqual([PROJECT_A]);
    expect(body.read_only).toBe(false);
    expect(body.scopes).toEqual([...CAPTURE_PAIRING_SCOPES]);
    for (const scope of body.scopes as string[]) {
      expect(scope).not.toContain("*");
      expect(scope).not.toMatch(/^(ops|audit|token|worker):/);
    }
    expect(body.scopes).toContain("capture:read");
    expect(body.scopes).toContain("capture:write");
    expect(body.scopes).toContain("task:read");
    expect(body.scopes).toContain("task:write");
    expect(JSON.stringify(request)).not.toContain(PAT);

    expect(created.token).toBe(PAT);
    expect(created.pat.id).toBe(TOKEN_ID);
    expect(created.pat.scopes).toEqual([...CAPTURE_PAIRING_SCOPES]);
    expect(created.pat.project_ids).toEqual([PROJECT_A]);
    expect(created.pat.read_only).toBe(false);
  });

  it("rejects hidden projects, empty allowlists, forbidden scopes and invalid names before any network call", async () => {
    const { client, requests } = makeClient(() =>
      jsonResponse({ token: PAT, pat: makeMeta() }),
    );
    const rejects = async (
      input: Parameters<typeof client.createToken>[0],
      code: string,
    ) => {
      await expect(client.createToken(input)).rejects.toMatchObject({ code });
    };
    await rejects(
      { projectIds: [], visibleProjects: VISIBLE, profileName: "Work" },
      "project_required",
    );
    await rejects(
      { projectIds: [HIDDEN_PROJECT], visibleProjects: VISIBLE, profileName: "Work" },
      "project_not_visible",
    );
    await rejects(
      {
        projectIds: [PROJECT_A, HIDDEN_PROJECT],
        visibleProjects: VISIBLE,
        profileName: "Work",
      },
      "project_not_visible",
    );
    for (const scope of [
      "ops:admin",
      "ops:read",
      "audit:read",
      "token:manage",
      "worker:claim",
      "capture:*",
      "project:*",
      "made_up:read",
    ]) {
      await expect(
        client.createToken({
          projectIds: [PROJECT_A],
          visibleProjects: VISIBLE,
          scopes: [scope],
        }),
      ).rejects.toMatchObject({ code: "forbidden_scope" });
    }
    await rejects(
      { projectIds: [PROJECT_A], visibleProjects: VISIBLE, name: "   " },
      "validation_failed",
    );
    expect(requests).toHaveLength(0);
  });

  it("refuses over-broad or mismatched server responses without returning the token", () => {
    const expected = {
      projectIds: [PROJECT_A],
      scopes: [...CAPTURE_PAIRING_SCOPES],
    };
    const badResponses = [
      { token: PAT, pat: makeMeta({ scopes: [...CAPTURE_PAIRING_SCOPES, "ops:admin"] }) },
      { token: PAT, pat: makeMeta({ scopes: ["capture:write", "token:manage"] }) },
      { token: PAT, pat: makeMeta({ project_ids: [PROJECT_A, PROJECT_B] }) },
      { token: PAT, pat: makeMeta({ read_only: true }) },
      { token: PAT, pat: makeMeta({ scopes: ["project:read", "task:read", "task:write"] }) },
      { token: `atr_agt_${"C".repeat(43)}`, pat: makeMeta() },
      { token: "not-a-token", pat: makeMeta() },
      { token: PAT, pat: makeMeta({ id: "not-a-uuid" }) },
      { token: PAT },
    ];
    for (const body of badResponses) {
      let caught: unknown;
      try {
        parsePairingTokenResponse(body, expected);
      } catch (error) {
        caught = error;
      }
      expect(caught).toBeInstanceOf(PairingClientError);
      const error = caught as PairingClientError;
      expect(error.code).toBe("invalid_response");
      expect(error.message).not.toContain(PAT);
      expect(JSON.stringify({ code: error.code, message: error.message })).not.toContain(PAT);
    }
  });

  it("lists only capture-scoped non-read-only tokens as secret-free metadata", async () => {
    const { client, requests } = makeClient(() =>
      jsonResponse({
        items: [
          { ...makeMeta(), token: PAT, ignored_secret: PAT },
          makeMeta({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e92", name: "Admin token", scopes: ["ops:admin", "capture:write"] }),
          makeMeta({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e93", read_only: true }),
          makeMeta({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e94", scopes: ["project:read"] }),
          makeMeta({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e95", revoked_at: NOW }),
          { id: "bad" },
        ],
        has_more: false,
      }),
    );
    const tokens = await client.listTokens();
    expect(requests[0]).toMatchObject({ method: "GET", path: "/api/v1/me/tokens?limit=200" });
    expect(tokens).toHaveLength(1);
    expect(tokens[0]).toMatchObject({
      id: TOKEN_ID,
      name: "Atrium Capture on Work",
      token_prefix: "atr_pat_CCCCCCCC",
      project_ids: [PROJECT_A],
      read_only: false,
    });
    expect(JSON.stringify(tokens)).not.toContain(PAT);
    expect(JSON.stringify(tokens)).not.toContain("ignored_secret");
  });

  it("revokes a capture token by validated id and maps typed server/network errors", async () => {
    const { client, requests } = makeClient((request) => {
      if (request.method === "DELETE") {
        return jsonResponse({ pat: makeMeta({ revoked_at: NOW }) });
      }
      if (request.path === "/api/v1/me/tokens" && request.method === "POST") {
        return jsonResponse(
          {
            error: {
              code: "insufficient_scope",
              message: "Token lacks the required scope.",
              request_id: "req-1",
              retryable: false,
            },
          },
          403,
        );
      }
      return jsonResponse(
        {
          error: {
            code: "rate_limited",
            message: "Too many attempts.",
            request_id: "req-2",
            retryable: true,
          },
        },
        429,
      );
    });
    await expect(client.revokeToken("../../etc")).rejects.toMatchObject({
      code: "invalid_token_id",
    });
    expect(requests).toHaveLength(0);
    const revoked = await client.revokeToken(TOKEN_ID.toUpperCase());
    expect(requests[0]).toMatchObject({
      method: "DELETE",
      path: `/api/v1/me/tokens/${TOKEN_ID}`,
    });
    expect(revoked.revoked_at).toBe(NOW);

    await expect(
      client.createToken({ projectIds: [PROJECT_A], visibleProjects: VISIBLE }),
    ).rejects.toMatchObject({ code: "insufficient_scope", status: 403 });
    await expect(client.listTokens()).rejects.toMatchObject({
      code: "rate_limited",
      retryable: true,
    });
  });

  it("sanitizes names, project ids and scopes deterministically", () => {
    expect(buildCaptureTokenName(undefined, "Work\nProfile")).toBe(
      "Atrium Capture on Work Profile",
    );
    expect(buildCaptureTokenName(undefined, undefined)).toBe("Atrium Capture on Desktop");
    expect(buildCaptureTokenName("  Custom  ", "Work")).toBe("Custom");
    expect(buildCaptureTokenName("x".repeat(200), "Work")).toHaveLength(120);
    expect(normalizePairingScopes().sort()).toEqual([...CAPTURE_PAIRING_SCOPES].sort());
    expect(normalizePairingScopes(["capture:write", "task:read"]).sort()).toEqual(
      ["capture:write", "task:read"].sort(),
    );
    expect(normalizePairingScopes(["task:read"]).includes("capture:write")).toBe(true);
    expect(normalizePairingProjectIds([PROJECT_B, PROJECT_A, PROJECT_A], VISIBLE)).toEqual([
      PROJECT_B,
      PROJECT_A,
    ]);
    expect(() => normalizePairingProjectIds(["not-a-uuid"], VISIBLE)).toThrow(PairingClientError);
  });
});
