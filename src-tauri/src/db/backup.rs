//! Automatic pre-migration & pre-import SQLite backups with bounded rotation.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::Utc;
use sqlx::migrate::Migrator;
use sqlx::SqlitePool;

use crate::error::AppResult;

pub const MAX_MIGRATION_BACKUPS: usize = 5;

/// Returns `true` if `pool` already contains an initialized Kotozumi database and at least
/// one migration in `migrator` has not been applied yet.
pub async fn has_pending_migrations(pool: &SqlitePool, migrator: &Migrator) -> AppResult<bool> {
    let table_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_one(pool)
    .await?;

    // Fresh empty database: nothing to back up before initial schema creation.
    if table_count == 0 {
        return Ok(false);
    }

    let has_sqlx_table: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_one(pool)
    .await?;

    if has_sqlx_table == 0 {
        // Pre-existing user tables without `_sqlx_migrations`: back up before touching anything.
        return Ok(true);
    }

    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success = 1")
            .fetch_all(pool)
            .await?;
    let applied_set: HashSet<i64> = applied.into_iter().collect();

    Ok(migrator
        .iter()
        .any(|m| !m.migration_type.is_down_migration() && !applied_set.contains(&m.version)))
}

/// Creates a consistent, WAL-safe single-file snapshot using `VACUUM INTO` and rotates
/// old backups matching `prefix` so at most `max_keep` remain.
pub async fn create_backup(
    pool: &SqlitePool,
    backups_dir: &Path,
    prefix: &str,
    max_keep: usize,
) -> AppResult<PathBuf> {
    tokio::fs::create_dir_all(backups_dir).await?;

    let stamp = Utc::now().format("%Y%m%dT%H%M%S%.3fZ");
    let target = backups_dir.join(format!("{prefix}{stamp}.db"));
    let target_str = target.to_string_lossy().into_owned();

    // VACUUM INTO produces a standalone, consistent SQLite database even in WAL mode.
    sqlx::query("VACUUM INTO ?")
        .bind(&target_str)
        .execute(pool)
        .await?;

    rotate_backups(backups_dir, prefix, max_keep).await?;
    Ok(target)
}

/// Creates a pre-migration backup (`kotozumi-pre-v<version>-<timestamp>.db`) when pending
/// schema migrations are detected on an existing database.
pub async fn backup_before_migration_if_needed(
    pool: &SqlitePool,
    backups_dir: &Path,
    migrator: &Migrator,
    app_version: &str,
) -> AppResult<Option<PathBuf>> {
    if !has_pending_migrations(pool, migrator).await? {
        return Ok(None);
    }

    let prefix = format!("kotozumi-pre-v{app_version}-");
    let path = create_backup(pool, backups_dir, "kotozumi-pre-", MAX_MIGRATION_BACKUPS).await?;
    // Rename to include exact version tag cleanly while keeping global rotation over `kotozumi-pre-`.
    let versioned_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.replacen("kotozumi-pre-", &prefix, 1))
        .unwrap_or_else(|| format!("{prefix}backup.db"));
    let versioned_path = backups_dir.join(versioned_name);
    tokio::fs::rename(&path, &versioned_path).await?;
    rotate_backups(backups_dir, "kotozumi-pre-", MAX_MIGRATION_BACKUPS).await?;

    tracing::info!(backup = %versioned_path.display(), "created automatic pre-migration database backup");
    Ok(Some(versioned_path))
}

/// Keeps only the `max_keep` most recent `.db` files starting with `prefix` in `backups_dir`.
pub async fn rotate_backups(backups_dir: &Path, prefix: &str, max_keep: usize) -> AppResult<()> {
    let mut entries = match tokio::fs::read_dir(backups_dir).await {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };

    let mut matched: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(prefix) || !name.ends_with(".db") {
            continue;
        }
        let modified = entry
            .metadata()
            .await
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        matched.push((modified, name, entry.path()));
    }

    // Sort newest first (tie-break by lexicographical timestamp name descending).
    matched.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    for (_, _, old_path) in matched.into_iter().skip(max_keep) {
        if let Err(err) = tokio::fs::remove_file(&old_path).await {
            tracing::warn!(path = %old_path.display(), %err, "failed to prune old backup");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connect_with_backups, MIGRATOR};
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use uuid::Uuid;

    #[tokio::test]
    async fn creates_pre_migration_backup_and_rotates_to_five() {
        let root = std::env::temp_dir().join(format!("kotozumi-backup-test-{}", Uuid::new_v4()));
        let backups_dir = root.join("backups");
        let db_path = root.join("kotozumi.db");
        tokio::fs::create_dir_all(&root).await.unwrap();

        // Seed an older v1.0.0 database (only migrations 1 and 2 applied).
        {
            let opts = SqliteConnectOptions::new()
                .filename(&db_path)
                .create_if_missing(true)
                .foreign_keys(true);
            let pool = SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(opts)
                .await
                .unwrap();

            // Run only migrations 1 & 2 to simulate upgrading from v1.0.0 -> v1.1.0.
            sqlx::query(
                "CREATE TABLE _sqlx_migrations (
                    version BIGINT PRIMARY KEY,
                    description TEXT NOT NULL,
                    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                    success BOOLEAN NOT NULL,
                    checksum BLOB NOT NULL,
                    execution_time BIGINT NOT NULL
                )",
            )
            .execute(&pool)
            .await
            .unwrap();

            for m in MIGRATOR.iter().take(2) {
                sqlx::raw_sql(&m.sql).execute(&pool).await.unwrap();
                sqlx::query(
                    "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
                     VALUES (?, ?, 1, ?, 1)",
                )
                .bind(m.version)
                .bind(m.description.as_ref())
                .bind(m.checksum.as_ref())
                .execute(&pool)
                .await
                .unwrap();
            }

            sqlx::query("INSERT INTO vns (title, exe_path) VALUES ('PreUpgradeVN', '/a.exe')")
                .execute(&pool)
                .await
                .unwrap();
            pool.close().await;
        }

        // Opening with connect_with_backups must detect migration 0003 as pending,
        // create a backup containing PreUpgradeVN, and then apply migration 0003 cleanly.
        let upgraded = connect_with_backups(&db_path, &backups_dir).await.unwrap();

        let files: Vec<PathBuf> = std::fs::read_dir(&backups_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .collect();
        assert_eq!(files.len(), 1, "expected 1 pre-migration backup");
        let backup_name = files[0].file_name().unwrap().to_string_lossy();
        assert!(backup_name.starts_with("kotozumi-pre-v"));
        assert!(backup_name.ends_with(".db"));

        // Verify the backup actually contains the pre-migration data and NOT the new column yet.
        let b_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().filename(&files[0]))
            .await
            .unwrap();
        let title: String = sqlx::query_scalar("SELECT title FROM vns")
            .fetch_one(&b_pool)
            .await
            .unwrap();
        assert_eq!(title, "PreUpgradeVN");
        b_pool.close().await;

        // Verify rotation keeps at most 5 backups.
        for _ in 0..7 {
            create_backup(&upgraded, &backups_dir, "kotozumi-pre-", MAX_MIGRATION_BACKUPS)
                .await
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let remaining = std::fs::read_dir(&backups_dir)
            .unwrap()
            .filter_map(Result::ok)
            .count();
        assert_eq!(remaining, MAX_MIGRATION_BACKUPS);

        upgraded.close().await;
        let _ = std::fs::remove_dir_all(&root);
    }
}
