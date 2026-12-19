use std::path::PathBuf;
use tokio::time::Instant;
use tauri::{Manager, State};
use tetsuyomi_core::data::scheduler::HybridScheduler;
use tetsuyomi_core::data::manga::{MangaRepository, SqliteMangaRepository, MangaUpdate};
use tetsuyomi_core::domain::manga::MangaStatus;
use tetsuyomi_core::data::chapter::{ChapterRepository, SqliteChapterRepository};
use tetsuyomi_core::data::source::{SourceRepository, SqliteSourceRepository, SourceRecord};
use tetsuyomi_core::data::track::{TrackRepository, SqliteTrackRepository};

use chrono::Utc;
use tetsuyomi_core::data::backup::{BackupFlags, BackupRepository};
use tetsuyomi_core::data::db::Database;
use tetsuyomi_core::data::sync::backup_orchestrator::{run_full_backup, OrchestratorConfig};
use tetsuyomi_core::data::sync::gdrive::{
    GDriveService, ReqwestGDriveHttp,
};
use tetsuyomi_core::data::sync::gdrive_client_config::oauth_client_credentials;
use tetsuyomi_core::error::AppError;
use tetsuyomi_core::data::sync::gdrive_credentials_store::{
    create_app_settings_table, SqliteGDriveCredentialStore,
};
use tetsuyomi_core::data::sync::gdrive_loopback::{
    credentials_from_exchange, exchange_code, LoopbackAuthServer,
};
use tetsuyomi_core::data::sync::gdrive_credentials_store::GDriveCredentialStore;
use tetsuyomi_core::data::sync::backup_schedule::timestamp_to_name;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::Write;

// Write startup debug info
fn write_startup_log(msg: &str) {
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/tetsuyomi_startup.log")
        .unwrap();
    writeln!(log, "[STARTUP] {}", msg).unwrap();
}

/// Shared application state owned by the Tauri window.
///
/// The credential store is the single source of truth for OAuth tokens;
/// `GDriveService` is rebuilt from it on every call (cheap, since it only
/// holds an HTTP client + a credentials clone).
struct AppState {
    db: Database,
    creds_store: SqliteGDriveCredentialStore,
    backup_dir: PathBuf,
}

/// Responses ---------------------------------------------------------------

#[derive(Debug, Serialize)]
struct BackupResponse {
    path: String,
    bytes: usize,
}

#[derive(Debug, Serialize)]
struct RestoreResponse {
    restored: usize,
}

#[derive(Debug, Serialize)]
struct SyncResponse {
    pushed: usize,
    pulled: usize,
}

#[derive(Debug, Serialize)]
struct GDriveConnectResponse {
    ok: bool,
    message: String,
}

#[derive(Debug, Serialize)]
struct GDriveUploadResponse {
    uploaded: bool,
    gdrive_file_id: Option<String>,
    backup_bytes: usize,
    pruned: usize,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct GDriveFileItem {
    id: String,
    name: String,
    mime_type: String,
    size: Option<u64>,
    created_time: Option<String>,
}

#[derive(Debug, Serialize)]
struct GDriveStatusResponse {
    connected: bool,
    message: String,
}

#[derive(Debug, Serialize)]
struct GDriveDisconnectResponse {
    ok: bool,
}

/// Standard API response format matching frontend expectations
#[derive(Debug, Serialize)]
struct ApiResponse<T> {
    success: bool,
    data: Option<T>,
    error: Option<String>,
}

impl<T> ApiResponse<T> {
    fn ok(data: T) -> Self {
        Self { success: true, data: Some(data), error: None }
    }
    fn err(msg: String) -> Self {
        Self { success: false, data: None, error: Some(msg) }
    }
}

/// Manga-related responses
#[derive(Debug, Serialize)]
struct MangaListResponse {
    mangas: Vec<MangaListItem>,
}

#[derive(Debug, Serialize)]
struct MangaListItem {
    id: i64,
    title: String,
    author: String,
    status: String,
    thumbnail: String, // frontend expects 'thumbnail' not 'thumbnail_url'
    source_id: i64,
    source_name: String,
    favorite: bool,
}

#[derive(Debug, Serialize)]
struct MangaDetailResponse {
    id: i64,
    url: String,
    source_id: i64,
    title: String,
    author: String,
    artist: String,
    description: String,
    genre: Vec<String>,
    status: String,
    thumbnail_url: String,
    favorite: bool,
    notes: String,
}

#[derive(Debug, Serialize)]
struct SourceListResponse {
    sources: Vec<SourceItem>,
}

#[derive(Debug, Serialize)]
struct SourceItem {
    id: i64,
    name: String,
    language: String,
}

#[derive(Debug, Serialize)]
struct ChapterListResponse {
    chapters: Vec<ChapterItem>,
}

#[derive(Debug, Serialize)]
struct ChapterItem {
    id: i64,
    manga_id: i64,
    title: String,
    number: String,
    date_updated: String,
    read: bool,
    bookmark: bool,
    last_page: i32,
}

#[derive(Debug, Serialize)]
struct SearchResponse {
    mangas: Vec<MangaListItem>,
}

/// Commands -----------------------------------------------------------------

/// Create a local gzip backup of the library database.
#[tauri::command]
async fn create_backup(
    include_manga: bool,
    state: State<'_, AppState>,
) -> Result<BackupResponse, AppError> {
    let mut flags = BackupFlags::default_all();
    flags.include_manga = include_manga;

    let repo = BackupRepository::new(state.db.pool().clone());
    let data = repo.create_backup(&flags).await?;

    std::fs::create_dir_all(&state.backup_dir)?;
    let now = Utc::now().timestamp();
    let file_name = format!("tetsuyomi-{}.proto.gz", timestamp_to_name(now));
    let path = state.backup_dir.join(&file_name);
    std::fs::write(&path, &data)?;

    Ok(BackupResponse {
        path: path.to_string_lossy().to_string(),
        bytes: data.len(),
    })
}

/// Suggest a backup file path for the restore flow (no native file picker yet;
/// the backup directory is the canonical location).
#[tauri::command]
async fn pick_backup_file(state: State<'_, AppState>) -> Result<BackupResponse, AppError> {
    std::fs::create_dir_all(&state.backup_dir)?;
    let now = Utc::now().timestamp();
    let file_name = format!("tetsuyomi-{}.proto.gz", timestamp_to_name(now));
    let path = state.backup_dir.join(&file_name);
    Ok(BackupResponse {
        path: path.to_string_lossy().to_string(),
        bytes: 0,
    })
}

/// Restore library data from a gzip backup file.
#[tauri::command]
async fn restore_backup(
    path: String,
    state: State<'_, AppState>,
) -> Result<RestoreResponse, AppError> {
    let data = tokio::fs::read(&path)
        .await
        .map_err(|e| AppError::Io(e))?;
    let repo = BackupRepository::new(state.db.pool().clone());
    let restored = repo.restore_backup(&data).await?;
    Ok(RestoreResponse { restored })
}

/// Placeholder sync (full two-phase sync is a separate ticket). Returns zeros
/// so the settings screen doesn't error until sync is implemented.
#[tauri::command]
async fn sync_now() -> Result<SyncResponse, AppError> {
    Ok(SyncResponse {
        pushed: 0,
        pulled: 0,
    })
}

/// One-shot Google Drive connect: bind loopback listener, open the consent URL
/// in the system browser, wait for the redirect, exchange the code, persist
/// credentials. Mirrors the proven `tetsuyomi-gdrive -- setup` CLI flow.
#[tauri::command]
async fn gdrive_connect(state: State<'_, AppState>) -> Result<GDriveConnectResponse, AppError> {
    let (client_id, client_secret) = oauth_client_credentials();

    let server = LoopbackAuthServer::bind().await?;
    let url = server.authorization_url(&client_id);

    // Best-effort: open the consent URL in the system browser.
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", &url])
        .spawn();

    let code = server.wait_for_code(std::time::Duration::from_secs(300)).await?;

    let redirect_uri = format!("http://127.0.0.1:{}", server.port);
    let http = ReqwestGDriveHttp::new()?;
    let outcome = exchange_code(&http, &client_id, &client_secret, &code, &redirect_uri).await?;
    let creds = credentials_from_exchange(&client_id, &client_secret, &outcome);

    state.creds_store.save(&creds).await?;

    Ok(GDriveConnectResponse {
        ok: true,
        message: "Connected to Google Drive".to_string(),
    })
}

/// Create a backup and upload it to Google Drive in one call.
#[tauri::command]
async fn gdrive_upload_backup(
    _include_manga: bool,
    state: State<'_, AppState>,
) -> Result<GDriveUploadResponse, AppError> {
    let Some(creds) = state.creds_store.load().await? else {
        return Ok(GDriveUploadResponse {
            uploaded: false,
            gdrive_file_id: None,
            backup_bytes: 0,
            pruned: 0,
            error: Some("Not connected to Google Drive. Run Connect first.".to_string()),
        });
    };

    let now = Utc::now().timestamp();
    let outcome = run_full_backup(
        state.db.pool(),
        &creds,
        &OrchestratorConfig::default(),
        now,
    )
    .await?;

    Ok(GDriveUploadResponse {
        uploaded: outcome.uploaded,
        gdrive_file_id: outcome.gdrive_file_id,
        backup_bytes: outcome.backup_bytes,
        pruned: outcome.pruned,
        error: outcome.upload_error,
    })
}

/// List backup files stored on Google Drive.
#[tauri::command]
async fn gdrive_list_backups(state: State<'_, AppState>) -> Result<Vec<GDriveFileItem>, AppError> {
    let Some(creds) = state.creds_store.load().await? else {
        return Ok(Vec::new());
    };
    let http = ReqwestGDriveHttp::new()?;
    let service = GDriveService::new(std::sync::Arc::new(http), creds);
    let files = service.list_files().await?;
    Ok(files
        .into_iter()
        .map(|f| GDriveFileItem {
            id: f.id,
            name: f.name,
            mime_type: f.mime_type,
            size: f.size,
            created_time: f.created_time,
        })
        .collect())
}

/// Show whether Drive credentials are stored and valid.
#[tauri::command]
async fn gdrive_status(state: State<'_, AppState>) -> Result<GDriveStatusResponse, AppError> {
    match state.creds_store.load().await? {
        Some(creds) if creds.is_valid => Ok(GDriveStatusResponse {
            connected: true,
            message: "Connected to Google Drive".to_string(),
        }),
        Some(_) => Ok(GDriveStatusResponse {
            connected: false,
            message: "Stored credentials are not valid. Reconnect.".to_string(),
        }),
        None => Ok(GDriveStatusResponse {
            connected: false,
            message: "Not connected. Run Connect first.".to_string(),
        }),
    }
}

/// Remove stored Drive credentials (sign out).
#[tauri::command]
async fn gdrive_disconnect(state: State<'_, AppState>) -> Result<GDriveDisconnectResponse, AppError> {
    state.creds_store.clear().await?;
    Ok(GDriveDisconnectResponse { ok: true })
}

/// Manga commands ------------------------------------------------------------

/// List all manga in the library.
#[tauri::command]
async fn list_mangas(state: State<'_, AppState>) -> Result<ApiResponse<MangaListResponse>, AppError> {
    // Write to debug log file
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/tetsuyomi_debug.log")
        .unwrap();
    writeln!(log, "[DEBUG RUST] list_mangas called").unwrap();

    let repo = SqliteMangaRepository::new(state.db.pool().clone());
    let mangas = repo.all().await?;
    writeln!(log, "[DEBUG RUST] Found {} mangas", mangas.len()).unwrap();

    // Also get source names for each manga
    let source_repo = SqliteSourceRepository::new(state.db.pool().clone());
    let sources = source_repo.all().await?;
    let source_map: std::collections::HashMap<i64, String> = sources
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();

    let items = mangas.into_iter().map(|m| MangaListItem {
        id: m.id,
        title: m.title,
        author: m.author,
        status: m.status.to_code().to_string(),
        thumbnail: m.thumbnail_url,
        source_id: m.source_id,
        source_name: source_map.get(&m.source_id).cloned().unwrap_or_default(),
        favorite: m.favorite,
    }).collect();

    let response = ApiResponse::ok(MangaListResponse { mangas: items });
    writeln!(log, "[DEBUG RUST] Returning response: success={}, data_count={}", response.success, response.data.as_ref().map(|d| d.mangas.len()).unwrap_or(0)).unwrap();
    Ok(response)
}

/// Get detailed manga information.
#[tauri::command]
async fn get_manga_details(id: i64, state: State<'_, AppState>) -> Result<ApiResponse<MangaDetailResponse>, AppError> {
    let repo = SqliteMangaRepository::new(state.db.pool().clone());
    let manga = repo.find_by_id(id).await?
        .ok_or_else(|| AppError::Validation(format!("Manga not found: {}", id)))?;

    Ok(ApiResponse::ok(MangaDetailResponse {
        id: manga.id,
        url: manga.url,
        source_id: manga.source_id,
        title: manga.title,
        author: manga.author,
        artist: manga.artist,
        description: manga.description,
        genre: manga.genre,
        status: manga.status.to_code().to_string(),
        thumbnail_url: manga.thumbnail_url,
        favorite: manga.favorite,
        notes: manga.notes,
    }))
}

/// Search manga in the library.
#[tauri::command]
async fn search_mangas(query: String, state: State<'_, AppState>) -> Result<ApiResponse<SearchResponse>, AppError> {
    let repo = SqliteMangaRepository::new(state.db.pool().clone());
    let mangas = repo.all().await?;

    let source_repo = SqliteSourceRepository::new(state.db.pool().clone());
    let sources = source_repo.all().await?;
    let source_map: std::collections::HashMap<i64, String> = sources
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();

    let query_lower = query.to_lowercase();
    let items = mangas
        .into_iter()
        .filter(|m| {
            m.title.to_lowercase().contains(&query_lower) ||
            m.author.to_lowercase().contains(&query_lower)
        })
        .map(|m| MangaListItem {
            id: m.id,
            title: m.title,
            author: m.author,
            status: m.status.to_code().to_string(),
            thumbnail: m.thumbnail_url,
            source_id: m.source_id,
            source_name: source_map.get(&m.source_id).cloned().unwrap_or_default(),
            favorite: m.favorite,
        })
        .collect();

    Ok(ApiResponse::ok(SearchResponse { mangas: items }))
}

/// Source commands -----------------------------------------------------------

/// List all registered sources/extensions.
#[tauri::command]
async fn list_sources(state: State<'_, AppState>) -> Result<ApiResponse<SourceListResponse>, AppError> {
    let repo = SqliteSourceRepository::new(state.db.pool().clone());
    let sources = repo.all().await?;

    let items = sources.into_iter().map(|s| SourceItem {
        id: s.id,
        name: s.name,
        language: s.language,
    }).collect();

    Ok(ApiResponse::ok(SourceListResponse { sources: items }))
}

/// Get source details.
#[tauri::command]
async fn get_source_details(id: i64, state: State<'_, AppState>) -> Result<SourceItem, AppError> {
    let repo = SqliteSourceRepository::new(state.db.pool().clone());
    let source = repo.find(id).await?
        .ok_or_else(|| AppError::Validation(format!("Source not found: {}", id)))?;

    Ok(SourceItem {
        id: source.id,
        name: source.name,
        language: source.language,
    })
}

/// Update source (trigger extension update).
#[tauri::command]
async fn update_source(id: i64, state: State<'_, AppState>) -> Result<SourceItem, AppError> {
    let repo = SqliteSourceRepository::new(state.db.pool().clone());
    let source = repo.find(id).await?
        .ok_or_else(|| AppError::Validation(format!("Source not found: {}", id)))?;

    // TODO: Actually trigger extension update
    // For now just return the source
    Ok(SourceItem {
        id: source.id,
        name: source.name,
        language: source.language,
    })
}

/// Chapter commands ----------------------------------------------------------

/// Fetch chapters for a manga.
#[tauri::command]
async fn fetch_chapters(manga_id: i64, state: State<'_, AppState>) -> Result<ChapterListResponse, AppError> {
    let repo = SqliteChapterRepository::new(state.db.pool().clone());
    let chapters = repo.all(manga_id).await?;

    let items = chapters.into_iter().map(|c| ChapterItem {
        id: c.id,
        manga_id: c.manga_id,
        title: c.remote_name,
        number: c.remote_number.map_or("".to_string(), |n| n.to_string()),
        date_updated: c.remote_date_upload.map_or("".to_string(), |d| d.to_string()),
        read: c.read,
        bookmark: c.bookmark,
        last_page: c.last_page_read,
    }).collect();

    Ok(ChapterListResponse { chapters: items })
}

/// Get chapter pages.
#[tauri::command]
async fn get_chapter_pages(chapter_id: i64, state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    // TODO: Implement chapter page fetching
    Ok(Vec::new())
}

/// Save page progress.
#[tauri::command]
async fn save_page_progress(manga_id: i64, chapter_id: i64, page: i32, state: State<'_, AppState>) -> Result<(), AppError> {
    let repo = SqliteChapterRepository::new(state.db.pool().clone());
    repo.update_last_page(chapter_id, page).await?;
    Ok(())
}

/// Get reading stats for a manga.
#[tauri::command]
async fn get_reading_stats(manga_id: i64, state: State<'_, AppState>) -> Result<serde_json::Value, AppError> {
    // TODO: Implement reading stats
    Ok(serde_json::json!({}))
}

/// Reader settings commands --------------------------------------------------

#[tauri::command]
async fn get_reader_settings(state: State<'_, AppState>) -> Result<serde_json::Value, AppError> {
    // TODO: Implement reader settings
    Ok(serde_json::json!({}))
}

#[tauri::command]
async fn save_reader_settings(settings: serde_json::Value, state: State<'_, AppState>) -> Result<(), AppError> {
    // TODO: Implement save reader settings
    Ok(())
}

/// Appearance settings -------------------------------------------------------

#[tauri::command]
async fn get_appearance_settings(state: State<'_, AppState>) -> Result<serde_json::Value, AppError> {
    // TODO: Implement appearance settings
    Ok(serde_json::json!({}))
}

#[tauri::command]
async fn save_appearance_settings(settings: serde_json::Value, state: State<'_, AppState>) -> Result<(), AppError> {
    // TODO: Implement save appearance settings
    Ok(())
}

/// Browse settings -----------------------------------------------------------

#[tauri::command]
async fn get_browse_settings(state: State<'_, AppState>) -> Result<serde_json::Value, AppError> {
    // TODO: Implement browse settings
    Ok(serde_json::json!({}))
}

#[tauri::command]
async fn save_browse_settings(settings: serde_json::Value, state: State<'_, AppState>) -> Result<(), AppError> {
    // TODO: Implement save browse settings
    Ok(())
}

/// Scan extensions -----------------------------------------------------------

#[tauri::command]
async fn scan_extensions_now(state: State<'_, AppState>) -> Result<serde_json::Value, AppError> {
    // TODO: Implement extension scanning
    Ok(serde_json::json!({}))
}

/// Sync settings -------------------------------------------------------------

#[tauri::command]
async fn get_sync_settings(state: State<'_, AppState>) -> Result<serde_json::Value, AppError> {
    // TODO: Implement sync settings
    Ok(serde_json::json!({}))
}

#[tauri::command]
async fn save_sync_settings(settings: serde_json::Value, state: State<'_, AppState>) -> Result<(), AppError> {
    // TODO: Implement save sync settings
    Ok(())
}

/// App setup ---------------------------------------------------------------

/// Spawns a periodic scheduler tick task on the Tokio runtime.
/// Calls HybridScheduler::process_tick() at the configured interval,
/// which handles backoff-aware update cycles and schedules the next check.
///
/// Safety: The scheduler must live for the entire program duration.
/// The scheduler is stored in AppState via Box::into_raw which leaks it,
/// providing 'static lifetime for tokio::spawn.
async fn spawn_scheduler_tick(
    scheduler: &'static mut HybridScheduler,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            // Wait until our next scheduled check time
            if let Some(next_check) = scheduler.next_check {
                let now = Instant::now();
                if now < next_check {
                    let sleep_duration = next_check - now;
                    tokio::time::sleep(sleep_duration).await;
                }
            }

            // Process a tick (update cycle with backoff awareness)
            if scheduler.is_running() {
                scheduler.process_tick().await;
            }

            // The scheduler internally updates next_check via schedule_next_check(),
            // but we re-read it for the next iteration's wait calculation.
            // The tick itself may also adjust next_check based on failures/success.
        }
    })
}

async fn init_state(
    app: &tauri::AppHandle,
) -> Result<AppState, AppError> {
    let data_dir = app
        .path()
        .data_dir()
        .unwrap_or_else(|_| std::env::current_dir().unwrap());
    let tetsuyomi_dir = data_dir.join("tetsuyomi");
    std::fs::create_dir_all(&tetsuyomi_dir)?;
    let backup_dir = tetsuyomi_dir.join("backups");
    std::fs::create_dir_all(&backup_dir)?;

    let db_path = tetsuyomi_dir.join("tetsuyomi.db");
    let db = Database::open(&db_path).await?;
    tetsuyomi_core::data::migrate::migrate(db.pool()).await?;
    create_app_settings_table(db.pool()).await?;

    let creds_store = SqliteGDriveCredentialStore::new(db.pool().clone());

    // Initialize the hybrid scheduler for timed/batch updates
    // Store in AppState via Box::into_raw which leaks it for 'static lifetime
    // This satisfies tokio::spawn's 'static lifetime requirement
    let mut scheduler =
        HybridScheduler::with_default_config(db.pool().clone())
            .expect("scheduler must create with default config");
    scheduler.start().await.expect("scheduler must start");

    // SAFETY: Box::into_raw consumes the Box and transfers ownership of the
    // heap allocation to a raw *mut HybridScheduler. The raw pointer is never
    // dropped - it's captured by the spawned task via 'static lifetime below.
    // This is sound because:
    // 1. The scheduler is the only owner after Box is consumed
    // 2. The spawned task holds the sole 'static reference
    // 3. AppState's lifetime encompasses the entire Tauri app duration
    // 4. Dropping the raw pointer would cause a double-free or use-after-free
    let scheduler_raw: *mut HybridScheduler = Box::into_raw(Box::new(scheduler));

    // Spawn the periodic tick loop that drives process_tick -> run_update_cycle
    // This integrates Feature 8 (Timed/batch updates completion) into the runtime
    // The scheduler_raw pointer is captured as &'static mut HybridScheduler
    // because it was allocated on the heap via Box and will never be dropped
    let _tick_handle = spawn_scheduler_tick(unsafe { &mut *scheduler_raw }).await;

    // The scheduler is now 'static (via the leaked raw pointer) and held by
    // the spawned task. AppState does not store it to avoid double-free.

    Ok(AppState {
        db,
        creds_store,
        backup_dir,
    })
}

fn main() {
    write_startup_log("main() started");
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            // Manga
            list_mangas,
            get_manga_details,
            search_mangas,
            // Sources
            list_sources,
            get_source_details,
            update_source,
            // Chapters
            fetch_chapters,
            get_chapter_pages,
            save_page_progress,
            get_reading_stats,
            // Reader settings
            get_reader_settings,
            save_reader_settings,
            // Appearance settings
            get_appearance_settings,
            save_appearance_settings,
            // Browse settings
            get_browse_settings,
            save_browse_settings,
            // Extensions
            scan_extensions_now,
            // Sync settings
            get_sync_settings,
            save_sync_settings,
            // Backup & sync
            create_backup,
            pick_backup_file,
            restore_backup,
            sync_now,
            // Google Drive
            gdrive_connect,
            gdrive_upload_backup,
            gdrive_list_backups,
            gdrive_status,
            gdrive_disconnect,
        ])
        .setup(|app| {
            write_startup_log("setup hook called");
            // Tauri's setup hook runs before a Tokio runtime exists;
            // build a small throwaway runtime for DB init.
            let rt = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");
            let state = rt
                .block_on(init_state(app.handle()))
                .expect("failed to initialize Tetsuyomi state");
            write_startup_log("init_state completed");
            app.manage(state);
            write_startup_log("state managed");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Tetsuyomi application");
}
