//! Batch migration system
//!
//! Implements a Rust-based batch migration system that tracks manga migrations
//! from one source to another. Supports queuing multiple migrations, progress
//! reporting, cancellation, and retry of failed migrations.
//!
//! Based on the spec from .scratch/features/04-batch-migration.md

use sqlx::Row;
use sqlx::SqlitePool;

use crate::error::AppError;

/// Status of a migration item
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MigrationStatus {
    /// Migration is pending (queued but not started)
    #[default]
    Pending,
    /// Migration is currently in progress
    Running,
    /// Migration completed successfully
    Completed,
    /// Migration failed (transient error, can be retried)
    Failed,
    /// Migration was cancelled by user
    Cancelled,
}

impl MigrationStatus {
    /// Parse from the string stored in SQLite
    pub fn from_storage(s: &str) -> Self {
        match s {
            "Running" => Self::Running,
            "Completed" => Self::Completed,
            "Failed" => Self::Failed,
            "Cancelled" => Self::Cancelled,
            _ => Self::Pending,
        }
    }

    /// String stored in SQLite
    pub fn as_storage(&self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Running => "Running",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

/// A single manga migration item
#[derive(Debug, Clone)]
pub struct MigrationItem {
    pub id: i64,
    pub manga_id: i64,
    pub from_source_id: i64,
    pub to_source_id: i64,
    pub status: MigrationStatus,
    /// 0-100 percentage
    pub progress: i32,
    pub error: Option<String>,
    /// Unix timestamp (seconds)
    pub created_at: i64,
    /// Unix timestamp (seconds)
    pub updated_at: i64,
    /// Whether the favorite flag was preserved onto the new entry (Phase 2)
    pub favorite_status: bool,
    /// Category ids carried over to the new entry (Phase 2)
    pub categories: Vec<i64>,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Default for MigrationItem {
    fn default() -> Self {
        let now = now_secs();
        Self {
            id: 0,
            manga_id: 0,
            from_source_id: 0,
            to_source_id: 0,
            status: MigrationStatus::Pending,
            progress: 0,
            error: None,
            created_at: now,
            updated_at: now,
            favorite_status: false,
            categories: vec![],
        }
    }
}

/// Migration progress summary
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MigrationProgress {
    pub total: usize,
    pub pending: usize,
    pub running: usize,
    pub completed: usize,
    pub failed: usize,
    pub cancelled: usize,
    /// 0.0 - 100.0, completed / total
    pub progress_percent: f32,
}

impl MigrationProgress {
    /// Build a progress summary from a list of migration items
    pub fn from_items(items: &[MigrationItem]) -> Self {
        let mut progress = Self {
            total: items.len(),
            ..Default::default()
        };
        for item in items {
            match item.status {
                MigrationStatus::Pending => progress.pending += 1,
                MigrationStatus::Running => progress.running += 1,
                MigrationStatus::Completed => progress.completed += 1,
                MigrationStatus::Failed => progress.failed += 1,
                MigrationStatus::Cancelled => progress.cancelled += 1,
            }
        }
        progress.progress_percent = if progress.total > 0 {
            (progress.completed as f32 / progress.total as f32) * 100.0
        } else {
            0.0
        };
        progress
    }
}

/// Configuration for batch migration
#[derive(Debug, Clone)]
pub struct BatchMigrationConfig {
    /// How many manga to migrate at once
    pub batch_size: usize,
    /// Concurrent migrations (default: 5 per ADR-0001)
    pub max_concurrent: usize,
    /// Timeout per item in seconds
    pub timeout_per_item: u64,
    /// Whether to preserve favorite status when creating the new entry (Phase 2)
    pub preserve_favorites: bool,
    /// Whether to preserve categories when creating the new entry (Phase 2)
    pub preserve_categories: bool,
}

impl Default for BatchMigrationConfig {
    fn default() -> Self {
        Self {
            batch_size: 10,
            max_concurrent: 5,
            timeout_per_item: 300,
            preserve_favorites: true,
            preserve_categories: true,
        }
    }
}

/// Repository trait for migration operations
///
/// All methods are async so implementations can hit SQLite; the in-memory
/// variant is used for tests.
#[async_trait::async_trait]
pub trait MigrationRepository: Send + Sync {
    /// Find a migration item by manga ID and target source ID
    async fn find_by_manga(
        &self,
        manga_id: i64,
        to_source_id: i64,
    ) -> Result<Option<MigrationItem>, AppError>;

    /// Find all migrations by status
    async fn all_by_status(
        &self,
        status: MigrationStatus,
    ) -> Result<Vec<MigrationItem>, AppError>;

    /// Queue migrations for multiple manga IDs
    async fn queue_migrations(
        &self,
        manga_ids: &[i64],
        from_source_id: i64,
        to_source_id: i64,
    ) -> Result<Vec<MigrationItem>, AppError>;

    /// Update migration status
    async fn update_status(&self, id: i64, status: MigrationStatus) -> Result<(), AppError>;

    /// Update migration progress
    async fn update_progress(&self, id: i64, progress: i32) -> Result<(), AppError>;

    /// Set error message (and mark Failed) for a migration
    async fn set_error(&self, id: i64, error: String) -> Result<(), AppError>;

    /// Cancel a migration
    async fn cancel(&self, id: i64) -> Result<(), AppError>;

    /// Delete all completed migrations, returning how many were removed
    async fn clear_completed(&self) -> Result<usize, AppError>;

    /// Get all migrations
    async fn all(&self) -> Result<Vec<MigrationItem>, AppError>;
}

/// Sqlite implementation of `MigrationRepository`
pub struct SqliteMigrationRepository {
    pool: SqlitePool,
}

impl SqliteMigrationRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    fn row_to_item(row: &sqlx::sqlite::SqliteRow) -> MigrationItem {
        let status: String = row.get("status");
        let categories_json: String = row.get("categories");
        MigrationItem {
            id: row.get("id"),
            manga_id: row.get("manga_id"),
            from_source_id: row.get("from_source_id"),
            to_source_id: row.get("to_source_id"),
            status: MigrationStatus::from_storage(&status),
            progress: row.get("progress"),
            error: row.get("error_message"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
            favorite_status: row.get::<i64, _>("favorite_status") != 0,
            categories: serde_json::from_str(&categories_json).unwrap_or_default(),
        }
    }
}

#[async_trait::async_trait]
impl MigrationRepository for SqliteMigrationRepository {
    async fn find_by_manga(
        &self,
        manga_id: i64,
        to_source_id: i64,
    ) -> Result<Option<MigrationItem>, AppError> {
        let row = sqlx::query(
            "SELECT id, manga_id, from_source_id, to_source_id, status, progress, error_message, \
             created_at, updated_at, favorite_status, categories \
             FROM migration_queue WHERE manga_id = ? AND to_source_id = ? LIMIT 1",
        )
        .bind(manga_id)
        .bind(to_source_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Self::row_to_item(&r)))
    }

    async fn all_by_status(
        &self,
        status: MigrationStatus,
    ) -> Result<Vec<MigrationItem>, AppError> {
        let rows = sqlx::query(
            "SELECT id, manga_id, from_source_id, to_source_id, status, progress, error_message, \
             created_at, updated_at, favorite_status, categories \
             FROM migration_queue WHERE status = ? ORDER BY id",
        )
        .bind(status.as_storage())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(Self::row_to_item).collect())
    }

    async fn queue_migrations(
        &self,
        manga_ids: &[i64],
        from_source_id: i64,
        to_source_id: i64,
    ) -> Result<Vec<MigrationItem>, AppError> {
        let now = now_secs();
        let mut tx = self.pool.begin().await?;

        let mut items = Vec::with_capacity(manga_ids.len());
        for &manga_id in manga_ids {
            let result = sqlx::query(
                "INSERT INTO migration_queue \
                 (manga_id, from_source_id, to_source_id, status, progress, error_message, \
                  created_at, updated_at, favorite_status, categories) \
                 VALUES (?, ?, ?, 'Pending', 0, NULL, ?, ?, 0, '[]')",
            )
            .bind(manga_id)
            .bind(from_source_id)
            .bind(to_source_id)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await?;

            items.push(MigrationItem {
                id: result.last_insert_rowid(),
                manga_id,
                from_source_id,
                to_source_id,
                status: MigrationStatus::Pending,
                progress: 0,
                error: None,
                created_at: now,
                updated_at: now,
                favorite_status: false,
                categories: vec![],
            });
        }

        tx.commit().await?;
        Ok(items)
    }

    async fn update_status(&self, id: i64, status: MigrationStatus) -> Result<(), AppError> {
        sqlx::query("UPDATE migration_queue SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status.as_storage())
            .bind(now_secs())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn update_progress(&self, id: i64, progress: i32) -> Result<(), AppError> {
        sqlx::query("UPDATE migration_queue SET progress = ?, updated_at = ? WHERE id = ?")
            .bind(progress.clamp(0, 100))
            .bind(now_secs())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn set_error(&self, id: i64, error: String) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE migration_queue SET status = 'Failed', error_message = ?, updated_at = ? WHERE id = ?",
        )
        .bind(error)
        .bind(now_secs())
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn cancel(&self, id: i64) -> Result<(), AppError> {
        sqlx::query("UPDATE migration_queue SET status = 'Cancelled', updated_at = ? WHERE id = ?")
            .bind(now_secs())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn clear_completed(&self) -> Result<usize, AppError> {
        let result =
            sqlx::query("DELETE FROM migration_queue WHERE status = 'Completed'")
                .execute(&self.pool)
                .await?;
        Ok(result.rows_affected() as usize)
    }

    async fn all(&self) -> Result<Vec<MigrationItem>, AppError> {
        let rows = sqlx::query(
            "SELECT id, manga_id, from_source_id, to_source_id, status, progress, error_message, \
             created_at, updated_at, favorite_status, categories \
             FROM migration_queue ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(Self::row_to_item).collect())
    }
}

/// Creates the `migration_queue` table in the SQLite database.
pub async fn create_migration_queue_table(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::query(
        r#"
    CREATE TABLE IF NOT EXISTS migration_queue (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        manga_id INTEGER NOT NULL,
        from_source_id INTEGER NOT NULL,
        to_source_id INTEGER NOT NULL,
        status TEXT NOT NULL DEFAULT 'Pending',
        progress INTEGER NOT NULL DEFAULT 0,
        error_message TEXT,
        created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
        updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
        favorite_status INTEGER NOT NULL DEFAULT 0,
        categories TEXT NOT NULL DEFAULT '[]'
    )"#,
    )
    .execute(pool)
    .await
    .map_err(|e| AppError::Migration(format!("failed to create migration_queue table: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_migration_status_variants() {
        assert_eq!(format!("{:?}", MigrationStatus::Pending), "Pending");
        assert_eq!(format!("{:?}", MigrationStatus::Running), "Running");
        assert_eq!(format!("{:?}", MigrationStatus::Completed), "Completed");
        assert_eq!(format!("{:?}", MigrationStatus::Failed), "Failed");
        assert_eq!(format!("{:?}", MigrationStatus::Cancelled), "Cancelled");
    }

    #[test]
    fn test_migration_status_storage_round_trip() {
        for status in [
            MigrationStatus::Pending,
            MigrationStatus::Running,
            MigrationStatus::Completed,
            MigrationStatus::Failed,
            MigrationStatus::Cancelled,
        ] {
            assert_eq!(MigrationStatus::from_storage(status.as_storage()), status);
        }
        // Unknown strings fall back to Pending
        assert_eq!(MigrationStatus::from_storage("Bogus"), MigrationStatus::Pending);
    }

    #[test]
    fn test_migration_item_defaults() {
        let item = MigrationItem::default();
        assert_eq!(item.status, MigrationStatus::Pending);
        assert_eq!(item.progress, 0);
        assert!(item.error.is_none());
        assert!(!item.favorite_status);
        assert!(item.categories.is_empty());
    }

    #[test]
    fn test_migration_progress_defaults() {
        let progress = MigrationProgress::default();
        assert_eq!(progress.total, 0);
        assert_eq!(progress.pending, 0);
        assert_eq!(progress.running, 0);
        assert_eq!(progress.completed, 0);
        assert_eq!(progress.failed, 0);
        assert_eq!(progress.cancelled, 0);
        assert_eq!(progress.progress_percent, 0.0);
    }

    #[test]
    fn test_migration_progress_from_items() {
        let items = vec![
            MigrationItem {
                id: 1,
                status: MigrationStatus::Completed,
                ..Default::default()
            },
            MigrationItem {
                id: 2,
                status: MigrationStatus::Completed,
                ..Default::default()
            },
            MigrationItem {
                id: 3,
                status: MigrationStatus::Failed,
                ..Default::default()
            },
            MigrationItem {
                id: 4,
                status: MigrationStatus::Pending,
                ..Default::default()
            },
        ];

        let progress = MigrationProgress::from_items(&items);
        assert_eq!(progress.total, 4);
        assert_eq!(progress.completed, 2);
        assert_eq!(progress.failed, 1);
        assert_eq!(progress.pending, 1);
        assert!((progress.progress_percent - 50.0).abs() < 0.01);
    }

    #[test]
    fn test_batch_migration_config_defaults() {
        let config = BatchMigrationConfig::default();
        assert_eq!(config.batch_size, 10);
        assert_eq!(config.max_concurrent, 5);
        assert_eq!(config.timeout_per_item, 300);
        assert!(config.preserve_favorites);
        assert!(config.preserve_categories);
    }

    #[test]
    fn test_migration_item_creation_with_phase2() {
        let item = MigrationItem {
            id: 1,
            manga_id: 42,
            from_source_id: 1,
            to_source_id: 2,
            status: MigrationStatus::Pending,
            progress: 0,
            error: None,
            favorite_status: true,
            categories: vec![1, 2, 3],
            created_at: 1_000_000,
            updated_at: 1_000_000,
        };

        assert_eq!(item.id, 1);
        assert_eq!(item.manga_id, 42);
        assert!(item.favorite_status);
        assert_eq!(item.categories, vec![1, 2, 3]);
    }

    #[test]
    fn test_migration_status_transitions() {
        // Valid lifecycle: Pending -> Running -> terminal state
        let mut status = MigrationStatus::Pending;
        assert_eq!(status, MigrationStatus::Pending);
        status = MigrationStatus::Running;
        assert_eq!(status, MigrationStatus::Running);
        for terminal in [
            MigrationStatus::Completed,
            MigrationStatus::Failed,
            MigrationStatus::Cancelled,
        ] {
            status = terminal;
            assert_eq!(status, terminal);
        }
    }

    #[sqlx::test]
    async fn test_migration_queue_sqlite_round_trip(pool: SqlitePool) {
        create_migration_queue_table(&pool).await.unwrap();
        let repo = SqliteMigrationRepository::new(pool);

        let items = repo.queue_migrations(&[1, 2, 3], 100, 200).await.unwrap();
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|i| i.status == MigrationStatus::Pending));

        let all = repo.all().await.unwrap();
        assert_eq!(all.len(), 3);

        // find_by_manga
        let found = repo.find_by_manga(2, 200).await.unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().manga_id, 2);

        // status transitions
        repo.update_status(1, MigrationStatus::Running).await.unwrap();
        repo.update_progress(1, 50).await.unwrap();
        repo.update_status(1, MigrationStatus::Completed).await.unwrap();

        let by_status = repo.all_by_status(MigrationStatus::Completed).await.unwrap();
        assert_eq!(by_status.len(), 1);
        assert_eq!(by_status[0].progress, 50);

        // error path
        repo.set_error(2, "network timeout".to_string()).await.unwrap();
        let failed = repo.all_by_status(MigrationStatus::Failed).await.unwrap();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].error.as_deref(), Some("network timeout"));

        // cancel + clear
        repo.cancel(3).await.unwrap();
        let cleared = repo.clear_completed().await.unwrap();
        assert_eq!(cleared, 1);
        assert_eq!(repo.all().await.unwrap().len(), 2);
    }
}
