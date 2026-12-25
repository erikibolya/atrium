-- No backfill: accepted history remains a point-in-time record.
CREATE TABLE goal_acceptance_plans (
    version uuid PRIMARY KEY,
    task_id uuid NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    plan_run_id uuid REFERENCES runs(id) DEFERRABLE INITIALLY DEFERRED,
    original jsonb NOT NULL,
    checks jsonb NOT NULL CHECK (jsonb_array_length(checks) BETWEEN 1 AND 32),
    children uuid[] NOT NULL,
    duplicate_of uuid REFERENCES tasks(id) DEFERRABLE INITIALLY DEFERRED,
    created_at timestamptz NOT NULL,
    build_commit text,
    required_commits text[] NOT NULL DEFAULT '{}',
    requested_at timestamptz,
    requested_revision bigint,
    accepted_at timestamptz,
    UNIQUE (task_id, version)
);
CREATE UNIQUE INDEX goal_current_plan ON goal_acceptance_plans(task_id) WHERE accepted_at IS NULL;
CREATE INDEX goal_project ON goal_acceptance_plans(project_id, task_id);
CREATE INDEX goal_duplicate_wait ON goal_acceptance_plans(duplicate_of) WHERE accepted_at IS NULL;
CREATE TABLE goal_acceptance_reports (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version uuid NOT NULL REFERENCES goal_acceptance_plans(version) ON DELETE CASCADE,
    check_key text NOT NULL,
    task_revision bigint NOT NULL,
    reported_at timestamptz NOT NULL,
    token_id uuid NOT NULL,
    deployment_id uuid,
    outcome text NOT NULL,
    observation jsonb NOT NULL,
    UNIQUE(version,task_revision)
);
CREATE INDEX goal_latest_check ON goal_acceptance_reports(version,check_key,id DESC);

-- Use the same latest observation for the verifier, UI and completion decision.
-- Select first, then invalidate. A failure must never expose an older passing observation.
CREATE VIEW goal_check_state AS
SELECT a.version, c AS definition, pos, r.outcome, r.reported_at,
       (r.observation->>'observed_at_ms')::bigint AS observed_at_ms,
       (r.observation->>'data_at_ms')::bigint AS data_at_ms,
       e.id AS environment_id, d.id AS deployment_id,
       COALESCE(r.task_revision >= a.requested_revision, false) AS current_request,
       COALESCE(r.task_revision >= a.requested_revision AND r.reported_at >= a.requested_at
            AND p.id IS NOT NULL AND u.status = 'active' AND u.global_role = 'owner'
            AND p.revoked_at IS NULL AND NOT p.read_only AND p.scopes=ARRAY['acceptance:verify']
            AND ARRAY(SELECT project_id FROM personal_access_token_projects WHERE token_id=p.id)=ARRAY[a.project_id]
            AND (NOT EXISTS (SELECT FROM personal_access_token_teams WHERE token_id=p.id)
                 OR EXISTS (SELECT FROM personal_access_token_teams s JOIN tasks t ON t.team_id=s.team_id
                            WHERE s.token_id=p.id AND t.id=a.task_id))
           AND (NOT (c ? 'service') OR (d.id IS NOT NULL AND d.id = r.deployment_id)), false)
           AS applicable, p.expires_at
FROM goal_acceptance_plans a
CROSS JOIN LATERAL jsonb_array_elements(a.checks) WITH ORDINALITY AS checks(c,pos)
LEFT JOIN LATERAL (
    SELECT * FROM goal_acceptance_reports h
    WHERE h.version=a.version AND h.check_key=c->>'key' ORDER BY h.id DESC LIMIT 1
) r ON true
LEFT JOIN personal_access_tokens p ON p.id=r.token_id
LEFT JOIN accounts u ON u.id=p.account_id
LEFT JOIN environments e ON e.project_id=a.project_id AND e.slug=c#>>'{service,environment}'
    AND e.status='active' AND e.kind IN ('alpha','custom') AND NOT e.protected
LEFT JOIN environment_deployments d ON d.id=e.current_deployment_id AND d.project_id=e.project_id
    AND d.environment_id=e.id AND d.status='succeeded' AND d.confirmed_commit_sha=a.build_commit;
