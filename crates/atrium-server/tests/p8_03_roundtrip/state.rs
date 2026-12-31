use super::{Client, Path, TestApp, Value, digest, fs};

pub(super) fn exported(root: &Path, slug: &str, project: &str) {
    let rows = |entity: &str| {
        fs::read_to_string(root.join(format!("{entity}.jsonl")))
            .unwrap()
            .lines()
            .map(|line| {
                let row: Value = serde_json::from_str(line).unwrap();
                assert_eq!(row["project_id"], project);
                row
            })
            .collect::<Vec<_>>()
    };
    if slug == "history" {
        let [run]: [Value; 1] = rows("legacy_runs").try_into().unwrap();
        let [artifact]: [Value; 1] = rows("artifact_refs").try_into().unwrap();
        assert!(run["id"].is_string());
        assert_eq!(artifact["legacy_run_id"], run["id"]);
        assert_eq!(artifact["task_id"], run["task_id"]);
        assert_eq!(artifact["run_id"], Value::Null);
        assert_eq!(rows("runs"), [] as [Value; 0]);
        let members = rows("project_memberships");
        assert_eq!(members.len(), 2);
        for (id, role) in [
            ("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01", "member"),
            ("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02", "manager"),
        ] {
            let member = members.iter().find(|m| m["account_id"] == id).unwrap();
            assert_eq!(member["role"], role);
        }
    } else {
        assert!(
            rows("artifact_refs")
                .iter()
                .all(|row| row.get("legacy_run_id").is_none())
        );
        let [capture]: [Value; 1] = rows("visual_captures").try_into().unwrap();
        let [round]: [Value; 1] = rows("visual_rounds").try_into().unwrap();
        assert_eq!(capture["round_id"], round["id"]);
        assert_eq!(round["capture_id"], capture["id"]);
        assert_eq!(capture["submitted_at"], "2026-10-01T09:45:00+00:00");
        assert_eq!(round["submitted_at"], capture["submitted_at"]);
    }
}

async fn check(app: &TestApp, cases: &[(&'static str, i64)]) {
    for &(sql, expected) in cases {
        let actual: i64 = sqlx::query_scalar(sql).fetch_one(&app.pool).await.unwrap();
        assert_eq!(actual, expected, "{sql}");
    }
}

pub(super) async fn empty(app: &TestApp) {
    check(
        app,
        &[
            ("SELECT count(*) FROM projects", 0),
            ("SELECT count(*) FROM legacy_import_batches", 0),
            ("SELECT count(*) FROM legacy_id_map", 0),
            ("SELECT count(*) FROM legacy_import_history", 0),
            ("SELECT count(*) FROM artifacts", 0),
            (
                "SELECT count(*) FROM audit_events WHERE action='ops.legacy_import'",
                0,
            ),
        ],
    )
    .await;
    assert!(!app.artifact_root.exists());
}

pub(super) async fn persisted(app: &TestApp, client: &Client) {
    check(app, &[
        ("SELECT count(*) FROM accounts", 3),
        ("SELECT count(*) FROM projects", 2),
        ("SELECT count(*) FROM projects WHERE status='archived' AND archived_at IS NOT NULL
          AND repository_url IS NULL AND verify_command IS NULL AND review_policy='human_approval'", 2),
        ("SELECT count(*) FROM project_memberships", 2),
        ("SELECT count(*) FROM project_memberships m JOIN projects p ON p.id=m.project_id
          WHERE p.slug='history' AND m.role='member' AND m.account_id='0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01'", 1),
        ("SELECT count(*) FROM project_memberships m JOIN projects p ON p.id=m.project_id
          WHERE p.slug='history' AND m.role='manager' AND m.account_id='0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02'", 1),
        ("SELECT count(*) FROM legacy_import_batches", 2),
        ("SELECT count(*) FROM legacy_import_history WHERE record->>'cost_usd'='1.25'
          AND record->>'tokens'='123'", 1),
        ("SELECT count(*) FROM legacy_import_history WHERE record->>'type'='run.log'", 1),
        ("SELECT count(*) FROM artifacts a JOIN legacy_import_history h ON a.id=h.atrium_id
          JOIN legacy_import_history r ON h.record->>'run_id'=r.atrium_id::text AND r.project_id=a.project_id
          JOIN legacy_id_map m ON m.atrium_id=r.atrium_id AND m.entity_kind='run'
          WHERE a.run_id IS NULL AND a.task_id::text=r.record->>'task_id' AND a.source='legacy_import'", 1),
        ("SELECT count(*) FROM legacy_import_history WHERE record ? 'decisions'", 1),
        ("SELECT count(*) FROM knowledge_documents", 1),
        ("SELECT count(*) FROM knowledge_documents WHERE status='proposed' AND approved_at IS NULL", 1),
        ("SELECT count(*) FROM tasks", 2),
        ("SELECT count(*) FROM tasks WHERE status IN ('backlog','done') AND queue_epoch=0", 2),
        ("SELECT count(*) FROM project_loops WHERE state='stopped' AND stopped_at IS NOT NULL", 2),
        // Migration 0049 requires one active system orchestrator even on a stopped project.
        ("SELECT count(*) FROM agent_instances WHERE status='active'", 2),
        ("SELECT count(*) FROM agent_instances a JOIN project_loops l USING(project_id)
          WHERE a.status='active' AND a.system_managed AND a.role_key='orchestrator'
          AND l.state='stopped'", 2),
        ("SELECT count(*) FROM worker_commands", 0),
        ("SELECT count(*) FROM runs", 0),
        ("SELECT count(*) FROM budget_limits", 0),
        ("SELECT count(*) FROM visual_captures WHERE status='submitted'", 1),
        ("SELECT count(*) FROM visual_rounds WHERE kind='intake'", 1),
        ("SELECT count(*) FROM visual_captures c JOIN visual_rounds r
          ON r.id=c.round_id AND r.capture_id=c.id AND r.project_id=c.project_id AND r.task_id=c.task_id
          JOIN projects p ON p.id=c.project_id WHERE p.slug='visual'
          AND c.created_at='2026-10-01T09:10:00Z' AND c.submitted_at='2026-10-01T09:45:00Z'
          AND r.created_at=c.submitted_at AND r.submitted_at=c.submitted_at", 1),
        ("SELECT count(*) FROM visual_annotations WHERE note LIKE 'Move %REDACTED%'", 1),
        ("SELECT count(*) FROM (SELECT record::text AS data FROM legacy_import_history
          UNION ALL SELECT to_jsonb(t)::text FROM tasks t
          UNION ALL SELECT to_jsonb(a)::text FROM visual_annotations a
          UNION ALL SELECT to_jsonb(c)::text FROM visual_captures c
          UNION ALL SELECT metadata::text FROM audit_events) x WHERE strpos(data,'FAKE_')>0", 0),
    ]).await;
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT storage_key,sha256,size_bytes FROM artifacts WHERE source='legacy_import'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 4);
    for (key, sha, size) in rows {
        let data = app.state.artifact_store().read_blob(&key).unwrap();
        client.clean(&data);
        assert_eq!(digest(&data), sha);
        assert_eq!(data.len(), usize::try_from(size).unwrap());
    }
}
