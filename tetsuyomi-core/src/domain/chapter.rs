//! Chapter domain entity

use serde::{Deserialize, Serialize};

/// Content access state of a chapter, stored in the `remote_content_access` column
/// as an integer code.
///
/// This matches Mihon's `ContentAccess` enum semantics:
/// - 0: Open (fully accessible)
/// - 1: Unlocked (requires a key, but has one)
/// - 2: Locked (requires a key, but has none)
/// - 3: Scheduled (locked until a future `unlock_at` timestamp)
///
/// Code 3 with a null `unlock_at` is stored as Locked, not Scheduled.
/// This preserves Mihon database compatibility (ADR-0003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "SCREAMING_SNAKE_CASE")]
#[derive(Default)]
pub enum ContentAccess {
    #[serde(rename = "OPEN")]
    Open,
    #[serde(rename = "UNLOCKED")]
    Unlocked,
    #[serde(rename = "LOCKED")]
    #[default]
    Locked,
    #[serde(rename = "SCHEDULED")]
    Scheduled {
        /// Epoch milliseconds when access becomes unlocked; `None` means locked.
        unlock_at: i64,
    },
}

impl ContentAccess {
    /// Returns the integer code for the `chapter.remote_content_access` column.
    pub fn to_code(self) -> i64 {
        match self {
            ContentAccess::Open => 0,
            ContentAccess::Unlocked => 1,
            ContentAccess::Locked => 2,
            ContentAccess::Scheduled { .. } => 3,
        }
    }

    /// Port of Mihon's `ContentAccess.of(code, unlockAt)` function.
    /// Reads the `remote_content_access` code and optional `remote_unlock_at`
    /// to reconstruct the stored access state.
    ///
    /// Code 3 (Scheduled) with null unlock_at falls back to Locked, matching
    /// Mihon's behavior: "The access stored as [code], [Locked] for anything
    /// that can't be read back, so it's never shown as open."
    pub fn from_storage(code: i64, unlock_at: Option<i64>) -> Self {
        match code {
            0 => ContentAccess::Open,
            1 => ContentAccess::Unlocked,
            3 => unlock_at
                .map(|ts| ContentAccess::Scheduled { unlock_at: ts })
                .unwrap_or(ContentAccess::Locked),
            _ => ContentAccess::Locked,
        }
    }

    /// Returns the unlock timestamp for Scheduled chapters, or None otherwise.
    pub fn unlock_at(self) -> Option<i64> {
        match self {
            ContentAccess::Scheduled { unlock_at } => Some(unlock_at),
            _ => None,
        }
    }
}


/// A chapter as stored in the local database (`chapter` table, Mihon column
/// names).
///
/// `remote_number` is a nullable decimal string in Mihon; Tetsuyomi stores it
/// as a parsed float, or `None` when unparsable. `remote_order` is the source
/// ordering used by backups and the reader.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chapter {
    pub id: i64,
    pub manga_id: i64,
    pub remote_url: String,
    pub remote_name: String,
    pub remote_scanlators: Vec<String>,
    pub remote_volume: Option<String>,
    /// Chapter number as parsed from `remote_number`; `None` when unparsable.
    pub remote_number: Option<f64>,
    /// Epoch milliseconds the chapter was uploaded (`remote_date_upload`).
    pub remote_date_upload: Option<i64>,
    /// Source ordering, unique per manga (`remote_order`).
    pub remote_order: f64,
    /// Reader position within the chapter (`user_last_page_read`).
    pub last_page_read: i32,
    /// Whether all pages have been read (`user_read`).
    pub read: bool,
    /// Whether the chapter is bookmarked (`user_bookmark`).
    pub bookmark: bool,
    /// Epoch milliseconds of the last chapter-list fetch that saw this
    /// chapter (`state_date_fetch`).
    pub date_fetch: i64,
    /// Content access state; maps from `remote_content_access` (code) and
    /// `remote_unlock_at` via `ContentAccess::from_storage`.
    pub access: ContentAccess,
}

impl Default for Chapter {
    fn default() -> Self {
        Self {
            id: 0,
            manga_id: 0,
            remote_url: String::new(),
            remote_name: String::new(),
            remote_scanlators: Vec::new(),
            remote_volume: None,
            remote_number: None,
            remote_date_upload: None,
            remote_order: 0.0,
            last_page_read: 0,
            read: false,
            bookmark: false,
            date_fetch: 0,
            access: ContentAccess::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_round_trip_content_access_codes() {
        // Open, Unlocked map directly; Locked and Scheduled need special handling
        assert_eq!(ContentAccess::Open.to_code(), 0);
        assert_eq!(ContentAccess::Unlocked.to_code(), 1);
        assert_eq!(ContentAccess::Locked.to_code(), 2);
        assert_eq!(ContentAccess::Scheduled { unlock_at: 12345 }.to_code(), 3);

        // from_storage round-trips known codes
        assert_eq!(ContentAccess::from_storage(0, None), ContentAccess::Open);
        assert_eq!(ContentAccess::from_storage(1, None), ContentAccess::Unlocked);
        assert_eq!(ContentAccess::from_storage(2, None), ContentAccess::Locked);
    }

    #[test]
    fn should_store_scheduled_with_unlock_at() {
        let access = ContentAccess::Scheduled { unlock_at: 1700000000000 };
        assert_eq!(access.to_code(), 3);
        assert_eq!(access.unlock_at(), Some(1700000000000));

        let restored = ContentAccess::from_storage(3, Some(1700000000000));
        assert_eq!(restored, access);
    }

    #[test]
    fn should_fall_back_to_locked_for_scheduled_without_unlock_at() {
        // Mihon: code 3 with null unlock_at reads back as Locked
        let access = ContentAccess::from_storage(3, None);
        assert_eq!(access, ContentAccess::Locked);
    }

    #[test]
    fn should_fall_back_to_locked_for_unrecognized_codes() {
        assert_eq!(ContentAccess::from_storage(42, None), ContentAccess::Locked);
        assert_eq!(ContentAccess::from_storage(-1, None), ContentAccess::Locked);
        assert_eq!(ContentAccess::from_storage(100, Some(5000)), ContentAccess::Locked);
    }
}