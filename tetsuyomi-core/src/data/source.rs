// Source repository: CRUD operations for source metadata.
//
// Port of Mihon's `SourceRepositoryImpl` with sqlx 0.9 positional bind parameters.
//
// The `source` table stores imported sources (both built-in and user-imported).
// The `stub_source` entry represents missing external sources for backup compatibility.
//
// Mihon only persists the source registry triple (id, name, lang); the full
// runtime source lives in an extension APK. Stub sources written by backup
// restore carry negative ids and round-trip here unchanged, since the id is a
// plain INTEGER primary key.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::domain::source::{Lang, SourceInfo};
use crate::error::AppError;

/// A registered source as persisted in the `source` table.
///
/// Mirrors Mihon's persisted source triple: id, display name, and language
/// code. Everything else about a source (URL, API flag) is runtime state owned
/// by the extension, not the database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRecord {
    pub id: i64,
    pub name: String,
    /// Lowercase language code, e.g. `"en"`, `"ja"`.
    pub language: String,
}

impl From<&SourceInfo> for SourceRecord {
    fn from(info: &SourceInfo) -> Self {
        Self {
            id: info.id,
            name: info.name.clone(),
            language: info.lang.code().to_string(),
        }
    }
}

impl From<&SourceRecord> for SourceInfo {
    fn from(record: &SourceRecord) -> Self {
        Self {
            id: record.id,
            name: record.name.clone(),
            url: String::new(),
            lang: Lang::from_code(&record.language),
            api: false,
        }
    }
}

/// Trait for source registry operations.
#[async_trait]
pub trait SourceRepository: Send + Sync {
    /// Gets all registered sources, ordered by name.
    async fn all(&self) -> Result<Vec<SourceRecord>, AppError>;

    /// Gets a source by id.
    async fn find(&self, id: i64) -> Result<Option<SourceRecord>, AppError>;

    /// Inserts a source or updates it in place on id conflict. Returns the id.
    async fn upsert(&self, record: &SourceRecord) -> Result<i64, AppError>;

    /// Imports a batch of sources atomically (backup restore path).
    async fn upsert_batch(&self, records: &[SourceRecord]) -> Result<(), AppError>;

    /// Deletes a source. Returns true if a row was deleted.
    async fn delete(&self, id: i64) -> Result<bool, AppError>;
}

/// Sqlite implementation of `SourceRepository`.
pub struct SqliteSourceRepository {
    pool: SqlitePool,
}

impl SqliteSourceRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SourceRepository for SqliteSourceRepository {
    async fn all(&self) -> Result<Vec<SourceRecord>, AppError> {
        let rows: Vec<(i64, String, String)> =
            sqlx::query_as("SELECT id, name, language FROM source ORDER BY name")
                .fetch_all(&self.pool)
                .await?;

        Ok(rows
            .into_iter()
            .map(|(id, name, language)| SourceRecord {
                id,
                name,
                language,
            })
            .collect())
    }

    async fn find(&self, id: i64) -> Result<Option<SourceRecord>, AppError> {
        let row: Option<(i64, String, String)> =
            sqlx::query_as("SELECT id, name, language FROM source WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;

        Ok(row.map(|(id, name, language)| SourceRecord {
            id,
            name,
            language,
        }))
    }

    async fn upsert(&self, record: &SourceRecord) -> Result<i64, AppError> {
        sqlx::query(
            r#"
            INSERT INTO source(id, name, language) VALUES (?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET name = excluded.name, language = excluded.language
            "#,
        )
        .bind(record.id)
        .bind(&record.name)
        .bind(&record.language)
        .execute(&self.pool)
        .await?;

        Ok(record.id)
    }

    async fn upsert_batch(&self, records: &[SourceRecord]) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await?;

        for record in records {
            sqlx::query(
                r#"
                INSERT INTO source(id, name, language) VALUES (?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET name = excluded.name, language = excluded.language
                "#,
            )
            .bind(record.id)
            .bind(&record.name)
            .bind(&record.language)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(())
    }

    async fn delete(&self, id: i64) -> Result<bool, AppError> {
        let result = sqlx::query("DELETE FROM source WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Database, migrate};

    async fn setup_test_db() -> (SqliteSourceRepository, Database) {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory db must open");
        migrate(db.pool()).await.expect("migrate must succeed");
        let repo = SqliteSourceRepository::new(db.pool().clone());
        (repo, db)
    }

    fn record(id: i64, name: &str, language: &str) -> SourceRecord {
        SourceRecord {
            id,
            name: name.to_string(),
            language: language.to_string(),
        }
    }

    #[tokio::test]
    async fn should_upsert_and_find_source() {
        let (repo, db) = setup_test_db().await;

        let source = record(2499283573021220255, "MangaDex", "en");
        let id = repo.upsert(&source).await.expect("upsert must succeed");
        assert_eq!(id, 2499283573021220255);

        let found = repo
            .find(2499283573021220255)
            .await
            .expect("find must succeed")
            .expect("source should exist");

        assert_eq!(found.id, 2499283573021220255);
        assert_eq!(found.name, "MangaDex");
        assert_eq!(found.language, "en");

        db.close().await;
    }

    #[tokio::test]
    async fn should_upsert_idempotently_on_same_id() {
        let (repo, db) = setup_test_db().await;

        let id = repo
            .upsert(&record(1, "Old Name", "ja"))
            .await
            .expect("first upsert must succeed");
        assert_eq!(id, 1);

        repo.upsert(&record(1, "New Name", "en"))
            .await
            .expect("second upsert must succeed");

        let all = repo.all().await.expect("all must succeed");
        assert_eq!(all.len(), 1, "upsert on the same id must not duplicate rows");
        assert_eq!(all[0].name, "New Name");
        assert_eq!(all[0].language, "en");

        db.close().await;
    }

    #[tokio::test]
    async fn should_order_sources_by_name() {
        let (repo, db) = setup_test_db().await;

        for (id, name) in [(3i64, "Webtoons"), (1, "MangaDex"), (2, "Bato.to")] {
            repo.upsert(&record(id, name, "en"))
                .await
                .expect("upsert must succeed");
        }

        let all = repo.all().await.expect("all must succeed");
        let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["Bato.to", "MangaDex", "Webtoons"]);

        db.close().await;
    }

    #[tokio::test]
    async fn should_import_batch_atomically() {
        let (repo, db) = setup_test_db().await;

        let batch = vec![
            record(1, "MangaDex", "en"),
            record(-2, "Missing Source", "ja"),
            record(3, "Bato.to", "en"),
        ];
        repo.upsert_batch(&batch)
            .await
            .expect("batch import must succeed");

        let all = repo.all().await.expect("all must succeed");
        assert_eq!(all.len(), 3, "batch import must insert every record");
        let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["Bato.to", "MangaDex", "Missing Source"]);

        // Re-importing overlapping data must update, not duplicate.
        let update = vec![record(1, "MangaDex Updated", "en"), record(4, "RawKuma", "zh")];
        repo.upsert_batch(&update)
            .await
            .expect("second batch import must succeed");

        let all = repo.all().await.expect("all must succeed after re-import");
        assert_eq!(all.len(), 4, "re-import must not duplicate rows");
        let mangadex = repo
            .find(1)
            .await
            .expect("find must succeed")
            .expect("source should exist");
        assert_eq!(mangadex.name, "MangaDex Updated");

        db.close().await;
    }

    #[tokio::test]
    async fn should_return_none_for_missing_source() {
        let (repo, db) = setup_test_db().await;

        let found = repo
            .find(9999)
            .await
            .expect("find must succeed on a miss");
        assert!(found.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_source_once() {
        let (repo, db) = setup_test_db().await;

        repo.upsert(&record(42, "Bato.to", "en"))
            .await
            .expect("upsert must succeed");

        let deleted = repo.delete(42).await.expect("delete must succeed");
        assert!(deleted, "delete of an existing source must return true");

        let deleted_again = repo.delete(42).await.expect("second delete must succeed");
        assert!(!deleted_again, "delete of a missing source must return false");

        let found = repo
            .find(42)
            .await
            .expect("find must succeed after delete");
        assert!(found.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_round_trip_negative_id_stub_source() {
        let (repo, db) = setup_test_db().await;

        // Backup restore writes stub sources with negative ids for external
        // sources missing from the device; these must persist unchanged.
        let stub = record(-123456789, "Stub: Missing Extension", "es");
        repo.upsert(&stub).await.expect("stub upsert must succeed");

        let found = repo
            .find(-123456789)
            .await
            .expect("find must succeed")
            .expect("stub source should exist");
        assert_eq!(found.id, -123456789);
        assert_eq!(found.name, "Stub: Missing Extension");
        assert_eq!(found.language, "es");

        db.close().await;
    }
}
