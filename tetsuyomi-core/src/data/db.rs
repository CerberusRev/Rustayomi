//SQLite connection management
//
//A thin wrapper over [`SqlitePool`] shared by every repository. Desktop and
//the future Android port both point this at a single Mihon-compatible
//database file; tests use `sqlite::memory:`.

use std::path::Path;
use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous};

use crate::error::AppError;

/// Pool configuration knobs. Defaults mirror what Mihon needs from a desktop
/// process: a small writer-friendly pool with durability trades closer to
/// Mihon's Android defaults than to SQLx's.
#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    /// Maximum connections in the pool. SQLite serializes writers, so a large
    /// pool only inflates contention; 5 matches the update scheduler's
    /// concurrency limit (ADR-0001).
    pub max_connections: u32,
    /// Seconds an acquire waits before failing.
    pub acquire_timeout_seconds: u64,
    /// Run `PRAGMA foreign_keys = ON` on every connection.
    pub foreign_keys: bool,
    /// Journal mode. WAL by default: concurrent readers during a library
    /// update must not block on the writer.
    pub wal: bool,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            max_connections: 5,
            acquire_timeout_seconds: 10,
            foreign_keys: true,
            wal: true,
        }
    }
}

/// Shared SQLite connection pool behind every repository.
#[derive(Debug, Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    /// Connects to (creating if needed) the SQLite file at `path`.
    pub async fn open(path: &Path) -> Result<Self, AppError> {
        Self::open_with_config(path, &DatabaseConfig::default()).await
    }

    /// Connects with explicit pool and pragma configuration.
    pub async fn open_with_config(path: &Path, config: &DatabaseConfig) -> Result<Self, AppError> {
        let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))
            .map(|options| {
                options
                    .create_if_missing(true)
                    .foreign_keys(config.foreign_keys)
                    .journal_mode(if config.wal {
                        SqliteJournalMode::Wal
                    } else {
                        SqliteJournalMode::Delete
                    })
                    .synchronous(if config.wal {
                        SqliteSynchronous::Normal
                    } else {
                        SqliteSynchronous::Full
                    })
            })
            .map_err(|error| AppError::Database(format!("invalid connect options: {error}")))?;

        Self::from_options(options, config).await
    }

    /// Opens an in-memory database for tests. Each pooled connection would
    /// get its own private memory database, so the pool is capped at one
    /// connection to keep all statements on the same database.
    pub async fn open_in_memory() -> Result<Self, AppError> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|error| AppError::Database(format!("invalid connect options: {error}")))?;

        Self::from_options(
            options,
            &DatabaseConfig {
                max_connections: 1,
                ..DatabaseConfig::default()
            },
        )
        .await
    }

    async fn from_options(options: SqliteConnectOptions, config: &DatabaseConfig) -> Result<Self, AppError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(config.max_connections)
            .acquire_timeout(std::time::Duration::from_secs(config.acquire_timeout_seconds))
            .connect_with(options)
            .await
            .map_err(|error| AppError::Database(format!("failed to open database: {error}")))?;

        Ok(Self { pool })
    }

    /// Wraps an existing pool (e.g. handed over from an embedding app).
    pub fn from_pool(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// The underlying pool, for repositories and transactional helpers.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Closes all pooled connections, flushing pending writes.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn should_open_in_memory_database_and_run_pragmas() {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory database must open");

        let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(db.pool())
            .await
            .expect("foreign_keys pragma must be readable");
        assert_eq!(fk, 1, "foreign keys must be enforced");

        let one: i64 = sqlx::query_scalar("SELECT 1")
            .fetch_one(db.pool())
            .await
            .expect("trivial query must succeed");
        assert_eq!(one, 1);
    }

    #[tokio::test]
    async fn should_create_database_file_on_open() {
        let temp_dir = tempfile::tempdir().expect("tempdir must be created");
        let db_path = temp_dir.path().join("tetsuyomi-test.db");

        {
            let db = Database::open(&db_path)
                .await
                .expect("file database must open");
            sqlx::query("CREATE TABLE probe(value INTEGER NOT NULL)")
                .execute(db.pool())
                .await
                .expect("probe table must be created");
            db.close().await;
        }

        assert!(db_path.exists(), "opening must create the database file");

        // Reopening the same file must see the persisted table.
        let db = Database::open(&db_path).await.expect("reopen must succeed");
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'probe'",
        )
        .fetch_one(db.pool())
        .await
        .expect("sqlite_master query must succeed");
        assert_eq!(count, 1, "probe table must persist across reopenings");
        db.close().await;
    }
}
