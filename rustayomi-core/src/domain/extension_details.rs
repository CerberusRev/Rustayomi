//! Extension details domain model
//!
//! Represents installed extension metadata and state.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Status of an installed extension
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ExtensionStatus {
    #[default]
    Active,
    Disabled,
    Error,
    DisabledByRating,
}

impl ExtensionStatus {
    pub fn is_active(&self) -> bool {
        matches!(self, ExtensionStatus::Active)
    }

    pub fn can_enable(&self) -> bool {
        matches!(self, ExtensionStatus::Active | ExtensionStatus::Error | ExtensionStatus::DisabledByRating)
    }
}

/// Source type for categorizing extensions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SourceType {
    #[default]
    Manga,
    Book,
    Comics,
    Novels,
    Audio,
    Video,
    Other,
}

impl SourceType {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceType::Manga => "Manga",
            SourceType::Book => "Book",
            SourceType::Comics => "Comics",
            SourceType::Novels => "Novels",
            SourceType::Audio => "Audio",
            SourceType::Video => "Video",
            SourceType::Other => "Other",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            SourceType::Manga => "📚",
            SourceType::Book => "📖",
            SourceType::Comics => "🖼️",
            SourceType::Novels => "📜",
            SourceType::Audio => "🎵",
            SourceType::Video => "🎬",
            SourceType::Other => "🔧",
        }
    }
}

/// Rating category for extensions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, PartialOrd, Ord)]
pub enum Rating {
    #[default]
    None,
    Mature,
    Explicit,
}

impl Rating {
    pub fn as_str(&self) -> &'static str {
        match self {
            Rating::None => "None",
            Rating::Mature => "Mature",
            Rating::Explicit => "Explicit",
        }
    }

    pub fn color(&self) -> (u8, u8, u8) {
        match self {
            Rating::None => (158, 158, 158),
            Rating::Mature => (255, 152, 0),
            Rating::Explicit => (244, 67, 54),
        }
    }
}

/// Details about an installed extension
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionDetails {
    /// Unique identifier (package name for Android APK)
    pub id: String,
    /// Display name of the extension
    pub name: String,
    /// Author of the extension
    pub author: String,
    /// Version code (build number)
    pub version_code: i64,
    /// Version name (e.g., "1.0.0")
    pub version_name: String,
    /// Source URL the extension operates on
    pub url: String,
    /// Source type category
    #[serde(default)]
    pub source_type: SourceType,
    /// Content rating
    #[serde(default)]
    pub rating: Rating,
    /// Language codes supported
    pub langcodes: Vec<String>,
    /// Whether the extension supports API
    pub api_supported: bool,
    /// Last update timestamp (milliseconds since epoch)
    pub last_updated: Option<i64>,
    /// Update available flag
    pub update_available: bool,
    /// Current installation status
    #[serde(default)]
    pub status: ExtensionStatus,
    /// Whether the extension is a favorite
    pub favorite: bool,
    /// Permissions required by this extension
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Source ID (if this is a built-in source)
    pub source_id: Option<i64>,
    /// Category this extension belongs to (for filtering)
    #[serde(default)]
    pub category: String,
}

impl ExtensionDetails {
    pub fn new(id: String, name: String, url: String) -> Self {
        Self {
            id,
            name,
            author: String::new(),
            version_code: 0,
            version_name: String::new(),
            url,
            source_type: SourceType::Manga,
            rating: Rating::None,
            langcodes: Vec::new(),
            api_supported: true,
            last_updated: None,
            update_available: false,
            status: ExtensionStatus::default(),
            favorite: false,
            permissions: Vec::new(),
            source_id: None,
            category: String::new(),
        }
    }

    pub fn with_version(mut self, version_code: i64, version_name: String) -> Self {
        self.version_code = version_code;
        self.version_name = version_name;
        self
    }

    pub fn with_rating(mut self, rating: Rating) -> Self {
        self.rating = rating;
        self
    }

    pub fn with_source_type(mut self, source_type: SourceType) -> Self {
        self.source_type = source_type;
        self
    }

    pub fn with_permissions(mut self, permissions: Vec<String>) -> Self {
        self.permissions = permissions;
        self
    }

    pub fn with_source_id(mut self, source_id: i64) -> Self {
        self.source_id = Some(source_id);
        self
    }

    pub fn is_newer_than(&self, other: &ExtensionDetails) -> bool {
        self.version_code > other.version_code
    }

    pub fn age_days(&self) -> Option<i64> {
        self.last_updated.map(|ts| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            (now - ts) / (1000 * 60 * 60 * 24)
        })
    }
}