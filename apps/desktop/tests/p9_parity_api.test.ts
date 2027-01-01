import { describe, expect, it, vi } from "vitest";
import { HubApiError, createFetchTransport, createHubApi } from "../src/modules/hub";
import {
  AGENT_ID,
  AUDIT_REPORT_ID,
  BOOST_ID,
  DECISION_ID,
  OTHER_ACCOUNT_ID,
  PROJECT_ID,
  PROPOSAL_ID,
  ROLE_ID,
  SCHEDULE_ID,
  SESSION_ID,
  TASK_ID,
  TEAM_ID,
  makeAgent,
  makeAuditReport,
  makeAutonomyDecision,
  makeAutonomyFeature,
  makeAutonomyProposal,
  makeAutonomyReport,
  makeAutonomySchedule,
  makeAutonomySession,
  makeBoost,
  makeBudgets,
  makeKnowledgeDoc,
  makeMembership,
  makeMetrics,
  makeRole,
  makeRun,
  makeRunDetail,
  makeSchedule,
  makeTeam,
} from "./p6_03_fakes";

function jsonResponse(body: unknown, init: { status?: number } = {}) {
  return new Response(JSON.stringify(body), {
    status: init.status ?? 200,
    headers: { "Content-Type": "application/json" },
  });
}

interface CapturedCall {
  url: URL;
  method: string;
  body: unknown;
}

function makeCapturingFetch(handler: (call: CapturedCall) => unknown) {
  const calls: CapturedCall[] = [];
  const fetchImpl = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const call: CapturedCall = {
      url: new URL(String(input)),
      method: init?.method ?? "GET",
      body: init?.body ? JSON.parse(String(init.body)) : undefined,
    };
    calls.push(call);
    const result = handler(call);
    if (result instanceof Response) return result;
    return jsonResponse(result);
  });
  return { calls, fetchImpl: fetchImpl as unknown as typeof fetch };
}

describe("P9 parity HubApi client (teams, roles, agents, budgets, boosts, schedule, memberships)", () => {
  it.each(["listTeams", "listRoles", "listAgents"] as const)(
    "rejects foreign, duplicate and incomplete later pages before returning %s", async list => {
      const first = { listTeams: makeTeam(), listRoles: makeRole(), listAgents: makeAgent() }[list];
      for (const second of [
        { items: [{ ...first, id: "second", project_id: "another" }], has_more: false },
        { items: [first], has_more: false },
        { items: [{ ...first, id: "second" }], has_more: true, next_cursor: "second" },
        { items: [], has_more: true },
      ]) {
        const api = createHubApi(async req => ({ ok: true, status: 200,
          body: req.query?.cursor ? second : { items: [first], has_more: true, next_cursor: "second" },
        }));
        await expect(api[list](PROJECT_ID)).rejects.toMatchObject({ code: "invalid_server_response" });
      }
    },
  );

  it("requires the server's 204 for roster deletion", async () => {
    const api = createHubApi(async () => ({ ok: true, status: 200, body: { deleted: false } }));
    await expect(api.deleteAgent(PROJECT_ID, AGENT_ID)).rejects.toMatchObject({ code: "invalid_server_response" });
  });

  it("builds the exact parity routes, filters and expected-revision bodies", async () => {
    const team = makeTeam();
    const role = makeRole();
    const agent = makeAgent();
    const budgets = makeBudgets();
    const boost = makeBoost();
    const schedule = makeSchedule();
    const membership = makeMembership();
    const { calls, fetchImpl } = makeCapturingFetch((call) => {
      const path = call.url.pathname;
      if (path === `/api/v1/projects/${PROJECT_ID}/teams` && call.method === "GET") {
        return { items: [team], has_more: false };
      }
      if (path === `/api/v1/projects/${PROJECT_ID}/teams` && call.method === "POST") {
        return { ...team, id: "team-new", name: (call.body as { name: string }).name };
      }
      if (path.endsWith(`/teams/${TEAM_ID}`) && call.method === "PATCH") {
        return { ...team, revision: 2 };
      }
      if (path.endsWith(`/teams/${TEAM_ID}`) && call.method === "DELETE") {
        return new Response(null, { status: 204 });
      }
      if (path.endsWith(`/teams/${TEAM_ID}/archive`)) return { ...team, archived_at: "2026-12-16T12:00:00.000Z" };
      if (path.endsWith(`/teams/${TEAM_ID}/restore`)) return team;
      if (path.endsWith(`/teams/${TEAM_ID}/make-default`)) return { ...team, is_default: true };
      if (path.endsWith(`/roles/draft-assistant`)) {
        return {
          source: "deterministic_template",
          name: "QA",
          key: "qa",
          agent_name: "qa",
          prompt: "You are QA.",
          permissions: { edit: "ask" },
          requires_human_confirmation: true,
        };
      }
      if (path === `/api/v1/projects/${PROJECT_ID}/roles` && call.method === "GET") {
        return { items: [role], has_more: false };
      }
      if (path === `/api/v1/projects/${PROJECT_ID}/roles` && call.method === "POST") {
        return { ...role, id: ROLE_ID, key: (call.body as { key: string }).key };
      }
      if (path.endsWith(`/roles/${ROLE_ID}`) && call.method === "PATCH") {
        return { ...role, name: "Renamed" };
      }
      if (path === `/api/v1/projects/${PROJECT_ID}/agents` && call.method === "GET") {
        return { items: [agent], has_more: false };
      }
      if (path === `/api/v1/projects/${PROJECT_ID}/agents` && call.method === "POST") {
        return { ...agent, id: "agent-new" };
      }
      if (path.endsWith(`/agents/${AGENT_ID}`) && call.method === "PATCH") {
        return { ...agent, status: "disabled" };
      }
      if (path.endsWith(`/agents/${AGENT_ID}`) && call.method === "DELETE") {
        return new Response(null, { status: 204 });
      }
      if (path.endsWith("/budgets") && call.method === "GET") return budgets;
      if (path.endsWith("/budgets") && call.method === "PUT") {
        return { ...budgets, revision: 2 };
      }
      if (path.endsWith("/boosts") && call.method === "GET") {
        return { items: [boost], has_more: false };
      }
      if (path.endsWith(`/boosts/${BOOST_ID}/revoke`)) return { ...boost, status: "revoked" };
      if (path.endsWith("/boosts") && call.method === "POST") return { ...boost, id: "boost-new" };
      if (path.endsWith(`/boosts/${BOOST_ID}`)) return boost;
      if (path.endsWith("/schedule") && call.method === "GET") return schedule;
      if (path.endsWith("/schedule") && call.method === "PUT") return { ...schedule, revision: 1 };
      if (path.endsWith("/memberships") && call.method === "GET") {
        return { items: [membership], has_more: false };
      }
      if (path.endsWith("/memberships") && call.method === "POST") return membership;
      if (path.includes("/memberships/") && call.method === "PATCH") return membership;
      if (path.includes("/memberships/") && call.method === "DELETE") {
        return new Response(null, { status: 204 });
      }
      return jsonResponse({ error: { code: "not_found", message: "Not found" } }, { status: 404 });
    });
    const api = createHubApi(createFetchTransport({ baseUrl: "https://atrium.test", fetchImpl }));

    const teams = await api.listTeams(PROJECT_ID);
    expect(teams).toHaveLength(1);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/teams`);
    expect(calls.at(-1)?.url.searchParams.get("limit")).toBe("200");

    await api.createTeam(PROJECT_ID, { name: "QA", color: ["#", "f472b6"].join(""), icon: "folders", preset: "custom" });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { name: "QA", color: ["#", "f472b6"].join(""), icon: "folders", preset: "custom" },
    });
    await api.updateTeam(PROJECT_ID, TEAM_ID, { name: "Design", description: null, expected_revision: 1 });
    expect(calls.at(-1)).toMatchObject({
      method: "PATCH",
      body: { name: "Design", description: null, expected_revision: 1 },
    });
    await api.archiveTeam(PROJECT_ID, TEAM_ID);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/teams/${TEAM_ID}/archive`);
    await api.restoreTeam(PROJECT_ID, TEAM_ID);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/teams/${TEAM_ID}/restore`);
    await api.makeDefaultTeam(PROJECT_ID, TEAM_ID);
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/teams/${TEAM_ID}/make-default`,
    );
    await api.deleteTeam(PROJECT_ID, TEAM_ID, "Development");
    expect(calls.at(-1)).toMatchObject({
      method: "DELETE",
      body: { confirmation: "Development" },
    });
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/teams/${TEAM_ID}`);

    const draft = await api.draftRoleAssistant(PROJECT_ID, {
      name: "QA",
      key: "qa",
      brief: "Test",
      team_id: TEAM_ID,
    });
    expect(draft.requires_human_confirmation).toBe(true);
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { name: "QA", key: "qa", brief: "Test", team_id: TEAM_ID },
    });
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/roles/draft-assistant`);

    await api.listRoles(PROJECT_ID, { scope: "team", team_id: TEAM_ID, role_key: "designer" });
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/roles`);
    expect(calls.at(-1)?.url.searchParams.get("scope")).toBe("team");
    expect(calls.at(-1)?.url.searchParams.get("team_id")).toBe(TEAM_ID);
    expect(calls.at(-1)?.url.searchParams.get("role_key")).toBe("designer");
    await api.createRole(PROJECT_ID, {
      key: "designer",
      name: "Designer",
      team_id: TEAM_ID,
      agent_name: "designer-agent",
      model: "openai/gpt-5",
      prompt: "Design.",
      permissions: { edit: "allow", shell: "deny" },
    });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: {
        key: "designer",
        name: "Designer",
        team_id: TEAM_ID,
        permissions: { edit: "allow", shell: "deny" },
      },
    });
    await api.updateRole(PROJECT_ID, ROLE_ID, { model: null, prompt: "New", expected_revision: 1 });
    expect(calls.at(-1)).toMatchObject({
      method: "PATCH",
      body: { model: null, prompt: "New", expected_revision: 1 },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/roles/${ROLE_ID}`,
    );

    await api.listAgents(PROJECT_ID, { team_id: TEAM_ID, role_key: "designer", status: "disabled" });
    expect(calls.at(-1)?.url.searchParams.get("team_id")).toBe(TEAM_ID);
    expect(calls.at(-1)?.url.searchParams.get("role_key")).toBe("designer");
    expect(calls.at(-1)?.url.searchParams.get("status")).toBe("disabled");
    await api.createAgent(PROJECT_ID, {
      name: "Iris",
      role_key: "designer",
      team_id: TEAM_ID,
      desk_index: 3,
      model: "m",
      avatar: "iris",
    });
    expect(calls.at(-1)).toMatchObject({ method: "POST", body: { name: "Iris", desk_index: 3 } });
    await api.updateAgent(PROJECT_ID, AGENT_ID, {
      status: "disabled",
      desk_index: 4,
      model: null,
      expected_revision: 1,
    });
    expect(calls.at(-1)).toMatchObject({
      method: "PATCH",
      body: { status: "disabled", desk_index: 4, model: null, expected_revision: 1 },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/agents/${AGENT_ID}`,
    );
    await api.deleteAgent(PROJECT_ID, AGENT_ID);
    expect(calls.at(-1)).toMatchObject({ method: "DELETE" });

    const fetchedBudgets = await api.getBudgets(PROJECT_ID);
    expect(fetchedBudgets.revision).toBe(1);
    await api.putBudgets(PROJECT_ID, {
      project_limit_micros: 10_000_000,
      project_limit_tokens: null,
      daily_limit_tokens: 5000,
      task_limits: [{ task_id: TASK_ID, limit_micros: 1000, limit_tokens: null }],
      expected_revision: 1,
    });
    expect(calls.at(-1)).toMatchObject({
      method: "PUT",
      body: {
        project_limit_micros: 10_000_000,
        project_limit_tokens: null,
        daily_limit_tokens: 5000,
        task_limits: [{ task_id: TASK_ID, limit_micros: 1000, limit_tokens: null }],
        expected_revision: 1,
      },
    });

    await api.listBoosts(PROJECT_ID, { status: "active" });
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/boosts`);
    expect(calls.at(-1)?.url.searchParams.get("status")).toBe("active");
    await api.createBoost(PROJECT_ID, {
      slots: 2,
      starts_at: "2026-12-16T10:00:00.000Z",
      expires_at: "2026-12-16T12:00:00.000Z",
      reason: "Crunch",
      team_id: TEAM_ID,
    });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: {
        slots: 2,
        starts_at: "2026-12-16T10:00:00.000Z",
        expires_at: "2026-12-16T12:00:00.000Z",
        reason: "Crunch",
        team_id: TEAM_ID,
      },
    });
    await api.getBoost(PROJECT_ID, BOOST_ID);
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/boosts/${BOOST_ID}`,
    );
    await api.revokeBoost(PROJECT_ID, BOOST_ID, "Done");
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { reason: "Done" },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/boosts/${BOOST_ID}/revoke`,
    );

    await api.getSchedule(PROJECT_ID);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/schedule`);
    await api.putSchedule(PROJECT_ID, {
      enabled: true,
      timezone: "Europe/Prague",
      windows: [{ days: [1, 2, 3, 4, 5], start: "09:00", end: "17:00" }],
      finish_in_progress: true,
      manual_override_until: null,
      expected_revision: 0,
    });
    expect(calls.at(-1)).toMatchObject({
      method: "PUT",
      body: {
        enabled: true,
        timezone: "Europe/Prague",
        windows: [{ days: [1, 2, 3, 4, 5], start: "09:00", end: "17:00" }],
        finish_in_progress: true,
        manual_override_until: null,
        expected_revision: 0,
      },
    });

    await api.listMemberships(PROJECT_ID);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/memberships`);
    await api.addMembership(PROJECT_ID, { account_id: OTHER_ACCOUNT_ID, role: "viewer" });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { account_id: OTHER_ACCOUNT_ID, role: "viewer" },
    });
    await api.updateMembership(PROJECT_ID, OTHER_ACCOUNT_ID, "member");
    expect(calls.at(-1)).toMatchObject({
      method: "PATCH",
      body: { role: "member" },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/memberships/${OTHER_ACCOUNT_ID}`,
    );
    await api.removeMembership(PROJECT_ID, OTHER_ACCOUNT_ID);
    expect(calls.at(-1)).toMatchObject({ method: "DELETE" });
  });

  it("builds autonomy, knowledge, audit, metrics, runs and artifact routes", async () => {
    const schedule = makeAutonomySchedule();
    const session = makeAutonomySession();
    const feature = makeAutonomyFeature();
    const report = makeAutonomyReport();
    const proposal = makeAutonomyProposal();
    const decision = makeAutonomyDecision();
    const doc = makeKnowledgeDoc();
    const audit = makeAuditReport();
    const metrics = makeMetrics({ role_metrics: [] });
    const run = makeRun();
    const runDetail = makeRunDetail();
    const { calls, fetchImpl } = makeCapturingFetch((call) => {
      const path = call.url.pathname;
      if (path.endsWith("/autonomy/schedules") && call.method === "GET") {
        return { items: [schedule] };
      }
      if (path.endsWith("/autonomy/schedules") && call.method === "POST") return schedule;
      if (path.includes("/autonomy/schedules/") && path.endsWith("/enable")) {
        return { ...schedule, state: "enabled" };
      }
      if (path.includes("/autonomy/schedules/") && call.method === "PATCH") return schedule;
      if (path.endsWith("/autonomy/schedules/" + SCHEDULE_ID) && call.method === "GET") return schedule;
      if (path.endsWith("/autonomy/sessions") && call.method === "GET") return { items: [session] };
      if (path.endsWith(`/autonomy/sessions/${SESSION_ID}`)) return session;
      if (path.endsWith(`/autonomy/sessions/${SESSION_ID}/stop`)) {
        return { ...session, state: "stopped" };
      }
      if (path.endsWith(`/autonomy/sessions/${SESSION_ID}/report/regenerate`)) {
        return { ...report, id: "report-v2", version: 2, trigger: "on_demand" };
      }
      if (path.endsWith(`/autonomy/sessions/${SESSION_ID}/report`)) return report;
      if (path.endsWith(`/autonomy/sessions/${SESSION_ID}/report/reviewed`)) {
        return { ...report, reviewed_at: "2026-12-16T11:00:00.000Z" };
      }
      if (path.endsWith(`/autonomy/sessions/${SESSION_ID}/features`)) {
        return { items: [feature] };
      }
      if (path.endsWith(`/autonomy/sessions/${SESSION_ID}/features/${TASK_ID}/decision`)) {
        const body = call.body as { decision: string; note?: string; run_id: string };
        return {
          session_id: SESSION_ID,
          task_id: TASK_ID,
          run_id: body.run_id,
          decision: body.decision,
          note: body.note,
          task_status: "review",
          run_status: "running",
          merged: body.decision === "approve",
          merge_command_id: body.decision === "approve" ? "merge-cmd" : undefined,
          replayed: false,
          feature: {
            ...feature,
            can_decide: false,
            can_request_changes: false,
            decision: {
              decision: body.decision,
              actor: "human",
              note: body.note,
              task_status: "review",
              run_status: "running",
              merged: body.decision === "approve",
              decided_at: "2026-12-16T12:15:00.000Z",
            },
          },
        };
      }
      if (path.endsWith("/autonomy/proposals") && call.method === "GET") {
        return { items: [proposal] };
      }
      if (path.endsWith(`/autonomy/proposals/${PROPOSAL_ID}`)) return proposal;
      if (path.endsWith(`/autonomy/proposals/${PROPOSAL_ID}/approve`)) {
        return { ...proposal, state: "promoted", task_id: TASK_ID };
      }
      if (path.endsWith(`/autonomy/proposals/${PROPOSAL_ID}/reject`)) {
        return { ...proposal, state: "rejected" };
      }
      if (path.endsWith("/autonomy/decisions")) return { items: [decision] };

      if (path.endsWith("/knowledge/search")) return { items: [doc], has_more: false };
      if (path.endsWith(`/knowledge/${doc.id}`) && call.method === "PATCH") {
        return { ...doc, title: "Edited" };
      }
      if (path.endsWith(`/knowledge/${doc.id}/archive`)) return { ...doc, archived_at: "2026-12-16T12:00:00.000Z" };
      if (path.endsWith(`/knowledge/${doc.id}/supersede`)) return { ...doc, id: "doc-new", status: "proposed" };
      if (path.endsWith(`/knowledge/${doc.id}/compare`)) {
        return { document_id: doc.id, project_id: PROJECT_ID, from: doc, to: doc, changes: [], identical: true };
      }
      if (path.endsWith(`/knowledge/${doc.id}/history`)) {
        return {
          document_id: doc.id,
          project_id: PROJECT_ID,
          scope: doc.scope,
          versions: [doc],
          history: [],
        };
      }

      if (path.endsWith("/audit-reports") && call.method === "GET") {
        return { items: [audit], has_more: false };
      }
      if (path.endsWith(`/audit-reports/${AUDIT_REPORT_ID}`)) return audit;
      if (path.endsWith(`/audit-reports/${AUDIT_REPORT_ID}/remediation-tasks`)) {
        return { report_id: AUDIT_REPORT_ID, links: [], tasks: [] };
      }
      if (
        path.endsWith(`/audit-reports/${AUDIT_REPORT_ID}/findings/missing-timeout/dismiss`)
      ) {
        return {
          ...audit,
          findings: audit.findings.map((finding) =>
            finding.finding_key === "missing-timeout"
              ? { ...finding, status: "dismissed", dismiss_reason: "Accepted" }
              : finding,
          ),
        };
      }
      if (
        path.endsWith(`/audit-reports/${AUDIT_REPORT_ID}/findings/missing-timeout/restore`)
      ) {
        return {
          ...audit,
          findings: audit.findings.map((finding) =>
            finding.finding_key === "missing-timeout" ? { ...finding, status: "open" } : finding,
          ),
        };
      }
      if (path.endsWith("/metrics")) return metrics;
      if (path.endsWith("/runs")) return { items: [run], has_more: false };
      if (path.endsWith(`/artifacts/${runDetail.evidence.artifacts[0]!.id}/metadata`)) {
        return { ...runDetail.evidence.artifacts[0]!, revision: 1, updated_at: "2026-12-16T12:00:00.000Z" };
      }
      if (path.endsWith(`/artifacts/${runDetail.evidence.artifacts[0]!.id}/preview/descriptor`)) {
        return { artifact_id: runDetail.evidence.artifacts[0]!.id, state: "ready" };
      }
      return jsonResponse({ error: { code: "not_found", message: "Not found" } }, { status: 404 });
    });
    const api = createHubApi(createFetchTransport({ baseUrl: "https://atrium.test", fetchImpl }));

    await api.listAutonomySchedules(PROJECT_ID, { state: "enabled" });
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/autonomy/schedules`);
    expect(calls.at(-1)?.url.searchParams.get("state")).toBe("enabled");
    await api.createAutonomySchedule(PROJECT_ID, {
      name: "Nightly",
      cadence: "daily",
      timezone: "UTC",
      starts_at: "2026-12-17T02:00:00.000Z",
      local_time: "02:30",
      duration_minutes: 30,
      budget_cap_micros: 1_000_000,
      max_proposals: 2,
      enabled: true,
    });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { name: "Nightly", cadence: "daily", local_time: "02:30", enabled: true },
    });
    await api.getAutonomySchedule(PROJECT_ID, SCHEDULE_ID);
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/schedules/${SCHEDULE_ID}`,
    );
    await api.updateAutonomySchedule(PROJECT_ID, SCHEDULE_ID, {
      name: "Renamed",
      expected_revision: 1,
    });
    expect(calls.at(-1)).toMatchObject({
      method: "PATCH",
      body: { name: "Renamed", expected_revision: 1 },
    });
    await api.autonomyScheduleAction(PROJECT_ID, SCHEDULE_ID, "enable", 2);
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { expected_revision: 2 },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/schedules/${SCHEDULE_ID}/enable`,
    );
    await api.listAutonomySessions(PROJECT_ID, { state: "running", limit: 10 });
    expect(calls.at(-1)?.url.searchParams.get("state")).toBe("running");
    expect(calls.at(-1)?.url.searchParams.get("limit")).toBe("10");
    await api.getAutonomySession(PROJECT_ID, SESSION_ID);
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/sessions/${SESSION_ID}`,
    );
    await api.stopAutonomySession(PROJECT_ID, SESSION_ID, "operator stop");
    expect(calls.at(-1)).toMatchObject({ method: "POST", body: { detail: "operator stop" } });
    const fetchedReport = await api.getAutonomyReport(PROJECT_ID, SESSION_ID, 1);
    expect(fetchedReport.version).toBe(1);
    expect(calls.at(-1)?.url.searchParams.get("version")).toBe("1");
    await api.markAutonomyReportReviewed(PROJECT_ID, SESSION_ID, "Looks good", fetchedReport.version);
    expect(calls.at(-1)).toMatchObject({ method: "POST", body: { note: "Looks good", expected_version: 1 } });
    await api.markAutonomyReportReviewed(PROJECT_ID, SESSION_ID, undefined, 1);
    expect(calls.at(-1)?.body).toEqual({ expected_version: 1 });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/sessions/${SESSION_ID}/report/reviewed`,
    );
    const regenerated = await api.regenerateAutonomyReport(PROJECT_ID, SESSION_ID);
    expect(regenerated.version).toBe(2);
    expect(regenerated.trigger).toBe("on_demand");
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: {},
      url: expect.objectContaining({
        pathname: `/api/v1/projects/${PROJECT_ID}/autonomy/sessions/${SESSION_ID}/report/regenerate`,
      }),
    });
    const features = await api.listAutonomySessionFeatures(PROJECT_ID, SESSION_ID);
    expect(features.items).toHaveLength(1);
    expect(features.items[0]).toEqual(feature);
    expect(calls.at(-1)?.url.searchParams.has("cursor")).toBe(false);
    await api.listAutonomySessionFeatures(PROJECT_ID, SESSION_ID, "after/+?=");
    expect(calls.at(-1)?.url.searchParams.get("cursor")).toBe("after/+?=");
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/sessions/${SESSION_ID}/features`,
    );
    const decided = await api.decideAutonomyFeature(PROJECT_ID, SESSION_ID, TASK_ID, {
      decision: "request_changes",
      note: "Add a test first",
      run_id: feature.run_id!,
    });
    expect(decided.decision).toBe("request_changes");
    expect(decided.feature.decision?.note).toBe("Add a test first");
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { decision: "request_changes", note: "Add a test first", run_id: feature.run_id },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/sessions/${SESSION_ID}/features/${TASK_ID}/decision`,
    );
    await api.listAutonomyProposals(PROJECT_ID, { state: "proposed" });
    expect(calls.at(-1)?.url.searchParams.get("state")).toBe("proposed");
    await api.getAutonomyProposal(PROJECT_ID, PROPOSAL_ID);
    await api.approveAutonomyProposal(PROJECT_ID, PROPOSAL_ID);
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/proposals/${PROPOSAL_ID}/approve`,
    );
    await api.rejectAutonomyProposal(PROJECT_ID, PROPOSAL_ID, "Duplicate");
    expect(calls.at(-1)).toMatchObject({ method: "POST", body: { feedback: "Duplicate" } });
    await api.listAutonomyDecisions(PROJECT_ID);
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/autonomy/decisions`,
    );

    await api.searchKnowledge(PROJECT_ID, {
      q: "receipt",
      status: ["active", "proposed"],
      scope: "project",
      role_key: "programmer",
      pinned: true,
      review_after: "2026-12-31T23:59:59.999Z",
      include_archived: true,
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/knowledge/search`,
    );
    expect(calls.at(-1)?.url.searchParams.get("q")).toBe("receipt");
    expect(calls.at(-1)?.url.searchParams.getAll("status")).toEqual(["active", "proposed"]);
    expect(calls.at(-1)?.url.searchParams.get("scope")).toBe("project");
    expect(calls.at(-1)?.url.searchParams.get("role_key")).toBe("programmer");
    expect(calls.at(-1)?.url.searchParams.get("pinned")).toBe("true");
    expect(calls.at(-1)?.url.searchParams.get("review_after")).toBe("2026-12-31T23:59:59.999Z");
    expect(calls.at(-1)?.url.searchParams.get("include_archived")).toBe("true");

    await api.updateKnowledge(PROJECT_ID, doc.id, {
      title: "Edited",
      tags: ["Testing"],
      review_after: "2026-12-20T00:00:00.000Z",
      expected_revision: 2,
    });
    expect(calls.at(-1)).toMatchObject({
      method: "PATCH",
      body: {
        title: "Edited",
        tags: ["Testing"],
        review_after: "2026-12-20T00:00:00.000Z",
        expected_revision: 2,
      },
    });
    await api.knowledgeLifecycleAction(PROJECT_ID, doc.id, "archive", 2);
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { expected_revision: 2 },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/knowledge/${doc.id}/archive`,
    );
    await api.supersedeKnowledge(PROJECT_ID, doc.id, {
      title: "Next",
      body: "Next body",
      note: "Update",
    });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { title: "Next", body: "Next body", note: "Update" },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/knowledge/${doc.id}/supersede`,
    );
    const compared = await api.compareKnowledge(PROJECT_ID, doc.id, { from: "a", to: "b" });
    expect(compared.identical).toBe(true);
    expect(calls.at(-1)?.url.searchParams.get("from")).toBe("a");
    expect(calls.at(-1)?.url.searchParams.get("to")).toBe("b");
    await api.getKnowledgeHistory(PROJECT_ID, doc.id);
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/projects/${PROJECT_ID}/knowledge/${doc.id}/history`,
    );

    await api.listAuditReports(PROJECT_ID, {
      severity: ["high"],
      task_id: TASK_ID,
      limit: 50,
    });
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/audit-reports`);
    expect(calls.at(-1)?.url.searchParams.getAll("severity")).toEqual(["high"]);
    expect(calls.at(-1)?.url.searchParams.get("task_id")).toBe(TASK_ID);
    await api.getAuditReport(AUDIT_REPORT_ID);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/audit-reports/${AUDIT_REPORT_ID}`);
    await api.createRemediationTasks(AUDIT_REPORT_ID, {
      mode: "selected",
      finding_keys: ["missing-timeout"],
      priority: 5,
      role_key: "reviewer",
    });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: {
        mode: "selected",
        finding_keys: ["missing-timeout"],
        priority: 5,
        role_key: "reviewer",
      },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/audit-reports/${AUDIT_REPORT_ID}/remediation-tasks`,
    );
    const dismissed = await api.dismissAuditFinding(AUDIT_REPORT_ID, "missing-timeout", {
      reason: "Accepted",
    });
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: { reason: "Accepted" },
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/audit-reports/${AUDIT_REPORT_ID}/findings/missing-timeout/dismiss`,
    );
    expect(dismissed.findings[0]?.status).toBe("dismissed");
    const restoredAudit = await api.restoreAuditFinding(AUDIT_REPORT_ID, "missing-timeout");
    expect(calls.at(-1)).toMatchObject({
      method: "POST",
      body: {},
    });
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/audit-reports/${AUDIT_REPORT_ID}/findings/missing-timeout/restore`,
    );
    expect(restoredAudit.findings[0]?.status).toBe("open");

    await api.getMetrics(PROJECT_ID, {
      from: "2026-12-14T12:00:00.000Z",
      to: "2026-12-15T12:00:00.000Z",
      bucket: "day",
      role_key: "programmer",
    });
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/metrics`);
    expect(calls.at(-1)?.url.searchParams.get("from")).toBe("2026-12-14T12:00:00.000Z");
    expect(calls.at(-1)?.url.searchParams.get("to")).toBe("2026-12-15T12:00:00.000Z");
    expect(calls.at(-1)?.url.searchParams.get("bucket")).toBe("day");
    expect(calls.at(-1)?.url.searchParams.get("role_key")).toBe("programmer");

    const page = await api.listProjectRuns(PROJECT_ID, {
      limit: 10,
      status: ["failed", "cancelled"],
      task_id: TASK_ID,
    });
    expect(page.items).toHaveLength(1);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/projects/${PROJECT_ID}/runs`);
    expect(calls.at(-1)?.url.searchParams.get("limit")).toBe("10");
    expect(calls.at(-1)?.url.searchParams.getAll("status")).toEqual(["failed", "cancelled"]);
    expect(calls.at(-1)?.url.searchParams.get("task_id")).toBe(TASK_ID);

    const artifactId = runDetail.evidence.artifacts[0]!.id;
    const meta = await api.getArtifactMetadata(artifactId);
    expect(meta.revision).toBe(1);
    expect(calls.at(-1)?.url.pathname).toBe(`/api/v1/artifacts/${artifactId}/metadata`);
    const descriptor = await api.getArtifactPreviewDescriptor(artifactId);
    expect(descriptor.state).toBe("ready");
    expect(calls.at(-1)?.url.pathname).toBe(
      `/api/v1/artifacts/${artifactId}/preview/descriptor`,
    );
  });

  it("surfaces typed errors for unavailable parity endpoints", async () => {
    let status = 404;
    const transport = createFetchTransport({
      baseUrl: "",
      fetchImpl: (async () =>
        jsonResponse(
          {
            error: {
              code: status === 404 ? "not_found" : "conflict",
              message: "Not available",
            },
          },
          { status },
        )) as unknown as typeof fetch,
    });
    const api = createHubApi(transport);
    await expect(api.listProjectRuns(PROJECT_ID)).rejects.toMatchObject({
      status: 404,
      code: "not_found",
    });
    status = 409;
    try {
      await api.updateTeam(PROJECT_ID, TEAM_ID, { name: "X", expected_revision: 9 });
      expect.unreachable("expected error");
    } catch (error) {
      expect(error).toBeInstanceOf(HubApiError);
      expect((error as HubApiError).status).toBe(409);
      expect((error as HubApiError).code).toBe("conflict");
    }
  });
});
