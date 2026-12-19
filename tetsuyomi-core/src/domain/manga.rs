//! Manga domain entity

use serde::{Deserialize, Serialize};

/// Publication status of a manga, stored in the `manga.remote_status` column
/// as an integer code compatible with Mihon's `MangaStatus` enum (0-8).
///
/// [`MangaStatus::Planning`] is a Tetsuyomi extension carrying code 9; Mihon
/// reads it back as `Unknown` through its fallback mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MangaStatus {
    #[default]
    Unknown,
    Ongoing,
    Completed,
    Licensed,
    PublishingFinished,
    Cancelled,
    OnHold,
    Dropped,
    Upcoming,
    Planning,
}

impl MangaStatus {
    /// Mihon-compatible integer code for the `manga.remote_status` column.
    pub fn to_code(self) -> i64 {
        match self {
            MangaStatus::Unknown => 0,
            MangaStatus::Ongoing => 1,
            MangaStatus::Completed => 2,
            MangaStatus::Licensed => 3,
            MangaStatus::PublishingFinished => 4,
            MangaStatus::Cancelled => 5,
            MangaStatus::OnHold => 6,
            MangaStatus::Dropped => 7,
            MangaStatus::Upcoming => 8,
            MangaStatus::Planning => 9,
        }
    }

    /// Decodes a `manga.remote_status` code. Codes Mihon does not define fall
    /// back to [`MangaStatus::Unknown`], mirroring Mihon's `fromCode`.
    pub fn from_code(code: i64) -> Self {
        match code {
            1 => MangaStatus::Ongoing,
            2 => MangaStatus::Completed,
            3 => MangaStatus::Licensed,
            4 => MangaStatus::PublishingFinished,
            5 => MangaStatus::Cancelled,
            6 => MangaStatus::OnHold,
            7 => MangaStatus::Dropped,
            8 => MangaStatus::Upcoming,
            9 => MangaStatus::Planning,
            _ => MangaStatus::Unknown,
        }
    }
}

/// Chapter-fetch strategy for library updates, stored in the
/// `manga.remote_update_strategy` column as an ordinal compatible with
/// Mihon's `UpdateStrategy` enum (0-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UpdateStrategy {
    #[default]
    AlwaysUpdate,
    OnlyFetchOnce,
}

impl UpdateStrategy {
    /// Mihon-compatible ordinal for the `manga.remote_update_strategy` column.
    pub fn to_code(self) -> i64 {
        match self {
            UpdateStrategy::AlwaysUpdate => 0,
            UpdateStrategy::OnlyFetchOnce => 1,
        }
    }

    /// Decodes a `manga.remote_update_strategy` ordinal. Unknown values fall
    /// back to [`UpdateStrategy::AlwaysUpdate`] (the Mihon default).
    pub fn from_code(code: i64) -> Self {
        match code {
            1 => UpdateStrategy::OnlyFetchOnce,
            _ => UpdateStrategy::AlwaysUpdate,
        }
    }
}

/// Position of a page the reader bookmarked inside a chapter.
///
/// Not persisted by the 0001 schema; chapter-level bookmarks live on
/// `Chapter::bookmark`. Kept as part of the Ticket #01 public API.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Bookmark {
    pub chapter_id: i64,
    pub page: i32,
}

/// A manga entry as stored in the local database (`manga` table, Mihon column
/// names).
///
/// Nullable text columns map to the empty string, matching Mihon's domain
/// mapper. `favorite` is derived from `favorite_at` on read (`favorite` is
/// true exactly when `favorite_at` is `Some`); repositories enforce that
/// invariant on write.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Manga {
    pub id: i64,
    /// Source-local manga path, unique per source (`remote_url`).
    pub url: String,
    pub source_id: i64,
    pub title: String,
    pub author: String,
    pub artist: String,
    pub description: String,
    pub genre: Vec<String>,
    pub status: MangaStatus,
    pub thumbnail_url: String,
    pub update_strategy: UpdateStrategy,
    pub favorite: bool,
    /// Epoch milliseconds the manga was added to the library; `None` when the
    /// manga is not in the library (`user_favorite_at`).
    pub favorite_at: Option<i64>,
    pub notes: String,
    /// Epoch milliseconds of the last chapter-list fetch (`state_chapter_last_update`).
    pub last_update: Option<i64>,
    /// Epoch milliseconds of the next scheduled chapter-list fetch (`state_chapter_next_update`).
    pub next_update: Option<i64>,
    /// Days between chapter-list fetches (`state_chapter_fetch_interval`).
    pub fetch_interval: i32,
    /// Whether the manga's categories and chapters have been initialized for
    /// the update scheduler (`state_initialized`).
    pub initialized: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_round_trip_mihon_status_codes() {
        for code in 0..=8 {
            assert_eq!(MangaStatus::from_code(code).to_code(), code);
        }
        assert_eq!(MangaStatus::from_code(0), MangaStatus::Unknown);
        assert_eq!(MangaStatus::from_code(6), MangaStatus::OnHold);
        assert_eq!(MangaStatus::from_code(7), MangaStatus::Dropped);
    }

    #[test]
    fn should_fall_back_to_unknown_for_unrecognized_status_codes() {
        // Mihon's fromCode maps any unrecognized code to Unknown.
        assert_eq!(MangaStatus::from_code(42), MangaStatus::Unknown);
        assert_eq!(MangaStatus::from_code(-1), MangaStatus::Unknown);
    }

    #[test]
    fn should_keep_planning_as_tetsuyomi_extension_code() {
        // Planning is Tetsuyomi-specific (code 9); it must survive our own
        // round trips even though Mihon reads it back as Unknown.
        assert_eq!(MangaStatus::Planning.to_code(), 9);
        assert_eq!(MangaStatus::from_code(9), MangaStatus::Planning);
    }

    #[test]
    fn should_round_trip_update_strategy_ordinals() {
        assert_eq!(UpdateStrategy::AlwaysUpdate.to_code(), 0);
        assert_eq!(UpdateStrategy::OnlyFetchOnce.to_code(), 1);
        assert_eq!(UpdateStrategy::from_code(0), UpdateStrategy::AlwaysUpdate);
        assert_eq!(UpdateStrategy::from_code(1), UpdateStrategy::OnlyFetchOnce);
        assert_eq!(
            UpdateStrategy::from_code(99),
            UpdateStrategy::AlwaysUpdate
        );
    }
}
