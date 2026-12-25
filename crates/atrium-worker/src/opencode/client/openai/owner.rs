//! Compatibility with a static, read-only `OpenCode` 2.5.1 owner mount. A job using
//! another provider (e.g. `DeepSeek`) gets only that provider's active key.
use super::{OpenCodeError, OpenCodeResult, Path, SecretValue};
use sqlx::{ConnectOptions, sqlite::SqliteConnectOptions};

fn unavailable() -> OpenCodeError {
    OpenCodeError::offline("provider access", "Cannot read the selected provider key.")
}

pub(super) async fn selected_key(
    owner: &Path,
    provider: &str,
) -> OpenCodeResult<Option<SecretValue>> {
    if provider.eq_ignore_ascii_case("openai") {
        return Err(unavailable());
    }
    let root = owner.canonicalize().map_err(|_| unavailable())?;
    let data = if root.join("config/opencode").is_dir() {
        root.join("data/opencode")
    } else {
        root.clone()
    };
    let path = data.join("opencode.db");
    for name in [
        "opencode.db",
        "opencode.db-wal",
        "opencode.db-shm",
        "opencode.db-journal",
    ] {
        let file = data.join(name);
        match file.symlink_metadata() {
            Ok(meta) if meta.is_file() && file.canonicalize().is_ok_and(|p| p == file) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if file == path {
                    return Ok(None);
                }
            }
            _ => return Err(unavailable()),
        }
    }
    // Immutable mode ignores the WAL. Only use it on a checkpointed database.
    let mut db = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .immutable(!data.join("opencode.db-wal").exists())
        .disable_statement_logging()
        .connect()
        .await
        .map_err(|_| unavailable())?;
    // Select before checking the type: never silently switch to an older key when
    // the selected connection has a different authentication method.
    let selected = sqlx::query_scalar::<_, Option<String>>(
        "SELECT CASE WHEN json_extract(value,'$.type')='key' THEN json_extract(value,'$.key') END
         FROM credential WHERE integration_id=? ORDER BY active DESC, time_created DESC, id DESC LIMIT 1"
    )
    .bind(provider)
    .fetch_optional(&mut db)
    .await
    .map_err(|_| unavailable())?;
    sqlx::Connection::close(db)
        .await
        .map_err(|_| unavailable())?;
    match selected {
        Some(Some(key)) if !key.is_empty() => Ok(Some(SecretValue::new(key))),
        Some(_) => Err(OpenCodeError::config(
            "This worker needs a key for the selected provider.",
        )),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn mixed_mount_exports_only_the_selected_provider_key_without_modifying_it() {
        let root = std::env::temp_dir().join(format!("atrium-key-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("opencode.db");
        let mut db = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .connect()
            .await
            .unwrap();
        sqlx::raw_sql(r#"CREATE TABLE credential (id TEXT, integration_id TEXT, value TEXT, active INTEGER, time_created INTEGER);
            INSERT INTO credential VALUES
            ('1','openai','{"type":"oauth","refresh":"private"}',1,1),
            ('2','deepseek','{"type":"key","key":"selected"}',1,1),
            ('3','deepseek','{"type":"key","key":"inactive"}',0,2),
            ('4','other','{"type":"oauth","refresh":"private"}',1,3),
            ('5','other','{"type":"key","key":"old"}',0,4);"#)
            .execute(&mut db).await.unwrap();
        sqlx::Connection::close(db).await.unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(selected_key(&root, "openai").await.is_err());
        assert!(selected_key(&root, "other").await.is_err());
        assert!(selected_key(&root, "none").await.unwrap().is_none());
        let key = selected_key(&root, "deepseek").await.unwrap().unwrap();
        assert_eq!(key.expose_secret(), "selected");
        assert!(!format!("{key:?}").contains("selected"));
        #[cfg(unix)]
        for suffix in ["-wal", "-shm", "-journal"] {
            let link = root.join(format!("opencode.db{suffix}"));
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(selected_key(&root, "deepseek").await.is_err());
            std::fs::remove_file(link).unwrap();
        }
        assert_eq!(std::fs::read(path).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }
}
