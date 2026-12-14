//! Sync module
//!
//! Modules for backup scheduling and Google Drive integration.
//! Based on the spec from .scratch/features/06-backups-gdrive.md

pub mod gdrive;
pub mod backup_schedule;
pub mod gdrive_client_config;
pub mod gdrive_credentials_store;
pub mod gdrive_loopback;
pub mod backup_orchestrator;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sync_mod_imports() {
        // Verify modules can be imported
        use crate::data::sync::gdrive::GDriveConfig;
        use crate::data::sync::backup_schedule::BackupSchedule;
        use crate::data::sync::gdrive_credentials_store::GDriveCredentialStore;
    }
}