//! Google Drive credential storage (Feature 6, Phase 2)
//!
//! Persists OAuth credentials in SQLite. Desktop and Android share this via
//! tetsuyomi-core. Column naming follows a simple key/value store so future
//! settings (schedule, wifi-only flag, keep_last) can live beside them.
//!
//! The client secret is sensitive but is treated the same way Google's own
//! installed-app flow treats it: not a bearer secret, safe at rest in the
//! app's private database. A future hardening pass can move it to the OS
//! keyring (desktop) / Keystore (Android) without changing callers, because
//! access goes through this store's trait.

use async_trait::async_trait;
use sqlx::SqlitePool;

use crate::data::sync::gdrive::GDriveCredentials;
use crate::error::AppError;

/// Key under which the serialized credentials JSON is stored
pub const CREDENTIALS_KEY: &str = "gdrive.credentials.json";

/// Storage for Google Drive OAuth credentials
#[async_trait]
pub trait GDriveCredentialStore: Send + Sync {
    /// Load stored credentials, if any
    async fn load(&self) -> Result<Option<GDriveCredentials>, AppError>;

    /// Save (or overwrite) credentials
    async fn save(&self, credentials: &GDriveCredentials) -> Result<(), AppError>;

    /// Remove stored credentials (user signed out)
    async fn clear(&self) -> Result<(), AppError>;
}

/// Sqlite-backed credential store
pub struct SqliteGDriveCredentialStore {
    pool: SqlitePool,
}

impl SqliteGDriveCredentialStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GDriveCredentialStore for SqliteGDriveCredentialStore {
    async fn load(&self) -> Result<Option<GDriveCredentials>, AppError> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT value FROM app_settings WHERE key = ?")
                .bind(CREDENTIALS_KEY)
                .fetch_optional(&self.pool)
                .await?;

        let Some((json,)) = row else {
            return Ok(None);
        };

        let creds: GDriveCredentials = serde_json::from_str(&json)
            .map_err(AppError::Serialization)?;
        Ok(Some(creds))
    }

    async fn save(&self, credentials: &GDriveCredentials) -> Result<(), AppError> {
        let json = serde_json::to_string(credentials)?;
        sqlx::query(
            "INSERT INTO app_settings (key, value) VALUES (?, ?) \
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        )
        .bind(CREDENTIALS_KEY)
        .bind(json)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn clear(&self) -> Result<(), AppError> {
        sqlx::query("DELETE FROM app_settings WHERE key = ?")
            .bind(CREDENTIALS_KEY)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// Creates the `app_settings` key/value table.
pub async fn create_app_settings_table(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::query(
        r#"
    CREATE TABLE IF NOT EXISTS app_settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    )"#,
    )
    .execute(pool)
    .await
    .map_err(|e| AppError::Migration(format!("failed to create app_settings table: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_creds() -> GDriveCredentials {
        GDriveCredentials {
            client_id: "cid.apps.googleusercontent.com".to_string(),
            client_secret: "GOCSPX-test".to_string(),
            refresh_token: "1//rt-test".to_string(),
            is_valid: true,
        }
    }

    #[sqlx::test]
    async fn test_save_load_round_trip(pool: SqlitePool) {
        create_app_settings_table(&pool).await.unwrap();
        let store = SqliteGDriveCredentialStore::new(pool);

        assert!(store.load().await.unwrap().is_none());

        store.save(&test_creds()).await.unwrap();
        let loaded = store.load().await.unwrap().unwrap();
        assert_eq!(loaded, test_creds());
    }

    #[sqlx::test]
    async fn test_save_overwrites(pool: SqlitePool) {
        create_app_settings_table(&pool).await.unwrap();
        let store = SqliteGDriveCredentialStore::new(pool);

        store.save(&test_creds()).await.unwrap();
        let updated = GDriveCredentials {
            refresh_token: "1//rt-new".to_string(),
            ..test_creds()
        };
        store.save(&updated).await.unwrap();

        let loaded = store.load().await.unwrap().unwrap();
        assert_eq!(loaded.refresh_token, "1//rt-new");
    }

    #[sqlx::test]
    async fn test_clear(pool: SqlitePool) {
        create_app_settings_table(&pool).await.unwrap();
        let store = SqliteGDriveCredentialStore::new(pool);

        store.save(&test_creds()).await.unwrap();
        store.clear().await.unwrap();
        assert!(store.load().await.unwrap().is_none());

        // Clearing again is a no-op
        store.clear().await.unwrap();
    }

    #[sqlx::test]
    async fn test_android_creds_without_secret_round_trip(pool: SqlitePool) {
        create_app_settings_table(&pool).await.unwrap();
        let store = SqliteGDriveCredentialStore::new(pool);

        let android_creds = GDriveCredentials {
            client_secret: String::new(),
            ..test_creds()
        };
        store.save(&android_creds).await.unwrap();
        let loaded = store.load().await.unwrap().unwrap();
        assert_eq!(loaded.client_secret, "");
    }
}
