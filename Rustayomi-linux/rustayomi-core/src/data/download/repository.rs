//! Download repository
//!
//! Handles download queue persistence and status tracking for the download
//! continuity feature. Phase 2 adds chunk-level resume tracking so interrupted
//! downloads continue from the last completed chunk.
//!
//! Based on the spec from .scratch/features/07-download-continuity.md

use async_trait::async_trait;
use sqlx::Row;
use sqlx::SqlitePool;

use crate::error::AppError;

/// Status of a download
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownloadStatus {
    /// Download is pending (queued but not started)
    #[default]
    Pending,
    /// Download is currently in progress
    InProgress,
    /// Download completed successfully
    Completed,
    /// Download failed
    Failed,
    /// Download was cancelled
    Cancelled,
}

impl DownloadStatus {
    /// Parse from the string stored in SQLite
    pub fn from_storage(s: &str) -> Self {
        match s {
            "InProgress" => Self::InProgress,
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
            Self::InProgress => "InProgress",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

/// Download item tracking
#[derive(Debug, Clone)]
pub struct DownloadItem {
    /// Unique identifier
    pub id: i64,
    /// Associated manga ID
    pub manga_id: i64,
    /// File path where download is saved
    pub file_path: String,
    /// Current status
    pub status: DownloadStatus,
    /// Download progress (0-100 percentage)
    pub progress: i32,
    /// Number of bytes downloaded so far
    pub downloaded_bytes: i64,
    /// Total file size in bytes
    pub total_bytes: i64,
    /// When the download was created (unix seconds)
    pub created_at: i64,
    /// When the download was last updated (unix seconds)
    pub updated_at: i64,
    /// Error message if failed
    pub error: Option<String>,
    /// Phase 2: number of the highest completed chunk (resume point)
    pub last_completed_chunk: i32,
    /// Phase 2: total number of chunks for this download
    pub total_chunks: i32,
}

impl Default for DownloadItem {
    fn default() -> Self {
        let now = now_secs();
        Self {
            id: 0,
            manga_id: 0,
            file_path: String::new(),
            status: DownloadStatus::Pending,
            progress: 0,
            downloaded_bytes: 0,
            total_bytes: 0,
            created_at: now,
            updated_at: now,
            error: None,
            last_completed_chunk: -1,
            total_chunks: 1,
        }
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Download queue summary
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DownloadProgress {
    /// Total downloads in queue
    pub total: usize,
    /// Pending downloads
    pub pending: usize,
    /// In-progress downloads
    pub running: usize,
    /// Completed downloads
    pub completed: usize,
    /// Failed downloads
    pub failed: usize,
    /// Cancelled downloads
    pub cancelled: usize,
}

/// Phase 2: chunk-level resume settings
#[derive(Debug, Clone)]
pub struct ChunkResumeSettings {
    /// Chunk size in bytes (default 1 MiB)
    pub chunk_size: u64,
    /// Maximum retry attempts for a failed chunk
    pub max_retries: u32,
    /// How many chunks to fetch concurrently
    pub max_concurrent_chunks: usize,
}

impl Default for ChunkResumeSettings {
    fn default() -> Self {
        Self {
            chunk_size: 1024 * 1024,
            max_retries: 3,
            max_concurrent_chunks: 3,
        }
    }
}

impl ChunkResumeSettings {
    /// Phase 2: compute how many chunks a file of `total_bytes` splits into.
    pub fn chunk_count_for(&self, total_bytes: i64) -> i32 {
        if total_bytes <= 0 {
            return 1;
        }
        ((total_bytes as f64 / self.chunk_size as f64).ceil() as i32).max(1)
    }

    /// Phase 2: compute the resume point — the chunk index to start from —
    /// given how many bytes are already on disk.
    pub fn resume_chunk_for(&self, downloaded_bytes: i64) -> i32 {
        if downloaded_bytes <= 0 {
            return 0;
        }
        let complete = downloaded_bytes / self.chunk_size as i64;
        complete as i32
    }
}

/// Repository trait for download operations
#[async_trait]
pub trait DownloadRepository: Send + Sync {
    /// Find a download item by ID
    async fn find(&self, id: i64) -> Result<Option<DownloadItem>, AppError>;

    /// Find all downloads by manga ID
    async fn find_by_manga(&self, manga_id: i64) -> Result<Vec<DownloadItem>, AppError>;

    /// Create a new download item
    async fn create(&self, manga_id: i64, file_path: String) -> Result<DownloadItem, AppError>;

    /// Update download status
    async fn update_status(
        &self,
        id: i64,
        status: DownloadStatus,
        progress: i32,
        downloaded_bytes: i64,
        total_bytes: i64,
        error: Option<String>,
    ) -> Result<(), AppError>;

    /// Phase 2: record chunk progress for resumable downloads
    async fn update_chunk_progress(
        &self,
        id: i64,
        last_completed_chunk: i32,
        total_chunks: i32,
        downloaded_bytes: i64,
    ) -> Result<(), AppError>;

    /// Phase 2: find all incomplete downloads eligible for resumption on startup
    async fn find_resumable(&self) -> Result<Vec<DownloadItem>, AppError>;

    /// Remove a download item
    async fn remove(&self, id: i64) -> Result<(), AppError>;

    /// Get download progress summary
    async fn get_progress(&self) -> Result<DownloadProgress, AppError>;
}

fn row_to_item(row: &sqlx::sqlite::SqliteRow) -> DownloadItem {
    let status: String = row.get("status");
    DownloadItem {
        id: row.get("id"),
        manga_id: row.get("manga_id"),
        file_path: row.get("file_path"),
        status: DownloadStatus::from_storage(&status),
        progress: row.get("progress"),
        downloaded_bytes: row.get("downloaded_bytes"),
        total_bytes: row.get("total_bytes"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        error: row.get("error_message"),
        last_completed_chunk: row
            .try_get::<i64, _>("last_completed_chunk")
            .map(|v| v as i32)
            .unwrap_or(-1),
        total_chunks: row
            .try_get::<i64, _>("total_chunks")
            .map(|v| v as i32)
            .unwrap_or(1),
    }
}

/// Sqlite implementation of `DownloadRepository`
pub struct SqliteDownloadRepository {
    pool: SqlitePool,
}

impl SqliteDownloadRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

}

#[async_trait]
impl DownloadRepository for SqliteDownloadRepository {
    async fn find(&self, id: i64) -> Result<Option<DownloadItem>, AppError> {
        let row = sqlx::query(
            "SELECT id, manga_id, file_path, status, progress, downloaded_bytes, total_bytes, \
             created_at, updated_at, error_message, last_completed_chunk, total_chunks \
             FROM download_queue WHERE id = ?",
        )
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| row_to_item(&r)))
    }

    async fn find_by_manga(&self, manga_id: i64) -> Result<Vec<DownloadItem>, AppError> {
        let rows = sqlx::query(
            "SELECT id, manga_id, file_path, status, progress, downloaded_bytes, total_bytes, \
             created_at, updated_at, error_message, last_completed_chunk, total_chunks \
             FROM download_queue WHERE manga_id = ?",
        )
            .bind(manga_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(row_to_item).collect())
    }

    async fn create(&self, manga_id: i64, file_path: String) -> Result<DownloadItem, AppError> {
        let now = now_secs();

        let result = sqlx::query(
            "INSERT INTO download_queue \
             (manga_id, file_path, status, progress, downloaded_bytes, total_bytes, \
              created_at, updated_at, error_message, last_completed_chunk, total_chunks) \
             VALUES (?, ?, 'Pending', 0, 0, 0, ?, ?, NULL, -1, 1)",
        )
        .bind(manga_id)
        .bind(&file_path)
        .bind(now)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(DownloadItem {
            id: result.last_insert_rowid(),
            manga_id,
            file_path,
            status: DownloadStatus::Pending,
            progress: 0,
            downloaded_bytes: 0,
            total_bytes: 0,
            created_at: now,
            updated_at: now,
            error: None,
            last_completed_chunk: -1,
            total_chunks: 1,
        })
    }

    async fn update_status(
        &self,
        id: i64,
        status: DownloadStatus,
        progress: i32,
        downloaded_bytes: i64,
        total_bytes: i64,
        error: Option<String>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE download_queue \
             SET status = ?, progress = ?, downloaded_bytes = ?, total_bytes = ?, \
                 error_message = ?, updated_at = ? \
             WHERE id = ?",
        )
        .bind(status.as_storage())
        .bind(progress.clamp(0, 100))
        .bind(downloaded_bytes)
        .bind(total_bytes)
        .bind(error)
        .bind(now_secs())
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn update_chunk_progress(
        &self,
        id: i64,
        last_completed_chunk: i32,
        total_chunks: i32,
        downloaded_bytes: i64,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE download_queue \
             SET last_completed_chunk = ?, total_chunks = ?, downloaded_bytes = ?, \
                 status = 'InProgress', updated_at = ? \
             WHERE id = ?",
        )
        .bind(last_completed_chunk)
        .bind(total_chunks)
        .bind(downloaded_bytes)
        .bind(now_secs())
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find_resumable(&self) -> Result<Vec<DownloadItem>, AppError> {
        // Anything not Completed/Cancelled can resume where it left off.
        let rows = sqlx::query(
            "SELECT id, manga_id, file_path, status, progress, downloaded_bytes, total_bytes, \
             created_at, updated_at, error_message, last_completed_chunk, total_chunks \
             FROM download_queue WHERE status IN ('Pending', 'InProgress', 'Failed') ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(row_to_item).collect())
    }

    async fn remove(&self, id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM download_queue WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn get_progress(&self) -> Result<DownloadProgress, AppError> {
        let rows = sqlx::query("SELECT status, COUNT(*) as count FROM download_queue GROUP BY status")
            .fetch_all(&self.pool)
            .await?;

        let mut progress = DownloadProgress::default();
        for row in &rows {
            let status: String = row.get("status");
            let count: i64 = row.get("count");
            match DownloadStatus::from_storage(&status) {
                DownloadStatus::Pending => progress.pending = count as usize,
                DownloadStatus::InProgress => progress.running = count as usize,
                DownloadStatus::Completed => progress.completed = count as usize,
                DownloadStatus::Failed => progress.failed = count as usize,
                DownloadStatus::Cancelled => progress.cancelled = count as usize,
            }
        }
        progress.total = progress.pending
            + progress.running
            + progress.completed
            + progress.failed
            + progress.cancelled;
        Ok(progress)
    }
}

/// Creates the `download_queue` table in the SQLite database.
pub async fn create_download_queue_table(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::query(
        r#"
    CREATE TABLE IF NOT EXISTS download_queue (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        manga_id INTEGER NOT NULL,
        file_path TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'Pending',
        progress INTEGER NOT NULL DEFAULT 0,
        downloaded_bytes INTEGER NOT NULL DEFAULT 0,
        total_bytes INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
        updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
        error_message TEXT,
        last_completed_chunk INTEGER NOT NULL DEFAULT -1,
        total_chunks INTEGER NOT NULL DEFAULT 1
    )"#,
    )
    .execute(pool)
    .await
    .map_err(|e| AppError::Migration(format!("failed to create download_queue table: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_download_status_variants() {
        assert_eq!(format!("{:?}", DownloadStatus::Pending), "Pending");
        assert_eq!(format!("{:?}", DownloadStatus::InProgress), "InProgress");
        assert_eq!(format!("{:?}", DownloadStatus::Completed), "Completed");
        assert_eq!(format!("{:?}", DownloadStatus::Failed), "Failed");
        assert_eq!(format!("{:?}", DownloadStatus::Cancelled), "Cancelled");
    }

    #[test]
    fn test_download_status_storage_round_trip() {
        for status in [
            DownloadStatus::Pending,
            DownloadStatus::InProgress,
            DownloadStatus::Completed,
            DownloadStatus::Failed,
            DownloadStatus::Cancelled,
        ] {
            assert_eq!(DownloadStatus::from_storage(status.as_storage()), status);
        }
        assert_eq!(DownloadStatus::from_storage("Bogus"), DownloadStatus::Pending);
    }

    #[test]
    fn test_download_item_defaults() {
        let item = DownloadItem::default();
        assert_eq!(item.status, DownloadStatus::Pending);
        assert_eq!(item.progress, 0);
        assert_eq!(item.downloaded_bytes, 0);
        assert_eq!(item.total_bytes, 0);
        assert_eq!(item.last_completed_chunk, -1);
        assert_eq!(item.total_chunks, 1);
    }

    #[test]
    fn test_download_progress_defaults() {
        let progress = DownloadProgress::default();
        assert_eq!(progress.total, 0);
        assert_eq!(progress.pending, 0);
        assert_eq!(progress.running, 0);
        assert_eq!(progress.completed, 0);
        assert_eq!(progress.failed, 0);
        assert_eq!(progress.cancelled, 0);
    }

    #[test]
    fn test_chunk_settings_defaults() {
        let settings = ChunkResumeSettings::default();
        assert_eq!(settings.chunk_size, 1024 * 1024);
        assert_eq!(settings.max_retries, 3);
        assert_eq!(settings.max_concurrent_chunks, 3);
    }

    #[test]
    fn test_chunk_count_for() {
        let settings = ChunkResumeSettings::default();
        // 3 MiB → 3 chunks
        assert_eq!(settings.chunk_count_for(3 * 1024 * 1024), 3);
        // 0 bytes → at least 1 chunk
        assert_eq!(settings.chunk_count_for(0), 1);
        // negative → 1 chunk
        assert_eq!(settings.chunk_count_for(-5), 1);
        // partial chunk rounds up
        assert_eq!(settings.chunk_count_for(1024 * 1024 + 1), 2);
    }

    #[test]
    fn test_resume_chunk_for() {
        let settings = ChunkResumeSettings::default();
        // Nothing downloaded → start from chunk 0
        assert_eq!(settings.resume_chunk_for(0), 0);
        // 2.5 chunks downloaded → resume at chunk 2 (0-indexed next incomplete)
        assert_eq!(settings.resume_chunk_for(2 * 1024 * 1024 + 512 * 1024), 2);
        // Exactly 3 chunks done → resume at 3
        assert_eq!(settings.resume_chunk_for(3 * 1024 * 1024), 3);
    }

    #[sqlx::test]
    async fn test_download_queue_sqlite_round_trip(pool: SqlitePool) {
        create_download_queue_table(&pool).await.unwrap();
        let repo = SqliteDownloadRepository::new(pool);

        let item = repo.create(42, "/tmp/manga/ch1.cbz".to_string()).await.unwrap();
        assert_eq!(item.manga_id, 42);
        assert_eq!(item.status, DownloadStatus::Pending);

        // chunk progress
        repo.update_chunk_progress(item.id, 2, 5, 2 * 1024 * 1024)
            .await
            .unwrap();
        let found = repo.find(item.id).await.unwrap().unwrap();
        assert_eq!(found.last_completed_chunk, 2);
        assert_eq!(found.total_chunks, 5);
        assert_eq!(found.downloaded_bytes, 2 * 1024 * 1024);
        assert_eq!(found.status, DownloadStatus::InProgress);

        // resumable includes InProgress downloads
        let resumable = repo.find_resumable().await.unwrap();
        assert_eq!(resumable.len(), 1);
        assert_eq!(resumable[0].id, item.id);

        // complete it → no longer resumable
        repo.update_status(
            item.id,
            DownloadStatus::Completed,
            100,
            5 * 1024 * 1024,
            5 * 1024 * 1024,
            None,
        )
        .await
        .unwrap();
        assert!(repo.find_resumable().await.unwrap().is_empty());

        let progress = repo.get_progress().await.unwrap();
        assert_eq!(progress.total, 1);
        assert_eq!(progress.completed, 1);

        // remove
        repo.remove(item.id).await.unwrap();
        assert!(repo.find(item.id).await.unwrap().is_none());
    }

    #[sqlx::test]
    async fn test_find_by_manga(pool: SqlitePool) {
        create_download_queue_table(&pool).await.unwrap();
        let repo = SqliteDownloadRepository::new(pool);

        repo.create(7, "/a.cbz".to_string()).await.unwrap();
        repo.create(7, "/b.cbz".to_string()).await.unwrap();
        repo.create(9, "/c.cbz".to_string()).await.unwrap();

        let for_7 = repo.find_by_manga(7).await.unwrap();
        assert_eq!(for_7.len(), 2);
        let for_9 = repo.find_by_manga(9).await.unwrap();
        assert_eq!(for_9.len(), 1);
    }
}
