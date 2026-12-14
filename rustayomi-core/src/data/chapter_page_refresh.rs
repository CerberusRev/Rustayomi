//! Per-chapter page refresh tracking
//!
//! Tracks the refresh status of pages within a chapter, allowing a full
//! chapter refresh to re-fetch ALL failed pages at once rather than just
//! the current page. Phase 2 adds error classification and abort support.
//!
//! Based on .scratch/features/03-chapter-refresh.md

use async_trait::async_trait;
use sqlx::Row;
use sqlx::SqlitePool;
use std::collections::HashMap;

use crate::error::AppError;

/// Status of a page within a chapter refresh operation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageRefreshStatus {
    /// Page has not been attempted yet
    #[default]
    NotAttempted,
    /// Page is currently being refreshed
    InProgress,
    /// Page failed to load
    Failed,
    /// Page loaded successfully
    Succeeded,
}

impl PageRefreshStatus {
    /// Parse from the string stored in SQLite
    pub fn from_storage(s: &str) -> Self {
        match s {
            "InProgress" => Self::InProgress,
            "Failed" => Self::Failed,
            "Succeeded" => Self::Succeeded,
            _ => Self::NotAttempted,
        }
    }

    /// String stored in SQLite
    pub fn as_storage(&self) -> &'static str {
        match self {
            Self::NotAttempted => "NotAttempted",
            Self::InProgress => "InProgress",
            Self::Failed => "Failed",
            Self::Succeeded => "Succeeded",
        }
    }
}

/// Error classification for failed pages (Phase 2)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[derive(Default)]
pub enum RefreshErrorClass {
    /// Transient error, retryable (network timeout, 5xx)
    #[default]
    Transient,
    /// Permanent error, requires user action (4xx, invalid URL)
    Permanent,
}


/// A persisted page-refresh record
#[derive(Debug, Clone)]
pub struct ChapterPageRefresh {
    pub chapter_id: i64,
    pub page_number: i32,
    pub refresh_status: PageRefreshStatus,
    /// Unix seconds of the last attempt
    pub last_attempted_at: i64,
    pub error_message: Option<String>,
}

/// Tracks which pages in a chapter have failed and need refresh.
/// Phase 2: error classification and abort support.
#[derive(Debug, Clone, Default)]
pub struct ChapterPageTracker {
    /// Chapter ID
    pub chapter_id: i64,
    /// Map of page index -> refresh status
    pub page_statuses: HashMap<i32, PageRefreshStatus>,
    /// User's last read page position (preserved during refresh)
    pub last_page_read: i32,
    /// Whether a full refresh is in progress
    pub refresh_in_progress: bool,
    /// Error classifications per page (Phase 2)
    pub page_errors: HashMap<i32, RefreshErrorClass>,
    /// Error messages per page (Phase 2)
    pub page_error_messages: HashMap<i32, String>,
    /// Whether abort was requested (Phase 2)
    pub abort_requested: bool,
}

impl ChapterPageTracker {
    /// Create a new tracker for the given chapter
    pub fn new(chapter_id: i64, last_page_read: i32) -> Self {
        Self {
            chapter_id,
            page_statuses: HashMap::new(),
            last_page_read,
            refresh_in_progress: false,
            page_errors: HashMap::new(),
            page_error_messages: HashMap::new(),
            abort_requested: false,
        }
    }

    /// Get the status of a specific page
    pub fn get_page_status(&self, page_index: i32) -> PageRefreshStatus {
        self.page_statuses
            .get(&page_index)
            .copied()
            .unwrap_or(PageRefreshStatus::NotAttempted)
    }

    /// Mark a page as in progress
    pub fn mark_in_progress(&mut self, page_index: i32) {
        self.page_statuses.insert(page_index, PageRefreshStatus::InProgress);
        self.page_errors.remove(&page_index);
        self.page_error_messages.remove(&page_index);
    }

    /// Mark a page as succeeded
    pub fn mark_succeeded(&mut self, page_index: i32) {
        self.page_statuses.insert(page_index, PageRefreshStatus::Succeeded);
        self.page_errors.remove(&page_index);
        self.page_error_messages.remove(&page_index);
    }

    /// Mark a page as failed with error classification
    pub fn mark_failed(
        &mut self,
        page_index: i32,
        error_class: RefreshErrorClass,
        error_message: Option<String>,
    ) {
        self.page_statuses.insert(page_index, PageRefreshStatus::Failed);
        self.page_errors.insert(page_index, error_class);
        if let Some(msg) = error_message {
            self.page_error_messages.insert(page_index, msg);
        } else {
            self.page_error_messages.remove(&page_index);
        }
    }

    /// Get all page indices that are marked as Failed
    pub fn failed_pages(&self) -> Vec<i32> {
        let mut pages: Vec<i32> = self
            .page_statuses
            .iter()
            .filter(|(_, status)| **status == PageRefreshStatus::Failed)
            .map(|(page_idx, _)| *page_idx)
            .collect();
        pages.sort_unstable();
        pages
    }

    /// Count of succeeded pages
    pub fn succeeded_count(&self) -> usize {
        self.count_with_status(PageRefreshStatus::Succeeded)
    }

    /// Count of failed pages
    pub fn failed_count(&self) -> usize {
        self.count_with_status(PageRefreshStatus::Failed)
    }

    /// Count of pages currently being refreshed
    pub fn in_progress_count(&self) -> usize {
        self.count_with_status(PageRefreshStatus::InProgress)
    }

    fn count_with_status(&self, status: PageRefreshStatus) -> usize {
        self.page_statuses.values().filter(|s| **s == status).count()
    }

    /// Total number of tracked pages
    pub fn total_tracked(&self) -> usize {
        self.page_statuses.len()
    }

    /// Check if refresh is in progress
    pub fn is_refresh_in_progress(&self) -> bool {
        self.refresh_in_progress
    }

    /// Set refresh in progress
    pub fn set_refresh_in_progress(&mut self, in_progress: bool) {
        self.refresh_in_progress = in_progress;
        if !in_progress {
            self.abort_requested = false;
        }
    }

    /// Preserve the last page read position
    pub fn preserve_last_page_read(&mut self, last_page: i32) {
        self.last_page_read = last_page;
    }

    /// Request abort of the current refresh operation (Phase 2)
    pub fn request_abort(&mut self) {
        self.abort_requested = true;
    }

    /// Whether abort was requested (Phase 2)
    pub fn abort_requested(&self) -> bool {
        self.abort_requested
    }

    /// Get error classification for a page (defaults to Transient for untracked)
    pub fn get_error_classification(&self, page_index: i32) -> RefreshErrorClass {
        self.page_errors
            .get(&page_index)
            .copied()
            .unwrap_or(RefreshErrorClass::Transient)
    }

    /// Get error message for a page, if stored
    pub fn get_error_message(&self, page_index: i32) -> Option<&str> {
        self.page_error_messages.get(&page_index).map(String::as_str)
    }

    /// All failed pages with their error classifications (Phase 2)
    pub fn failed_pages_with_errors(&self) -> Vec<(i32, RefreshErrorClass)> {
        self.failed_pages()
            .into_iter()
            .map(|p| (p, self.get_error_classification(p)))
            .collect()
    }

    /// Retryable failed pages (transient errors only)
    pub fn retryable_pages(&self) -> Vec<i32> {
        self.failed_pages_with_errors()
            .into_iter()
            .filter(|(_, class)| *class == RefreshErrorClass::Transient)
            .map(|(page, _)| page)
            .collect()
    }

    /// Convert to string for serialization/debugging
    pub fn as_string(&self) -> String {
        format!(
            "ChapterPageTracker[chapter_id={}, last_page_read={}, refresh_in_progress={}, tracked_pages={}, succeeded={}, failed={}, abort_requested={}]",
            self.chapter_id,
            self.last_page_read,
            self.refresh_in_progress,
            self.total_tracked(),
            self.succeeded_count(),
            self.failed_count(),
            self.abort_requested
        )
    }
}

/// Repository trait for chapter page refresh state persistence
#[async_trait]
pub trait ChapterPageRefreshRepository: Send + Sync {
    /// Find all refresh statuses for a chapter
    async fn find_by_chapter(&self, chapter_id: i64) -> Result<Vec<ChapterPageRefresh>, AppError>;

    /// Find all failed pages for a chapter (the full-refresh worklist)
    async fn find_failed_pages(&self, chapter_id: i64) -> Result<Vec<i32>, AppError>;

    /// Update the status of a specific page
    async fn update_status(
        &self,
        chapter_id: i64,
        page_number: i32,
        status: PageRefreshStatus,
    ) -> Result<(), AppError>;

    /// Mark a page as failed with an error message
    async fn mark_failed(
        &self,
        chapter_id: i64,
        page_number: i32,
        error: String,
    ) -> Result<(), AppError>;

    /// Mark a page as succeeded
    async fn mark_succeeded(&self, chapter_id: i64, page_number: i32) -> Result<(), AppError>;

    /// Clear refresh state for a chapter (after successful refresh)
    async fn clear_refresh_state(&self, chapter_id: i64) -> Result<(), AppError>;
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn row_to_record(row: &sqlx::sqlite::SqliteRow) -> ChapterPageRefresh {
    let status: String = row.get("refresh_status");
    ChapterPageRefresh {
        chapter_id: row.get("chapter_id"),
        page_number: row.get("page_number"),
        refresh_status: PageRefreshStatus::from_storage(&status),
        last_attempted_at: row.get("last_attempted_at"),
        error_message: row.get("error_message"),
    }
}

/// Sqlite implementation of `ChapterPageRefreshRepository`
pub struct SqliteChapterPageRefreshRepository {
    pool: SqlitePool,
}

impl SqliteChapterPageRefreshRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ChapterPageRefreshRepository for SqliteChapterPageRefreshRepository {
    async fn find_by_chapter(&self, chapter_id: i64) -> Result<Vec<ChapterPageRefresh>, AppError> {
        let rows = sqlx::query(
            "SELECT chapter_id, page_number, refresh_status, last_attempted_at, error_message \
             FROM chapter_page_refresh WHERE chapter_id = ? ORDER BY page_number",
        )
        .bind(chapter_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(row_to_record).collect())
    }

    async fn find_failed_pages(&self, chapter_id: i64) -> Result<Vec<i32>, AppError> {
        let rows: Vec<(i32,)> =
            sqlx::query_as("SELECT page_number FROM chapter_page_refresh WHERE chapter_id = ? AND refresh_status = 'Failed' ORDER BY page_number")
                .bind(chapter_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|(p,)| p).collect())
    }

    async fn update_status(
        &self,
        chapter_id: i64,
        page_number: i32,
        status: PageRefreshStatus,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO chapter_page_refresh \
             (chapter_id, page_number, refresh_status, last_attempted_at, error_message) \
             VALUES (?, ?, ?, ?, NULL) \
             ON CONFLICT (chapter_id, page_number) \
             DO UPDATE SET refresh_status = excluded.refresh_status, \
                           last_attempted_at = excluded.last_attempted_at, \
                           error_message = NULL",
        )
        .bind(chapter_id)
        .bind(page_number)
        .bind(status.as_storage())
        .bind(now_secs())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn mark_failed(
        &self,
        chapter_id: i64,
        page_number: i32,
        error: String,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO chapter_page_refresh \
             (chapter_id, page_number, refresh_status, last_attempted_at, error_message) \
             VALUES (?, ?, 'Failed', ?, ?) \
             ON CONFLICT (chapter_id, page_number) \
             DO UPDATE SET refresh_status = 'Failed', \
                           last_attempted_at = excluded.last_attempted_at, \
                           error_message = excluded.error_message",
        )
        .bind(chapter_id)
        .bind(page_number)
        .bind(now_secs())
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn mark_succeeded(&self, chapter_id: i64, page_number: i32) -> Result<(), AppError> {
        self.update_status(chapter_id, page_number, PageRefreshStatus::Succeeded)
            .await
    }

    async fn clear_refresh_state(&self, chapter_id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM chapter_page_refresh WHERE chapter_id = ?")
            .bind(chapter_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// Creates the `chapter_page_refresh` table in the SQLite database.
pub async fn create_chapter_page_refresh_table(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::query(
        r#"
    CREATE TABLE IF NOT EXISTS chapter_page_refresh (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        chapter_id INTEGER NOT NULL,
        page_number INTEGER NOT NULL,
        refresh_status TEXT NOT NULL DEFAULT 'NotAttempted',
        last_attempted_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
        error_message TEXT,
        UNIQUE(chapter_id, page_number)
    )"#,
    )
    .execute(pool)
    .await
    .map_err(|e| {
        AppError::Migration(format!("failed to create chapter_page_refresh table: {e}"))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_page_refresh_status_variants() {
        assert_eq!(format!("{:?}", PageRefreshStatus::NotAttempted), "NotAttempted");
        assert_eq!(format!("{:?}", PageRefreshStatus::InProgress), "InProgress");
        assert_eq!(format!("{:?}", PageRefreshStatus::Failed), "Failed");
        assert_eq!(format!("{:?}", PageRefreshStatus::Succeeded), "Succeeded");
    }

    #[test]
    fn test_page_refresh_status_storage_round_trip() {
        for status in [
            PageRefreshStatus::NotAttempted,
            PageRefreshStatus::InProgress,
            PageRefreshStatus::Failed,
            PageRefreshStatus::Succeeded,
        ] {
            assert_eq!(PageRefreshStatus::from_storage(status.as_storage()), status);
        }
        assert_eq!(
            PageRefreshStatus::from_storage("Bogus"),
            PageRefreshStatus::NotAttempted
        );
    }

    #[test]
    fn test_chapter_page_tracker_new() {
        let tracker = ChapterPageTracker::new(42, 5);
        assert_eq!(tracker.chapter_id, 42);
        assert_eq!(tracker.last_page_read, 5);
        assert!(!tracker.refresh_in_progress);
        assert!(!tracker.abort_requested);
        assert!(tracker.page_statuses.is_empty());
    }

    #[test]
    fn test_chapter_page_tracker_operations() {
        let mut tracker = ChapterPageTracker::new(42, 5);

        assert!(tracker.failed_pages().is_empty());
        assert_eq!(tracker.succeeded_count(), 0);
        assert_eq!(tracker.failed_count(), 0);
        assert_eq!(tracker.total_tracked(), 0);

        tracker.mark_in_progress(1);
        tracker.mark_succeeded(2);
        tracker.mark_failed(3, RefreshErrorClass::Transient, Some("timeout".to_string()));

        assert_eq!(tracker.get_page_status(1), PageRefreshStatus::InProgress);
        assert_eq!(tracker.get_page_status(2), PageRefreshStatus::Succeeded);
        assert_eq!(tracker.get_page_status(3), PageRefreshStatus::Failed);
        // Untracked pages report NotAttempted
        assert_eq!(tracker.get_page_status(99), PageRefreshStatus::NotAttempted);

        let failed = tracker.failed_pages();
        assert_eq!(failed, vec![3]);

        assert_eq!(tracker.get_error_classification(3), RefreshErrorClass::Transient);
        assert_eq!(tracker.get_error_message(3), Some("timeout"));
        assert_eq!(tracker.get_error_message(2), None);

        assert_eq!(tracker.succeeded_count(), 1);
        assert_eq!(tracker.failed_count(), 1);
        assert_eq!(tracker.in_progress_count(), 1);
        assert_eq!(tracker.total_tracked(), 3);
    }

    #[test]
    fn test_mark_succeeded_clears_error() {
        let mut tracker = ChapterPageTracker::new(1, 0);
        tracker.mark_failed(4, RefreshErrorClass::Permanent, Some("404".to_string()));
        assert_eq!(tracker.get_error_message(4), Some("404"));

        tracker.mark_succeeded(4);
        assert_eq!(tracker.get_page_status(4), PageRefreshStatus::Succeeded);
        assert_eq!(tracker.get_error_message(4), None);
        assert_eq!(tracker.failed_count(), 0);
    }

    #[test]
    fn test_chapter_page_abort() {
        let mut tracker = ChapterPageTracker::new(42, 5);

        tracker.set_refresh_in_progress(true);
        assert!(tracker.is_refresh_in_progress());

        tracker.request_abort();
        assert!(tracker.abort_requested());

        // Finishing the refresh clears the abort flag
        tracker.set_refresh_in_progress(false);
        assert!(!tracker.abort_requested());
        assert!(!tracker.is_refresh_in_progress());
    }

    #[test]
    fn test_failed_pages_with_errors_and_retryable() {
        let mut tracker = ChapterPageTracker::new(42, 5);

        tracker.mark_failed(1, RefreshErrorClass::Transient, None);
        tracker.mark_failed(3, RefreshErrorClass::Permanent, None);

        let failed_with_errors = tracker.failed_pages_with_errors();
        assert_eq!(failed_with_errors.len(), 2);
        assert!(failed_with_errors.contains(&(1, RefreshErrorClass::Transient)));
        assert!(failed_with_errors.contains(&(3, RefreshErrorClass::Permanent)));

        // Only transient errors are retryable
        assert_eq!(tracker.retryable_pages(), vec![1]);
    }

    #[test]
    fn test_position_preservation() {
        let mut tracker = ChapterPageTracker::new(42, 5);
        tracker.preserve_last_page_read(10);
        assert_eq!(tracker.last_page_read, 10);
    }

    #[test]
    fn test_error_classes() {
        assert_eq!(format!("{:?}", RefreshErrorClass::Transient), "Transient");
        assert_eq!(format!("{:?}", RefreshErrorClass::Permanent), "Permanent");
        // Default classification is Transient
        assert_eq!(RefreshErrorClass::default(), RefreshErrorClass::Transient);
    }

    #[test]
    fn test_as_string_contains_key_fields() {
        let tracker = ChapterPageTracker::new(42, 5);
        let s = tracker.as_string();
        assert!(s.contains("42"));
        assert!(s.contains("5"));
        assert!(s.contains("tracked_pages"));
    }

    #[sqlx::test]
    async fn test_page_refresh_sqlite_round_trip(pool: SqlitePool) {
        create_chapter_page_refresh_table(&pool).await.unwrap();
        let repo = SqliteChapterPageRefreshRepository::new(pool);

        // Mark pages
        repo.update_status(10, 0, PageRefreshStatus::InProgress).await.unwrap();
        repo.mark_succeeded(10, 0).await.unwrap();
        repo.mark_failed(10, 1, "timeout".to_string()).await.unwrap();
        repo.update_status(10, 2, PageRefreshStatus::Succeeded).await.unwrap();

        let records = repo.find_by_chapter(10).await.unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].refresh_status, PageRefreshStatus::Succeeded);
        assert_eq!(records[1].refresh_status, PageRefreshStatus::Failed);
        assert_eq!(records[1].error_message.as_deref(), Some("timeout"));
        assert_eq!(records[2].refresh_status, PageRefreshStatus::Succeeded);

        // Full-refresh worklist: failed pages only
        let failed = repo.find_failed_pages(10).await.unwrap();
        assert_eq!(failed, vec![1]);

        // Upsert conflict path: failed → succeeded overwrites status and error
        repo.mark_succeeded(10, 1).await.unwrap();
        let failed_after = repo.find_failed_pages(10).await.unwrap();
        assert!(failed_after.is_empty());

        // Clear state
        repo.clear_refresh_state(10).await.unwrap();
        assert!(repo.find_by_chapter(10).await.unwrap().is_empty());
    }
}
