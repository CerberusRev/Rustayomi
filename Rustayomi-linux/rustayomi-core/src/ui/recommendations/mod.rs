//! Recommendations module
//!
//! Provides recommendations from MAL, AniList, and Neko sources.
//! Based on the spec from .scratch/features/05-recommendations.md

use crate::error::AppError;
use async_trait::async_trait;
use std::sync::Arc;

/// Source of a recommendation (MAL, AniList, or Neko)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecommendationSource {
    /// MyAnimeList
    Mal,
    /// AniList
    AniList,
    /// Neko
    Neko,
}

impl std::fmt::Display for RecommendationSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecommendationSource::Mal => write!(f, "MAL"),
            RecommendationSource::AniList => write!(f, "AniList"),
            RecommendationSource::Neko => write!(f, "Neko"),
        }
    }
}

/// A recommendation containing manga/anime details from a recommendation source
#[derive(Clone, Debug)]
pub struct Recommendation {
    /// Unique identifier
    pub id: i64,
    /// Title of the recommended manga/anime
    pub title: String,
    /// URL to the source
    pub url: String,
    /// Description/synopsis
    pub description: String,
    /// Cover art image URL
    pub cover_url: String,
    /// Source of the recommendation
    pub source: RecommendationSource,
    /// Optional score/rating (e.g., MAL score/10)
    pub score: Option<i32>,
}

impl Recommendation {
    /// Create a new recommendation
    pub fn new(
        id: i64,
        title: String,
        url: String,
        description: String,
        cover_url: String,
        source: RecommendationSource,
        score: Option<i32>,
    ) -> Self {
        Self {
            id,
            title,
            url,
            description,
            cover_url,
            source,
            score,
        }
    }

    /// Convert to string for debugging
    pub fn as_string(&self) -> String {
        format!(
            "Recommendation[id={}, title={}, source={:?}, score={:?}]",
            self.id, self.title, self.source, self.score
        )
    }
}

/// Error type for recommendation operations
#[derive(Debug)]
pub enum RecommendationError {
    /// Client not available (OAuth not configured, etc.)
    ClientNotAvailable,
    /// API error (network, rate limit, etc.)
    ApiError(String),
    /// Parsing error
    ParsingError(String),
    /// Recommendation not found
    NotFound,
}

impl std::fmt::Display for RecommendationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecommendationError::ClientNotAvailable => {
                write!(f, "Recommendation client not available")
            }
            RecommendationError::ApiError(msg) => write!(f, "API error: {msg}"),
            RecommendationError::ParsingError(msg) => write!(f, "Parsing error: {msg}"),
            RecommendationError::NotFound => write!(f, "Recommendation not found"),
        }
    }
}

impl std::error::Error for RecommendationError {}

/// Trait for recommendation clients (MAL, AniList, Neko)
#[async_trait]
pub trait RecommendationClient: Send + Sync {
    /// Fetch recommendations based on manga/anime context
    async fn get_recommendations(&self) -> Result<Vec<Recommendation>, AppError>;

    /// Get the source name for UI display
    fn source_name(&self) -> &'static str;

    /// Check if client is available (OAuth token valid, etc.)
    fn is_available(&self) -> bool;

    /// Get the recommendation source enum
    fn source(&self) -> RecommendationSource;
}

/// Concrete implementation for MyAnimeList
#[derive(Debug, Default)]
pub struct MalClient;

#[async_trait]
impl RecommendationClient for MalClient {
    async fn get_recommendations(&self) -> Result<Vec<Recommendation>, AppError> {
        // Phase 1: Return empty vec - OAuth and API handling in frontend
        Ok(vec![])
    }

    fn source_name(&self) -> &'static str {
        "MAL"
    }

    fn is_available(&self) -> bool {
        // Phase 1: Always available, OAuth handled by frontend
        true
    }

    fn source(&self) -> RecommendationSource {
        RecommendationSource::Mal
    }
}

/// Concrete implementation for AniList
#[derive(Debug, Default)]
pub struct AniListClient;

#[async_trait]
impl RecommendationClient for AniListClient {
    async fn get_recommendations(&self) -> Result<Vec<Recommendation>, AppError> {
        // Phase 1: Return empty vec - OAuth and API handling in frontend
        Ok(vec![])
    }

    fn source_name(&self) -> &'static str {
        "AniList"
    }

    fn is_available(&self) -> bool {
        // Phase 1: Always available, OAuth handled by frontend
        true
    }

    fn source(&self) -> RecommendationSource {
        RecommendationSource::AniList
    }
}

/// Concrete implementation for Neko
#[derive(Debug, Default)]
pub struct NekoClient;

#[async_trait]
impl RecommendationClient for NekoClient {
    async fn get_recommendations(&self) -> Result<Vec<Recommendation>, AppError> {
        // Phase 1: Return empty vec - OAuth and API handling in frontend
        Ok(vec![])
    }

    fn source_name(&self) -> &'static str {
        "Neko"
    }

    fn is_available(&self) -> bool {
        // Phase 1: Always available, simpler token-based auth
        true
    }

    fn source(&self) -> RecommendationSource {
        RecommendationSource::Neko
    }
}

/// Recommendations manager that handles multiple clients
#[derive(Clone)]
pub struct Recommendations {
    /// MAL client
    mal: Arc<dyn RecommendationClient>,
    /// AniList client
    anilist: Arc<dyn RecommendationClient>,
    /// Neko client
    neko: Arc<dyn RecommendationClient>,
}

impl Default for Recommendations {
    fn default() -> Self {
        Self::new()
    }
}

impl Recommendations {
    /// Create a new Recommendations manager
    pub fn new() -> Self {
        Self {
            mal: Arc::new(MalClient),
            anilist: Arc::new(AniListClient),
            neko: Arc::new(NekoClient),
        }
    }

    /// Get recommendations from MAL
    pub async fn get_mal_recommendations(&self) -> Result<Vec<Recommendation>, AppError> {
        self.mal.get_recommendations().await
    }

    /// Get recommendations from AniList
    pub async fn get_anilist_recommendations(&self) -> Result<Vec<Recommendation>, AppError> {
        self.anilist.get_recommendations().await
    }

    /// Get recommendations from Neko
    pub async fn get_neko_recommendations(&self) -> Result<Vec<Recommendation>, AppError> {
        self.neko.get_recommendations().await
    }

    /// Get recommendations from all three sources
    pub async fn get_all_recommendations(&self) -> Result<Vec<Recommendation>, AppError> {
        let mal = self.mal.get_recommendations().await?;
        let anilist = self.anilist.get_recommendations().await?;
        let neko = self.neko.get_recommendations().await?;

        Ok([mal, anilist, neko].concat())
    }

    /// Get recommendations from a specific source
    pub fn get_source(&self, source: RecommendationSource) -> Arc<dyn RecommendationClient> {
        match source {
            RecommendationSource::Mal => Arc::clone(&self.mal),
            RecommendationSource::AniList => Arc::clone(&self.anilist),
            RecommendationSource::Neko => Arc::clone(&self.neko),
        }
    }

    /// Check if all clients are available
    pub fn all_available(&self) -> bool {
        self.mal.is_available() && self.anilist.is_available() && self.neko.is_available()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recommendation_source_display() {
        assert_eq!(format!("{}", RecommendationSource::Mal), "MAL");
        assert_eq!(format!("{}", RecommendationSource::AniList), "AniList");
        assert_eq!(format!("{}", RecommendationSource::Neko), "Neko");
    }

    #[test]
    fn test_recommendation_creation() {
        let rec = Recommendation::new(
            1,
            "Test Manga".to_string(),
            "https://example.com".to_string(),
            "A test description".to_string(),
            "https://example.com/cover.jpg".to_string(),
            RecommendationSource::Mal,
            Some(8),
        );

        assert_eq!(rec.id, 1);
        assert_eq!(rec.title, "Test Manga");
        assert_eq!(rec.url, "https://example.com");
        assert_eq!(rec.description, "A test description");
        assert_eq!(rec.cover_url, "https://example.com/cover.jpg");
        assert_eq!(rec.source, RecommendationSource::Mal);
        assert_eq!(rec.score, Some(8));
    }

    #[test]
    fn test_recommendation_no_score() {
        let rec = Recommendation::new(
            2,
            "Test Manga 2".to_string(),
            "https://example.com".to_string(),
            "Another test description".to_string(),
            "https://example.com/cover2.jpg".to_string(),
            RecommendationSource::AniList,
            None,
        );

        assert_eq!(rec.id, 2);
        assert_eq!(rec.title, "Test Manga 2");
        assert_eq!(rec.score, None);
        assert_eq!(rec.source, RecommendationSource::AniList);
    }

    #[test]
    fn test_recommendation_as_string() {
        let rec = Recommendation::new(
            1,
            "Test Manga".to_string(),
            "https://example.com".to_string(),
            "A test description".to_string(),
            "https://example.com/cover.jpg".to_string(),
            RecommendationSource::Neko,
            Some(7),
        );

        let s = rec.as_string();
        assert!(s.contains("1"));
        assert!(s.contains("Test Manga"));
        assert!(s.contains("Neko"));
        assert!(s.contains("7"));
    }

    #[test]
    fn test_mal_client() {
        let client = MalClient;
        assert_eq!(client.source_name(), "MAL");
        assert!(client.is_available());
        assert_eq!(client.source(), RecommendationSource::Mal);
    }

    #[test]
    fn test_ani_list_client() {
        let client = AniListClient;
        assert_eq!(client.source_name(), "AniList");
        assert!(client.is_available());
        assert_eq!(client.source(), RecommendationSource::AniList);
    }

    #[test]
    fn test_neko_client() {
        let client = NekoClient;
        assert_eq!(client.source_name(), "Neko");
        assert!(client.is_available());
        assert_eq!(client.source(), RecommendationSource::Neko);
    }

    #[tokio::test]
    async fn test_recommendations_manager() {
        let recs = Recommendations::new();
        assert!(recs.all_available());

        // Test getting clients
        let mal_client = recs.get_source(RecommendationSource::Mal);
        assert_eq!(mal_client.source_name(), "MAL");

        // Test getting all recommendations (empty vecs in Phase 1)
        let all = recs.get_all_recommendations().await.unwrap();
        assert!(all.is_empty());
    }

    #[test]
    fn test_recommendation_client_trait() {
        // Verify the trait methods exist and work
        let mal: &dyn RecommendationClient = &MalClient;
        let anilist: &dyn RecommendationClient = &AniListClient;
        let neko: &dyn RecommendationClient = &NekoClient;

        assert_eq!(mal.source_name(), "MAL");
        assert_eq!(anilist.source_name(), "AniList");
        assert_eq!(neko.source_name(), "Neko");

        assert_eq!(mal.source(), RecommendationSource::Mal);
        assert_eq!(anilist.source(), RecommendationSource::AniList);
        assert_eq!(neko.source(), RecommendationSource::Neko);
    }
}
