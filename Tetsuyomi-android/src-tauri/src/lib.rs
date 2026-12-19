mod catalog;
mod downloads;
mod host;
mod offline;

use catalog::{Catalog, CatalogClient};
use downloads::{Download, Downloads};
use offline::{Chapter, Manga, Result, Source};
use serde_json::{json, Value};
use tauri::{ipc::{Channel, Response}, AppHandle, Manager, State};

#[tauri::command]
async fn fetch_extension_catalog(client: State<'_, CatalogClient>, address: String) -> Result<Catalog> {
    client.fetch(&address).await
}

#[tauri::command]
async fn manage_extension(app: AppHandle, action: String, args: Value) -> Result<Value> {
    match action.as_str() {
        "install" | "list" | "trust" | "enable" | "remove" => host::execute(&app, &action, args).await,
        _ => Err("Invalid extension management action.".into()),
    }
}

#[tauri::command]
async fn open_source_webview(app: AppHandle, source: Source, url: Option<String>) -> Result<Value> {
    let mut args = host::source_args(&source);
    if let Some(url) = url {
        args["url"] = json!(url);
    }
    host::execute(&app, "webview", args).await
}

#[tauri::command]
async fn source_filters(app: AppHandle, source: Source) -> Result<Value> {
    host::execute(&app, "filters", host::source_args(&source)).await
}

#[tauri::command]
async fn browse_source(
    app: AppHandle,
    source: Source,
    query: String,
    page: u32,
    mode: Option<String>,
    filters: Option<Value>,
) -> Result<Value> {
    if page == 0 || query.chars().count() > 200 {
        return Err("Invalid source search.".into());
    }
    let mut args = host::source_args(&source);
    args["query"] = json!(query);
    args["page"] = json!(page);
    if let Some(m) = mode {
        args["mode"] = json!(m);
    }
    if let Some(f) = filters {
        args["filters"] = f;
    }
    host::execute(&app, "browse", args).await
}

#[tauri::command]
async fn source_chapters(app: AppHandle, manga: Manga) -> Result<Value> {
    let source = manga.source.as_ref().ok_or("This title only has downloaded chapters.")?;
    let url = manga.url.as_deref().ok_or("This title has no source URL.")?;
    let mut args = host::source_args(source);
    args["url"] = json!(url);
    args["title"] = json!(manga.title);
    host::execute(&app, "chapters", args).await
}

#[tauri::command]
async fn source_cover(app: AppHandle, source: Source, url: String) -> Result<Response> {
    let mut args = host::source_args(&source);
    args["url"] = json!(url);
    host::image(&app, "cover", args).await.map(Response::new)
}

#[tauri::command]
async fn open_chapter(app: AppHandle, downloads: State<'_, Downloads>, chapter: Chapter) -> Result<usize> {
    if let Some(count) = downloads.page_count(&chapter.id).await? {
        return Ok(count);
    }
    host::page_count(&app, &chapter).await
}

#[tauri::command]
async fn page_image(
    app: AppHandle, downloads: State<'_, Downloads>, chapter: Chapter, page: usize,
) -> Result<Response> {
    if let Some(bytes) = downloads.page(&chapter.id, page).await? {
        return Ok(Response::new(bytes));
    }
    host::page(&app, &chapter, page).await.map(Response::new)
}

#[tauri::command]
async fn list_downloads(downloads: State<'_, Downloads>) -> Result<Vec<Download>> {
    downloads.list().await
}

#[tauri::command]
async fn download_chapter(
    app: AppHandle, downloads: State<'_, Downloads>, manga: Manga, chapter: Chapter,
    progress: Channel<[usize; 2]>,
) -> Result<Download> {
    downloads.save(&app, manga, chapter, |done, total| {
        let _ = progress.send([done, total]);
    }).await
}

#[tauri::command]
async fn cancel_download(downloads: State<'_, Downloads>, chapter_id: String) -> Result<()> {
    downloads.cancel(&chapter_id).await
}

#[tauri::command]
async fn host_utility(app: AppHandle, action: String, payload: Option<Value>) -> Result<Value> {
    match action.as_str() {
        "clear_cookies"
        | "clear_webview_data"
        | "clear_cache"
        | "device_info"
        | "set_window_flags"
        | "set_orientation"
        | "set_user_agent"
        | "set_notification_privacy"
        | "open_notification_settings"
        | "open_battery_settings"
        | "check_network"
        | "revoke_all_trust" => {
            let args = match payload {
                Some(Value::Object(map)) => Value::Object(map),
                _ => json!({}),
            };
            host::execute(&app, &action, args).await
        }
        _ => Err("Invalid utility action.".into()),
    }
}

#[tauri::command]
async fn save_backup(app: AppHandle, payload: String) -> Result<String> {
    if payload.len() > 8 * 1024 * 1024 {
        return Err("Backup data is too large.".into());
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("backups");
    tokio::fs::create_dir_all(&dir).await.map_err(|_| "Could not create backup directory.")?;
    let path = dir.join("tetsuyomi-backup-latest.json");
    tokio::fs::write(&path, payload.as_bytes()).await.map_err(|_| "Could not write backup file.")?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
async fn load_backup(app: AppHandle) -> Result<String> {
    let path = app.path().app_data_dir().map_err(|e| e.to_string())?
        .join("backups")
        .join("tetsuyomi-backup-latest.json");
    tokio::fs::read_to_string(&path).await.map_err(|_| "No local backup found yet.".into())
}

#[tauri::command]
async fn remove_download(downloads: State<'_, Downloads>, chapter_id: String) -> Result<()> {
    downloads.remove(&chapter_id).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_extension_host::init())
        .setup(|app| {
            app.manage(CatalogClient::new()?);
            app.manage(Downloads::new(app.path().app_data_dir()?.join("downloads")));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            fetch_extension_catalog, manage_extension, open_source_webview, source_filters, browse_source, source_chapters,
            source_cover, open_chapter, page_image, list_downloads, download_chapter, cancel_download, remove_download,
            host_utility, save_backup, load_backup,
        ])
        .run(tauri::generate_context!())
        .expect("could not start Tetsuyomi");
}
