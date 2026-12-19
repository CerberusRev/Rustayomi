use std::{
    collections::HashSet,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::{fs, sync::Mutex, time::sleep};

use crate::host;
use tauri::AppHandle;

use crate::offline::{Chapter, Manga, Result};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
pub struct Download {
    manga: Manga,
    chapter: Chapter,
    pages: usize,
}

pub struct Downloads {
    root: PathBuf,
    transfer: Mutex<()>,
    active_count: AtomicUsize,
    cancelled: Mutex<HashSet<String>>,
}

impl Downloads {
    pub fn new(root: PathBuf) -> Self {
        // An interrupted transfer or deletion can only leave files in staging.
        let _ = std::fs::remove_dir_all(root.join("staging"));
        Self {
            root,
            transfer: Mutex::new(()),
            active_count: AtomicUsize::new(0),
            cancelled: Mutex::new(HashSet::new()),
        }
    }

    pub async fn cancel(&self, chapter_id: &str) -> Result<()> {
        let id = chapter_directory(chapter_id)?;
        self.cancelled.lock().await.insert(id);
        Ok(())
    }

    async fn is_cancelled(&self, id: &str) -> bool {
        self.cancelled.lock().await.contains(id)
    }

    async fn clear_cancelled(&self, id: &str) {
        self.cancelled.lock().await.remove(id);
    }

    pub async fn list(&self) -> Result<Vec<Download>> {
        let mut entries = match fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err("Could not read downloads.".into()),
        };
        let mut downloads = Vec::new();
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|_| "Could not read downloads.")?
        {
            if let Ok(Some(download)) = read_manifest(&entry.path()).await {
                downloads.push(download);
            }
        }
        Ok(downloads)
    }

    pub async fn page_count(&self, chapter_id: &str) -> Result<Option<usize>> {
        let chapter_dir = self.root.join(chapter_directory(chapter_id)?);
        Ok(read_manifest(&chapter_dir).await?.map(|download| download.pages))
    }

    pub async fn page(&self, chapter_id: &str, page: usize) -> Result<Option<Vec<u8>>> {
        let chapter_dir = self.root.join(chapter_directory(chapter_id)?);
        let Some(download) = read_manifest(&chapter_dir).await? else {
            return Ok(None);
        };
        if page >= download.pages {
            return Err("Page is unavailable.".into());
        }
        fs::read(chapter_dir.join(page.to_string()))
            .await
            .map(Some)
            .map_err(|_| "Could not read the downloaded page.".into())
    }

    pub async fn save(
        &self,
        app: &AppHandle,
        manga: Manga,
        chapter: Chapter,
        progress: impl Fn(usize, usize),
    ) -> Result<Download> {
        let id = chapter_directory(&chapter.id)?;
        self.clear_cancelled(&id).await;
        let queued = self.active_count.fetch_add(1, Ordering::SeqCst) + 1;
        if queued == 1 {
            host::download_service_update(
                app,
                &manga.title,
                &format!("{} · Preparing…", chapter.label),
                0,
                0,
            )
            .await;
        }

        let outcome = self.save_inner(app, &id, manga, chapter, progress).await;

        self.clear_cancelled(&id).await;
        let remaining = self.active_count.fetch_sub(1, Ordering::SeqCst).saturating_sub(1);
        if remaining == 0 {
            host::download_service_stop(app).await;
        }
        outcome
    }

    async fn save_inner(
        &self,
        app: &AppHandle,
        id: &str,
        manga: Manga,
        chapter: Chapter,
        progress: impl Fn(usize, usize),
    ) -> Result<Download> {
        let _transfer = self.transfer.lock().await;
        if self.is_cancelled(id).await {
            return Err("Download cancelled.".into());
        }
        let destination = self.root.join(id);
        if let Some(download) = read_manifest(&destination).await? {
            return Ok(download);
        }

        let remaining_now = self.active_count.load(Ordering::SeqCst);
        let queue_suffix = if remaining_now > 1 {
            format!(" · {} in queue", remaining_now)
        } else {
            String::new()
        };
        host::download_service_update(
            app,
            &manga.title,
            &format!("{} · Loading pages…{}", chapter.label, queue_suffix),
            0,
            0,
        )
        .await;

        let pages = fetch_page_count_with_retry(app, &chapter).await?;
        let staging = self.root.join("staging").join(id);
        let _ = fs::remove_dir_all(&staging).await;
        fs::create_dir_all(&staging).await.map_err(|_| "Could not create download storage.")?;
        let download = Download { manga, chapter, pages };
        let result = async {
            progress(0, pages);
            for index in 0..pages {
                if self.is_cancelled(id).await {
                    return Err("Download cancelled.".into());
                }
                let bytes = fetch_page_with_retry(app, &download.chapter, index, pages).await?;
                fs::write(staging.join(index.to_string()), bytes)
                    .await.map_err(|_| "Could not save a downloaded page.")?;
                let done = index + 1;
                progress(done, pages);
                let active_now = self.active_count.load(Ordering::SeqCst);
                let extra = if active_now > 1 {
                    format!(" ({} in queue)", active_now)
                } else {
                    String::new()
                };
                host::download_service_update(
                    app,
                    &download.manga.title,
                    &format!("{} · {}/{}{}", download.chapter.label, done, pages, extra),
                    done,
                    pages,
                )
                .await;
            }
            let manifest = serde_json::to_vec(&download).map_err(|_| "Could not save chapter details.")?;
            fs::write(staging.join("chapter.json"), manifest)
                .await.map_err(|_| "Could not save chapter details.")?;
            fs::rename(&staging, destination)
                .await.map_err(|_| "Could not finalize the download.")?;
            Ok(download)
        }.await;
        if result.is_err() {
            let _ = fs::remove_dir_all(staging).await;
        }
        result
    }

    pub async fn remove(&self, chapter_id: &str) -> Result<()> {
        let id = chapter_directory(chapter_id)?;
        let _transfer = self.transfer.lock().await;
        let source = self.root.join(&id);
        let staging_root = self.root.join("staging");
        let staging = staging_root.join(format!("removed-{id}"));
        fs::create_dir_all(staging_root)
            .await
            .map_err(|_| "Could not remove the download.")?;
        match fs::rename(source, &staging).await {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err("Could not remove the download.".into()),
        }
        let _ = fs::remove_dir_all(staging).await;
        Ok(())
    }
}

async fn fetch_page_count_with_retry(app: &AppHandle, chapter: &Chapter) -> Result<usize> {
    let delays = [Duration::from_millis(700), Duration::from_millis(1800)];
    let mut last_error = String::new();
    for attempt in 0..=delays.len() {
        match host::page_count(app, chapter).await {
            Ok(count) => return Ok(count),
            Err(error) => {
                last_error = error;
                if let Some(delay) = delays.get(attempt) {
                    sleep(*delay).await;
                }
            }
        }
    }
    Err(format!("Could not load chapter pages: {last_error}"))
}

async fn fetch_page_with_retry(
    app: &AppHandle,
    chapter: &Chapter,
    index: usize,
    total: usize,
) -> Result<Vec<u8>> {
    let delays = [Duration::from_millis(700), Duration::from_millis(1800)];
    let mut last_error = String::new();
    for attempt in 0..=delays.len() {
        let refresh = attempt == delays.len();
        match host::page_with_refresh(app, chapter, index, refresh).await {
            Ok(bytes) => return Ok(bytes),
            Err(error) => {
                last_error = error;
                if let Some(delay) = delays.get(attempt) {
                    sleep(*delay).await;
                }
            }
        }
    }
    Err(format!("Page {}/{} failed: {last_error}", index + 1, total))
}

fn chapter_directory(chapter_id: &str) -> Result<String> {
    Uuid::parse_str(chapter_id)
        .map(|id| id.to_string())
        .map_err(|_| "Invalid downloaded chapter ID.".into())
}

async fn read_manifest(dir: &Path) -> Result<Option<Download>> {
    match fs::read(dir.join("chapter.json")).await {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| "Could not read downloaded chapter details.".into()),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(None)
        }
        Err(_) => Err("Could not read downloaded chapter details.".into()),
    }
}
