mod downloads;
mod mangadex;

use downloads::{Download, Downloads};
use mangadex::{Chapter, Manga, MangaDex, Result};
use tauri::{
    ipc::{Channel, Response},
    Manager, State,
};

#[tauri::command]
async fn search(
    provider: State<'_, MangaDex>,
    title: String,
    offset: u32,
) -> Result<mangadex::Listing<Manga>> {
    provider.search(&title, offset).await
}

#[tauri::command]
async fn cover_image(
    provider: State<'_, MangaDex>,
    manga_id: String,
    cover: String,
) -> Result<Response> {
    provider.cover_image(&manga_id, &cover).await.map(Response::new)
}

#[tauri::command]
async fn chapters(
    provider: State<'_, MangaDex>,
    manga_id: String,
    offset: u32,
) -> Result<mangadex::Listing<Chapter>> {
    provider.chapters(&manga_id, offset).await
}

#[tauri::command]
async fn open_chapter(
    provider: State<'_, MangaDex>,
    downloads: State<'_, Downloads>,
    chapter_id: String,
) -> Result<usize> {
    if let Some(pages) = downloads.page_count(&chapter_id).await? {
        return Ok(pages);
    }
    provider.open_chapter(&chapter_id).await
}

#[tauri::command]
async fn page_image(
    provider: State<'_, MangaDex>,
    downloads: State<'_, Downloads>,
    chapter_id: String,
    page: usize,
) -> Result<Response> {
    if let Some(bytes) = downloads.page(&chapter_id, page).await? {
        return Ok(Response::new(bytes));
    }
    provider.image(&chapter_id, page).await.map(Response::new)
}

#[tauri::command]
async fn list_downloads(downloads: State<'_, Downloads>) -> Result<Vec<Download>> {
    downloads.list().await
}

#[tauri::command]
async fn download_chapter(
    provider: State<'_, MangaDex>,
    downloads: State<'_, Downloads>,
    manga: Manga,
    chapter: Chapter,
    progress: Channel<[usize; 2]>,
) -> Result<Download> {
    downloads
        .save(&provider, manga, chapter, |done, total| {
            let _ = progress.send([done, total]);
        })
        .await
}

#[tauri::command]
async fn remove_download(downloads: State<'_, Downloads>, chapter_id: String) -> Result<()> {
    downloads.remove(&chapter_id).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(MangaDex::new()?);
            app.manage(Downloads::new(app.path().app_data_dir()?.join("downloads")));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search,
            cover_image,
            chapters,
            open_chapter,
            page_image,
            list_downloads,
            download_chapter,
            remove_download
        ])
        .run(tauri::generate_context!())
        .expect("could not start Rustayomi");
}
