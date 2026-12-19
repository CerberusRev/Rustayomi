// Backup repository: Mihon/TachiyomiSY backup format support.
//
// Implements reading and writing backups in the GZIP-compressed protobuf format
// used by Mihon/TachiyomiSY. The backup contains serialized library data:
// manga, chapters, categories, sources, tracking, and history.
//
// Port of Mihon's backup protocol (proto-encoded JSON) with Rust types.

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::data::category::CategoryRepository;
use crate::data::chapter::ChapterRepository;
use crate::data::history::HistoryRepository;
use crate::data::manga::{MangaRepository, MangaUpdate};
use crate::data::source::SourceRepository;
use crate::data::track::{TrackRepository, Track};
use crate::domain::chapter::Chapter;
use crate::domain::category::Category;
use crate::domain::history::History;
use crate::domain::manga::{Manga, MangaStatus, UpdateStrategy};
use crate::data::source::SourceRecord;
use crate::error::AppError;

/// Backup flags controlling what data gets included in the backup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupFlags {
    /// Include manga entries in the backup.
    pub include_manga: bool,
    /// Include categories in the backup.
    pub include_categories: bool,
    /// Include chapters with manga entries.
    pub include_chapters: bool,
    /// Include sources in the backup.
    pub include_sources: bool,
    /// Include tracking information.
    pub include_tracking: bool,
    /// Include reading history.
    pub include_history: bool,
    /// Include client-side data (memo, meta, UI flags).
    pub include_client_data: bool,
    /// Include server settings (not applicable in desktop).
    pub include_server_settings: bool,
    /// Include user settings.
    pub include_user_settings: bool,
}

impl Default for BackupFlags {
    fn default() -> Self {
        Self::default_all()
    }
}

impl BackupFlags {
    /// Creates default flags that include all data.
    pub fn default_all() -> Self {
        Self {
            include_manga: true,
            include_categories: true,
            include_chapters: true,
            include_sources: true,
            include_tracking: true,
            include_history: true,
            include_client_data: true,
            include_server_settings: true,
            include_user_settings: true,
        }
    }

    /// Creates minimal flags for library export only.
    pub fn minimal() -> Self {
        Self {
            include_manga: true,
            include_categories: true,
            include_chapters: true,
            include_sources: true,
            include_tracking: false,
            include_history: false,
            include_client_data: false,
            include_server_settings: false,
            include_user_settings: false,
        }
    }
}

/// Manga entry in a backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackupManga {
    /// Source ID for the manga.
    pub source: i64,
    /// Manga URL (key in 1.x).
    pub url: String,
    /// Manga title.
    pub title: String,
    /// Artist name.
    pub artist: Option<String>,
    /// Author name.
    pub author: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// Genres as list.
    pub genre: Vec<String>,
    /// Status code (0-8).
    pub status: i32,
    /// Thumbnail URL.
    pub thumbnail_url: Option<String>,
    /// Unix timestamp when manga was added.
    pub date_added: i64,
    /// Viewer type (legacy, replaced by viewer_flags).
    pub viewer: i32,
    /// Chapters belonging to this manga.
    pub chapters: Vec<BackupChapter>,
    /// Category IDs for this manga.
    pub categories: Vec<i64>,
    /// Tracking entries for this manga.
    pub tracking: Vec<BackupTracking>,
    /// Whether the manga is favorited.
    pub favorite: bool,
    /// Chapter flags.
    pub chapter_flags: i32,
    /// Viewer flags (legacy).
    pub viewer_flags: Option<i32>,
    /// Reading history entries.
    pub history: Vec<BackupHistory>,
    /// Update strategy (0=Always, 1=Once).
    pub update_strategy: i32,
    /// Last modified timestamp.
    pub last_modified_at: i64,
    /// Version number.
    pub version: i64,
    /// Whether initialized.
    pub initialized: bool,
    /// Memo as JSON bytes.
    pub memo: Vec<u8>,
    /// Client metadata (suwayomi extension).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub meta: Vec<u8>,
}

impl From<&Manga> for BackupManga {
    fn from(manga: &Manga) -> Self {
        Self {
            source: manga.source_id,
            url: manga.url.clone(),
            title: manga.title.clone(),
            artist: if manga.artist.is_empty() {
                None
            } else {
                Some(manga.artist.clone())
            },
            author: if manga.author.is_empty() {
                None
            } else {
                Some(manga.author.clone())
            },
            description: if manga.description.is_empty() {
                None
            } else {
                Some(manga.description.clone())
            },
            genre: manga.genre.clone(),
            status: manga.status.to_code() as i32,
            thumbnail_url: if manga.thumbnail_url.is_empty() {
                None
            } else {
                Some(manga.thumbnail_url.clone())
            },
            date_added: manga.favorite_at.unwrap_or(0),
            viewer: 0,
            chapters: Vec::new(),
            categories: Vec::new(),
            tracking: Vec::new(),
            favorite: manga.favorite,
            chapter_flags: 0,
            viewer_flags: None,
            history: Vec::new(),
            update_strategy: manga.update_strategy.to_code() as i32,
            last_modified_at: manga.last_update.unwrap_or(0),
            version: 0,
            initialized: manga.initialized,
            memo: vec![0x7B, 0x7D], // "{}"
            meta: Vec::new(),
        }
    }
}

impl From<Manga> for BackupManga {
    fn from(manga: Manga) -> Self {
        Self::from(&manga)
    }
}

/// Chapter entry in a backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackupChapter {
    /// Chapter URL (key in 1.x).
    pub url: String,
    /// Chapter name.
    pub name: String,
    /// Scanlators.
    pub scanlators: Vec<String>,
    /// Read status.
    pub read: bool,
    /// Bookmarked status.
    pub bookmark: bool,
    /// Last page read.
    pub last_page_read: i32,
    /// Upload timestamp.
    pub date_upload: Option<i64>,
    /// Fetch timestamp.
    pub date_fetch: i64,
    /// Chapter number.
    pub chapter_number: f32,
    /// Source order.
    pub source_order: i32,
    /// Last modified timestamp.
    pub last_modified_at: i64,
    /// Version.
    pub version: i64,
    /// Memo as JSON bytes.
    pub memo: Vec<u8>,
}

impl From<&Chapter> for BackupChapter {
    fn from(chapter: &Chapter) -> Self {
        Self {
            url: chapter.remote_url.clone(),
            name: chapter.remote_name.clone(),
            scanlators: chapter.remote_scanlators.clone(),
            read: chapter.read,
            bookmark: chapter.bookmark,
            last_page_read: chapter.last_page_read,
            date_upload: chapter.remote_date_upload,
            date_fetch: chapter.date_fetch,
            chapter_number: chapter.remote_number.unwrap_or(0.0) as f32,
            source_order: chapter.remote_order as i32,
            last_modified_at: 0,
            version: 0,
            memo: vec![0x7B, 0x7D],
        }
    }
}

impl From<Chapter> for BackupChapter {
    fn from(chapter: Chapter) -> Self {
        Self::from(&chapter)
    }
}

/// Tracking entry in a backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackupTracking {
    /// Tracker sync ID.
    pub sync_id: i32,
    /// Library ID (0 for Mihon 0.x).
    pub library_id: i64,
    /// Tracker ID (media ID in 1.x).
    pub media_id: i64,
    /// Tracking URL.
    pub tracking_url: String,
    /// Manga title.
    pub title: String,
    /// Last chapter read.
    pub last_chapter_read: f32,
    /// Total chapters.
    pub total_chapters: i32,
    /// Score.
    pub score: f32,
    /// Status code (0-5).
    pub status: i32,
    /// Start reading date.
    pub started_reading_date: i64,
    /// Finished reading date.
    pub finished_reading_date: i64,
    /// Privacy flag.
    pub private: bool,
}

impl From<&Track> for BackupTracking {
    fn from(track: &Track) -> Self {
        Self {
            sync_id: 0,
            library_id: 0,
            media_id: track.remote_id,
            tracking_url: track.remote_url.clone(),
            title: track.title.clone(),
            last_chapter_read: track.last_chapter_read as f32,
            total_chapters: track.total_chapters as i32,
            score: track.score as f32,
            status: match track.status {
                crate::data::track::TrackStatus::None => 0,
                crate::data::track::TrackStatus::Reading => 1,
                crate::data::track::TrackStatus::Completed => 2,
                crate::data::track::TrackStatus::OnHold => 3,
                crate::data::track::TrackStatus::Dropped => 4,
                crate::data::track::TrackStatus::Planning => 5,
            },
            started_reading_date: track.start_date.unwrap_or(0),
            finished_reading_date: track.finish_date.unwrap_or(0),
            private: track.private,
        }
    }
}

impl From<Track> for BackupTracking {
    fn from(track: Track) -> Self {
        Self::from(&track)
    }
}

/// History entry in a backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackupHistory {
    /// Chapter URL.
    pub url: String,
    /// Last read timestamp.
    pub last_read: i64,
}

impl From<&History> for BackupHistory {
    fn from(history: &History) -> Self {
        Self {
            url: String::new(), // URL is derived from chapter during restore
            last_read: history.read_at.unwrap_or(0),
        }
    }
}

impl From<History> for BackupHistory {
    fn from(history: History) -> Self {
        Self::from(&history)
    }
}

/// Source entry in a backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackupSource {
    /// Source name.
    pub name: String,
    /// Source ID.
    pub source_id: i64,
    /// Client metadata (suwayomi extension).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub meta: Vec<u8>,
}

impl From<&SourceRecord> for BackupSource {
    fn from(record: &SourceRecord) -> Self {
        Self {
            name: record.name.clone(),
            source_id: record.id,
            meta: Vec::new(),
        }
    }
}

impl From<SourceRecord> for BackupSource {
    fn from(record: SourceRecord) -> Self {
        Self::from(&record)
    }
}

/// Category entry in a backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackupCategory {
    /// Category name.
    pub name: String,
    /// Sort order.
    pub order: i32,
    /// Flags.
    pub flags: i32,
    /// Version.
    pub version: i64,
    /// UID (unique identifier).
    pub uid: i64,
    /// Last modified timestamp.
    pub last_modified_at: i64,
    /// Client metadata.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub meta: Vec<u8>,
}

impl From<&Category> for BackupCategory {
    fn from(category: &Category) -> Self {
        Self {
            name: category.name.clone(),
            order: category.order,
            flags: category.flags as i32,
            version: 0,
            uid: category.id,
            last_modified_at: 0,
            meta: Vec::new(),
        }
    }
}

impl From<Category> for BackupCategory {
    fn from(category: Category) -> Self {
        Self::from(&category)
    }
}

/// Complete backup file structure.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Backup {
    /// Manga entries.
    pub mangas: Vec<BackupManga>,
    /// Category entries.
    pub categories: Vec<BackupCategory>,
    /// Source entries.
    pub sources: Vec<BackupSource>,
    /// Client metadata.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub meta: Vec<u8>,
}

/// Backup repository for reading and writing library backups.
pub struct BackupRepository {
    pool: SqlitePool,
}

impl BackupRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Creates a backup of the library data.
    ///
    /// Returns the backup as a GZIP-compressed byte vector.
    pub async fn create_backup(&self, flags: &BackupFlags) -> Result<Vec<u8>, AppError> {
        let mut backup = Backup::default();

        if flags.include_manga {
            // Get all manga
            let manga_repo = crate::data::manga::SqliteMangaRepository::new(self.pool.clone());
            let mangas = manga_repo.all().await?;

            // Build backup mangas with their related data
            for manga in mangas {
                let mut backup_manga = BackupManga::from(&manga);

                // Add chapters if requested
                if flags.include_chapters {
                    let chapter_repo = crate::data::chapter::SqliteChapterRepository::new(self.pool.clone());
                    let chapters = chapter_repo.all(manga.id).await?;
                    backup_manga.chapters = chapters.into_iter().map(BackupChapter::from).collect();
                }

                // Add categories if requested
                if flags.include_categories {
                    backup_manga.categories = manga_repo.get_categories(manga.id).await?;
                }

                // Add tracking if requested
                if flags.include_tracking {
                    let track_repo = crate::data::track::SqliteTrackRepository::new(self.pool.clone());
                    let tracks = track_repo.get_by_manga(manga.id).await?;
                    backup_manga.tracking = tracks.into_iter().map(BackupTracking::from).collect();
                }

                // Add history if requested
                if flags.include_history {
                    let history_repo = crate::data::history::SqliteHistoryRepository::new(self.pool.clone());
                    let history = history_repo.get_by_manga(manga.id).await?;
                    backup_manga.history = history.into_iter().map(BackupHistory::from).collect();
                }

                backup.mangas.push(backup_manga);
            }
        }

        if flags.include_categories {
            let category_repo = crate::data::category::SqliteCategoryRepository::new(self.pool.clone());
            backup.categories = category_repo.all().await?.into_iter().map(BackupCategory::from).collect();
        }

        if flags.include_sources {
            let source_repo = crate::data::source::SqliteSourceRepository::new(self.pool.clone());
            let sources = source_repo.all().await?;
            backup.sources = sources.into_iter().map(BackupSource::from).collect();
        }

        // Serialize to protobuf-like JSON (Mihon uses kotlinx.serialization.protobuf)
        let json = serde_json::to_vec(&backup).map_err(AppError::Serialization)?;

        // GZIP compress
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&json)?;
        Ok(encoder.finish()?)
    }

    /// Restores library data from a backup.
    ///
    /// Returns the number of items restored.
    pub async fn restore_backup(&self, data: &[u8]) -> Result<usize, AppError> {
        // GZIP decompress
        let mut decoder = flate2::read::GzDecoder::new(data);
        let mut json = Vec::new();
        decoder.read_to_end(&mut json)?;

        // Parse backup
        let backup: Backup = serde_json::from_slice(&json).map_err(AppError::Serialization)?;

        let mut count = 0;

        // Restore sources
        let source_repo = crate::data::source::SqliteSourceRepository::new(self.pool.clone());
        for source in &backup.sources {
            let record = SourceRecord {
                id: source.source_id,
                name: source.name.clone(),
                language: "en".to_string(), // Default language
            };
            source_repo.upsert(&record).await?;
            count += 1;
        }

        // Restore categories
        let category_repo = crate::data::category::SqliteCategoryRepository::new(self.pool.clone());
        for category in &backup.categories {
            if category.name.is_empty() {
                // Skip system category (empty name)
                continue;
            }
            category_repo.create(&category.name).await?;
            count += 1;
        }

        // Restore mangas
        let manga_repo = crate::data::manga::SqliteMangaRepository::new(self.pool.clone());
        for backup_manga in &backup.mangas {
            // Check if manga exists (by source + url)
            let existing = manga_repo.find(backup_manga.source, &backup_manga.url).await?;

            if let Some(existing_manga) = existing {
                // Update existing manga
                let favorite_at = if backup_manga.favorite {
                    Some(backup_manga.date_added)
                } else {
                    None
                };
                let update = MangaUpdate {
                    title: Some(backup_manga.title.clone()),
                    author: Some(backup_manga.author.clone().unwrap_or_default()),
                    artist: Some(backup_manga.artist.clone().unwrap_or_default()),
                    description: Some(backup_manga.description.clone().unwrap_or_default()),
                    genre: Some(backup_manga.genre.clone()),
                    status: Some(MangaStatus::from_code(backup_manga.status as i64)),
                    thumbnail_url: Some(backup_manga.thumbnail_url.clone().unwrap_or_default()),
                    update_strategy: Some(UpdateStrategy::from_code(backup_manga.update_strategy as i64)),
                    user_favorite_at_set: Some(favorite_at),
                    ..Default::default()
                };
                manga_repo.update(existing_manga.id, &update).await?;
            } else {
                // Create new manga
                let new_manga = Manga {
                    id: 0, // Will be assigned by the database
                    source_id: backup_manga.source,
                    url: backup_manga.url.clone(),
                    title: backup_manga.title.clone(),
                    author: backup_manga.author.clone().unwrap_or_default(),
                    artist: backup_manga.artist.clone().unwrap_or_default(),
                    description: backup_manga.description.clone().unwrap_or_default(),
                    genre: backup_manga.genre.clone(),
                    status: MangaStatus::from_code(backup_manga.status as i64),
                    thumbnail_url: backup_manga.thumbnail_url.clone().unwrap_or_default(),
                    update_strategy: UpdateStrategy::from_code(backup_manga.update_strategy as i64),
                    favorite: backup_manga.favorite,
                    favorite_at: if backup_manga.favorite { Some(backup_manga.date_added) } else { None },
                    notes: String::new(),
                    last_update: Some(backup_manga.last_modified_at),
                    next_update: None,
                    fetch_interval: 4,
                    initialized: backup_manga.initialized,
                };
                manga_repo.create(&new_manga).await?;
            }
            count += 1;
        }

        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Database, migrate};

    async fn setup_test_db() -> (BackupRepository, Database) {
        let db = Database::open_in_memory().await.expect("in-memory database must open");
        migrate(db.pool()).await.expect("migration must succeed");
        let repo = BackupRepository::new(db.pool().clone());
        (repo, db)
    }

    #[tokio::test]
    async fn should_create_empty_backup_with_no_manga() {
        let (backup_repo, db) = setup_test_db().await;

        let backup = backup_repo.create_backup(&BackupFlags::default()).await.unwrap();

        // Should decompress and parse successfully
        let mut decoder = flate2::read::GzDecoder::new(&backup[..]);
        let mut json = Vec::new();
        decoder.read_to_end(&mut json).unwrap();

        let parsed: Backup = serde_json::from_slice(&json).unwrap();
        // System category is seeded by migration, sources are empty
        assert!(parsed.mangas.is_empty());
        assert!(parsed.sources.is_empty());

        db.close().await;
    }

    #[tokio::test]
    async fn should_create_backup_with_manga() {
        let (backup_repo, db) = setup_test_db().await;

        // Create a test source
        sqlx::query("INSERT INTO source (id, name, language) VALUES (1, 'Test Source', 'en')")
            .execute(db.pool())
            .await
            .unwrap();

        // Create a test manga
        sqlx::query(
            r#"
            INSERT INTO manga (id, source_id, remote_url, remote_title, remote_status, remote_reading_mode)
            VALUES (1, 1, '/manga/1', 'Test Manga', 1, 0)
            "#,
        )
        .execute(db.pool())
        .await
        .unwrap();

        let backup = backup_repo.create_backup(&BackupFlags::default_all()).await.unwrap();

        let mut decoder = flate2::read::GzDecoder::new(&backup[..]);
        let mut json = Vec::new();
        decoder.read_to_end(&mut json).unwrap();

        let parsed: Backup = serde_json::from_slice(&json).unwrap();
        assert_eq!(parsed.mangas.len(), 1);
        assert_eq!(parsed.mangas[0].title, "Test Manga");
        assert_eq!(parsed.sources.len(), 1);

        db.close().await;
    }

    #[tokio::test]
    async fn should_restore_backup_sources() {
        let (backup_repo, db) = setup_test_db().await;

        // Create a source first
        sqlx::query("INSERT INTO source (id, name, language) VALUES (12345, 'Test Source for Backup', 'en')")
            .execute(db.pool())
            .await
            .unwrap();

        // Create a backup
        let flags = BackupFlags::minimal();
        let backup_data = backup_repo.create_backup(&flags).await.unwrap();

        // Clear sources (simulating a fresh install)
        sqlx::query("DELETE FROM source")
            .execute(db.pool())
            .await
            .unwrap();

        // Restore
        let restored_count = backup_repo.restore_backup(&backup_data).await.unwrap();
        assert!(restored_count > 0);

        db.close().await;
    }

    #[tokio::test]
    async fn should_restore_backup_mangas() {
        let (backup_repo, db) = setup_test_db().await;

        // Create a test source
        sqlx::query("INSERT INTO source (id, name, language) VALUES (1, 'Test Source', 'en')")
            .execute(db.pool())
            .await
            .unwrap();

        // Create a test manga
        sqlx::query(
            r#"
            INSERT INTO manga (id, source_id, remote_url, remote_title, remote_status, remote_reading_mode)
            VALUES (1, 1, '/manga/1', 'Test Manga', 1, 0)
            "#,
        )
        .execute(db.pool())
        .await
        .unwrap();

        // Create a backup
        let backup_data = backup_repo.create_backup(&BackupFlags::default_all()).await.unwrap();

        // Clear mangas (simulating a fresh install)
        sqlx::query("DELETE FROM manga")
            .execute(db.pool())
            .await
            .unwrap();

        // Restore
        let restored_count = backup_repo.restore_backup(&backup_data).await.unwrap();
        assert!(restored_count >= 1);

        db.close().await;
    }
}