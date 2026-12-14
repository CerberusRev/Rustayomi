//Category repository: CRUD operations for reading list categories.
//
//Port of Mihon's `CategoryRepositoryImpl` with sqlx 0.9 positional bind parameters.
//
//Note: Mihon deletes categories with id <= 0 (placeholder/invalid IDs).

use async_trait::async_trait;
use sqlx::{Row, SqlitePool};

use crate::domain::category::Category;
use crate::error::AppError;

/// Trait for category operations.
#[async_trait]
pub trait CategoryRepository: Send + Sync {
    /// Returns all categories, ordered by sort_order.
    async fn all(&self) -> Result<Vec<Category>, AppError>;

    /// Finds a category by id.
    async fn find(&self, id: i64) -> Result<Option<Category>, AppError>;

    /// Creates a new category. Returns its assigned id.
    async fn create(&self, name: &str) -> Result<i64, AppError>;

    /// Updates a category's name. Returns true if any row was modified.
    async fn rename(&self, id: i64, name: &str) -> Result<bool, AppError>;

    /// Updates the sort order for multiple categories.
    /// Category ids are reordered according to the provided vector.
    async fn set_sort_order(&self, ordered_ids: &[i64]) -> Result<(), AppError>;

    /// Deletes a category by id. Returns true if a row was deleted.
    ///
    /// Mihon's behavior: categories with id <= 0 are protected from deletion
    /// (these are placeholder categories like "All" or "Uncategorized").
    async fn delete(&self, id: i64) -> Result<bool, AppError>;
}

/// Sqlite implementation of `CategoryRepository`.
pub struct SqliteCategoryRepository {
    pool: SqlitePool,
}

impl SqliteCategoryRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CategoryRepository for SqliteCategoryRepository {
    async fn all(&self) -> Result<Vec<Category>, AppError> {
        let rows = sqlx::query("SELECT id, name, `order`, flags FROM category ORDER BY `order`")
            .fetch_all(&self.pool)
            .await?;

        let categories = rows
            .into_iter()
            .map(|row| {
                Ok::<Category, sqlx::Error>(Category {
                    id: row.get::<i64, _>("id"),
                    name: row.get::<String, _>("name"),
                    order: row.get::<i32, _>("order"),
                    flags: row.get::<i64, _>("flags"),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(categories)
    }

    async fn find(&self, id: i64) -> Result<Option<Category>, AppError> {
        let row = sqlx::query("SELECT id, name, `order`, flags FROM category WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;

        Ok(row.map(|row| Category {
            id: row.get::<i64, _>("id"),
            name: row.get::<String, _>("name"),
            order: row.get::<i32, _>("order"),
            flags: row.get::<i64, _>("flags"),
        }))
    }

    async fn create(&self, name: &str) -> Result<i64, AppError> {
        let id = sqlx::query(
            "INSERT INTO category (name, `order`) VALUES (?, (SELECT IFNULL(MAX(`order`), 0) + 1 FROM category))",
        )
        .bind(name)
        .execute(&self.pool)
        .await?
        .last_insert_rowid();

        Ok(id)
    }

    async fn rename(&self, id: i64, name: &str) -> Result<bool, AppError> {
        let result = sqlx::query("UPDATE category SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    async fn set_sort_order(&self, ordered_ids: &[i64]) -> Result<(), AppError> {
        // Mihon sets order to the index in the provided list.
        // To avoid UNIQUE constraint violations during reassignment, we use a two-phase approach:
        // 1. Shift existing orders to negative values (temporarily out of range)
        // 2. Set target orders from the list

        if ordered_ids.is_empty() {
            return Ok(());
        }

        // Get max current order to shift values sufficiently
        let max_order: i32 = sqlx::query_scalar("SELECT IFNULL(MAX(`order`), 0) FROM category")
            .fetch_one(&self.pool)
            .await?;

        // Compute shift: need to make all current orders negative, then set new orders 0..n
        // Shift amount = max_order + ordered_ids.len() + 1 to ensure all shifted values are negative
        let shift = max_order + ordered_ids.len() as i32 + 1;

        // Phase 1: Shift all orders to negative values
        sqlx::query("UPDATE category SET `order` = `order` - ? WHERE `order` >= 0")
            .bind(shift)
            .execute(&self.pool)
            .await?;

        // Phase 2: Set target orders from the provided list
        for (index, &id) in ordered_ids.iter().enumerate() {
            sqlx::query("UPDATE category SET `order` = ? WHERE id = ?")
                .bind(index as i32)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        Ok(())
    }

    async fn delete(&self, id: i64) -> Result<bool, AppError> {
        // Guard: do not delete placeholder categories (id <= 0)
        if id <= 0 {
            return Ok(false);
        }

        let result = sqlx::query("DELETE FROM category WHERE id = ?")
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

    async fn setup_test_db() -> (SqliteCategoryRepository, Database) {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory database must open");

        // Run the real schema, which also seeds the system category (id 0,
        // empty name, order -1).
        migrate(db.pool()).await.expect("migrate must succeed");

        let repo = SqliteCategoryRepository::new(db.pool().clone());
        (repo, db)
    }

    #[tokio::test]
    async fn should_create_and_find_category_round_trip() {
        let (repo, db) = setup_test_db().await;

        let id = repo.create("Reading").await.expect("create must succeed");
        assert!(id > 0);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("category should exist");
        assert_eq!(found.id, id);
        assert_eq!(found.name, "Reading");
        assert_eq!(found.flags, 0);
        // First user category sorts above the system category (-1).
        assert_eq!(found.order, 0);

        // A missing id reads back as None.
        let missing = repo.find(9_999).await.expect("find must succeed");
        assert!(missing.is_none());

        db.close().await;
    }

    #[tokio::test]
    async fn should_order_all_with_system_category_first() {
        let (repo, db) = setup_test_db().await;

        // The migration seeds the system category (id 0, order -1).
        let categories = repo.all().await.expect("all must succeed");
        assert_eq!(categories.len(), 1);
        assert_eq!(categories[0].id, 0);
        assert_eq!(categories[0].name, "");
        assert_eq!(categories[0].order, -1);

        repo.create("Reading").await.expect("create must succeed");
        repo.create("Paused").await.expect("create must succeed");
        repo.create("Plan").await.expect("create must succeed");

        let categories = repo.all().await.expect("all must succeed");
        let names: Vec<&str> = categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["", "Reading", "Paused", "Plan"]);
        let orders: Vec<i32> = categories.iter().map(|c| c.order).collect();
        assert_eq!(orders, vec![-1, 0, 1, 2]);

        db.close().await;
    }

    #[tokio::test]
    async fn should_reject_duplicate_order_from_raw_insert() {
        let (repo, db) = setup_test_db().await;
        repo.create("Reading").await.expect("create must succeed");

        // `order` carries a UNIQUE constraint; a raw insert colliding with an
        // existing order must fail rather than silently reorder rows.
        let duplicate = sqlx::query("INSERT INTO category (name, `order`) VALUES ('Dupe', 0)")
            .execute(db.pool())
            .await;
        assert!(duplicate.is_err(), "duplicate `order` must violate UNIQUE");

        db.close().await;
    }

    #[tokio::test]
    async fn should_rename_category_true_for_existing_false_for_missing() {
        let (repo, db) = setup_test_db().await;
        let id = repo.create("Reading").await.expect("create must succeed");

        let renamed = repo.rename(id, "Currently Reading").await.expect("rename must succeed");
        assert!(renamed);

        let found = repo
            .find(id)
            .await
            .expect("find must succeed")
            .expect("category should exist");
        assert_eq!(found.name, "Currently Reading");

        // Renaming a missing id reports false.
        let missing = repo.rename(9_999, "Nope").await.expect("rename must succeed");
        assert!(!missing);

        db.close().await;
    }

    #[tokio::test]
    async fn should_set_sort_order_reorders_categories() {
        let (repo, db) = setup_test_db().await;
        let reading = repo.create("Reading").await.expect("create must succeed");
        let paused = repo.create("Paused").await.expect("create must succeed");
        let plan = repo.create("Plan").await.expect("create must succeed");

        // Reverse the original creation order.
        repo.set_sort_order(&[plan, paused, reading])
            .await
            .expect("set_sort_order must succeed");

        let categories = repo.all().await.expect("all must succeed");
        let names: Vec<&str> = categories
            .iter()
            .filter(|c| c.id != 0)
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, vec!["Plan", "Paused", "Reading"]);
        let orders: Vec<i32> = categories
            .iter()
            .filter(|c| c.id != 0)
            .map(|c| c.order)
            .collect();
        assert_eq!(orders, vec![0, 1, 2]);

        db.close().await;
    }

    #[tokio::test]
    async fn should_delete_category_true_then_false() {
        let (repo, db) = setup_test_db().await;
        let id = repo.create("Reading").await.expect("create must succeed");

        let deleted = repo.delete(id).await.expect("delete must succeed");
        assert!(deleted);

        let found = repo.find(id).await.expect("find must succeed");
        assert!(found.is_none());

        // Deleting the same id again reports false.
        let again = repo.delete(id).await.expect("delete must succeed");
        assert!(!again);

        // The system category (id 0, seeded by the migration) is protected.
        let system = repo.delete(0).await.expect("delete must succeed");
        assert!(!system);
        let system_category = repo
            .find(0)
            .await
            .expect("find must succeed")
            .expect("system category should survive");
        assert_eq!(system_category.id, 0);

        db.close().await;
    }
}