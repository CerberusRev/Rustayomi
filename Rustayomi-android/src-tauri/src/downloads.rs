use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tokio::{fs, sync::Mutex};

use crate::mangadex::{parse_id, Chapter, Manga, MangaDex, Result};

#[derive(Deserialize, Serialize)]
pub struct Download {
    manga: Manga,
    chapter: Chapter,
    pages: usize,
}

pub struct Downloads {
    root: PathBuf,
    transfer: Mutex<()>,
}

impl Downloads {
    pub fn new(root: PathBuf) -> Self {
        // An interrupted transfer or deletion can only leave files in staging.
        let _ = std::fs::remove_dir_all(root.join("staging"));
        Self {
            root,
            transfer: Mutex::new(()),
        }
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
        let chapter_dir = self.root.join(parse_id(chapter_id)?.to_string());
        Ok(read_manifest(&chapter_dir).await?.map(|download| download.pages))
    }

    pub async fn page(&self, chapter_id: &str, page: usize) -> Result<Option<Vec<u8>>> {
        let chapter_dir = self.root.join(parse_id(chapter_id)?.to_string());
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
        provider: &MangaDex,
        manga: Manga,
        chapter: Chapter,
        progress: impl Fn(usize, usize),
    ) -> Result<Download> {
        let id = parse_id(&chapter.id)?.to_string();
        let _transfer = self.transfer.lock().await;
        let destination = self.root.join(&id);
        if let Some(download) = read_manifest(&destination).await? {
            return Ok(download);
        }

        let urls = provider.chapter_urls(&id).await?;
        let staging = self.root.join("staging").join(id);
        fs::create_dir_all(&staging)
            .await
            .map_err(|_| "Could not create download storage.")?;
        let download = Download {
            manga,
            chapter,
            pages: urls.len(),
        };

        let result = async {
            progress(0, download.pages);
            for (index, url) in urls.iter().enumerate() {
                let bytes = provider.fetch_image(url).await?;
                fs::write(staging.join(index.to_string()), bytes)
                    .await
                    .map_err(|_| "Could not save a downloaded page.")?;
                progress(index + 1, download.pages);
            }
            let manifest = serde_json::to_vec(&download).map_err(|_| "Could not save chapter details.")?;
            fs::write(staging.join("chapter.json"), manifest)
                .await
                .map_err(|_| "Could not save chapter details.")?;
            fs::rename(&staging, destination)
                .await
                .map_err(|_| "Could not finalize the download.")?;
            Ok(download)
        }
        .await;
        if result.is_err() {
            let _ = fs::remove_dir_all(staging).await;
        }
        result
    }

    pub async fn remove(&self, chapter_id: &str) -> Result<()> {
        let id = parse_id(chapter_id)?.to_string();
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
