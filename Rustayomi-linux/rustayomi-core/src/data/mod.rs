//Data access layer: SQLite connection management, migrations, and the
//repository implementations (Ticket #02).

pub mod backup;
pub mod category;
pub mod chapter;
pub mod chapter_page_refresh;
pub mod db;
pub mod download;
pub mod json_columns;
pub mod library_update;
pub mod manga;
pub mod migrate;
pub mod migration;
pub mod performance;
pub mod scheduler; // Hybrid scheduler and background tasks (Ticket #09)
pub mod source;
pub mod sync;
pub mod track;
pub mod history;

pub use backup::{Backup, BackupChapter, BackupCategory, BackupHistory, BackupManga, BackupFlags, BackupRepository, BackupSource, BackupTracking};
pub use db::{Database, DatabaseConfig};
pub use library_update::{
    LibraryUpdateConfig, LibraryUpdateService, NullUpdater, SourceUpdater, UpdateItem,
    UpdateProgress, UpdateStatus,
};
pub use migrate::{migrate, Migration};

// Re-export repository traits for convenient access
pub use manga::MangaRepository;
pub use chapter::ChapterRepository;
pub use category::CategoryRepository;
pub use track::TrackRepository;
pub use source::SourceRepository;
pub use history::HistoryRepository;
pub use scheduler::{HybridScheduler, SchedulerConfig, SchedulerProgress, SchedulerState, SchedulerError, UpdateTask};
