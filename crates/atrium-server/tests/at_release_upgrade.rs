//! Every worker branch must be safe to apply on top of the released server.
mod support;

use atrium_server::db::migrations::{MIGRATOR, run};
use sqlx::SqlSafeStr;
use sqlx::migrate::{MigrateError, Migration, Migrator};
use support::db::empty_test_db_or_skip;
use uuid::Uuid;

#[test]
fn migration_versions_are_unambiguous_across_worker_branches() {
    let versions: Vec<_> = MIGRATOR.iter().map(|m| m.version).collect();
    assert!(
        versions.windows(2).all(|pair| pair[0] < pair[1]),
        "{versions:?}"
    );
    assert_eq!(
        versions
            .iter()
            .copied()
            .filter(|v| *v <= 45)
            .collect::<Vec<_>>(),
        (1..=45).filter(|v| *v != 17).collect::<Vec<_>>()
    );
}

fn with_released_line_endings(migration: &Migration) -> Migration {
    if !(27..=32).contains(&migration.version) {
        return migration.clone();
    }
    let text = migration
        .sql
        .as_str()
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");
    Migration::new(
        migration.version,
        migration.description.clone(),
        migration.migration_type,
        sqlx::AssertSqlSafe(text).into_sql_str(),
        migration.no_tx,
    )
}

#[tokio::test]
async fn upgrade_rejects_modified_sql_even_for_legacy_windows_versions() {
    let Some(db) = empty_test_db_or_skip("upgrade_rejects_changed_sql").await else {
        return;
    };
    let legacy = Migrator::with_migrations(
        MIGRATOR
            .iter()
            .take_while(|m| m.version <= 27)
            .map(|m| {
                if m.version == 27 {
                    Migration::new(
                        m.version,
                        m.description.clone(),
                        m.migration_type,
                        "SELECT 1;\r\n".into_sql_str(),
                        false,
                    )
                } else {
                    m.clone()
                }
            })
            .collect(),
    );
    legacy.run(db.pool()).await.unwrap();
    assert!(matches!(
        run(db.pool()).await,
        Err(MigrateError::VersionMismatch(27))
    ));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn upgrade_from_0088_preserves_an_unproven_review_and_its_assignment() {
    let Some(db) = empty_test_db_or_skip("upgrade_design_review_0088").await else {
        return;
    };
    let pool = db.pool();
    let legacy = Migrator::with_migrations(
        MIGRATOR
            .iter()
            .filter(|m| m.version <= 88)
            .map(with_released_line_endings)
            .collect::<Vec<_>>(),
    );
    legacy.run(pool).await.unwrap();
    let owner = Uuid::now_v7();
    let project = Uuid::now_v7();
    let task = Uuid::now_v7();
    let review = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id,email,display_name) VALUES ($1,'review@example.test','Reviewer')",
    )
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO projects (id,created_by,name,slug) VALUES ($1,$2,'Review','review')")
        .bind(project)
        .bind(owner)
        .execute(pool)
        .await
        .unwrap();
    let agent:Uuid=sqlx::query_scalar("SELECT id FROM agent_instances WHERE project_id=$1 AND role_key='designer' ORDER BY id LIMIT 1")
        .bind(project).fetch_one(pool).await.unwrap();
    // Older backups may contain an incomplete reverse link. The upgrade
    // cannot reconstruct which bytes were actually sent to the reviewer.
    sqlx::query("INSERT INTO tasks (id,project_id,kind,title,status,attempts_used,created_by,design_handoff_id)
        VALUES ($1,$2,'implementation','Review existing design','review',1,$3,$4)")
        .bind(task).bind(project).bind(owner).bind(Uuid::now_v7()).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO runs (id,task_id,agent_id,status,attempt_number,head_commit,verify_exit_code)
        VALUES ($1,$2,$3,'waiting_for_approval',1,repeat('a',40),0)",
    )
    .bind(review)
    .bind(task)
    .bind(agent)
    .execute(pool)
    .await
    .unwrap();
    let receipt = Uuid::now_v7();
    let retired = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO delete_receipts
           (id,target_type,target_id,project_id,target_name,actor_account_id,replacement_project_id)
         VALUES ($1,'project',$2,$2,'Retired project',$3,$4)",
    )
    .bind(receipt)
    .bind(retired)
    .bind(owner)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    run(pool).await.unwrap();
    run(pool).await.unwrap();
    let retained:bool=sqlx::query_scalar(
        "SELECT r.design_review_sha256 IS NULL AND r.design_agent_released_at IS NULL
           AND r.capture_review_sha256 IS NULL AND r.merge_evidence_held_at IS NULL
           AND EXISTS(SELECT FROM task_evidence_holds e WHERE e.task_id=t.id AND e.merge_retry_run_id IS NULL)
           AND r.agent_id=$2 AND r.status='waiting_for_approval' AND r.verify_exit_code=0
           AND r.head_commit=repeat('a',40) AND t.status='review' AND t.attempts_used=1 AND h.broken_link
         FROM runs r JOIN tasks t ON t.id=r.task_id JOIN design_implementation_holds h ON h.task_id=t.id
         WHERE r.id=$1")
        .bind(review).bind(agent).fetch_one(pool).await.unwrap();
    assert!(retained);
    check_revisions_after_upgrade(pool, receipt, retired, project).await;
    let installed: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT version,checksum FROM _sqlx_migrations WHERE version<=88 AND success ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        installed,
        legacy
            .iter()
            .map(|m| (m.version, m.checksum.to_vec()))
            .collect::<Vec<_>>()
    );
    db.cleanup().await.unwrap();
}

async fn check_revisions_after_upgrade(
    pool: &sqlx::PgPool,
    receipt: Uuid,
    retired: Uuid,
    project: Uuid,
) {
    let historical: bool = sqlx::query_scalar(
        "SELECT d.target_id=$2 AND d.replacement_project_id=$3 AND d.target_revision IS NULL
             AND d.replacement_revision IS NULL AND p.revision=1
         FROM delete_receipts d JOIN projects p ON p.id=d.replacement_project_id WHERE d.id=$1",
    )
    .bind(receipt)
    .bind(retired)
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        historical,
        "preserve pre-upgrade receipts without inferring revisions"
    );
    for next in [2_i64, 3] {
        let revision: i64 = sqlx::query_scalar(
            "UPDATE projects SET name='Updated project',revision=1 WHERE id=$1 RETURNING revision",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(revision, next);
        run(pool).await.unwrap();
    }
}

#[tokio::test]
async fn upgrade_from_0045_preserves_custom_models_roster_and_legacy_study() {
    let Some(db) = empty_test_db_or_skip("upgrade_from_0045").await else {
        return;
    };
    let pool = db.pool();
    let legacy = Migrator::with_migrations(
        MIGRATOR
            .iter()
            .filter(|m| m.version <= 45)
            .map(with_released_line_endings)
            .collect::<Vec<_>>(),
    );
    legacy.run(pool).await.expect("released schema");
    let project = Uuid::now_v7();
    let account = Uuid::now_v7();
    let task = Uuid::now_v7();
    let study = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id,email,display_name) VALUES ($1,'release@example.test','Release')",
    )
    .bind(account)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO projects (id,created_by,name,slug) VALUES ($1,$2,'Existing project','existing')")
        .bind(project).bind(account).execute(pool).await.unwrap();
    let agent: Uuid = sqlx::query_scalar("UPDATE agent_instances SET model='test/custom-model', name='Existing developer' WHERE project_id=$1 AND name='Nova' RETURNING id")
        .bind(project).fetch_one(pool).await.unwrap();
    let role: Uuid = sqlx::query_scalar("UPDATE roles SET model='test/custom-reviewer' WHERE project_id=$1 AND key='reviewer' RETURNING id")
        .bind(project).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO tasks (id,project_id,kind,title,created_by) VALUES ($1,$2,'design_study','Legacy design',$3)")
        .bind(task).bind(project).bind(account).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO design_studies (id,project_id,task_id,title,brief,created_by) VALUES ($1,$2,$3,'Existing study','Existing brief',$4)")
        .bind(study).bind(project).bind(task).bind(account).execute(pool).await.unwrap();
    run(pool).await.expect("upgrade the released schema");
    run(pool).await.expect("migration replay");
    let released: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT version, checksum FROM _sqlx_migrations WHERE version <= 45 ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        released,
        legacy
            .iter()
            .map(|m| (m.version, m.checksum.to_vec()))
            .collect::<Vec<_>>()
    );
    for (sql, id) in [
        (
            "SELECT count(*) FROM agent_instances WHERE id=$1 AND name='Existing developer' AND role_key='programmer' AND model='test/custom-model'",
            agent,
        ),
        (
            "SELECT count(*) FROM roles WHERE id=$1 AND key='reviewer' AND model='test/custom-reviewer'",
            role,
        ),
        (
            "SELECT count(*) FROM design_studies WHERE id=$1 AND title='Existing study' AND brief='Existing brief' AND task_id IS NOT NULL AND generation_job_id IS NULL",
            study,
        ),
        (
            "SELECT count(*) FROM agent_instances WHERE project_id=$1 AND role_key='orchestrator' AND system_managed",
            project,
        ),
        (
            "SELECT count(*) FROM roles WHERE project_id=$1 AND key='designer'",
            project,
        ),
    ] {
        assert_eq!(
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql))
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap(),
            1,
            "{sql}"
        );
    }
    db.cleanup().await.unwrap();
}
