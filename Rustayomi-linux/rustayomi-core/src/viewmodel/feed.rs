//! Feed ViewModel
//!
//! Manages feed state including entries, drag/drop reorder, and deletion.
//! Ported from Mihon's `FeedViewModel.kt`.

use crate::domain::source::SourceInfo;

/// A feed entry representing content from a source
#[derive(Debug, Clone)]
pub struct FeedEntry {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub source_name: String,
    pub thumbnail_url: String,
    pub published_at: i64,
    pub last_read: Option<i64>,
    pub unread_count: i32,
    /// Type of content: "latest" or "updated"
    pub feed_type: FeedType,
    /// Source ID for navigation
    pub source_id: i64,
    /// Manga URL
    pub url: String,
}

/// Type of feed content
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeedType {
    #[default]
    Latest,
    Updated,
}

impl FeedType {
    pub fn as_str(&self) -> &'static str {
        match self {
            FeedType::Latest => "Latest",
            FeedType::Updated => "Updated",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            FeedType::Latest => "📅",
            FeedType::Updated => "🔄",
        }
    }
}

/// Feed state for managing feed entries
#[derive(Debug, Clone, Default)]
pub struct FeedState {
    /// Sorted list of feed entries
    entries: Vec<FeedEntry>,
    /// Current filter for feed type
    feed_type_filter: Option<FeedType>,
    /// Selected source ID for filtering
    source_filter: Option<i64>,
    /// Search query
    search_query: String,
    /// Current view mode
    view_mode: FeedViewMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeedViewMode {
    #[default]
    List,
    Grid,
}

impl FeedState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_entries(mut self, entries: Vec<FeedEntry>) -> Self {
        self.entries = entries;
        self
    }

    pub fn set_feed_type_filter(&mut self, filter: Option<FeedType>) {
        self.feed_type_filter = filter;
    }

    pub fn set_source_filter(&mut self, source_id: Option<i64>) {
        self.source_filter = source_id;
    }

    pub fn set_search_query(&mut self, query: String) {
        self.search_query = query;
    }

    pub fn toggle_view_mode(&mut self) {
        self.view_mode = match self.view_mode {
            FeedViewMode::List => FeedViewMode::Grid,
            FeedViewMode::Grid => FeedViewMode::List,
        };
    }

    pub fn refresh(&mut self, entries: Vec<FeedEntry>) {
        // Preserve order for drag/drop, replace content
        let mut new_entries = entries;
        new_entries.sort_by_key(|e| -e.published_at); // Sort by published date, newest first
        self.entries = new_entries;
    }

    /// Move entry from old index to new index (for drag/drop reorder)
    pub fn move_entry(&mut self, old_index: usize, new_index: usize) {
        if old_index < self.entries.len() && new_index < self.entries.len() {
            let entry = self.entries.remove(old_index);
            self.entries.insert(new_index, entry);
        }
    }

    /// Delete an entry by ID
    pub fn delete_entry(&mut self, entry_id: i64) {
        self.entries.retain(|e| e.id != entry_id);
    }

    /// Delete multiple entries
    pub fn delete_entries(&mut self, entry_ids: &[i64]) {
        self.entries.retain(|e| !entry_ids.contains(&e.id));
    }

    /// Get visible entries based on current filters
    pub fn visible_entries(&self) -> Vec<&FeedEntry> {
        let query = self.search_query.to_lowercase();
        self.entries
            .iter()
            .filter(|e| {
                // Feed type filter
                if let Some(filter) = self.feed_type_filter {
                    if e.feed_type != filter {
                        return false;
                    }
                }
                // Source filter
                if let Some(source_id) = self.source_filter {
                    if e.source_id != source_id {
                        return false;
                    }
                }
                // Search query
                if !query.is_empty() {
                    e.title.to_lowercase().contains(&query)
                        || e.author.to_lowercase().contains(&query)
                        || e.source_name.to_lowercase().contains(&query)
                } else {
                    true
                }
            })
            .collect()
    }

    pub fn entries(&self) -> &[FeedEntry] {
        &self.entries
    }

    pub fn filter(&self) -> Option<FeedType> {
        self.feed_type_filter
    }

    pub fn source_filter(&self) -> Option<i64> {
        self.source_filter
    }

    pub fn search_query(&self) -> &str {
        &self.search_query
    }

    pub fn view_mode(&self) -> FeedViewMode {
        self.view_mode
    }

    pub fn entry_count(&self) -> usize {
        self.visible_entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.visible_entries().is_empty()
    }
}

/// Actions that can be performed on the feed
#[derive(Debug, Clone)]
pub enum FeedAction {
    Refresh,
    ToggleLatestUpdated,
    SetFeedTypeFilter(FeedType),
    ClearFeedTypeFilter,
    SelectSource(i64),
    ClearSourceFilter,
    Search(String),
    ClearSearch,
    ToggleViewMode,
    DeleteEntry(i64),
    DeleteSelected,
    Reorder { from: usize, to: usize },
}

/// Messages for the feed screen
#[derive(Debug, Clone)]
pub enum FeedMessage {
    Action(FeedAction),
    EntrySelected(i64),
    EntryLongPress { entry_id: i64, index: usize },
    ClearFilters,
    OpenSourceFilter,
    OpenSettings,
}

/// Create a feed entry from source info
pub fn create_feed_entry(
    source_info: &SourceInfo,
    feed_type: FeedType,
    title: String,
    author: String,
    thumbnail_url: String,
    published_at: i64,
) -> FeedEntry {
    FeedEntry {
        id: source_info.id + if feed_type == FeedType::Latest { 1000000 } else { 2000000 },
        title,
        author,
        source_name: source_info.name.clone(),
        thumbnail_url,
        published_at,
        last_read: None,
        unread_count: 1,
        feed_type,
        source_id: source_info.id,
        url: String::new(),
    }
}