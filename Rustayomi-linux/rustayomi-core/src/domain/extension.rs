//! Extension contract traits for manga source plugins.
//!
//! Port of Mihon's `HttpSource`, `SourceFactory`, `ParsedHttpSource`, `AutoPage`.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::page::Page;
use super::source::{Lang, Source, SourceInfo};

/// HTTP response body with metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    /// Response body as string (text) or error message.
    pub body: String,
    /// HTTP status code (e.g., 200, 404, 403).
    pub code: i32,
    /// Response headers as key-value pairs.
    pub headers: Vec<(String, String)>,
}

impl Response {
    pub fn new(body: String, code: i32) -> Self {
        Self { body, code, headers: Vec::new() }
    }

    pub fn error(message: String) -> Self {
        Self { body: message, code: 500, headers: Vec::new() }
    }

    pub fn is_successful(&self) -> bool {
        (200..=299).contains(&self.code)
    }
}

/// Source factory trait: creates source instances from metadata.
///
/// Port of Mihon's `SourceFactory`. Extensions implement this to be
/// discovered and instantiated by the extension manager.
#[async_trait]
pub trait ExtensionFactory: Send + Sync {
    /// Creates a source instance. Returns None if instantiation fails.
    async fn create_source(&self) -> Option<Box<dyn Source>>;

    /// The display name of this extension (e.g., "MyMangaLoader").
    fn name(&self) -> &str;

    /// The URL this extension operates on.
    fn url(&self) -> &str;

    /// Language code for the extension (e.g., "en", "ja").
    fn lang(&self) -> Lang;

    /// API version the extension targets.
    fn api(&self) -> i32;
}

/// HTTP source trait: provides async manga operations.
///
/// Port of Mihon's `HttpSource`. Extensions implement this to provide
/// manga discovery, chapter listing, and page fetching.
#[async_trait]
pub trait HttpSource: Source + Send + Sync {
    /// Logs in to the source. Returns Ok(true) if successful, Err on failure.
    async fn login(&self) -> Result<bool, String>;

    /// Fetches a page list for a chapter.
    async fn page_list(&self, url: &str) -> Result<Vec<Page>, String>;

    /// Searches for manga on this source.
    async fn search(&self, query: &str) -> Result<Vec<SourceInfo>, String>;

    /// Fetches popular/latest manga on this source.
    async fn popular(&self) -> Result<Vec<SourceInfo>, String>;

    /// Fetches latest updates on this source.
    async fn updates(&self, date: i64) -> Result<Vec<SourceInfo>, String>;

    /// Gets the page count for a URL (used for progress calculation).
    async fn page_count(&self, url: &str) -> Result<i32, String> {
        let pages = self.page_list(url).await?;
        Ok(pages.len() as i32)
    }
}

/// Trait for parsed HTTP sources with auto-extraction of URL/name/order.
///
/// Port of Mihon's `ParsedHttpSource`. Extensions use this for sources
/// that derive metadata from page content.
#[async_trait]
pub trait ParsedHttpSource: HttpSource {
    /// Parses chapter metadata from a URL. Returns (url, name, order).
    fn parse_chapter(&self, url: &str) -> (String, String, f64) {
        (url.to_string(), String::new(), 0.0)
    }

    /// Parses manga metadata from a URL. Returns (url, name, lang).
    fn parse_manga(&self, url: &str) -> (String, String, Lang) {
        (url.to_string(), String::new(), self.lang())
    }
}

/// Trait for automatic page fetching with caching.
///
/// Port of Mihon's `AutoPage`. Extensions can implement this for
/// automatic page URL extraction.
#[async_trait]
pub trait AutoPage: HttpSource {
    /// Gets the page URL for a given page number.
    async fn page_url(&self, url: &str, page_number: i32) -> Result<String, String>;
}