mod mangadex;

use mangadex::{Chapter, Manga, MangaDex, Result};
use tauri::{ipc::Response, Manager, State};

#[tauri::command]
async fn search(
    provider: State<'_, MangaDex>,
    title: String,
    offset: u32,
) -> Result<mangadex::Listing<Manga>> {
    provider.search(&title, offset).await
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
async fn open_chapter(provider: State<'_, MangaDex>, chapter_id: String) -> Result<usize> {
    provider.open_chapter(&chapter_id).await
}

#[tauri::command]
async fn page_image(
    provider: State<'_, MangaDex>,
    chapter_id: String,
    page: usize,
) -> Result<Response> {
    provider.image(&chapter_id, page).await.map(Response::new)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(MangaDex::new()?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![search, chapters, open_chapter, page_image])
        .run(tauri::generate_context!())
        .expect("could not start Rustayomi");
}
