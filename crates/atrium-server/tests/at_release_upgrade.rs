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
