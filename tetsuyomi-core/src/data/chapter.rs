//Chapter repository: CRUD operations for reading list entries.
//
//Port of Mihon's `ChapterRepositoryImpl` with sqlx 0.9 positional bind parameters.

use async_trait::async_trait;
use sqlx::{Row, SqlitePool};

use crate::domain::chapter::{Chapter, ContentAccess};
use crate::error::AppError;

/// Trait for chapter list operations.
#[async_trait]
pub trait ChapterRepository: Send + Sync {
    /// Returns all chapters for a manga, ordered by `remote_order`.
    async fn all(&self, manga_id: i64) -> Result<Vec<Chapter>, AppError>;

    /// Finds a chapter by its internal id.
    async fn find(&self, id: i64) -> Result<Option<Chapter>, AppError>;

    /// Creates a new chapter entry. Returns its assigned id.
    async fn create(&self, manga_id: i64, chapter: &Chapter) -> Result<i64, AppError>;

    /// Updates an existing chapter. Returns true if any row was modified.
    async fn update(&self, id: i64, chapter: &Chapter) -> Result<bool, AppError>;

    /// Deletes all chapters for a manga (called when manga is deleted).
    async fn delete_all(&self, manga_id: i64) -> Result<(), AppError>;

    /// Deletes a single chapter. Returns true if a row was deleted.
    async fn delete(&self, id: i64) -> Result<bool, AppError>;

    /// Updates last page read position.
    async fn update_last_page(&self, id: i64, last_page: i32) -> Result<bool, AppError>;

    /// Sets the read state for a chapter.
    async fn set_read(&self, id: i64, read: bool) -> Result<bool, AppError>;

    /// Sets the bookmark state for a chapter.
    async fn set_bookmark(&self, id: i64, bookmark: bool) -> Result<bool, AppError>;

    /// Updates all chapters for a manga with new metadata.
    async fn update_bulk(
        &self,
        manga_id: i64,
        updates: Vec<(i64, String, String, Vec<String>, Option<String>, Option<f64>, Option<i64>, f64)>,
    ) -> Result<(), AppError>;
}

/// Sqlite implementation of `ChapterRepository`.
pub struct SqliteChapterRepository {
    pool: SqlitePool,
}

impl SqliteChapterRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ChapterRepository for SqliteChapterRepository {
    async fn all(&self, manga_id: i64) -> Result<Vec<Chapter>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT
                id, manga_id, remote_url, remote_name, remote_scanlators,
                remote_volume, remote_number, remote_date_upload, remote_order,
                user_last_page_read, user_read, user_bookmark,
                state_date_fetch, remote_content_access, remote_unlock_at
            FROM chapter
            WHERE manga_id = ?
            ORDER BY remote_order
            "#,
        )
        .bind(manga_id)
        .fetch_all(&self.pool)
        .await?;

        let chapters = rows
            .into_iter()
            .map(|row| {
                let access = ContentAccess::from_storage(
                    row.get::<i64, _>("remote_content_access"),
                    row.get::<Option<i64>, _>("remote_unlock_at"),
                );

                // remote_number is TEXT in Mihon's schema; parse as string and convert.
                let number: Option<f64> = row
                    .get::<Option<String>, _>("remote_number")
                    .and_then(|s| s.parse().ok());

                // remote_order is INTEGER in Mihon's schema; parse as i64 and convert.
                let order: f64 = row.get::<i64, _>("remote_order") as f64;

                Ok::<Chapter, sqlx::Error>(Chapter {
                    id: row.get::<i64, _>("id"),
                    manga_id: row.get::<i64, _>("manga_id"),
                    remote_url: row.get::<String, _>("remote_url"),
                    remote_name: row.get::<String, _>("remote_name"),
                    remote_scanlators: serde_json::from_str(&row.get::<String, _>("remote_scanlators"))
                        .unwrap_or_default(),
                    remote_volume: row.get::<Option<String>, _>("remote_volume"),
                    remote_number: number,
                    remote_date_upload: row.get::<Option<i64>, _>("remote_date_upload"),
                    remote_order: order,
                    last_page_read: row.get::<i32, _>("user_last_page_read"),
                    read: row.get::<i32, _>("user_read") != 0,
                    bookmark: row.get::<i32, _>("user_bookmark") != 0,
                    date_fetch: row.get::<i64, _>("state_date_fetch"),
                    access,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(chapters)
    }

    async fn find(&self, id: i64) -> Result<Option<Chapter>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT
                id, manga_id, remote_url, remote_name, remote_scanlators,
                remote_volume, remote_number, remote_date_upload, remote_order,
                user_last_page_read, user_read, user_bookmark,
                state_date_fetch, remote_content_access, remote_unlock_at
            FROM chapter
            WHERE id = ?
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let access = ContentAccess::from_storage(
            row.get::<i64, _>("remote_content_access"),
            row.get::<Option<i64>, _>("remote_unlock_at"),
        );

        // remote_number is TEXT in Mihon's schema; parse as string and convert.
        let number: Option<f64> = row
            .get::<Option<String>, _>("remote_number")
            .and_then(|s| s.parse().ok());

        // remote_order is INTEGER in Mihon's schema; parse as i64 and convert.
        let order: f64 = row.get::<i64, _>("remote_order") as f64;

        Ok(Some(Chapter {
            id: row.get::<i64, _>("id"),
            manga_id: row.get::<i64, _>("manga_id"),
            remote_url: row.get::<String, _>("remote_url"),
            remote_name: row.get::<String, _>("remote_name"),
            remote_scanlators: serde_json::from_str(&row.get::<String, _>("remote_scanlators"))
                .unwrap_or_default(),
            remote_volume: row.get::<Option<String>, _>("remote_volume"),
            remote_number: number,
            remote_date_upload: row.get::<Option<i64>, _>("remote_date_upload"),
            remote_order: order,
            last_page_read: row.get::<i32, _>("user_last_page_read"),
            read: row.get::<i32, _>("user_read") != 0,
            bookmark: row.get::<i32, _>("user_bookmark") != 0,
            date_fetch: row.get::<i64, _>("state_date_fetch"),
            access,
        }))
    }

    async fn create(&self, manga_id: i64, chapter: &Chapter) -> Result<i64, AppError> {
        let scanlator_json = serde_json::to_string(&chapter.remote_scanlators)
            .unwrap_or_else(|_| "[]".to_string());

        let id = sqlx::query(
            r#"
            INSERT INTO chapter(
                manga_id, remote_url, remote_name, remote_scanlators,
                remote_volume, remote_number, remote_date_upload, remote_order,
                user_last_page_read, user_read, user_bookmark,
                state_date_fetch, remote_content_access, remote_unlock_at
            ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)

            "#,
        )
        .bind(manga_id)
        .bind(&chapter.remote_url)
        .bind(&chapter.remote_name)
        .bind(&scanlator_json)
        .bind(&chapter.remote_volume)
        // remote_number is TEXT in schema; bind f64 → sqlx coerces to text
        .bind(chapter.remote_number)
        .bind(chapter.remote_date_upload)
        .bind(chapter.remote_order)
        .bind(chapter.last_page_read)
        .bind(if chapter.read { 1i64 } else { 0i64 })
        .bind(if chapter.bookmark { 1i64 } else { 0i64 })
        .bind(chapter.date_fetch)
        .bind(chapter.access.to_code())
        .bind(chapter.access.unlock_at())
        .execute(&self.pool)
        .await?
        .last_insert_rowid();

        Ok(id)
    }

    async fn update(&self, id: i64, chapter: &Chapter) -> Result<bool, AppError> {
        let scanlator_json = serde_json::to_string(&chapter.remote_scanlators)
            .unwrap_or_else(|_| "[]".to_string());

        let result = sqlx::query(
            r#"
            UPDATE chapter SET
                remote_url = ?, remote_name = ?, remote_scanlators = ?,
                remote_volume = ?, remote_number = ?, remote_date_upload = ?, remote_order = ?,
                user_last_page_read = ?, user_read = ?, user_bookmark = ?,
                state_date_fetch = ?, remote_content_access = ?, remote_unlock_at = ?
            WHERE id = ?
            "#,
        )
        .bind(&chapter.remote_url)
        .bind(&chapter.remote_name)
        .bind(&scanlator_json)
        .bind(&chapter.remote_volume)
        .bind(chapter.remote_number)
        .bind(chapter.remote_date_upload)
        .bind(chapter.remote_order)
        .bind(chapter.last_page_read)
        .bind(if chapter.read { 1i64 } else { 0i64 })
        .bind(if chapter.bookmark { 1i64 } else { 0i64 })
        .bind(chapter.date_fetch)
        .bind(chapter.access.to_code())
        .bind(chapter.access.unlock_at())
        .bind(id)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn delete_all(&self, manga_id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM chapter WHERE manga_id = ?")
            .bind(manga_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete(&self, id: i64) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM chapter WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn update_last_page(&self, id: i64, last_page: i32) -> Result<bool, AppError> {
        let result = sqlx::query("UPDATE chapter SET user_last_page_read = ? WHERE id = ?")
            .bind(last_page)
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn set_read(&self, id: i64, read: bool) -> Result<bool, AppError> {
        let result = sqlx::query("UPDATE chapter SET user_read = ? WHERE id = ?")
            .bind(if read { 1i64 } else { 0i64 })
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn set_bookmark(&self, id: i64, bookmark: bool) -> Result<bool, AppError> {
        let result = sqlx::query("UPDATE chapter SET user_bookmark = ? WHERE id = ?")
            .bind(if bookmark { 1i64 } else { 0i64 })
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn update_bulk(
        &self,
        manga_id: i64,
        updates: Vec<(i64, String, String, Vec<String>, Option<String>, Option<f64>, Option<i64>, f64)>,
    ) -> Result<(), AppError> {
        for (id, url, name, scanlator, volume, number, date_upload, index) in updates {
            let scanlator_json = serde_json::to_string(&scanlator)
                .unwrap_or_else(|_| "[]".to_string());

            sqlx::query(
                r#"
                UPDATE chapter SET
                    remote_url = ?, remote_name = ?, remote_scanlators = ?,
                    remote_volume = ?, remote_number = ?, remote_date_upload = ?, remote_order = ?
                WHERE id = ? AND manga_id = ?
                "#,
            )
            .bind(url)
            .bind(name)
            .bind(&scanlator_json)
            .bind(volume)
            .bind(number)
            .bind(date_upload)
            .bind(index)
            .bind(id)
            .bind(manga_id)
            .execute(&self.pool)
            .await?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::manga::{MangaRepository, SqliteMangaRepository};
    use crate::data::{migrate, Database};
    use crate::domain::manga::Manga;

    async fn setup_test_db() -> (SqliteChapterRepository, Database) {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory database must open");

        // Run the real schema so the manga -> chapter foreign key resolves.
        migrate(db.pool()).await.expect("migrate must succeed");

        let repo = SqliteChapterRepository::new(db.pool().clone());
        (repo, db)
    }

    /// Seeds one manga through the real manga repository so chapter foreign
    /// keys resolve. Returns the assigned manga id.
    async fn seed_manga(db: &Database, url: &str) -> i64 {
        let manga_repo = SqliteMangaRepository::new(db.pool().clone());

        let manga = Manga {
            source_id: 1,
            url: url.to_string(),
            title: "Test Manga".to_string(),
            ..Default::default()
        };
        manga_repo.create(&manga).await.expect("manga must insert")
    }

    /// Builds an unsaved chapter for the given source order and URL.
    fn test_chapter(order: f64, url: &str) -> Chapter {
        Chapter {
            remote_url: url.to_string(),
            remote_name: format!("Chapter {order}"),
            remote_scanlators: vec!["Group A".to_string()],
            remote_volume: Some("3".to_string()),
            remote_number: Some(order),
            remote_date_upload: Some(1_700_000_000_000),
            remote_order: order,
            last_page_read: 0,
            read: false,
            bookmark: false,
            date_fetch: 1_700_000_100_000,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn should_create_and_find_chapter_round_trip() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/chapter-test").await;

        let mut chapter = test_chapter(1.0, "/manga/chapter-test/1");
        chapter.access = ContentAccess::Scheduled {
            unlock_at: 1_700_000_200_000,
        };
        chapter.read = true;
        chapter.bookmark = true;

        let id = repo
            .create(manga_id, &chapter)
            .await
            .expect("create must succeed");
        assert!(id > 0);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert_eq!(found.id, id);
        assert_eq!(found.manga_id, manga_id);
        assert_eq!(found.remote_url, "/manga/chapter-test/1");
        assert_eq!(found.remote_name, "Chapter 1");
        assert_eq!(found.remote_scanlators, vec!["Group A".to_string()]);
        assert_eq!(found.remote_volume.as_deref(), Some("3"));
        assert_eq!(found.remote_number, Some(1.0));
        assert_eq!(found.remote_date_upload, Some(1_700_000_000_000));
        assert_eq!(found.remote_order, 1.0);
        assert!(found.read);
        assert!(found.bookmark);
        assert_eq!(found.date_fetch, 1_700_000_100_000);
        assert_eq!(
            found.access,
            ContentAccess::Scheduled {
                unlock_at: 1_700_000_200_000
            }
        );

        // A missing id reads back as None.
        let missing = repo.find(9_999).await.expect("find must succeed");
        assert!(missing.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_order_all_by_remote_order() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/order-test").await;

        // Insert out of order to prove the ORDER BY does the sorting.
        for order in [2.0f64, 0.0, 1.0] {
            let chapter = test_chapter(order, &format!("/manga/order-test/{order}"));
            repo.create(manga_id, &chapter)
                .await
                .expect("create must succeed");
        }

        let chapters = repo.all(manga_id).await.expect("all must succeed");
        let orders: Vec<f64> = chapters.iter().map(|c| c.remote_order).collect();
        assert_eq!(orders, vec![0.0, 1.0, 2.0]);

        // Chapters are scoped to their manga.
        assert!(repo
            .all(manga_id + 1)
            .await
            .expect("all must succeed")
            .is_empty());

        db.close().await;
    }

    #[tokio::test]
    async fn should_update_chapter_returns_true_for_existing_false_for_missing() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/update-test").await;

        let mut chapter = test_chapter(1.0, "/manga/update-test/1");
        let id = repo
            .create(manga_id, &chapter)
            .await
            .expect("create must succeed");

        chapter.remote_url = "/manga/update-test/renamed".to_string();
        chapter.remote_name = "Renamed".to_string();
        chapter.remote_scanlators = vec!["Group B".to_string(), "Group C".to_string()];
        chapter.remote_volume = None;
        chapter.remote_number = None;
        chapter.remote_date_upload = None;
        chapter.remote_order = 2.0;
        chapter.access = ContentAccess::Open;
        chapter.bookmark = true;

        let updated = repo.update(id, &chapter).await.expect("update must succeed");
        assert!(updated);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert_eq!(found.remote_url, "/manga/update-test/renamed");
        assert_eq!(found.remote_name, "Renamed");
        assert_eq!(
            found.remote_scanlators,
            vec!["Group B".to_string(), "Group C".to_string()]
        );
        assert_eq!(found.remote_volume, None);
        assert_eq!(found.remote_number, None);
        assert_eq!(found.remote_date_upload, None);
        assert_eq!(found.remote_order, 2.0);
        assert_eq!(found.access, ContentAccess::Open);
        assert!(!found.read);
        assert!(found.bookmark);

        // Updating a missing id reports false.
        let missing = repo
            .update(9_999, &chapter)
            .await
            .expect("update must succeed");
        assert!(!missing);

        db.close().await;
    }

    #[tokio::test]
    async fn should_set_read_toggle() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/read-test").await;

        let chapter = test_chapter(1.0, "/manga/read-test/1");
        let id = repo
            .create(manga_id, &chapter)
            .await
            .expect("create must succeed");

        let marked = repo.set_read(id, true).await.expect("set_read must succeed");
        assert!(marked);
        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert!(found.read);

        let unmarked = repo.set_read(id, false).await.expect("set_read must succeed");
        assert!(unmarked);
        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert!(!found.read);

        // Missing ids report false.
        let missing = repo.set_read(9_999, true).await.expect("set_read must succeed");
        assert!(!missing);

        db.close().await;
    }

    #[tokio::test]
    async fn should_set_bookmark_toggle() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/bookmark-test").await;

        let chapter = test_chapter(1.0, "/manga/bookmark-test/1");
        let id = repo
            .create(manga_id, &chapter)
            .await
            .expect("create must succeed");

        let marked = repo
            .set_bookmark(id, true)
            .await
            .expect("set_bookmark must succeed");
        assert!(marked);
        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert!(found.bookmark);

        let unmarked = repo
            .set_bookmark(id, false)
            .await
            .expect("set_bookmark must succeed");
        assert!(unmarked);
        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert!(!found.bookmark);

        // Missing ids report false.
        let missing = repo
            .set_bookmark(9_999, true)
            .await
            .expect("set_bookmark must succeed");
        assert!(!missing);

        db.close().await;
    }

    #[tokio::test]
    async fn should_update_last_page_persists() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/last-page-test").await;

        let chapter = test_chapter(1.0, "/manga/last-page-test/1");
        let id = repo
            .create(manga_id, &chapter)
            .await
            .expect("create must succeed");

        let saved = repo
            .update_last_page(id, 7)
            .await
            .expect("update_last_page must succeed");
        assert!(saved);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert_eq!(found.last_page_read, 7);

        // Missing ids report false.
        let missing = repo
            .update_last_page(9_999, 0)
            .await
            .expect("update_last_page must succeed");
        assert!(!missing);

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_chapter_true_then_false() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/delete-test").await;

        let chapter = test_chapter(1.0, "/manga/delete-test/1");
        let id = repo
            .create(manga_id, &chapter)
            .await
            .expect("create must succeed");

        let deleted = repo.delete(id).await.expect("delete must succeed");
        assert!(deleted);

        let found = repo.find(id).await.expect("find must succeed");
        assert!(found.is_none());

        // Deleting the same id again reports false.
        let again = repo.delete(id).await.expect("delete must succeed");
        assert!(!again);

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_all_clears_one_manga_only() {
        let (repo, db) = setup_test_db().await;
        let manga_a = seed_manga(&db, "/manga/delete-all-a").await;
        let manga_b = seed_manga(&db, "/manga/delete-all-b").await;

        for order in [1.0f64, 2.0] {
            let chapter = test_chapter(order, &format!("/manga/delete-all-a/{order}"));
            repo.create(manga_a, &chapter)
                .await
                .expect("create must succeed");
        }
        for order in [1.0f64, 2.0] {
            let chapter = test_chapter(order, &format!("/manga/delete-all-b/{order}"));
            repo.create(manga_b, &chapter)
                .await
                .expect("create must succeed");
        }

        repo.delete_all(manga_a).await.expect("delete_all must succeed");

        assert!(repo.all(manga_a).await.expect("all must succeed").is_empty());
        let remaining = repo.all(manga_b).await.expect("all must succeed");
        assert_eq!(remaining.len(), 2);

        db.close().await;
    }

    #[tokio::test]
    async fn should_update_bulk_refreshes_metadata() {
        let (repo, db) = setup_test_db().await;
        let manga_id = seed_manga(&db, "/manga/bulk-test").await;
        let other_manga = seed_manga(&db, "/manga/bulk-other").await;

        let id1 = repo
            .create(manga_id, &test_chapter(1.0, "/manga/bulk-test/1"))
            .await
            .expect("create must succeed");
        let id2 = repo
            .create(manga_id, &test_chapter(2.0, "/manga/bulk-test/2"))
            .await
            .expect("create must succeed");

        let updates = vec![
            (
                id1,
                "/manga/bulk-test/1v2".to_string(),
                "Chapter 1 v2".to_string(),
                vec!["Group D".to_string()],
                Some("4".to_string()),
                Some(1.5),
                Some(1_700_000_300_000),
                10.0,
            ),
            (
                id2,
                "/manga/bulk-test/2v2".to_string(),
                "Chapter 2 v2".to_string(),
                Vec::new(),
                None,
                None,
                None,
                20.0,
            ),
        ];
        repo.update_bulk(manga_id, updates)
            .await
            .expect("update_bulk must succeed");

        let c1 = repo
            .find(id1)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert_eq!(c1.remote_url, "/manga/bulk-test/1v2");
        assert_eq!(c1.remote_name, "Chapter 1 v2");
        assert_eq!(c1.remote_scanlators, vec!["Group D".to_string()]);
        assert_eq!(c1.remote_volume.as_deref(), Some("4"));
        assert_eq!(c1.remote_number, Some(1.5));
        assert_eq!(c1.remote_date_upload, Some(1_700_000_300_000));
        assert_eq!(c1.remote_order, 10.0);

        let c2 = repo
            .find(id2)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert_eq!(c2.remote_url, "/manga/bulk-test/2v2");
        assert_eq!(c2.remote_scanlators, Vec::<String>::new());
        assert_eq!(c2.remote_order, 20.0);

        // Rows guarded by the manga_id filter are left alone.
        repo.update_bulk(
            other_manga,
            vec![(
                id1,
                "wrong".to_string(),
                "wrong".to_string(),
                Vec::new(),
                None,
                None,
                None,
                99.0,
            )],
        )
        .await
        .expect("update_bulk must succeed");

        let untouched = repo
            .find(id1)
            .await
            .expect("find must succeed")
            .expect("chapter should exist");
        assert_eq!(untouched.remote_url, "/manga/bulk-test/1v2");
        assert_eq!(untouched.remote_order, 10.0);

        db.close().await;
    }
}