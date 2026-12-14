//Manga repository: CRUD operations for library entries.
//
//Port of Mihon's `MangaRepositoryImpl` with sqlx 0.9 positional bind parameters.
//The `MangaRow` struct is full-fidelity (all 32 columns) to preserve backup
//compatibility; `Manga`/`Bookmark` are layered on top.

use async_trait::async_trait;
use serde_json::Value;
use sqlx::{QueryBuilder, Row, SqlitePool};

use crate::domain::manga::{Manga, MangaStatus, UpdateStrategy};
use crate::error::AppError;

/// Full-fidelity row structure for the `manga` table (32 columns).
///
/// Column names match Mihon's Sqldelight schema exactly for backup compatibility.
/// Nullable columns use `Option<T>`; BLOB columns store JSON bytes.
#[derive(Debug, Clone)]
pub struct MangaRow {
    pub id: i64,
    pub source_id: i64,
    pub remote_url: String,
    pub remote_title: String,
    pub remote_author: Option<String>,
    pub remote_artist: Option<String>,
    pub remote_description: Option<String>,
    pub remote_genre: Vec<String>,
    pub remote_status: MangaStatus,
    pub remote_cover: Option<String>,
    pub remote_update_strategy: UpdateStrategy,
    /// JSON bytes of `RemoteMemo` - stored as BLOB in Mihon
    pub remote_memo: Vec<u8>,
    pub remote_alt_titles: Vec<String>,
    pub remote_banner: Option<String>,
    pub remote_language: Option<String>,
    pub remote_original_language: Option<String>,
    pub remote_content_rating: Option<i32>,
    pub remote_rating: Option<String>,
    pub remote_reading_mode: Option<i32>,
    pub remote_external_links: Vec<String>,
    pub remote_extra_info: Vec<String>,
    /// Tracker config per source, as JSON
    pub remote_trackers: Value,
    pub remote_stats: Value,
    pub user_favorite_at: Option<i64>,
    pub user_notes: String,
    pub user_reader_flags: i64,
    pub user_chapter_flags: i64,
    pub state_chapter_last_update: Option<i64>,
    pub state_chapter_next_update: Option<i64>,
    pub state_chapter_fetch_interval: i32,
    pub state_cover_last_modified: Option<i64>,
    pub state_initialized: bool,
}

impl MangaRow {
    /// Maps this row to the domain `Manga` struct.
    ///
    /// `favorite` is derived from `user_favorite_at`: true when `Some(_)`.
    pub fn to_domain(&self) -> Manga {
        Manga {
            id: self.id,
            source_id: self.source_id,
            url: self.remote_url.clone(),
            title: self.remote_title.clone(),
            author: self.remote_author.clone().unwrap_or_default(),
            artist: self.remote_artist.clone().unwrap_or_default(),
            description: self.remote_description.clone().unwrap_or_default(),
            genre: self.remote_genre.clone(),
            status: self.remote_status,
            thumbnail_url: self.remote_cover.clone().unwrap_or_default(),
            update_strategy: self.remote_update_strategy,
            favorite: self.user_favorite_at.is_some(),
            favorite_at: self.user_favorite_at,
            notes: self.user_notes.clone(),
            last_update: self.state_chapter_last_update,
            next_update: self.state_chapter_next_update,
            fetch_interval: self.state_chapter_fetch_interval,
            initialized: self.state_initialized,
        }
    }

    /// Creates a `MangaRow` from a domain `Manga` for storage.
    ///
    /// `user_favorite_at` is set when `manga.favorite` is true.
    pub fn from_domain(manga: &Manga, source_id: i64) -> Self {
        Self {
            id: manga.id,
            source_id,
            remote_url: manga.url.clone(),
            remote_title: manga.title.clone(),
            remote_author: if manga.author.is_empty() {
                None
            } else {
                Some(manga.author.clone())
            },
            remote_artist: if manga.artist.is_empty() {
                None
            } else {
                Some(manga.artist.clone())
            },
            remote_description: if manga.description.is_empty() {
                None
            } else {
                Some(manga.description.clone())
            },
            remote_genre: manga.genre.clone(),
            remote_status: manga.status,
            remote_cover: if manga.thumbnail_url.is_empty() {
                None
            } else {
                Some(manga.thumbnail_url.clone())
            },
            remote_update_strategy: manga.update_strategy,
            remote_memo: vec![0x7B, 0x7D], // "{}" - default JSON object as bytes
            remote_alt_titles: Vec::new(),
            remote_banner: None,
            remote_language: None,
            remote_original_language: None,
            remote_content_rating: None,
            remote_rating: None,
            remote_reading_mode: None,
            remote_external_links: Vec::new(),
            remote_extra_info: Vec::new(),
            remote_trackers: Value::Object(serde_json::Map::new()),
            remote_stats: Value::Object(serde_json::Map::new()),
            user_favorite_at: if manga.favorite { manga.favorite_at } else { None },
            user_notes: manga.notes.clone(),
            user_reader_flags: 0,
            user_chapter_flags: 0,
            state_chapter_last_update: manga.last_update,
            state_chapter_next_update: manga.next_update,
            state_chapter_fetch_interval: manga.fetch_interval,
            state_cover_last_modified: None,
            state_initialized: manga.initialized,
        }
    }
}

/// Partial manga update with optional fields.
///
/// The `user_favorite_at_set` flag distinguishes:
/// - `None`: leave `user_favorite_at` unchanged
/// - `Some(None)`: set `user_favorite_at` to NULL (unfavorite)
/// - `Some(Some(ts))`: set `user_favorite_at` to the timestamp (favorite)
#[derive(Debug, Clone, Default)]
pub struct MangaUpdate {
    pub title: Option<String>,
    pub author: Option<String>,
    pub artist: Option<String>,
    pub description: Option<String>,
    pub genre: Option<Vec<String>>,
    pub status: Option<MangaStatus>,
    pub thumbnail_url: Option<String>,
    pub update_strategy: Option<UpdateStrategy>,
    pub notes: Option<String>,
    pub user_favorite_at_set: Option<Option<i64>>,
    pub fetch_interval: Option<i32>,
    pub initialized: Option<bool>,
}

/// Trait for manga library operations.
///
/// Matches Mihon's `MangaRepository` interface with async Rust methods.
#[async_trait]
pub trait MangaRepository: Send + Sync {
    /// Returns all manga in the library, ordered by title.
    async fn all(&self) -> Result<Vec<Manga>, AppError>;

    /// Finds a manga by its unique (source_id, remote_url) pair.
    async fn find(&self, source_id: i64, remote_url: &str) -> Result<Option<Manga>, AppError>;

    /// Finds a manga by internal id.
    async fn find_by_id(&self, id: i64) -> Result<Option<Manga>, AppError>;

    /// Creates a new manga entry. Returns its assigned id.
    async fn create(&self, manga: &Manga) -> Result<i64, AppError>;

    /// Updates an existing manga. Returns true if any row was modified.
    async fn update(&self, id: i64, update: &MangaUpdate) -> Result<bool, AppError>;

    /// Deletes a manga by id. Returns true if a row was deleted.
    async fn delete(&self, id: i64) -> Result<bool, AppError>;

    /// Sets the manga's categories.
    async fn set_categories(
        &self,
        manga_id: i64,
        category_ids: &[i64],
    ) -> Result<(), AppError>;

    /// Adds or removes excluded scanlators for a manga.
    async fn set_excluded_scanlators(
        &self,
        manga_id: i64,
        excluded_scanlators: &[String],
    ) -> Result<(), AppError>;

    /// Returns all category ids for a manga.
    async fn get_categories(&self, manga_id: i64) -> Result<Vec<i64>, AppError>;

    /// Returns all excluded scanlators for a manga.
    async fn get_excluded_scanlators(&self, manga_id: i64) -> Result<Vec<String>, AppError>;

    /// Returns manga ids that are currently favorited, ordered by favorite_at descending.
    async fn get_favorite_ids(&self) -> Result<Vec<i64>, AppError>;

    /// Updates the `next_update` timestamp for scheduled fetches.
    async fn update_next_update(&self, manga_id: i64, next_update: i64) -> Result<bool, AppError>;

    /// Sets which manga are initialized (ready for updates).
    async fn set_initialized(&self, manga_ids: &[i64], initialized: bool) -> Result<(), AppError>;
}

/// SQLite implementation of `MangaRepository`.
pub struct SqliteMangaRepository {
    pool: SqlitePool,
}

impl SqliteMangaRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MangaRepository for SqliteMangaRepository {
    async fn all(&self) -> Result<Vec<Manga>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT
                id, source_id, remote_url, remote_title,
                remote_author, remote_artist, remote_description,
                remote_genre, remote_status, remote_cover,
                remote_update_strategy, remote_memo, remote_alt_titles,
                remote_banner, remote_language, remote_original_language,
                remote_content_rating, remote_rating, remote_reading_mode,
                remote_external_links, remote_extra_info, remote_trackers,
                remote_stats, user_favorite_at, user_notes, user_reader_flags,
                user_chapter_flags, state_chapter_last_update, state_chapter_next_update,
                state_chapter_fetch_interval, state_cover_last_modified, state_initialized
            FROM manga
            ORDER BY remote_title COLLATE NOCASE
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mangas: Result<Vec<Manga>, sqlx::Error> = rows
            .into_iter()
            .map(|row| {
                // Decode JSON arrays from text columns
                let genre: Vec<String> =
                    serde_json::from_str(&row.get::<String, _>("remote_genre"))
                        .unwrap_or_default();

                Ok::<Manga, sqlx::Error>(Manga {
                    id: row.get::<i64, _>("id"),
                    source_id: row.get::<i64, _>("source_id"),
                    url: row.get::<String, _>("remote_url"),
                    title: row.get::<String, _>("remote_title"),
                    author: row.get::<Option<String>, _>("remote_author").unwrap_or_default(),
                    artist: row.get::<Option<String>, _>("remote_artist").unwrap_or_default(),
                    description: row
                        .get::<Option<String>, _>("remote_description")
                        .unwrap_or_default(),
                    genre,
                    status: MangaStatus::from_code(row.get::<i64, _>("remote_status")),
                    thumbnail_url: row
                        .get::<Option<String>, _>("remote_cover")
                        .unwrap_or_default(),
                    update_strategy: UpdateStrategy::from_code(row.get::<i64, _>(
                        "remote_update_strategy",
                    )),
                    favorite: row.get::<Option<i64>, _>("user_favorite_at").is_some(),
                    favorite_at: row.get::<Option<i64>, _>("user_favorite_at"),
                    notes: row.get::<String, _>("user_notes"),
                    last_update: row.get::<Option<i64>, _>("state_chapter_last_update"),
                    next_update: row.get::<Option<i64>, _>("state_chapter_next_update"),
                    fetch_interval: row.get::<i32, _>("state_chapter_fetch_interval"),
                    initialized: {
                        let v: i64 = row.get("state_initialized");
                        v != 0
                    },
                })
            })
            .collect();

        mangas.map_err(|e| AppError::Database(format!("Failed to map manga row: {e}")))
    }

    async fn find(&self, source_id: i64, remote_url: &str) -> Result<Option<Manga>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT
                id, source_id, remote_url, remote_title,
                remote_author, remote_artist, remote_description,
                remote_genre, remote_status, remote_cover,
                remote_update_strategy, remote_memo, remote_alt_titles,
                remote_banner, remote_language, remote_original_language,
                remote_content_rating, remote_rating, remote_reading_mode,
                remote_external_links, remote_extra_info, remote_trackers,
                remote_stats, user_favorite_at, user_notes, user_reader_flags,
                user_chapter_flags, state_chapter_last_update, state_chapter_next_update,
                state_chapter_fetch_interval, state_cover_last_modified, state_initialized
            FROM manga
            WHERE source_id = ? AND remote_url = ?
            "#,
        )
        .bind(source_id)
        .bind(remote_url)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let genre: Vec<String> =
            serde_json::from_str(&row.get::<String, _>("remote_genre")).unwrap_or_default();

        Ok(Some(Manga {
            id: row.get::<i64, _>("id"),
            source_id: row.get::<i64, _>("source_id"),
            url: row.get::<String, _>("remote_url"),
            title: row.get::<String, _>("remote_title"),
            author: row.get::<Option<String>, _>("remote_author").unwrap_or_default(),
            artist: row.get::<Option<String>, _>("remote_artist").unwrap_or_default(),
            description: row.get::<Option<String>, _>("remote_description").unwrap_or_default(),
            genre,
            status: MangaStatus::from_code(row.get::<i64, _>("remote_status")),
            thumbnail_url: row.get::<Option<String>, _>("remote_cover").unwrap_or_default(),
            update_strategy: UpdateStrategy::from_code(row.get::<i64, _>("remote_update_strategy")),
            favorite: row.get::<Option<i64>, _>("user_favorite_at").is_some(),
            favorite_at: row.get::<Option<i64>, _>("user_favorite_at"),
            notes: row.get::<String, _>("user_notes"),
            last_update: row.get::<Option<i64>, _>("state_chapter_last_update"),
            next_update: row.get::<Option<i64>, _>("state_chapter_next_update"),
            fetch_interval: row.get::<i32, _>("state_chapter_fetch_interval"),
            initialized: {
                let v: i64 = row.get("state_initialized");
                v != 0
            },
        }))
    }

    async fn find_by_id(&self, id: i64) -> Result<Option<Manga>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT
                id, source_id, remote_url, remote_title,
                remote_author, remote_artist, remote_description,
                remote_genre, remote_status, remote_cover,
                remote_update_strategy, remote_memo, remote_alt_titles,
                remote_banner, remote_language, remote_original_language,
                remote_content_rating, remote_rating, remote_reading_mode,
                remote_external_links, remote_extra_info, remote_trackers,
                remote_stats, user_favorite_at, user_notes, user_reader_flags,
                user_chapter_flags, state_chapter_last_update, state_chapter_next_update,
                state_chapter_fetch_interval, state_cover_last_modified, state_initialized
            FROM manga
            WHERE id = ?
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let genre: Vec<String> =
            serde_json::from_str(&row.get::<String, _>("remote_genre")).unwrap_or_default();

        Ok(Some(Manga {
            id: row.get::<i64, _>("id"),
            source_id: row.get::<i64, _>("source_id"),
            url: row.get::<String, _>("remote_url"),
            title: row.get::<String, _>("remote_title"),
            author: row.get::<Option<String>, _>("remote_author").unwrap_or_default(),
            artist: row.get::<Option<String>, _>("remote_artist").unwrap_or_default(),
            description: row.get::<Option<String>, _>("remote_description").unwrap_or_default(),
            genre,
            status: MangaStatus::from_code(row.get::<i64, _>("remote_status")),
            thumbnail_url: row.get::<Option<String>, _>("remote_cover").unwrap_or_default(),
            update_strategy: UpdateStrategy::from_code(row.get::<i64, _>("remote_update_strategy")),
            favorite: row.get::<Option<i64>, _>("user_favorite_at").is_some(),
            favorite_at: row.get::<Option<i64>, _>("user_favorite_at"),
            notes: row.get::<String, _>("user_notes"),
            last_update: row.get::<Option<i64>, _>("state_chapter_last_update"),
            next_update: row.get::<Option<i64>, _>("state_chapter_next_update"),
            fetch_interval: row.get::<i32, _>("state_chapter_fetch_interval"),
            initialized: {
                let v: i64 = row.get("state_initialized");
                v != 0
            },
        }))
    }

    async fn create(&self, manga: &Manga) -> Result<i64, AppError> {
        let genre_json = serde_json::to_string(&manga.genre)
            .unwrap_or_else(|_| "[]".to_string());

        let id = sqlx::query(
            r#"
            INSERT INTO manga(
                source_id, remote_url, remote_title,
                remote_author, remote_artist, remote_description,
                remote_genre, remote_status, remote_cover,
                remote_update_strategy, remote_memo, remote_alt_titles,
                remote_banner, remote_language, remote_original_language,
                remote_content_rating, remote_rating, remote_reading_mode,
                remote_external_links, remote_extra_info, remote_trackers,
                remote_stats, user_favorite_at, user_notes, user_reader_flags,
                user_chapter_flags, state_chapter_last_update, state_chapter_next_update,
                state_chapter_fetch_interval, state_cover_last_modified, state_initialized
            ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
            "#,
        )
        .bind(manga.source_id)
        .bind(&manga.url)
        .bind(&manga.title)
        .bind(Option::<String>::from(manga.author.clone()).as_deref())
        .bind(Option::<String>::from(manga.artist.clone()).as_deref())
        .bind(Option::<String>::from(manga.description.clone()).as_deref())
        .bind(&genre_json)
        .bind(manga.status.to_code())
        .bind(Option::<String>::from(manga.thumbnail_url.clone()).as_deref())
        .bind(manga.update_strategy.to_code())
        .bind(b"{}".as_slice()) // remote_memo: "{}"
        .bind("[]") // remote_alt_titles
        .bind(None::<&str>) // remote_banner
        .bind(None::<&str>) // remote_language
        .bind(None::<&str>) // remote_original_language
        .bind(None::<i32>) // remote_content_rating
        .bind(None::<&str>) // remote_rating
        .bind(None::<i32>) // remote_reading_mode
        .bind("[]") // remote_external_links
        .bind("[]") // remote_extra_info
        .bind("{}".as_bytes()) // remote_trackers: {}
        .bind("{}".as_bytes()) // remote_stats: {}
        .bind(manga.favorite_at)
        .bind(&manga.notes)
        .bind(0i64) // user_reader_flags
        .bind(0i64) // user_chapter_flags
        .bind(manga.last_update)
        .bind(manga.next_update)
        .bind(manga.fetch_interval)
        .bind(None::<i64>) // state_cover_last_modified
        .bind(if manga.initialized { 1i64 } else { 0i64 })
        .execute(&self.pool)
        .await?
        .last_insert_rowid();

        Ok(id)
    }

    async fn update(&self, id: i64, update: &MangaUpdate) -> Result<bool, AppError> {
        // Use sqlx 0.9 QueryBuilder with separated() for dynamic SET clauses
        // Each Some field adds "col = ?" and a bind value.
        let mut qb = QueryBuilder::new("UPDATE manga SET ");

        let mut sep = qb.separated(", ");

        if let Some(ref title) = update.title {
            sep.push("remote_title = ").push_bind_unseparated(title);
        }

        if let Some(ref author) = update.author {
            sep.push("remote_author = ").push_bind_unseparated(author);
        }

        if let Some(ref artist) = update.artist {
            sep.push("remote_artist = ").push_bind_unseparated(artist);
        }

        if let Some(ref desc) = update.description {
            sep.push("remote_description = ").push_bind_unseparated(desc);
        }

        if let Some(ref genre) = update.genre {
            let json = serde_json::to_string(genre)
                .unwrap_or_else(|_| "[]".to_string());
            sep.push("remote_genre = ").push_bind_unseparated(&json);
        }

        if let Some(status) = update.status {
            sep.push("remote_status = ").push_bind_unseparated(status.to_code());
        }

        if let Some(ref thumb) = update.thumbnail_url {
            sep.push("remote_cover = ").push_bind_unseparated(thumb);
        }

        if let Some(strategy) = update.update_strategy {
            sep.push("remote_update_strategy = ").push_bind_unseparated(strategy.to_code());
        }

        if let Some(ref notes) = update.notes {
            sep.push("user_notes = ").push_bind_unseparated(notes);
        }

        if let Some(favorite_at) = &update.user_favorite_at_set {
            // Bind the Option<i64> directly: Some(ts) writes the timestamp,
            // None writes NULL so `favorite` (derived from IS NOT NULL) clears.
            sep.push("user_favorite_at = ").push_bind_unseparated(*favorite_at);
        }

        if let Some(interval) = update.fetch_interval {
            sep.push("state_chapter_fetch_interval = ").push_bind_unseparated(interval as i64);
        }

        if let Some(initialized) = update.initialized {
            sep.push("state_initialized = ").push_bind_unseparated(if initialized { 1i64 } else { 0i64 });
        }

        // If no fields were set, qb will be just "UPDATE manga SET " which is invalid;
        // check by seeing if the separated list pushed anything.
        // We can detect this by trying to build and checking the SQL, or track a flag.
        // Simpler: just track if we pushed anything.
        let pushed = update.title.is_some()
            || update.author.is_some()
            || update.artist.is_some()
            || update.description.is_some()
            || update.genre.is_some()
            || update.status.is_some()
            || update.thumbnail_url.is_some()
            || update.update_strategy.is_some()
            || update.notes.is_some()
            || update.user_favorite_at_set.is_some()
            || update.fetch_interval.is_some()
            || update.initialized.is_some();

        if !pushed {
            return Ok(false);
        }

        // Add WHERE clause and execute
        qb.push(" WHERE id = ").push_bind(id);
        let result = qb.build().execute(&self.pool).await?;

        Ok(result.rows_affected() > 0)
    }
    async fn delete(&self, id: i64) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM manga WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn set_categories(
        &self,
        manga_id: i64,
        category_ids: &[i64],
    ) -> Result<(), AppError> {
        // Delete existing associations
        sqlx::query("DELETE FROM manga_category WHERE manga_id = ?")
            .bind(manga_id)
            .execute(&self.pool)
            .await?;

        // Insert new ones one at a time (simpler than bulk insert)
        for &cat_id in category_ids {
            sqlx::query("INSERT INTO manga_category (manga_id, category_id) VALUES (?, ?)")
                .bind(manga_id)
                .bind(cat_id)
                .execute(&self.pool)
                .await?;
        }

        Ok(())
    }

    async fn set_excluded_scanlators(
        &self,
        manga_id: i64,
        excluded_scanlators: &[String],
    ) -> Result<(), AppError> {
        // Delete existing exclusions
        sqlx::query("DELETE FROM excluded_scanlator WHERE manga_id = ?")
            .bind(manga_id)
            .execute(&self.pool)
            .await?;

        // Insert new ones
        for scanlator in excluded_scanlators {
            sqlx::query("INSERT INTO excluded_scanlator (manga_id, scanlator) VALUES (?, ?)")
                .bind(manga_id)
                .bind(scanlator)
                .execute(&self.pool)
                .await?;
        }

        Ok(())
    }

    async fn get_categories(&self, manga_id: i64) -> Result<Vec<i64>, AppError> {
        let rows = sqlx::query("SELECT category_id FROM manga_category WHERE manga_id = ?")
            .bind(manga_id)
            .fetch_all(&self.pool)
            .await?;

        Ok(rows.into_iter().map(|row| row.get::<i64, _>("category_id")).collect())
    }

    async fn get_excluded_scanlators(&self, manga_id: i64) -> Result<Vec<String>, AppError> {
        let rows = sqlx::query("SELECT scanlator FROM excluded_scanlator WHERE manga_id = ?")
            .bind(manga_id)
            .fetch_all(&self.pool)
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| row.get::<String, _>("scanlator"))
            .collect())
    }

    async fn get_favorite_ids(&self) -> Result<Vec<i64>, AppError> {
        let rows = sqlx::query(
            "SELECT id FROM manga WHERE user_favorite_at IS NOT NULL ORDER BY user_favorite_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(|r| r.get::<i64, _>("id")).collect())
    }

    async fn update_next_update(&self, manga_id: i64, next_update: i64) -> Result<bool, AppError> {
        let result = sqlx::query("UPDATE manga SET state_chapter_next_update = ? WHERE id = ?")
            .bind(next_update)
            .bind(manga_id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn set_initialized(&self, manga_ids: &[i64], initialized: bool) -> Result<(), AppError> {
        if manga_ids.is_empty() {
            return Ok(());
        }

        // Process in batches to handle dynamic IN clause
        let value = if initialized { 1i64 } else { 0i64 };

        for &id in manga_ids {
            sqlx::query("UPDATE manga SET state_initialized = ? WHERE id = ?")
                .bind(value)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Database;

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

    fn test_manga() -> Manga {
        Manga {
            id: 0,
            source_id: 1,
            url: "/manga/test".to_string(),
            title: "Test Manga".to_string(),
            author: "Test Author".to_string(),
            artist: "Test Artist".to_string(),
            description: "A test manga".to_string(),
            genre: vec!["Action".to_string(), "Adventure".to_string()],
            status: MangaStatus::Ongoing,
            thumbnail_url: "https://example.com/thumb.jpg".to_string(),
            update_strategy: UpdateStrategy::AlwaysUpdate,
            favorite: true,
            favorite_at: Some(1700000000000),
            notes: "Test notes".to_string(),
            last_update: Some(1700001000000),
            next_update: Some(1700002000000),
            fetch_interval: 4,
            initialized: true,
        }
    }

    #[tokio::test]
    async fn should_create_and_find_manga() {
        let (repo, db) = setup_test_db().await;

        let manga = test_manga();
        let _id = repo.create(&manga).await.expect("create must succeed");

        let found = repo
            .find(manga.source_id, &manga.url)
            .await
            .expect("find must succeed")
            .expect("manga should exist");

        assert_eq!(found.title, "Test Manga");
        assert_eq!(found.author, "Test Author");
        assert_eq!(found.genre, vec!["Action", "Adventure"]);
        assert_eq!(found.status, MangaStatus::Ongoing);
        assert!(found.favorite);
        assert_eq!(found.favorite_at, Some(1700000000000));

        db.close().await;
    }

    #[tokio::test]
    async fn should_update_manga_title() {
        let (repo, db) = setup_test_db().await;

        let manga = test_manga();
        let id = repo.create(&manga).await.expect("create must succeed");

        let update = MangaUpdate {
            title: Some("Updated Title".to_string()),
            ..Default::default()
        };

        let updated = repo.update(id, &update).await.expect("update must succeed");
        assert!(updated);

        let found = repo
            .find(manga.source_id, &manga.url)
            .await
            .expect("find must succeed")
            .expect("manga should exist");

        assert_eq!(found.title, "Updated Title");

        db.close().await;
    }

    #[tokio::test]
    async fn should_update_favorite_status() {
        let (repo, db) = setup_test_db().await;

        let mut manga = test_manga();
        manga.favorite = false;
        manga.favorite_at = None;
        let id = repo.create(&manga).await.expect("create must succeed");

        // Unfavorite
        let update = MangaUpdate {
            user_favorite_at_set: Some(None),
            ..Default::default()
        };
        let updated = repo.update(id, &update).await.expect("update must succeed");
        assert!(updated);

        let found = repo
            .find(manga.source_id, &manga.url)
            .await
            .expect("find must succeed")
            .expect("manga should exist");

        assert!(!found.favorite);
        assert!(found.favorite_at.is_none());

        // Favorite again
        let update = MangaUpdate {
            user_favorite_at_set: Some(Some(1700005000000)),
            ..Default::default()
        };
        let updated = repo.update(id, &update).await.expect("update must succeed");
        assert!(updated);

        let found = repo
            .find(manga.source_id, &manga.url)
            .await
            .expect("find must succeed")
            .expect("manga should exist");

        assert!(found.favorite);

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_manga() {
        let (repo, db) = setup_test_db().await;

        let manga = test_manga();
        let id = repo.create(&manga).await.expect("create must succeed");

        let deleted = repo.delete(id).await.expect("delete must succeed");
        assert!(deleted);

        let found = repo.find(id, "").await.expect("find must succeed");
        assert!(found.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_manage_categories() {
        let (repo, db) = setup_test_db().await;

        let manga = test_manga();
        let id = repo.create(&manga).await.expect("create must succeed");

        // Seed categories referenced by set_categories
        sqlx::query("INSERT INTO category (id, name, `order`, flags) VALUES (1, 'Reading', 0, 0), (2, 'Paused', 1, 0), (3, 'Plan', 2, 0), (4, 'Done', 3, 0)")
            .execute(db.pool())
            .await
            .expect("seed categories must succeed");

        // Set categories
        repo.set_categories(id, &[1, 2, 3]).await.expect("set_categories must succeed");
        let cats = repo.get_categories(id).await.expect("get_categories must succeed");
        assert_eq!(cats, vec![1, 2, 3]);

        // Update categories
        repo.set_categories(id, &[2, 4]).await.expect("set_categories must succeed");
        let cats = repo.get_categories(id).await.expect("get_categories must succeed");
        assert_eq!(cats, vec![2, 4]);

        db.close().await;
    }
}