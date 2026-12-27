//! SQLite connection management (WAL), automatic pre-migration backups and embedded migrations.

pub mod backup;
pub mod models;
pub mod repository;

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

use crate::error::AppResult;

pub use repository::Repository;

pub(crate) static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Opens (creating if needed) the on-disk database in WAL mode, takes an automatic
/// pre-migration backup in `<parent>/backups` if any migrations are pending, and runs migrations.
pub async fn connect(path: &Path) -> AppResult<SqlitePool> {
    let backups_dir = path
        .parent()
        .map(|p| p.join("backups"))
        .unwrap_or_else(|| Path::new("backups").to_path_buf());
    connect_with_backups(path, &backups_dir).await
}

/// Opens the database using an explicit backups directory (also used by tests).
pub async fn connect_with_backups(path: &Path, backups_dir: &Path) -> AppResult<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        // A full Yomitan import holds the WAL writer for several seconds.
        // Let queued telemetry inserts wait for its commit.
        .busy_timeout(Duration::from_secs(120));

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;

    backup::backup_before_migration_if_needed(
        &pool,
        backups_dir,
        &MIGRATOR,
        env!("CARGO_PKG_VERSION"),
    )
    .await?;

    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// In-memory database for tests. A single connection keeps the schema alive.
pub async fn connect_in_memory() -> AppResult<SqlitePool> {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}
