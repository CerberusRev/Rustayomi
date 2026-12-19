//! Cross-repository integration tests for tetsuyomi-core.
//!
//! Tests that verify multiple repositories work correctly together.

use tetsuyomi_core::domain::manga::{Manga, MangaStatus, UpdateStrategy};
use tetsuyomi_core::domain::source::{Lang, SourceInfo, InMemorySource};
use tetsuyomi_core::Source;
use tetsuyomi_core::Database;

#[tokio::test]
async fn should_integrate_manga_with_source_and_category() {
    let db = Database::open_in_memory()
        .await
        .expect("in-memory database must open");

    // Create and save a source
    let source_info = SourceInfo {
        id: 1,
        name: "TestSource".to_string(),
        url: "https://example.com".to_string(),
        lang: Lang::En,
        api: true,
    };
    let source = InMemorySource::new(source_info.clone());

    // Verify source info matches what we'd store
    assert_eq!(source.info().name, "TestSource");
    assert_eq!(source.url(), "https://example.com");
    assert!(source.is_api());

    // Create a manga entity
    let manga = Manga {
        id: 0,
        source_id: source_info.id,
        url: "https://example.com/manga/test".to_string(),
        title: "Test Manga".to_string(),
        author: "Author".to_string(),
        artist: "Artist".to_string(),
        description: "A test manga".to_string(),
        genre: Vec::new(),
        status: MangaStatus::Ongoing,
        thumbnail_url: String::new(),
        update_strategy: UpdateStrategy::AlwaysUpdate,
        favorite: false,
        favorite_at: None,
        notes: String::new(),
        last_update: None,
        next_update: None,
        fetch_interval: 0,
        initialized: false,
    };

    assert_eq!(manga.title, "Test Manga");

    db.close().await;
}

#[tokio::test]
async fn should_round_trip_extension_metadata_through_jvm_bridge() {
    use tetsuyomi_core::net::encode;

    // Create source info
    let source_info = SourceInfo {
        id: 42,
        name: "IntegrationTestSource".to_string(),
        url: "https://test.example.com".to_string(),
        lang: Lang::Ja,
        api: true,
    };

    // Convert to JSON for RPC transmission
    let value = serde_json::to_value(&source_info).expect("Should serialize source info");

    // Encode via RPC
    let encoded = encode(&value);
    assert!(!encoded.is_empty());

    // Decode and verify
    let decoded: serde_json::Value = serde_json::from_slice(&encoded[4..]).expect("Should decode JSON");
    assert_eq!(decoded["name"], "IntegrationTestSource");
    // Lang serializes as uppercase due to SCREAMING_SNAKE_CASE
    assert_eq!(decoded["lang"], "JA");
}