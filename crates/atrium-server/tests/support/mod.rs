//! Shared support modules for `atrium-server` integration tests.
//!
//! Test crates include this module with `mod support;`; items are shared by many test binaries so
//! unused warnings are allowed here.

#![allow(dead_code)]

pub mod db;

use std::path::{Path, PathBuf};

/// When the test clock advances past the offline threshold, a returning
/// worker has to establish presence independently of its old command lease.
pub async fn idle_heartbeat(
    queue: &atrium_server::queue::QueueService,
    worker_id: uuid::Uuid,
    now: time::OffsetDateTime,
) {
    use atrium_server::queue::{WorkerHeartbeatUpdate, WorkerStatus};
    let worker = queue
        .heartbeat_worker(&WorkerHeartbeatUpdate {
            worker_id,
            status: WorkerStatus::Idle,
            version: String::new(),
            build_commit: String::new(),
            capabilities: None,
            now,
        })
        .await
        .expect("returning worker heartbeat");
    assert_eq!(worker.status, WorkerStatus::Idle);
}

/// Provision the actual roster capacity used by queue tests with simultaneous runs.
/// A fresh project has one programmer; Nova is the designer.
pub async fn provision_programmers(pool: &sqlx::PgPool, project: uuid::Uuid, count: i32) {
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_id, role_key, name, status) \
         SELECT gen_random_uuid(), $1, r.id, r.key, 'Queue programmer ' || n, 'active' \
         FROM roles r CROSS JOIN generate_series(2, $2::integer) AS n \
         WHERE r.project_id=$1 AND r.key='programmer' AND r.team_id IS NULL",
    )
    .bind(project)
    .bind(count)
    .execute(pool)
    .await
    .expect("create additional programmers");
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances WHERE project_id=$1 \
         AND role_key='programmer' AND status='active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("count active programmers");
    assert_eq!(active, i64::from(count));
}

// Only PATH entries need to be consumable by Git. Keep canonical Windows
// prefixes for worker roots so repository containment checks compare like paths.
fn tool_path(path: &Path) -> String {
    #[cfg(windows)]
    if let Some(local) = path.to_string_lossy().strip_prefix(r"\\?\") {
        return local.replace('\\', "/");
    }
    path.to_string_lossy().into_owned()
}

pub fn fixture_toolchain(bin: Option<&Path>) -> String {
    #[cfg(windows)]
    let tools = {
        let git = std::env::split_paths(&std::env::var_os("PATH").expect("fixture PATH"))
            .find(|dir| dir.join("git.exe").is_file())
            .expect("Git for Windows");
        let system = PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"));
        [git, system.join("System32")]
    };
    #[cfg(not(windows))]
    let tools = [PathBuf::from("/usr/bin"), PathBuf::from("/bin")];
    std::env::join_paths(
        bin.into_iter()
            .map(tool_path)
            .chain(tools.iter().map(|p| tool_path(p))),
    )
    .expect("fixture toolchain")
    .into_string()
    .expect("UTF-8 toolchain")
}
