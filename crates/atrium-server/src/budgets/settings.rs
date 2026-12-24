//! Project settings/task lookups shared by AI budget estimation.

use serde_json::Value;
use sqlx::types::Json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::budgets::error::BudgetError;

/// Loads the project `settings` JSON object (empty object when malformed/non-object).
///
/// # Errors
///
/// Returns not-found or database errors.
pub async fn load_project_settings_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
) -> Result<Value, BudgetError> {
    let row = sqlx::query("SELECT settings FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_optional(&mut *conn)
        .await?;
    let Some(row) = row else {
        return Err(BudgetError::NotFound("project"));
    };
    let settings: Json<Value> = row.try_get("settings")?;
    Ok(match settings.0 {
        Value::Object(map) => Value::Object(map),
        _ => Value::Object(serde_json::Map::new()),
    })
}

/// Loads the stored task kind string (`implementation`, `audit`, ...).
///
/// # Errors
///
/// Returns not-found or database errors.
pub async fn task_kind_in_conn(
    conn: &mut PgConnection,
    task_id: Uuid,
) -> Result<String, BudgetError> {
    let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_optional(&mut *conn)
        .await?;
    kind.ok_or(BudgetError::NotFound("task"))
}
