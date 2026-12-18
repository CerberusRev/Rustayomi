mod catalog;
mod downloads;
mod offline;

use catalog::{Catalog, CatalogClient};
use downloads::{Download, Downloads};
use offline::Result;
use tauri::{ipc::Response, AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
async fn fetch_extension_catalog(
    client: State<'_, CatalogClient>,
    address: String,
) -> Result<Catalog> {
    client.fetch(&address).await
}

#[tauri::command]
fn open_extension_apk(app: AppHandle, address: String) -> Result<()> {
    let url = catalog::apk_url(&address)?;
    app.opener().open_url(url.as_str(), None::<&str>)
        .map_err(|_| "Could not open the extension download.".into())
}

#[tauri::command]
async fn open_chapter(downloads: State<'_, Downloads>, chapter_id: String) -> Result<usize> {
    downloads.page_count(&chapter_id).await?
        .ok_or_else(|| "This chapter is not downloaded on this device.".into())
}

#[tauri::command]
async fn page_image(
    downloads: State<'_, Downloads>,
    chapter_id: String,
    page: usize,
) -> Result<Response> {
    downloads.page(&chapter_id, page).await?
        .map(Response::new)
        .ok_or_else(|| "This chapter is not downloaded on this device.".into())
}

#[tauri::command]
async fn list_downloads(downloads: State<'_, Downloads>) -> Result<Vec<Download>> {
    downloads.list().await
}

#[tauri::command]
async fn remove_download(downloads: State<'_, Downloads>, chapter_id: String) -> Result<()> {
    downloads.remove(&chapter_id).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            app.manage(CatalogClient::new()?);
            app.manage(Downloads::new(app.path().app_data_dir()?.join("downloads")));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            fetch_extension_catalog,
            open_extension_apk,
            open_chapter,
            page_image,
            list_downloads,
            remove_download,
        ])
        .run(tauri::generate_context!())
        .expect("could not start Rustayomi");
}
