//! History domain entity: per-chapter reading history entries.

use serde::{Deserialize, Serialize};

/// A per-chapter reading history entry.
///
/// One row per chapter (chapter_id is UNIQUE): records when a chapter was
/// read and for how long. `read_at` is NULL until the chapter has been read.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct History {
    pub id: i64,
    pub manga_id: i64,
    pub chapter_id: i64,
    /// Unix timestamp (milliseconds) when the chapter was read; None until read.
    pub read_at: Option<i64>,
    /// Accumulated reading time in seconds.
    pub read_duration: i64,
}
