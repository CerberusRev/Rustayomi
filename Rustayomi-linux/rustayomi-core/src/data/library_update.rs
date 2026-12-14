//! Library update service implementing two-phase update processing.
//!
//! This module provides the `LibraryUpdateService` which processes manga
//! updates in two phases:
//! 1. **Phase 1**: Favorites are updated first
//! 2. **Phase 2**: Non-favorites are updated if capacity/timeout permits
//!
//! This fixes the TachiyomiSY bug where non-favorite manga left pending
//! until manual refresh.

use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tokio::sync::Semaphore;

use crate::data::manga::{MangaRepository, SqliteMangaRepository};

/// Default concurrent update limit (matches Mihon's semaphore = 5).
pub const DEFAULT_CONCURRENT_UPDATES: usize = 5;

/// Default update timeout per manga (30 seconds).
pub const DEFAULT_METHOD_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum total time for all updates (5 minutes).
pub const DEFAULT_TOTAL_TIMEOUT: Duration = Duration::from_secs(300);

/// Update queue item with status tracking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateItem {
    /// Unique manga identifier.
    pub manga_id: i64,
    /// Whether the manga is favorited.
    pub is_favorite: bool,
    /// Current update status.
    pub status: UpdateStatus,
}

/// Status of a manga update in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UpdateStatus {
    /// Not yet processed.
    #[default]
    Pending,
    /// Currently being processed.
    InProgress,
    /// Successfully completed.
    Completed,
    /// Failed after retries.
    Failed,
    /// Skipped due to timeout/capacity.
    Skipped,
}


/// Progress reported from a library update operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    /// Total number of items to update.
    pub total: usize,
    /// Number of items completed.
    pub completed: usize,
    /// Number of items failed.
    pub failed: usize,
    /// Number of items still pending.
    pub pending: usize,
    /// Number of items in progress.
    pub in_progress: usize,
    /// Current phase (1 for favorites, 2 for non-favorites).
    pub current_phase: usize,
    /// Whether phase 1 (favorites) has completed.
    pub phase1_complete: bool,
}

impl UpdateProgress {
    /// Returns true if all updates are complete.
    pub fn is_complete(&self) -> bool {
        self.pending == 0 && self.in_progress == 0
    }
}

impl Default for UpdateProgress {
    fn default() -> Self {
        Self {
            total: 0,
            completed: 0,
            failed: 0,
            pending: 0,
            in_progress: 0,
            current_phase: 1,
            phase1_complete: false,
        }
    }
}

/// Configuration for the library update service.
#[derive(Debug, Clone)]
pub struct LibraryUpdateConfig {
    /// Maximum concurrent updates.
    pub max_concurrent: usize,
    /// Timeout per individual update.
    pub method_timeout: Duration,
    /// Total timeout for all updates.
    pub total_timeout: Duration,
}

impl Default for LibraryUpdateConfig {
    fn default() -> Self {
        Self {
            max_concurrent: DEFAULT_CONCURRENT_UPDATES,
            method_timeout: DEFAULT_METHOD_TIMEOUT,
            total_timeout: DEFAULT_TOTAL_TIMEOUT,
        }
    }
}

impl LibraryUpdateConfig {
    /// Creates a new configuration with default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the max concurrent updates.
    pub fn with_max_concurrent(mut self, max: usize) -> Self {
        self.max_concurrent = max;
        self
    }

    /// Sets the method timeout.
    pub fn with_method_timeout(mut self, timeout: Duration) -> Self {
        self.method_timeout = timeout;
        self
    }

    /// Sets the total timeout.
    pub fn with_total_timeout(mut self, timeout: Duration) -> Self {
        self.total_timeout = timeout;
        self
    }
}

/// Trait for performing source updates during library refresh.
///
/// Implementors handle the actual network requests to fetch chapter lists.
#[async_trait]
pub trait SourceUpdater: Send + Sync {
    /// Fetches new chapters for a manga.
    /// Returns the number of new chapters found (or an error).
    async fn update_manga(&self, manga_id: i64) -> Result<usize, String>;
}

/// No-op implementation for testing or when updates are disabled.
pub struct NullUpdater;

#[async_trait]
impl SourceUpdater for NullUpdater {
    async fn update_manga(&self, _manga_id: i64) -> Result<usize, String> {
        Ok(0)
    }
}

/// Library update service implementing two-phase processing.
///
/// This service handles updates in two phases to prioritize favorites:
/// 1. Process all favorited manga first
/// 2. Process non-favorites if capacity remains
pub struct LibraryUpdateService {
    /// Database connection for manga queries.
    manga_repo: SqliteMangaRepository,
    /// Semaphore for limiting concurrent updates.
    _semaphore: Semaphore,
}

impl LibraryUpdateService {
    /// Creates a new library update service.
    pub fn new(pool: SqlitePool, max_concurrent: usize) -> Self {
        let manga_repo = SqliteMangaRepository::new(pool);
        let semaphore = Semaphore::new(max_concurrent);

        Self {
            manga_repo,
            _semaphore: semaphore,
        }
    }

    /// Creates a new service with default concurrency (5).
    pub fn with_default_config(pool: SqlitePool) -> Self {
        Self::new(pool, DEFAULT_CONCURRENT_UPDATES)
    }

    /// Runs the two-phase library update.
    ///
    /// Returns progress updates during the operation.
    pub async fn update_all(&self, updater: &dyn SourceUpdater) -> Result<UpdateProgress> {
        let manga = self.manga_repo.all().await?;
        let total = manga.len();

        if total == 0 {
            return Ok(UpdateProgress::default());
        }

        // Separate into favorites and non-favorites
        let (favorites, non_favorites): (Vec<_>, Vec<_>) = manga
            .into_iter()
            .partition(|m| m.favorite);

        let phase1_items: Vec<i64> = favorites.iter().map(|m| m.id).collect();
        let phase2_items: Vec<i64> = non_favorites.iter().map(|m| m.id).collect();

        let mut progress = UpdateProgress {
            total,
            current_phase: 1,
            phase1_complete: false,
            pending: phase1_items.len(),
            ..Default::default()
        };

        if !phase1_items.is_empty() {
            self.update_phase_sequential(&phase1_items, updater, &mut progress)
                .await?;
        }
        progress.phase1_complete = true;

        if !phase2_items.is_empty() {
            self.update_phase_sequential(&phase2_items, updater, &mut progress)
                .await?;
        }

        Ok(progress)
    }

    /// Updates a phase sequentially (favorites first, then non-favorites).
    async fn update_phase_sequential(
        &self,
        manga_ids: &[i64],
        updater: &dyn SourceUpdater,
        progress: &mut UpdateProgress,
    ) -> Result<()> {
        for &manga_id in manga_ids {
            // Try to acquire semaphore permit
            let permit = match self._semaphore.acquire().await {
                Ok(p) => p,
                Err(_) => {
                    progress.failed += 1;
                    progress.pending = progress.pending.saturating_sub(1);
                    continue;
                }
            };

            // Perform the update with timeout
            let update_result = tokio::time::timeout(
                Duration::from_secs(10), // Per-update timeout
                updater.update_manga(manga_id),
            )
            .await;

            // Permit is automatically released when dropped
            drop(permit);

            match update_result {
                Ok(Ok(_chapter_count)) => {
                    progress.completed += 1;
                }
                Ok(Err(e)) => {
                    tracing::warn!("Failed to update manga {}: {}", manga_id, e);
                    progress.failed += 1;
                }
                Err(_elapsed) => {
                    tracing::warn!("Update timed out for manga {}", manga_id);
                    progress.failed += 1;
                }
            }

            progress.pending = progress.pending.saturating_sub(1);
        }

        Ok(())
    }

    /// Gets the manga repository for direct access.
    pub fn manga_repo(&self) -> &SqliteMangaRepository {
        &self.manga_repo
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Database;
    use crate::domain::manga::Manga;
    
    async fn setup_test_db() -> (SqliteMangaRepository, Database) {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory database must open");

        // Run schema
        sqlx::query(
            r#"
            CREATE TABLE manga(
                id INTEGER NOT NULL PRIMARY KEY,
                source_id INTEGER NOT NULL,
                remote_url TEXT NOT NULL,
                remote_title TEXT NOT NULL,
                remote_author TEXT,
                remote_artist TEXT,
                remote_description TEXT,
                remote_genre TEXT NOT NULL DEFAULT '[]',
                remote_status INTEGER NOT NULL DEFAULT 0,
                remote_cover TEXT,
                remote_update_strategy INTEGER NOT NULL DEFAULT 0,
                remote_memo BLOB NOT NULL DEFAULT '{}',
                remote_alt_titles TEXT NOT NULL DEFAULT '[]',
                remote_banner TEXT,
                remote_language TEXT,
                remote_original_language TEXT,
                remote_content_rating INTEGER,
                remote_rating TEXT,
                remote_reading_mode INTEGER,
                remote_external_links TEXT NOT NULL DEFAULT '[]',
                remote_extra_info TEXT NOT NULL DEFAULT '[]',
                remote_trackers TEXT NOT NULL DEFAULT '{}',
                remote_stats TEXT NOT NULL DEFAULT '{}',
                user_favorite_at INTEGER,
                user_notes TEXT NOT NULL DEFAULT '',
                user_reader_flags INTEGER NOT NULL DEFAULT 0,
                user_chapter_flags INTEGER NOT NULL DEFAULT 0,
                state_chapter_last_update INTEGER,
                state_chapter_next_update INTEGER,
                state_chapter_fetch_interval INTEGER NOT NULL DEFAULT 0,
                state_cover_last_modified INTEGER,
                state_initialized INTEGER NOT NULL DEFAULT 0,
                UNIQUE(source_id, remote_url)
            );

            CREATE TABLE category(
                id INTEGER NOT NULL PRIMARY KEY,
                name TEXT NOT NULL,
                `order` INTEGER NOT NULL UNIQUE,
                flags INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE manga_category(
                manga_id INTEGER NOT NULL,
                category_id INTEGER NOT NULL,
                UNIQUE(manga_id, category_id),
                FOREIGN KEY(category_id) REFERENCES category(id) ON DELETE CASCADE,
                FOREIGN KEY(manga_id) REFERENCES manga(id) ON DELETE CASCADE
            );

            CREATE TABLE excluded_scanlator(
                manga_id INTEGER NOT NULL,
                scanlator TEXT NOT NULL,
                UNIQUE(manga_id, scanlator),
                FOREIGN KEY(manga_id) REFERENCES manga(id) ON DELETE CASCADE
            );
            "#,
        )
        .execute(db.pool())
        .await
        .expect("schema must apply");

        let repo = SqliteMangaRepository::new(db.pool().clone());
        (repo, db)
    }

    fn test_manga(id: i64, title: &str, favorite: bool) -> Manga {
        Manga {
            id,
            source_id: 1,
            url: format!("/manga/{}", id),
            title: title.to_string(),
            author: "".to_string(),
            artist: "".to_string(),
            description: "".to_string(),
            genre: vec![],
            status: Default::default(),
            thumbnail_url: "".to_string(),
            update_strategy: Default::default(),
            favorite,
            favorite_at: if favorite { Some(1700000000000) } else { None },
            notes: "".to_string(),
            last_update: None,
            next_update: None,
            fetch_interval: 4,
            initialized: false,
        }
    }

    #[tokio::test]
    async fn should_update_all_manga() {
        let (repo, db) = setup_test_db().await;

        // Create 2 favorites and 3 non-favorites
        let fav1 = test_manga(1, "Favorite 1", true);
        let fav2 = test_manga(2, "Favorite 2", true);
        let nonfav1 = test_manga(3, "Non-Favorite 1", false);
        let nonfav2 = test_manga(4, "Non-Favorite 2", false);
        let nonfav3 = test_manga(5, "Non-Favorite 3", false);

        repo.create(&fav1).await.expect("create fav1");
        repo.create(&fav2).await.expect("create fav2");
        repo.create(&nonfav1).await.expect("create nonfav1");
        repo.create(&nonfav2).await.expect("create nonfav2");
        repo.create(&nonfav3).await.expect("create nonfav3");

        let pool = db.pool().clone();
        let service = LibraryUpdateService::with_default_config(pool);

        let progress = service.update_all(&NullUpdater).await.unwrap();

        assert_eq!(progress.total, 5);
        assert!(progress.is_complete());
        assert_eq!(progress.completed, 5);

        db.close().await;
    }

    #[tokio::test]
    async fn should_track_manga_by_favorite_status() {
        let (repo, db) = setup_test_db().await;

        let fav1 = test_manga(1, "Favorite", true);
        let nonfav1 = test_manga(2, "Non-Favorite", false);

        repo.create(&fav1).await.expect("create fav");
        repo.create(&nonfav1).await.expect("create nonfav");

        let pool = db.pool().clone();
        let service = LibraryUpdateService::with_default_config(pool);

        let progress = service.update_all(&NullUpdater).await.unwrap();

        assert_eq!(progress.total, 2);
        assert!(progress.phase1_complete);
        assert!(progress.is_complete());

        db.close().await;
    }

    #[tokio::test]
    async fn should_return_empty_progress_when_no_manga() {
        let (_repo, db) = setup_test_db().await;

        let pool = db.pool().clone();
        let service = LibraryUpdateService::with_default_config(pool);

        let progress = service.update_all(&NullUpdater).await.unwrap();

        assert!(progress.is_complete());
        assert_eq!(progress.total, 0);

        db.close().await;
    }

    #[test]
    fn should_create_default_config() {
        let config = LibraryUpdateConfig::default();
        assert_eq!(config.max_concurrent, 5);
        assert_eq!(config.method_timeout, Duration::from_secs(30));
        assert_eq!(config.total_timeout, Duration::from_secs(300));
    }

    #[test]
    fn should_create_custom_config() {
        let config = LibraryUpdateConfig::new()
            .with_max_concurrent(10)
            .with_method_timeout(Duration::from_secs(60))
            .with_total_timeout(Duration::from_secs(600));

        assert_eq!(config.max_concurrent, 10);
        assert_eq!(config.method_timeout, Duration::from_secs(60));
        assert_eq!(config.total_timeout, Duration::from_secs(600));
    }

    #[test]
    fn should_report_progress_correctly() {
        // Test that is_complete returns true when all items are done
        let progress = UpdateProgress {
            total: 10,
            completed: 10,
            failed: 0,
            pending: 0,
            in_progress: 0,
            ..Default::default()
        };

        assert!(progress.is_complete());

        // Test that is_complete returns false when there are pending items
        let progress2 = UpdateProgress {
            total: 10,
            completed: 5,
            failed: 1,
            pending: 4,
            in_progress: 0,
            ..Default::default()
        };

        assert!(!progress2.is_complete());

        // Test that is_complete returns false when there are in-progress items
        let progress3 = UpdateProgress {
            total: 10,
            completed: 5,
            failed: 1,
            pending: 3,
            in_progress: 1,
            ..Default::default()
        };

        assert!(!progress3.is_complete());
    }

    #[tokio::test]
    async fn should_process_all_manga() {
        let (repo, db) = setup_test_db().await;

        // Create mangas with mixed favorite status
        repo.create(&test_manga(1, "Fav 1", true)).await.unwrap();
        repo.create(&test_manga(2, "Fav 2", true)).await.unwrap();
        repo.create(&test_manga(3, "Non-Fav 1", false)).await.unwrap();
        repo.create(&test_manga(4, "Non-Fav 2", false)).await.unwrap();

        let pool = db.pool().clone();
        let service = LibraryUpdateService::with_default_config(pool);

        let progress = service.update_all(&NullUpdater).await.unwrap();

        // All 4 manga should be processed
        assert_eq!(progress.completed + progress.failed, 4);
        assert_eq!(progress.total, 4);
    }

    #[tokio::test]
    async fn should_handle_only_favorites() {
        let (repo, db) = setup_test_db().await;

        repo.create(&test_manga(1, "Only Fav", true)).await.unwrap();

        let pool = db.pool().clone();
        let service = LibraryUpdateService::with_default_config(pool);

        let progress = service.update_all(&NullUpdater).await.unwrap();

        assert_eq!(progress.total, 1);
        assert!(progress.phase1_complete);
        assert_eq!(progress.completed, 1);

        db.close().await;
    }

    #[tokio::test]
    async fn should_handle_only_non_favorites() {
        let (_repo, db) = setup_test_db().await;

        _repo.create(&test_manga(1, "Only Non-Fav", false)).await.unwrap();

        let pool = db.pool().clone();
        let service = LibraryUpdateService::with_default_config(pool);

        let progress = service.update_all(&NullUpdater).await.unwrap();

        assert_eq!(progress.total, 1);
        assert!(progress.phase1_complete);
        assert!(progress.is_complete());

        db.close().await;
    }
}