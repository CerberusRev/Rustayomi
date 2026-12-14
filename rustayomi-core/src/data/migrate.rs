//! Schema migration runner
//!
//! Embeds the SQL files under `src/data/migrations/` and applies them in
//! filename order inside a transaction each, recording progress in the
//! `_sqlx_migrations` table (sqlx's standard format, readable by external
//! tooling).

use sqlx::{Pool, Sqlite, Transaction};
use sqlx::AssertSqlSafe;
use crate::error::AppError;

/// A migration step with its name and SQL content.
#[derive(Debug, Clone)]
pub struct Migration {
    pub name: String,
    pub sql: String,
}

/// Runs all embedded migrations in order.
///
/// Already-applied migrations (recorded with `success = 1`) are skipped, so
/// calling `migrate` repeatedly is idempotent.
pub async fn migrate(pool: &Pool<Sqlite>) -> Result<(), AppError> {
    ensure_migrations_table(pool).await?;
    let applied = applied_versions(pool).await?;
    let migrations = load_migrations();

    for migration in migrations {
        let version = version_of(&migration.name);
        if applied.contains(&version) {
            continue;
        }

        let mut tx: Transaction<'_, Sqlite> = pool.begin().await
            .map_err(|e| AppError::Migration(format!("failed to begin transaction: {e}")))?;

        // Apply the migration SQL
        for statement in split_sql_statements(&migration.sql) {
            if statement.trim().is_empty() {
                continue;
            }
            sqlx::query(AssertSqlSafe(statement))
                .execute(&mut *tx)
                .await
                .map_err(|e| AppError::Migration(format!("migration {} failed: {}", migration.name, e)))?;
        }

        // Record the migration as applied
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, installed_on, success, checksum, execution_time)
             VALUES (?, ?, datetime('now'), 1, ?, 0)"
        )
        .bind(version)
        .bind(&migration.name)
        .bind(format!("{:x}", md5_of(&migration.sql)))
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Migration(format!("failed to record migration {}: {}", migration.name, e)))?;

        tx.commit().await
            .map_err(|e| AppError::Migration(format!("failed to commit migration {}: {}", migration.name, e)))?;
    }

    Ok(())
}

async fn ensure_migrations_table(pool: &Pool<Sqlite>) -> Result<(), AppError> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS _sqlx_migrations (
            version BIGINT PRIMARY KEY,
            description TEXT NOT NULL,
            installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            success BOOLEAN NOT NULL,
            checksum BLOB,
            execution_time BIGINT NOT NULL
        )",
    )
    .execute(pool)
    .await
    .map_err(|e| AppError::Migration(format!("failed to create _sqlx_migrations: {e}")))?;
    Ok(())
}

/// Versions (leading number of the filename) already applied successfully.
async fn applied_versions(pool: &Pool<Sqlite>) -> Result<Vec<i64>, AppError> {
    let rows: Vec<(i64,)> = sqlx::query_as("SELECT version FROM _sqlx_migrations WHERE success = 1")
        .fetch_all(pool)
        .await
        .map_err(|e| AppError::Migration(format!("failed to read _sqlx_migrations: {e}")))?;
    Ok(rows.into_iter().map(|(v,)| v).collect())
}

/// Extracts the numeric version from a migration name like `"0001_initial"`.
fn version_of(name: &str) -> i64 {
    let digits: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().unwrap_or(0)
}

fn load_migrations() -> Vec<Migration> {
    vec![
        Migration {
            name: "0001_initial".to_string(),
            sql: include_str!("migrations/0001_initial.sql").to_string(),
        },
        Migration {
            name: "0002_chapter_page_refresh".to_string(),
            sql: include_str!("migrations/0002_chapter_page_refresh.sql").to_string(),
        },
    ]
}

/// Splits a migration script into individual statements.
///
/// Splits on `;` but ignores delimiters inside `--` line comments, so
/// semicolons appearing in comment prose do not produce bogus fragments
/// (the migration files are extensively commented).
fn split_sql_statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();

    for line in sql.lines() {
        // Comment lines are skipped entirely: semicolons in comment prose
        // must not terminate a statement.
        if line.trim_start().starts_with("--") {
            continue;
        }
        current.push_str(line);
        current.push('\n');
        if line.trim_end().ends_with(';') {
            statements.push(current.trim().to_string());
            current.clear();
        }
    }

    if !current.trim().is_empty() {
        statements.push(current.trim().to_string());
    }

    statements
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect()
}

fn md5_of(sql: &str) -> u64 {
    // Simple FNV-1a 64-bit checksum; the sqlx migration table stores a checksum
    // text, so use a hex digest implemented inline for portability.
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in sql.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
