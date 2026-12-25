import { describe, expect, it } from "vitest";

import { AtriumApiClient } from "../src/lib/api/client";
import {
  composeModelReference,
  createModelDefaultsApi,
  modelDefaultsPermission,
  parseModelReference,
  validateModelProviderId,
  validateRoleModelDefault,
} from "../src/lib/models/model-defaults";
import { createFakeSession } from "./helpers/fake-runtime";

describe("model defaults helpers", () => {
  it("parses and composes provider/model references including nested model ids", () => {
    expect(parseModelReference("openai/gpt-6.3-astra")).toEqual({
      provider: "openai",
      modelId: "gpt-6.3-astra",
    });
    expect(parseModelReference("openrouter/anthropic/claude-3.5-sonnet")).toEqual({
      provider: "openrouter",
      modelId: "anthropic/claude-3.5-sonnet",
    });
    expect(parseModelReference("ollama/llama3:latest")).toEqual({
      provider: "ollama",
      modelId: "llama3:latest",
    });
    expect(parseModelReference("missing-provider")).toEqual({
      provider: "",
      modelId: "missing-provider",
    });
    expect(composeModelReference("openrouter", "anthropic/claude-3.5-sonnet")).toBe(
      "openrouter/anthropic/claude-3.5-sonnet",
    );
    expect(composeModelReference("  ", "model")).toBe("model");
  });

  it("validates strict provider/model and variant syntax like the contract", () => {
    expect(validateRoleModelDefault("openai/gpt-6.3-astra", "high")).toBeNull();
    expect(validateRoleModelDefault("ollama/llama3:latest", null)).toBeNull();
    expect(validateRoleModelDefault("openrouter/anthropic/claude-3.5-sonnet", "max")).toBeNull();
    expect(validateRoleModelDefault("", null)).toBe("model_required");
    expect(validateRoleModelDefault("missing-provider", null)).toBe("model_invalid");
    expect(validateRoleModelDefault("openai/gpt-6.3-astra#high", null)).toBe("model_invalid");
    expect(validateRoleModelDefault("https://user:pass@host/model", null)).toBe(
      "model_invalid",
    );
    expect(validateRoleModelDefault("openai/gpt 4", null)).toBe("model_invalid");
    expect(validateRoleModelDefault("openai/gpt-6.3-astra", "bad variant")).toBe(
      "variant_invalid",
    );
    expect(validateRoleModelDefault("openai/gpt-6.3-astra", "")).toBe("variant_invalid");
  });

  it("validates custom provider ids without rejecting nested model ids", () => {
    expect(validateModelProviderId("custom-gateway")).toBeNull();
    expect(validateModelProviderId("openai")).toBeNull();
    expect(validateModelProviderId("custom_gateway.v2")).toBeNull();
    expect(validateModelProviderId("custom/gateway")).toBe("provider_invalid");
    expect(validateModelProviderId("custom gateway")).toBe("provider_invalid");
    expect(validateModelProviderId("..")).toBe("provider_invalid");
    expect(validateModelProviderId("")).toBe("model_required");
    // The composed reference still permits nested model segments under a valid provider.
    expect(
      validateRoleModelDefault("custom-gateway/anthropic/claude-sonnet-4-5", "max"),
    ).toBeNull();
  });

  it("mirrors server permissions for sessions, scoped PATs and read-only tokens", () => {
    const base = createFakeSession();
    const withSession = (
      overrides: Partial<typeof base.account> = {},
      principal: Partial<typeof base.principal> = {},
      kind: "session" | "pat" | "agent_token" = "session",
    ) => ({
      ...base,
      account: { ...base.account, ...overrides },
      principal: { ...base.principal, kind, ...principal },
    });
    expect(modelDefaultsPermission(withSession())).toEqual({
      canManage: true,
      reason: null,
    });
    expect(
      modelDefaultsPermission(
        withSession({ global_role: "admin" }, { scopes: ["ops:admin"], read_only: false }, "pat"),
      ),
    ).toEqual({ canManage: true, reason: null });
    expect(modelDefaultsPermission(withSession({ global_role: "member" }))).toEqual({
      canManage: false,
      reason: "not_admin",
    });
    expect(modelDefaultsPermission(withSession({}, { scopes: ["project:read"] }, "pat"))).toEqual({
      canManage: false,
      reason: "missing_scope",
    });
    expect(
      modelDefaultsPermission(
        withSession({}, { scopes: ["ops:admin"], read_only: true }, "pat"),
      ),
    ).toEqual({ canManage: false, reason: "read_only" });
    expect(modelDefaultsPermission(withSession({}, {}, "agent_token"))).toEqual({
      canManage: false,
      reason: "unsupported_credential",
    });
    expect(modelDefaultsPermission(null)).toEqual({
      canManage: false,
      reason: "unsupported_credential",
    });
  });

  it("uses the expected GET/PUT paths and rejects malformed server views", async () => {
    const requests: Array<{ method: string; path: string; body?: unknown }> = [];
    const client = new AtriumApiClient({
      async request(_profileId, request) {
        requests.push(request);
        const body =
          request.method === "GET"
            ? {
                schema_version: 1,
                revision: 3,
                updated_at: "2026-12-23T10:00:00.000Z",
                roles: {
                  orchestrator: { model: "openai/gpt-6.3-astra", variant: "high" },
                  reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
                  programmer: { model: "deepseek/deepseek-flash", variant: null },
                  qa: { model: "deepseek/deepseek-flash" },
                },
              }
            : {
                schema_version: 1,
                revision: 4,
                updated_at: "2026-12-23T10:01:00.000Z",
                roles: {
                  orchestrator: { model: "deepseek/deepseek-reasoner", variant: "max" },
                  reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
                  programmer: { model: "deepseek/deepseek-flash", variant: null },
                  qa: { model: "deepseek/deepseek-flash", variant: null },
                },
              };
        return {
          status: 200,
          body: JSON.stringify(body),
          content_type: "application/json",
          etag: `W/"${(body as { revision: number }).revision}"`,
        };
      },
    });
    const api = createModelDefaultsApi(client);
    const loaded = await api.get();
    expect(loaded.revision).toBe(3);
    expect(loaded.roles.qa).toEqual({ model: "deepseek/deepseek-flash", variant: null });

    const saved = await api.update({
      expected_revision: 3,
      roles: {
        orchestrator: { model: "deepseek/deepseek-reasoner", variant: "max" },
        reviewer: { model: "openai/gpt-6.3-astra", variant: "high" },
        programmer: { model: "deepseek/deepseek-flash", variant: null },
        qa: { model: "deepseek/deepseek-flash", variant: null },
      },
    });
    expect(saved.revision).toBe(4);
    expect(requests[0]).toEqual({
      method: "GET",
      path: "/api/v1/settings/model-defaults",
    });
    expect(requests[1]?.method).toBe("PUT");
    expect(requests[1]?.path).toBe("/api/v1/settings/model-defaults");
    expect(requests[1]?.body).toMatchObject({ expected_revision: 3 });

    const malformed = createModelDefaultsApi(
      new AtriumApiClient({
        async request() {
          return {
            status: 200,
            body: JSON.stringify({ schema_version: 1, revision: 1 }),
            content_type: "application/json",
          };
        },
      }),
    );
    await expect(malformed.get()).rejects.toMatchObject({ code: "invalid_server_response" });
  });
});
