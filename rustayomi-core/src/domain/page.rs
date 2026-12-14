//! Page domain entity for manga reader pages.

use serde::{Deserialize, Serialize};

/// Represents a single page in a manga chapter.
///
/// Used by `HttpSource::page_list()` to return page URLs for rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    /// Page number/index within the chapter (0-based or 1-based depending on source)
    pub number: i32,
    /// URL to the page image
    pub image_url: String,
    /// Whether the page should be skipped when scanning for reading progress
    pub with_disk_cache: bool,
}

impl Page {
    /// Creates a new Page with the given URL and number.
    pub fn new(image_url: impl Into<String>, number: i32) -> Self {
        Self {
            number,
            image_url: image_url.into(),
            with_disk_cache: false,
        }
    }

    /// Creates a Page that should be cached to disk.
    pub fn with_cache(image_url: impl Into<String>, number: i32) -> Self {
        Self {
            number,
            image_url: image_url.into(),
            with_disk_cache: true,
        }
    }

    /// Returns the page image URL.
    pub fn url(&self) -> &str {
        &self.image_url
    }
}