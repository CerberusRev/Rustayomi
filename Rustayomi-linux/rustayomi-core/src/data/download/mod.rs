//! Download continuity module
//!
//! Download queue persistence and resume logic (Feature 7).

pub mod repository;

pub use repository::{
    create_download_queue_table, DownloadItem, DownloadProgress, DownloadRepository,
    DownloadStatus, SqliteDownloadRepository,
};
