//! Backup orchestration: local backup + Google Drive upload + retention
//!
//! One call does the full end-to-end: create the gzip backup from the
//! database, upload it to the user's Drive "Tetsuyomi Backups" folder,
//! then prune old uploads beyond the retention limit.
//!
//! Based on the spec from .scratch/features/06-backups-gdrive.md

use crate::data::backup::BackupRepository;
use crate::data::sync::backup_schedule::{timestamp_to_name, BackupInterval, BackupSchedule};
use crate::data::sync::gdrive::{GDriveCredentials, GDriveService};
use crate::error::AppError;
use sqlx::SqlitePool;
use std::sync::Arc;

/// Result of a full end-to-end backup run
#[derive(Debug, Clone)]
pub struct BackupOutcome {
    /// Suggested file name (also the Drive file name)
    pub file_name: String,
    /// Size of the gzip archive in bytes
    pub backup_bytes: usize,
    /// Whether the archive reached Drive
    pub uploaded: bool,
    /// Drive file ID when uploaded
    pub gdrive_file_id: Option<String>,
    /// Upload error when `uploaded == false`
    pub upload_error: Option<String>,
    /// Number of old backups deleted by retention (Drive only)
    pub pruned: usize,
}

/// Configuration for an orchestrated run
#[derive(Debug, Clone)]
pub struct OrchestratorConfig {
    /// Backup flags (what data to include)
    pub include_chapters: bool,
    pub include_categories: bool,
    pub include_sources: bool,
    pub include_tracking: bool,
    pub include_history: bool,
    /// Upload to Google Drive after creating the local backup
    pub upload_to_gdrive: bool,
    /// Retention: keep the newest N backups on Drive (0 = keep all)
    pub keep_last: u32,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            include_chapters: true,
            include_categories: true,
            include_sources: true,
            include_tracking: true,
            include_history: true,
            upload_to_gdrive: true,
            keep_last: 5,
        }
    }
}

/// Run a full backup: create locally, optionally upload to Drive, prune.
///
/// The local backup is always created first and returned even if the
/// upload fails — the user never loses a backup because Drive was down.
pub async fn run_full_backup(
    pool: &SqlitePool,
    credentials: &GDriveCredentials,
    config: &OrchestratorConfig,
    now_unix: i64,
) -> Result<BackupOutcome, AppError> {
    // 1. Local backup (always)
    let repo = BackupRepository::new(pool.clone());
    let flags = crate::data::backup::BackupFlags {
        include_manga: true,
        include_categories: config.include_categories,
        include_chapters: config.include_chapters,
        include_sources: config.include_sources,
        include_tracking: config.include_tracking,
        include_history: config.include_history,
        include_client_data: true,
        include_server_settings: false,
        include_user_settings: true,
    };
    let data = repo.create_backup(&flags).await?;
    let file_name = format!("tetsuyomi-{}.proto.gz", timestamp_to_name(now_unix));
    let backup_bytes = data.len();

    // 2. Upload (optional, failure-tolerant)
    let mut outcome = BackupOutcome {
        file_name,
        backup_bytes,
        uploaded: false,
        gdrive_file_id: None,
        upload_error: None,
        pruned: 0,
    };

    if config.upload_to_gdrive {
        let http = Arc::new(
            crate::data::sync::gdrive::ReqwestGDriveHttp::new()?,
        );
        let service = GDriveService::new(http, credentials.clone());

        match service.upload_backup(&data, outcome.file_name.clone()).await {
            Ok(file) => {
                outcome.uploaded = true;
                outcome.gdrive_file_id = Some(file.id.clone());

                // 3. Retention on Drive (best-effort; count but don't fail the run)
                if config.keep_last > 0 {
                    outcome.pruned = service
                        .prune_old_backups(config.keep_last)
                        .await
                        .map(|deleted| deleted.len())
                        .unwrap_or(0);
                }
            }
            Err(e) => {
                outcome.upload_error = Some(e.to_string());
            }
        }
    }

    Ok(outcome)
}

/// Build a default schedule matching the orchestrator defaults.
pub fn default_schedule() -> BackupSchedule {
    BackupSchedule {
        enabled: true,
        interval: BackupInterval::Daily,
        last_backup_unix: None,
        upload_to_gdrive: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_orchestrator_config_defaults() {
        let config = OrchestratorConfig::default();
        assert!(config.upload_to_gdrive);
        assert_eq!(config.keep_last, 5);
        assert!(config.include_chapters);
    }

    #[test]
    fn test_default_schedule() {
        let schedule = default_schedule();
        assert!(schedule.enabled);
        assert_eq!(schedule.interval, BackupInterval::Daily);
        assert!(schedule.upload_to_gdrive);
        assert!(schedule.should_run(1_000_000)); // never ran before
    }

    #[sqlx::test]
    async fn test_run_full_backup_local_only(pool: SqlitePool) {
        crate::data::migrate::migrate(&pool).await.unwrap();

        let credentials = GDriveCredentials {
            client_id: "cid".to_string(),
            client_secret: "sec".to_string(),
            refresh_token: "rt".to_string(),
            is_valid: true,
        };
        // Upload disabled: pure local run
        let config = OrchestratorConfig {
            upload_to_gdrive: false,
            ..Default::default()
        };

        let outcome = run_full_backup(&pool, &credentials, &config, 1_700_000_000)
            .await
            .unwrap();

        assert!(!outcome.uploaded);
        assert!(outcome.gdrive_file_id.is_none());
        assert!(outcome.upload_error.is_none());
        assert_eq!(outcome.pruned, 0);
        assert_eq!(outcome.file_name, "tetsuyomi-20231114-221320.proto.gz");
        assert!(outcome.backup_bytes > 2);
    }
}
