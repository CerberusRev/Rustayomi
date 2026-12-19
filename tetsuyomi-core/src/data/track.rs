//Track repository: tracker service configuration and sync state.
//
//Port of Mihon's `MangaTrack` data class with sqlx 0.9 positional bind parameters.
//
//The `manga_track` table stores per-source tracker metadata (e.g., MyAnimeList,
//MangaUpdates) for manga entries, including read progress and status.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::error::AppError;

/// Track status code, stored in `manga_track.status` column.
///
/// Matches Mihon's `TrackerStatus` enum (0-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TrackStatus {
    #[default]
    None, // Not tracking
    Reading,
    Completed,
    OnHold,
    Dropped,
    Planning,
}

impl TrackStatus {
    /// Convert to integer code for database storage.
    pub fn to_code(self) -> i64 {
        match self {
            TrackStatus::None => 0,
            TrackStatus::Reading => 1,
            TrackStatus::Completed => 2,
            TrackStatus::OnHold => 3,
            TrackStatus::Dropped => 4,
            TrackStatus::Planning => 5,
        }
    }

    /// Convert from integer code. Unknown values fall back to `None`.
    pub fn from_code(code: i64) -> Self {
        match code {
            1 => TrackStatus::Reading,
            2 => TrackStatus::Completed,
            3 => TrackStatus::OnHold,
            4 => TrackStatus::Dropped,
            5 => TrackStatus::Planning,
            _ => TrackStatus::None,
        }
    }
}

/// A track entry for a manga with a specific tracker service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    pub manga_id: i64,
    pub tracker_id: i64,
    pub remote_id: i64,
    pub remote_url: String,
    pub library_id: Option<i64>,
    pub title: String,
    pub last_chapter_read: f64,
    pub total_chapters: i64,
    pub status: TrackStatus,
    pub score: f64,
    pub start_date: Option<i64>,
    pub finish_date: Option<i64>,
    pub private: bool,
}

impl Track {
    pub fn new(manga_id: i64, tracker_id: i64, remote_id: i64) -> Self {
        Self {
            id: 0,
            manga_id,
            tracker_id,
            remote_id,
            remote_url: String::new(),
            library_id: None,
            title: String::new(),
            last_chapter_read: 0.0,
            total_chapters: 0,
            status: TrackStatus::None,
            score: 0.0,
            start_date: None,
            finish_date: None,
            private: false,
        }
    }
}

/// A tracker service (e.g., MyAnimeList, MangaUpdates).
///
/// Stored separately from track entries; used for lookups and UI display.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tracker {
    pub id: i64,
    pub name: String,
    pub icon_url: Option<String>,
    pub lang_identifier: String,
    pub has_ongoing_status: bool,
    pub has_completed_status: bool,
    pub has_on_hold_status: bool,
    pub has_dropped_status: bool,
    pub has_planning_status: bool,
    pub has_search: bool,
    pub search_url: Option<String>,
    pub url_is_mal_id: bool,
}

impl Tracker {
    pub fn new(id: i64, name: &str) -> Self {
        Self {
            id,
            name: name.to_string(),
            icon_url: None,
            lang_identifier: String::new(),
            has_ongoing_status: true,
            has_completed_status: true,
            has_on_hold_status: true,
            has_dropped_status: true,
            has_planning_status: true,
            has_search: false,
            search_url: None,
            url_is_mal_id: true,
        }
    }
}

/// Trait for track operations.
#[async_trait]
pub trait TrackRepository: Send + Sync {
    /// Gets all tracks for a manga.
    async fn get_by_manga(&self, manga_id: i64) -> Result<Vec<Track>, AppError>;

    /// Gets a specific track by id.
    async fn find(&self, id: i64) -> Result<Option<Track>, AppError>;

    /// Creates a new track entry. Returns the assigned id.
    async fn create(&self, track: &Track) -> Result<i64, AppError>;

    /// Updates an existing track. Returns true if any row was modified.
    async fn update(&self, id: i64, track: &Track) -> Result<bool, AppError>;

    /// Deletes all tracks for a manga.
    async fn delete_all(&self, manga_id: i64) -> Result<(), AppError>;

    /// Deletes a specific track. Returns true if a row was deleted.
    async fn delete(&self, id: i64) -> Result<bool, AppError>;

    /// Gets tracks for multiple manga (for sync operations).
    async fn get_by_manga_ids(&self, manga_ids: &[i64]) -> Result<Vec<Track>, AppError>;

    /// Resets the read progress for a track.
    async fn reset_read_progress(&self, id: i64) -> Result<bool, AppError>;
}

/// Sqlite implementation of `TrackRepository`.
pub struct SqliteTrackRepository {
    pool: SqlitePool,
}

impl SqliteTrackRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TrackRepository for SqliteTrackRepository {
    async fn get_by_manga(&self, manga_id: i64) -> Result<Vec<Track>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT
                id, manga_id, tracker_id, remote_id, remote_url, library_id,
                title, last_chapter_read, total_chapters, status, score,
                start_date, finish_date, private
            FROM manga_track
            WHERE manga_id = ?
            "#,
        )
        .bind(manga_id)
        .fetch_all(&self.pool)
        .await?;

        let tracks = rows
            .into_iter()
            .map(|row| {
                Ok::<Track, sqlx::Error>(Track {
                    id: row.get::<i64, _>("id"),
                    manga_id: row.get::<i64, _>("manga_id"),
                    tracker_id: row.get::<i64, _>("tracker_id"),
                    remote_id: row.get::<i64, _>("remote_id"),
                    remote_url: row.get::<String, _>("remote_url"),
                    library_id: row.get::<Option<i64>, _>("library_id"),
                    title: row.get::<String, _>("title"),
                    last_chapter_read: row.get::<f64, _>("last_chapter_read"),
                    total_chapters: row.get::<i64, _>("total_chapters"),
                    status: TrackStatus::from_code(row.get::<i64, _>("status")),
                    score: row.get::<f64, _>("score"),
                    start_date: row.get::<Option<i64>, _>("start_date"),
                    finish_date: row.get::<Option<i64>, _>("finish_date"),
                    private: row.get::<i64, _>("private") != 0,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(tracks)
    }

    async fn find(&self, id: i64) -> Result<Option<Track>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT
                id, manga_id, tracker_id, remote_id, remote_url, library_id,
                title, last_chapter_read, total_chapters, status, score,
                start_date, finish_date, private
            FROM manga_track
            WHERE id = ?
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        Ok(Some(Track {
            id: row.get::<i64, _>("id"),
            manga_id: row.get::<i64, _>("manga_id"),
            tracker_id: row.get::<i64, _>("tracker_id"),
            remote_id: row.get::<i64, _>("remote_id"),
            remote_url: row.get::<String, _>("remote_url"),
            library_id: row.get::<Option<i64>, _>("library_id"),
            title: row.get::<String, _>("title"),
            last_chapter_read: row.get::<f64, _>("last_chapter_read"),
            total_chapters: row.get::<i64, _>("total_chapters"),
            status: TrackStatus::from_code(row.get::<i64, _>("status")),
            score: row.get::<f64, _>("score"),
            start_date: row.get::<Option<i64>, _>("start_date"),
            finish_date: row.get::<Option<i64>, _>("finish_date"),
            private: row.get::<i64, _>("private") != 0,
        }))
    }

    async fn create(&self, track: &Track) -> Result<i64, AppError> {
        let id = sqlx::query(
            r#"
            INSERT INTO manga_track(
                manga_id, tracker_id, remote_id, remote_url, library_id,
                title, last_chapter_read, total_chapters, status, score,
                start_date, finish_date, private
            ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)
            "#,
        )
        .bind(track.manga_id)
        .bind(track.tracker_id)
        .bind(track.remote_id)
        .bind(&track.remote_url)
        .bind(track.library_id)
        .bind(&track.title)
        .bind(track.last_chapter_read)
        .bind(track.total_chapters)
        .bind(track.status.to_code())
        .bind(track.score)
        .bind(track.start_date)
        .bind(track.finish_date)
        .bind(if track.private { 1i64 } else { 0i64 })
        .execute(&self.pool)
        .await?
        .last_insert_rowid();

        Ok(id)
    }

    async fn update(&self, id: i64, track: &Track) -> Result<bool, AppError> {
        let result = sqlx::query(
            r#"
            UPDATE manga_track SET
                manga_id = ?, tracker_id = ?, remote_id = ?, remote_url = ?, library_id = ?,
                title = ?, last_chapter_read = ?, total_chapters = ?, status = ?, score = ?,
                start_date = ?, finish_date = ?, private = ?
            WHERE id = ?
            "#,
        )
        .bind(track.manga_id)
        .bind(track.tracker_id)
        .bind(track.remote_id)
        .bind(&track.remote_url)
        .bind(track.library_id)
        .bind(&track.title)
        .bind(track.last_chapter_read)
        .bind(track.total_chapters)
        .bind(track.status.to_code())
        .bind(track.score)
        .bind(track.start_date)
        .bind(track.finish_date)
        .bind(if track.private { 1i64 } else { 0i64 })
        .bind(id)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn delete_all(&self, manga_id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM manga_track WHERE manga_id = ?")
            .bind(manga_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete(&self, id: i64) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM manga_track WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn get_by_manga_ids(&self, manga_ids: &[i64]) -> Result<Vec<Track>, AppError> {
        if manga_ids.is_empty() {
            return Ok(Vec::new());
        }

        // The only dynamic part is the `IN (...)` placeholder list, which is
        // composed solely of `?` characters — no user data is interpolated.
        let placeholders = (0..manga_ids.len()).map(|_| "?").collect::<Vec<_>>().join(", ");
        let query = format!("SELECT id, manga_id, tracker_id, remote_id, remote_url, library_id, title, last_chapter_read, total_chapters, status, score, start_date, finish_date, private FROM manga_track WHERE manga_id IN ({placeholders}) ORDER BY manga_id, tracker_id");

        let mut statement = sqlx::query(sqlx::AssertSqlSafe(query));
        for id in manga_ids {
            statement = statement.bind(*id);
        }

        let rows = statement.fetch_all(&self.pool).await?;

        let tracks = rows
            .into_iter()
            .map(|row| {
                Ok::<Track, sqlx::Error>(Track {
                    id: row.get::<i64, _>("id"),
                    manga_id: row.get::<i64, _>("manga_id"),
                    tracker_id: row.get::<i64, _>("tracker_id"),
                    remote_id: row.get::<i64, _>("remote_id"),
                    remote_url: row.get::<String, _>("remote_url"),
                    library_id: row.get::<Option<i64>, _>("library_id"),
                    title: row.get::<String, _>("title"),
                    last_chapter_read: row.get::<f64, _>("last_chapter_read"),
                    total_chapters: row.get::<i64, _>("total_chapters"),
                    status: TrackStatus::from_code(row.get::<i64, _>("status")),
                    score: row.get::<f64, _>("score"),
                    start_date: row.get::<Option<i64>, _>("start_date"),
                    finish_date: row.get::<Option<i64>, _>("finish_date"),
                    private: row.get::<i64, _>("private") != 0,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(tracks)
    }

    async fn reset_read_progress(&self, id: i64) -> Result<bool, AppError> {
        let result = sqlx::query("UPDATE manga_track SET last_chapter_read = 0, status = 0 WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{migrate, Database};

    async fn setup_test_db() -> (SqliteTrackRepository, Database) {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory database must open");

        // Run the migration which creates manga_track table and manga table.
        migrate(db.pool()).await.expect("migrate must succeed");

        // Seed a manga for foreign key references
        sqlx::query(
            "INSERT INTO manga (id, source_id, remote_url, remote_title, remote_status, remote_reading_mode) \
             VALUES (1, 1, '/manga/test', 'Test Manga', 0, 0)",
        )
        .execute(db.pool())
        .await
        .expect("seed manga must succeed");

        let repo = SqliteTrackRepository::new(db.pool().clone());
        (repo, db)
    }

    fn test_track(manga_id: i64) -> Track {
        Track {
            id: 0,
            manga_id,
            tracker_id: 1,
            remote_id: 12345,
            remote_url: "https://myanimelist.net/anime/12345".to_string(),
            library_id: None,
            title: "Test Anime".to_string(),
            last_chapter_read: 5.0,
            total_chapters: 25,
            status: TrackStatus::Reading,
            score: 8.5,
            start_date: Some(1_700_000_000_000),
            finish_date: None,
            private: false,
        }
    }

    #[tokio::test]
    async fn should_create_and_find_track_round_trip() {
        let (repo, db) = setup_test_db().await;

        let track = test_track(1);
        let id = repo.create(&track).await.expect("create must succeed");

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("track should exist");

        assert_eq!(found.manga_id, 1);
        assert_eq!(found.tracker_id, 1);
        assert_eq!(found.remote_id, 12345);
        assert_eq!(found.remote_url, "https://myanimelist.net/anime/12345");
        assert_eq!(found.title, "Test Anime");
        assert_eq!(found.last_chapter_read, 5.0);
        assert_eq!(found.total_chapters, 25);
        assert_eq!(found.status, TrackStatus::Reading);
        assert_eq!(found.score, 8.5);
        assert_eq!(found.start_date, Some(1_700_000_000_000));
        assert_eq!(found.finish_date, None);
        assert!(!found.private);

        // Missing id returns None
        let missing = repo.find(9_999).await.expect("find must succeed");
        assert!(missing.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_update_track() {
        let (repo, db) = setup_test_db().await;

        let track = test_track(1);
        let id = repo.create(&track).await.expect("create must succeed");

        // Update the track
        let updated_track = Track {
            id,
            manga_id: 1,
            tracker_id: 1,
            remote_id: 12345,
            remote_url: "https://myanimelist.net/anime/12345/episode-1".to_string(),
            library_id: None,
            title: "Updated Title".to_string(),
            last_chapter_read: 10.0,
            total_chapters: 30,
            status: TrackStatus::Completed,
            score: 9.0,
            start_date: Some(1_700_000_000_000),
            finish_date: Some(1_700_500_000_000),
            private: true,
        };

        let updated = repo.update(id, &updated_track).await.expect("update must succeed");
        assert!(updated);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("track should exist");

        assert_eq!(found.remote_url, "https://myanimelist.net/anime/12345/episode-1");
        assert_eq!(found.title, "Updated Title");
        assert_eq!(found.last_chapter_read, 10.0);
        assert_eq!(found.total_chapters, 30);
        assert_eq!(found.status, TrackStatus::Completed);
        assert_eq!(found.score, 9.0);
        assert_eq!(found.finish_date, Some(1_700_500_000_000));
        assert!(found.private);

        // Updating missing id returns false
        let missing = repo
            .update(9_999, &updated_track)
            .await
            .expect("update must succeed");
        assert!(!missing);

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_track() {
        let (repo, db) = setup_test_db().await;

        let track = test_track(1);
        let id = repo.create(&track).await.expect("create must succeed");

        let deleted = repo.delete(id).await.expect("delete must succeed");
        assert!(deleted);

        let found = repo.find(id).await.expect("find must succeed");
        assert!(found.is_none());

        // Deleting same id again returns false
        let again = repo.delete(id).await.expect("delete must succeed");
        assert!(!again);

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_all_tracks_for_manga() {
        let (repo, db) = setup_test_db().await;

        // Create tracks for manga 1
        let track1 = Track {
            id: 0,
            manga_id: 1,
            tracker_id: 1,
            remote_id: 1,
            ..test_track(1)
        };
        let track2 = Track {
            id: 0,
            manga_id: 1,
            tracker_id: 2,
            remote_id: 2,
            ..test_track(1)
        };

        repo.create(&track1).await.expect("create must succeed");
        repo.create(&track2).await.expect("create must succeed");

        // Verify tracks exist
        let tracks = repo.get_by_manga(1).await.expect("get_by_manga must succeed");
        assert_eq!(tracks.len(), 2);

        // Delete all for manga 1
        repo.delete_all(1).await.expect("delete_all must succeed");

        let tracks = repo.get_by_manga(1).await.expect("get_by_manga must succeed");
        assert!(tracks.is_empty());

        db.close().await;
    }

    #[tokio::test]
    async fn should_get_tracks_by_multiple_manga_ids() {
        let (repo, db) = setup_test_db().await;

        // Create track for manga 1
        let track1 = Track {
            id: 0,
            manga_id: 1,
            tracker_id: 1,
            remote_id: 1,
            ..test_track(1)
        };
        repo.create(&track1).await.expect("create must succeed");

        // Get by IDs
        let tracks = repo
            .get_by_manga_ids(&[1])
            .await
            .expect("get_by_manga_ids must succeed");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].manga_id, 1);

        // Empty slice returns empty
        let tracks = repo
            .get_by_manga_ids(&[])
            .await
            .expect("get_by_manga_ids must succeed");
        assert!(tracks.is_empty());

        db.close().await;
    }

    #[tokio::test]
    async fn should_reset_read_progress() {
        let (repo, db) = setup_test_db().await;

        let track = Track {
            id: 0,
            manga_id: 1,
            tracker_id: 1,
            remote_id: 1,
            ..test_track(1)
        };
        let id = repo.create(&track).await.expect("create must succeed");

        // Reset read progress
        let reset = repo.reset_read_progress(id).await.expect("reset_read_progress must succeed");
        assert!(reset);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("track should exist");
        assert_eq!(found.last_chapter_read, 0.0);
        assert_eq!(found.status, TrackStatus::None);

        db.close().await;
    }
}