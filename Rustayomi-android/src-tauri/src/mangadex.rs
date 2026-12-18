use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

use reqwest::{Client, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::sync::Semaphore;
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, String>;

const API: &str = "https://api.mangadex.org";
const COVERS: &str = "https://uploads.mangadex.org/covers";
const REPORT: &str = "https://api.mangadex.network/report";
const MAX_IMAGE_BYTES: usize = 24 * 1024 * 1024;
const MAX_COVER_BYTES: usize = 1024 * 1024;

pub struct MangaDex {
    http: Client,
    pages: Mutex<VecDeque<(String, Vec<Url>)>>,
    cover_requests: Semaphore,
}

#[derive(Serialize)]
pub struct Listing<T> {
    entries: Vec<T>,
    next: Option<u32>,
}

#[derive(Deserialize, Serialize)]
pub struct Manga {
    id: String,
    title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Chapter {
    pub(crate) id: String,
    label: String,
    title: String,
}

#[derive(Deserialize)]
struct ApiList<T> {
    data: Vec<Record<T>>,
    total: u32,
}

#[derive(Deserialize)]
struct Record<T> {
    id: String,
    attributes: T,
    #[serde(default)]
    relationships: Vec<Relationship>,
}

#[derive(Deserialize)]
struct Relationship {
    #[serde(rename = "type")]
    kind: String,
    attributes: Option<CoverAttributes>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CoverAttributes {
    file_name: Option<String>,
}

#[derive(Deserialize)]
struct MangaAttributes {
    title: BTreeMap<String, String>,
    #[serde(rename = "altTitles", default)]
    alt_titles: Vec<BTreeMap<String, String>>,
    #[serde(default)]
    description: BTreeMap<String, String>,
    status: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChapterAttributes {
    chapter: Option<String>,
    title: Option<String>,
    external_url: Option<String>,
    pages: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AtHome {
    base_url: String,
    chapter: PageList,
}

#[derive(Deserialize)]
struct PageList {
    hash: String,
    data: Vec<String>,
}

#[derive(Serialize)]
struct ImageReport<'a> {
    url: &'a str,
    success: bool,
    cached: bool,
    bytes: usize,
    duration: u64,
}

impl MangaDex {
    pub fn new() -> reqwest::Result<Self> {
        let http = Client::builder()
            .user_agent(concat!("Rustayomi/", env!("CARGO_PKG_VERSION"), " (https://github.com/CerberusRev/Rustayomi)"))
            .https_only(true)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self {
            http,
            pages: Mutex::new(VecDeque::new()),
            cover_requests: Semaphore::new(4),
        })
    }

    pub async fn search(&self, title: &str, offset: u32) -> Result<Listing<Manga>> {
        let title = title.trim();
        if title.chars().count() > 200 {
            return Err("Enter a manga title of at most 200 characters.".into());
        }
        let offset_query = offset.to_string();
        let mut query = vec![
            ("limit", "18"),
            ("offset", offset_query.as_str()),
            ("includes[]", "cover_art"),
            ("contentRating[]", "safe"),
            ("contentRating[]", "suggestive"),
            ("availableTranslatedLanguage[]", "en"),
        ];
        if title.is_empty() {
            query.push(("order[followedCount]", "desc"));
        } else {
            query.extend([("title", title), ("order[relevance]", "desc")]);
        }
        let response: ApiList<MangaAttributes> = self
            .json(self.http.get(format!("{API}/manga")).query(&query))
            .await?;
        let next = next_offset(offset, response.data.len(), response.total);
        let entries = response.data.into_iter().map(|record| {
            let attrs = record.attributes;
            let title = attrs.title.get("en")
                .or_else(|| attrs.alt_titles.iter().find_map(|titles| titles.get("en")))
                .or_else(|| attrs.title.values().next())
                .cloned()
                .unwrap_or_else(|| "Untitled".into());
            let cover = manga_cover(&record.id, &record.relationships);
            Manga {
                id: record.id,
                title,
                cover,
                description: attrs.description.get("en").filter(|text| !text.is_empty()).cloned(),
                status: attrs.status,
            }
        }).collect();
        Ok(Listing { entries, next })
    }

    pub async fn chapters(&self, manga_id: &str, offset: u32) -> Result<Listing<Chapter>> {
        let id = parse_id(manga_id)?;
        let response: ApiList<ChapterAttributes> = self
            .json(self.http.get(format!("{API}/manga/{id}/feed")).query(&[
                ("translatedLanguage[]", "en"),
                ("includeExternalUrl", "0"),
                ("contentRating[]", "safe"),
                ("contentRating[]", "suggestive"),
                ("order[volume]", "asc"),
                ("order[chapter]", "asc"),
                ("limit", "50"),
                ("offset", &offset.to_string()),
            ]))
            .await?;
        let next = next_offset(offset, response.data.len(), response.total);
        let entries = response.data.into_iter()
            .filter(|record| record.attributes.external_url.is_none() && record.attributes.pages > 0)
            .map(|record| Chapter {
                id: record.id,
                label: record.attributes.chapter.map_or_else(
                    || "Oneshot".into(),
                    |number| format!("Chapter {number}"),
                ),
                title: record.attributes.title.unwrap_or_default(),
            }).collect();
        Ok(Listing { entries, next })
    }

    pub async fn open_chapter(&self, chapter_id: &str) -> Result<usize> {
        let urls = self.chapter_urls(chapter_id).await?;
        let count = urls.len();
        let mut chapters = self.pages.lock().map_err(|_| "Could not open chapter.")?;
        chapters.retain(|(key, _)| key != chapter_id);
        chapters.push_front((chapter_id.into(), urls));
        chapters.truncate(4);
        Ok(count)
    }

    pub(crate) async fn chapter_urls(&self, chapter_id: &str) -> Result<Vec<Url>> {
        let id = parse_id(chapter_id)?;
        let response: AtHome = self
            .json(self.http.get(format!("{API}/at-home/server/{id}")).query(&[("forcePort443", true)]))
            .await?;
        let base = Url::parse(&response.base_url).map_err(|_| "MangaDex returned an invalid page server.")?;
        if base.scheme() != "https" || base.host_str().is_none() || base.port_or_known_default() != Some(443)
            || !base.username().is_empty() || base.password().is_some() {
            return Err("MangaDex returned an invalid page server.".into());
        }
        let urls: Vec<Url> = response.chapter.data.iter()
            .map(|file| page_url(&base, &response.chapter.hash, file))
            .collect::<Result<_>>()?;
        if urls.is_empty() {
            return Err("MangaDex has no pages for this chapter.".into());
        }
        Ok(urls)
    }

    pub async fn image(&self, chapter_id: &str, page: usize) -> Result<Vec<u8>> {
        let url = self.pages.lock().map_err(|_| "Could not load page.")?
            .iter().find(|(key, _)| key == chapter_id)
            .and_then(|(_, urls)| urls.get(page)).cloned().ok_or("Page is unavailable.")?;
        self.fetch_image(&url).await
    }

    pub async fn cover_image(&self, manga_id: &str, cover: &str) -> Result<Vec<u8>> {
        let manga_id = parse_id(manga_id)?;
        let prefix = format!("{COVERS}/{manga_id}/");
        let url = cover
            .strip_prefix(prefix.as_str())
            .and_then(|path| path.strip_suffix(".256.jpg"))
            .and_then(|file| cover_url(manga_id, file))
            .filter(|url| url.as_str() == cover)
            .ok_or("Invalid MangaDex cover URL.")?;
        let _request = self.cover_requests.acquire().await.map_err(|_| "Could not load cover.")?;
        let response = self.http.get(url)
            .timeout(Duration::from_secs(10))
            .send().await.map_err(request_error)?;
        check_status(response.status())?;
        read_image(response, MAX_COVER_BYTES).await
    }

    pub(crate) async fn fetch_image(&self, url: &Url) -> Result<Vec<u8>> {
        let start = Instant::now();
        let mut cached = false;
        let result = self.download_image(url, &mut cached).await;
        if !url.host_str().is_some_and(|host| host == "mangadex.org" || host.ends_with(".mangadex.org")) {
            let request = self.http.post(REPORT).timeout(Duration::from_secs(4)).json(&ImageReport {
                url: url.as_str(),
                success: result.is_ok(),
                cached,
                bytes: result.as_ref().map_or(0, Vec::len),
                duration: start.elapsed().as_millis() as u64,
            });
            tauri::async_runtime::spawn(async move { let _ = request.send().await; });
        }
        result
    }

    async fn download_image(&self, url: &Url, cached: &mut bool) -> Result<Vec<u8>> {
        let response = self.http.get(url.clone()).send().await.map_err(request_error)?;
        check_status(response.status())?;
        *cached = response.headers().get("x-cache").and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("HIT"));
        read_image(response, MAX_IMAGE_BYTES).await
    }

    async fn json<T: DeserializeOwned>(&self, request: reqwest::RequestBuilder) -> Result<T> {
        let response = request.send().await.map_err(request_error)?;
        check_status(response.status())?;
        response.json().await.map_err(|_| "MangaDex returned an unexpected response.".into())
    }
}

async fn read_image(mut response: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>> {
    let image = response.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok()).is_some_and(|value| value.starts_with("image/"));
    if !image {
        return Err("The image server did not return an image.".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(request_error)? {
        if bytes.len() + chunk.len() > max_bytes {
            return Err("This image exceeds the reader's size limit.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return Err("The image server returned an empty image.".into());
    }
    Ok(bytes)
}

pub(crate) fn parse_id(value: &str) -> Result<Uuid> {
    Uuid::parse_str(value).map_err(|_| "Invalid MangaDex ID.".into())
}

fn manga_cover(manga_id: &str, relationships: &[Relationship]) -> Option<String> {
    let manga_id = Uuid::parse_str(manga_id).ok()?;
    let file = relationships
        .iter()
        .find(|relationship| relationship.kind == "cover_art")?
        .attributes.as_ref()?.file_name.as_deref()?;
    cover_url(manga_id, file)
}

fn cover_url(manga_id: Uuid, file: &str) -> Option<String> {
    let (id, extension) = file.rsplit_once('.')?;
    let id = Uuid::parse_str(id).ok()?;
    if !matches!(extension, "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif") {
        return None;
    }
    Some(format!("{COVERS}/{manga_id}/{id}.{extension}.256.jpg"))
}

fn next_offset(offset: u32, received: usize, total: u32) -> Option<u32> {
    let next = offset.saturating_add(received as u32);
    (received > 0 && next < total && next < 10_000).then_some(next)
}

fn page_url(base: &Url, hash: &str, file: &str) -> Result<Url> {
    if [hash, file].iter().any(|part| part.is_empty() || matches!(*part, "." | "..")) {
        return Err("MangaDex returned an invalid page path.".into());
    }
    let mut url = base.clone();
    url.set_query(None);
    url.set_fragment(None);
    url.path_segments_mut().map_err(|_| "Invalid page server.")?
        .pop_if_empty().extend(["data", hash, file]);
    Ok(url)
}

fn check_status(status: StatusCode) -> Result<()> {
    match status {
        StatusCode::TOO_MANY_REQUESTS => Err("MangaDex is rate limiting requests. Wait a moment and try again.".into()),
        StatusCode::NOT_FOUND => Err("This content is no longer available on MangaDex.".into()),
        _ if status.is_success() => Ok(()),
        _ => Err(format!("MangaDex request failed ({status}).")),
    }
}

fn request_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "MangaDex took too long to respond. Try again.".into()
    } else {
        "Could not reach MangaDex. Check your connection and try again.".into()
    }
}
