//History repository: CRUD operations for reading history entries.
//
//Port of Mihon's `HistoryQueries` with sqlx 0.9 positional bind parameters.
//
//The `history` table holds one entry per chapter (`chapter_id` is UNIQUE):
//`read_at` stays NULL until the chapter has been read and then holds a Unix
//timestamp in milliseconds; `read_duration` accumulates reading time in
//seconds. Deleting the parent manga or chapter cascades to history rows.

use async_trait::async_trait;
use sqlx::{Row, SqlitePool};

use crate::domain::history::History;
use crate::error::AppError;

/// Trait for reading-history operations.
#[async_trait]
pub trait HistoryRepository: Send + Sync {
    /// Finds a history entry by its internal id.
    async fn find(&self, id: i64) -> Result<Option<History>, AppError>;

    /// Finds the history entry for a chapter. One entry exists per chapter.
    async fn find_by_chapter(&self, chapter_id: i64) -> Result<Option<History>, AppError>;

    /// Returns all history entries for a manga, newest read first (unread
    /// entries last).
    async fn get_by_manga(&self, manga_id: i64) -> Result<Vec<History>, AppError>;

    /// Returns the most recently read entries across the library, newest
    /// first (unread entries last). Powers the "Recently read" UI.
    async fn recent(&self, limit: i64) -> Result<Vec<History>, AppError>;

    /// Inserts a history entry, or updates the existing entry for the same
    /// chapter. Returns the row id.
    async fn upsert(&self, history: &History) -> Result<i64, AppError>;

    /// Marks a chapter read (`Some(timestamp)`) or unread (`None`). Returns
    /// true if a history row was modified.
    async fn set_read_at(&self, id: i64, read_at: Option<i64>) -> Result<bool, AppError>;

    /// Adds reading time in seconds to a history entry. Returns true if a
    /// history row was modified.
    async fn add_read_duration(&self, id: i64, seconds: i64) -> Result<bool, AppError>;

    /// Deletes a history entry. Returns true if a row was deleted.
    async fn delete(&self, id: i64) -> Result<bool, AppError>;

    /// Deletes all history entries for a manga.
    async fn delete_by_manga(&self, manga_id: i64) -> Result<(), AppError>;
}

/// Sqlite implementation of `HistoryRepository`.
pub struct SqliteHistoryRepository {
    pool: SqlitePool,
}

impl SqliteHistoryRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl HistoryRepository for SqliteHistoryRepository {
    async fn find(&self, id: i64) -> Result<Option<History>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT id, manga_id, chapter_id, read_at, read_duration
            FROM history
            WHERE id = ?
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        Ok(Some(History {
            id: row.get::<i64, _>("id"),
            manga_id: row.get::<i64, _>("manga_id"),
            chapter_id: row.get::<i64, _>("chapter_id"),
            read_at: row.get::<Option<i64>, _>("read_at"),
            read_duration: row.get::<i64, _>("read_duration"),
        }))
    }

    async fn find_by_chapter(&self, chapter_id: i64) -> Result<Option<History>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT id, manga_id, chapter_id, read_at, read_duration
            FROM history
            WHERE chapter_id = ?
            "#,
        )
        .bind(chapter_id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        Ok(Some(History {
            id: row.get::<i64, _>("id"),
            manga_id: row.get::<i64, _>("manga_id"),
            chapter_id: row.get::<i64, _>("chapter_id"),
            read_at: row.get::<Option<i64>, _>("read_at"),
            read_duration: row.get::<i64, _>("read_duration"),
        }))
    }

    async fn get_by_manga(&self, manga_id: i64) -> Result<Vec<History>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT id, manga_id, chapter_id, read_at, read_duration
            FROM history
            WHERE manga_id = ?
            ORDER BY read_at DESC NULLS LAST
            "#,
        )
        .bind(manga_id)
        .fetch_all(&self.pool)
        .await?;

        let entries = rows
            .into_iter()
            .map(|row| {
                Ok::<History, sqlx::Error>(History {
                    id: row.get::<i64, _>("id"),
                    manga_id: row.get::<i64, _>("manga_id"),
                    chapter_id: row.get::<i64, _>("chapter_id"),
                    read_at: row.get::<Option<i64>, _>("read_at"),
                    read_duration: row.get::<i64, _>("read_duration"),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(entries)
    }

    async fn recent(&self, limit: i64) -> Result<Vec<History>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT id, manga_id, chapter_id, read_at, read_duration
            FROM history
            ORDER BY read_at DESC NULLS LAST
            LIMIT ?
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        let entries = rows
            .into_iter()
            .map(|row| {
                Ok::<History, sqlx::Error>(History {
                    id: row.get::<i64, _>("id"),
                    manga_id: row.get::<i64, _>("manga_id"),
                    chapter_id: row.get::<i64, _>("chapter_id"),
                    read_at: row.get::<Option<i64>, _>("read_at"),
                    read_duration: row.get::<i64, _>("read_duration"),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(entries)
    }

    async fn upsert(&self, history: &History) -> Result<i64, AppError> {
        // One entry per chapter: a conflicting chapter_id updates the stored
        // read_at and read_duration instead of inserting a duplicate row.
        // RETURNING id works on both paths (fresh insert and conflict update).
        let id = sqlx::query(
            r#"
            INSERT INTO history(manga_id, chapter_id, read_at, read_duration)
            VALUES (?,?,?,?)
            ON CONFLICT(chapter_id) DO UPDATE SET
                read_at = excluded.read_at,
                read_duration = excluded.read_duration
            RETURNING id
            "#,
        )
        .bind(history.manga_id)
        .bind(history.chapter_id)
        .bind(history.read_at)
        .bind(history.read_duration)
        .fetch_one(&self.pool)
        .await?
        .get::<i64, _>("id");

        Ok(id)
    }

    async fn set_read_at(&self, id: i64, read_at: Option<i64>) -> Result<bool, AppError> {
        // Binding Option<i64> writes NULL for None (unread), matching Mihon's
        // history reset behavior.
        let result = sqlx::query("UPDATE history SET read_at = ? WHERE id = ?")
            .bind(read_at)
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn add_read_duration(&self, id: i64, seconds: i64) -> Result<bool, AppError> {
        let result =
            sqlx::query("UPDATE history SET read_duration = read_duration + ? WHERE id = ?")
                .bind(seconds)
                .bind(id)
                .execute(&self.pool)
                .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn delete(&self, id: i64) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM history WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn delete_by_manga(&self, manga_id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM history WHERE manga_id = ?")
            .bind(manga_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::manga::{MangaRepository, SqliteMangaRepository};
    use crate::data::{migrate, Database};
    use crate::domain::manga::Manga;

    async fn setup_test_db() -> (SqliteHistoryRepository, Database) {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory db must open");
        migrate(db.pool()).await.expect("migrate must succeed");
        let repo = SqliteHistoryRepository::new(db.pool().clone());
        (repo, db)
    }

    /// Seeds one manga (through the real manga repository) and `count`
    /// chapters with plain SQL, so the history foreign keys resolve without
    /// depending on the chapter repository. Returns the manga id and chapter ids.
    async fn seed_manga_and_chapters(db: &Database, count: i64) -> (i64, Vec<i64>) {
        let manga_repo = SqliteMangaRepository::new(db.pool().clone());

        let manga = Manga {
            source_id: 1,
            url: "/manga/history-test".to_string(),
            title: "History Test Manga".to_string(),
            ..Default::default()
        };
        let manga_id = manga_repo.create(&manga).await.expect("manga must insert");

        let mut chapter_ids = Vec::new();
        for i in 0..count {
            let chapter_id = sqlx::query(
                "INSERT INTO chapter(manga_id, remote_url, remote_name, remote_order)
                 VALUES (?,?,?,?)",
            )
            .bind(manga_id)
            .bind(format!("/manga/history-test/{i}"))
            .bind(format!("Chapter {i}"))
            .bind(i)
            .execute(db.pool())
            .await
            .expect("chapter must insert")
            .last_insert_rowid();
            chapter_ids.push(chapter_id);
        }

        (manga_id, chapter_ids)
    }

    /// Builds an unsaved history entry for a chapter.
    fn test_history(manga_id: i64, chapter_id: i64) -> History {
        History {
            id: 0,
            manga_id,
            chapter_id,
            read_at: None,
            read_duration: 0,
        }
    }

    #[tokio::test]
    async fn should_upsert_insert_then_update_same_chapter() {
        let (repo, db) = setup_test_db().await;
        let (_manga_id, chapter_ids) = seed_manga_and_chapters(&db, 1).await;
        let chapter_id = chapter_ids[0];

        let mut history = test_history(_manga_id, chapter_id);
        history.read_at = Some(1700000000000);
        history.read_duration = 30;

        let id = repo.upsert(&history).await.expect("upsert must insert");
        assert!(id > 0);

        let found = repo
            .find_by_chapter(chapter_id)
            .await
            .expect("find must succeed")
            .expect("row must exist");
        assert_eq!(found.id, id);
        assert_eq!(found.read_at, Some(1700000000000));
        assert_eq!(found.read_duration, 30);

        // Upserting the same chapter again updates instead of duplicating.
        let updated = History {
            id,
            manga_id: _manga_id,
            chapter_id,
            read_at: Some(1700000500000),
            read_duration: 90,
        };
        let id2 = repo.upsert(&updated).await.expect("upsert must update");
        assert_eq!(id2, id, "conflicting chapter_id must reuse the row");

        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM history WHERE chapter_id = ?")
            .bind(chapter_id)
            .fetch_one(db.pool())
            .await
            .expect("count must succeed");
        assert_eq!(rows, 1, "one history row per chapter");

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("row must exist");
        assert_eq!(found.read_at, Some(1700000500000));
        assert_eq!(found.read_duration, 90);

        db.close().await;
    }

    #[tokio::test]
    async fn should_find_by_chapter_and_return_none_on_miss() {
        let (repo, db) = setup_test_db().await;
        let (manga_id, chapter_ids) = seed_manga_and_chapters(&db, 2).await;

        let mut history = test_history(manga_id, chapter_ids[0]);
        history.read_at = Some(1700000000000);
        let _id = repo.upsert(&history).await.expect("upsert must insert");

        let found = repo
            .find_by_chapter(chapter_ids[0])
            .await
            .expect("find_by_chapter must succeed")
            .expect("entry must exist");
        assert_eq!(found.chapter_id, chapter_ids[0]);

        let miss = repo
            .find_by_chapter(chapter_ids[1])
            .await
            .expect("find_by_chapter must succeed");
        assert!(miss.is_none());

        let miss = repo.find(99999).await.expect("find must succeed");
        assert!(miss.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_order_get_by_manga_newest_first_with_nulls_last() {
        let (repo, db) = setup_test_db().await;
        let (manga_id, chapter_ids) = seed_manga_and_chapters(&db, 3).await;

        // Oldest, newest, then an unread entry (NULL read_at).
        let mut oldest = test_history(manga_id, chapter_ids[0]);
        oldest.read_at = Some(1700000000000);
        repo.upsert(&oldest).await.expect("upsert must insert");

        let mut newest = test_history(manga_id, chapter_ids[1]);
        newest.read_at = Some(1700000900000);
        repo.upsert(&newest).await.expect("upsert must insert");

        let unread = test_history(manga_id, chapter_ids[2]);
        repo.upsert(&unread).await.expect("upsert must insert");

        let entries = repo
            .get_by_manga(manga_id)
            .await
            .expect("get_by_manga must succeed");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].chapter_id, chapter_ids[1], "newest read first");
        assert_eq!(entries[0].read_at, Some(1700000900000));
        assert_eq!(entries[1].chapter_id, chapter_ids[0]);
        assert_eq!(entries[2].chapter_id, chapter_ids[2], "unread last");
        assert_eq!(entries[2].read_at, None);

        db.close().await;
    }

    #[tokio::test]
    async fn should_return_recent_entries_newest_first_and_respect_limit() {
        let (repo, db) = setup_test_db().await;
        let (manga_id, chapter_ids) = seed_manga_and_chapters(&db, 4).await;

        // Read three chapters at increasing times, leave the fourth unread.
        for (i, &chapter_id) in chapter_ids.iter().take(3).enumerate() {
            let mut history = test_history(manga_id, chapter_id);
            history.read_at = Some(1700000000000 + i as i64 * 1000);
            repo.upsert(&history).await.expect("upsert must insert");
        }
        let unread = test_history(manga_id, chapter_ids[3]);
        repo.upsert(&unread).await.expect("upsert must insert");

        let recent = repo.recent(2).await.expect("recent must succeed");
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].chapter_id, chapter_ids[2], "newest read first");
        assert_eq!(recent[1].chapter_id, chapter_ids[1]);

        // A limit larger than the row count returns everything, with the
        // unread entry ordered last.
        let all = repo.recent(10).await.expect("recent must succeed");
        assert_eq!(all.len(), 4);
        assert_eq!(all[3].chapter_id, chapter_ids[3]);
        assert_eq!(all[3].read_at, None);

        db.close().await;
    }

    #[tokio::test]
    async fn should_set_read_at_to_timestamp_and_back_to_null() {
        let (repo, db) = setup_test_db().await;
        let (manga_id, chapter_ids) = seed_manga_and_chapters(&db, 1).await;

        let history = test_history(manga_id, chapter_ids[0]);
        let id = repo.upsert(&history).await.expect("upsert must insert");

        let marked = repo
            .set_read_at(id, Some(1700000100000))
            .await
            .expect("set_read_at must succeed");
        assert!(marked);
        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("row must exist");
        assert_eq!(found.read_at, Some(1700000100000));

        let unmarked = repo
            .set_read_at(id, None)
            .await
            .expect("set_read_at must succeed");
        assert!(unmarked);
        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("row must exist");
        assert_eq!(found.read_at, None, "unread resets read_at to NULL");

        let miss = repo
            .set_read_at(99999, Some(1700000100000))
            .await
            .expect("set_read_at must succeed");
        assert!(!miss);

        db.close().await;
    }

    #[tokio::test]
    async fn should_accumulate_read_duration() {
        let (repo, db) = setup_test_db().await;
        let (manga_id, chapter_ids) = seed_manga_and_chapters(&db, 1).await;

        let mut history = test_history(manga_id, chapter_ids[0]);
        history.read_duration = 120;
        let id = repo.upsert(&history).await.expect("upsert must insert");

        let added = repo
            .add_read_duration(id, 60)
            .await
            .expect("add_read_duration must succeed");
        assert!(added);
        let added = repo
            .add_read_duration(id, 45)
            .await
            .expect("add_read_duration must succeed");
        assert!(added);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("row must exist");
        assert_eq!(found.read_duration, 225);

        let miss = repo
            .add_read_duration(99999, 60)
            .await
            .expect("add_read_duration must succeed");
        assert!(!miss);

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_once_then_report_missing() {
        let (repo, db) = setup_test_db().await;
        let (manga_id, chapter_ids) = seed_manga_and_chapters(&db, 1).await;

        let history = test_history(manga_id, chapter_ids[0]);
        let id = repo.upsert(&history).await.expect("upsert must insert");

        let deleted = repo.delete(id).await.expect("delete must succeed");
        assert!(deleted);

        let again = repo.delete(id).await.expect("delete must succeed");
        assert!(!again);

        let found = repo.find(id).await.expect("find must succeed");
        assert!(found.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_by_manga_only_removing_that_mangas_rows() {
        let (repo, db) = setup_test_db().await;

        let (manga_a_id, chapter_a_ids) = seed_manga_and_chapters(&db, 2).await;

        // A second manga with its own chapter.
        let manga_repo = SqliteMangaRepository::new(db.pool().clone());
        let manga_b = Manga {
            source_id: 1,
            url: "/manga/history-test-b".to_string(),
            title: "History Test Manga B".to_string(),
            ..Default::default()
        };
        let manga_b_id = manga_repo
            .create(&manga_b)
            .await
            .expect("manga must insert");
        let chapter_b_id = sqlx::query(
            "INSERT INTO chapter(manga_id, remote_url, remote_name, remote_order)
                 VALUES (?,?,?,?)",
        )
        .bind(manga_b_id)
        .bind("/manga/history-test-b/0")
        .bind("Chapter B0")
        .bind(0i64)
        .execute(db.pool())
        .await
        .expect("chapter must insert")
        .last_insert_rowid();

        let mut history_a = test_history(manga_a_id, chapter_a_ids[0]);
        history_a.read_at = Some(1700000000000);
        repo.upsert(&history_a).await.expect("upsert must insert");
        let mut history_a2 = test_history(manga_a_id, chapter_a_ids[1]);
        history_a2.read_at = Some(1700000001000);
        repo.upsert(&history_a2).await.expect("upsert must insert");
        let mut history_b = test_history(manga_b_id, chapter_b_id);
        history_b.read_at = Some(1700000002000);
        repo.upsert(&history_b).await.expect("upsert must insert");

        repo.delete_by_manga(manga_a_id)
            .await
            .expect("delete_by_manga must succeed");

        let remaining = repo.recent(100).await.expect("recent must succeed");
        assert_eq!(remaining.len(), 1, "only manga B's entry survives");
        assert_eq!(remaining[0].manga_id, manga_b_id);
        assert_eq!(remaining[0].chapter_id, chapter_b_id);

        db.close().await;
    }

    #[tokio::test]
    async fn should_cascade_delete_history_when_manga_is_deleted() {
        let (repo, db) = setup_test_db().await;
        let (manga_id, chapter_ids) = seed_manga_and_chapters(&db, 2).await;

        let mut history = test_history(manga_id, chapter_ids[0]);
        history.read_at = Some(1700000000000);
        repo.upsert(&history).await.expect("upsert must insert");

        let manga_repo = SqliteMangaRepository::new(db.pool().clone());
        let deleted = manga_repo
            .delete(manga_id)
            .await
            .expect("manga delete must succeed");
        assert!(deleted);

        let remaining = repo
            .get_by_manga(manga_id)
            .await
            .expect("get_by_manga must succeed");
        assert!(
            remaining.is_empty(),
            "history rows must cascade with the manga"
        );

        let all = repo.recent(100).await.expect("recent must succeed");
        assert!(all.is_empty());

        db.close().await;
    }
}
