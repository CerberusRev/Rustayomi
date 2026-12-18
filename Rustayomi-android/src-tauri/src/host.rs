use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tauri_plugin_extension_host::ExtensionHost;

use crate::offline::{Chapter, Result, Source};

#[derive(Deserialize)]
struct ImageFile {
    file: String,
}

#[derive(Deserialize)]
struct PageCount {
    pages: usize,
}

pub async fn execute(app: &AppHandle, operation: &str, mut args: Value) -> Result<Value> {
    let fields = args.as_object_mut().ok_or("Invalid extension command.")?;
    fields.insert("operation".into(), Value::String(operation.into()));
    app.state::<ExtensionHost<tauri::Wry>>().call("dispatch", args).await
}

pub fn source_args(source: &Source) -> Value {
    json!({
        "packageName": source.package_name,
        "sourceId": source.source_id,
    })
}

fn chapter_args(chapter: &Chapter) -> Result<Value> {
    let source = chapter.source.as_ref().ok_or("This chapter is only available as a download.")?;
    let url = chapter.url.as_deref().ok_or("This chapter has no source URL.")?;
    let mut args = source_args(source);
    args["url"] = json!(url);
    args["label"] = json!(chapter.label);
    Ok(args)
}

pub async fn page_count(app: &AppHandle, chapter: &Chapter) -> Result<usize> {
    let result = execute(app, "open", chapter_args(chapter)?).await?;
    let count: PageCount = serde_json::from_value(result).map_err(|_| "The extension returned an invalid page count.")?;
    Ok(count.pages)
}

pub async fn page(app: &AppHandle, chapter: &Chapter, page: usize) -> Result<Vec<u8>> {
    page_with_refresh(app, chapter, page, false).await
}

pub async fn page_with_refresh(
    app: &AppHandle,
    chapter: &Chapter,
    page: usize,
    refresh: bool,
) -> Result<Vec<u8>> {
    let mut args = chapter_args(chapter)?;
    args["page"] = json!(page);
    if refresh {
        args["refresh"] = json!(true);
    }
    image(app, "page", args).await
}

pub async fn download_service_update(
    app: &AppHandle,
    title: &str,
    detail: &str,
    progress: usize,
    max: usize,
) {
    let _ = execute(
        app,
        "download_service",
        json!({
            "state": "update",
            "title": title,
            "detail": detail,
            "progress": progress,
            "max": max,
        }),
    )
    .await;
}

pub async fn download_service_stop(app: &AppHandle) {
    let _ = execute(app, "download_service", json!({ "state": "stop" })).await;
}

pub async fn image(app: &AppHandle, operation: &str, args: Value) -> Result<Vec<u8>> {
    let result = execute(app, operation, args).await?;
    let image: ImageFile = serde_json::from_value(result).map_err(|_| "The extension returned an invalid image.")?;
    let safe_name = image.file.strip_prefix("image-")
        .and_then(|name| name.strip_suffix(".bin"))
        .is_some_and(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()));
    if !safe_name {
        return Err("The extension returned an invalid image filename.".into());
    }
    let path = app.path().app_cache_dir().map_err(|error| error.to_string())?
        .join("extension-images").join(image.file);
    let bytes = tokio::fs::read(&path).await;
    let _ = tokio::fs::remove_file(path).await;
    bytes.map_err(|_| "Could not read the extension image.".into())
}
