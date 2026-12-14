use std::path::PathBuf;
use tokio::time::Instant;
use tauri::{Manager, State};
use rustayomi_core::data::scheduler::HybridScheduler;

use chrono::Utc;
use rustayomi_core::data::backup::{BackupFlags, BackupRepository};
use rustayomi_core::data::db::Database;
use rustayomi_core::data::sync::backup_orchestrator::{run_full_backup, OrchestratorConfig};
use rustayomi_core::data::sync::gdrive::{
    GDriveService, ReqwestGDriveHttp,
};
use rustayomi_core::data::sync::gdrive_client_config::oauth_client_credentials;
use rustayomi_core::error::AppError;
use rustayomi_core::data::sync::gdrive_credentials_store::{
    create_app_settings_table, SqliteGDriveCredentialStore,
};
use rustayomi_core::data::sync::gdrive_loopback::{
    credentials_from_exchange, exchange_code, LoopbackAuthServer,
};
use rustayomi_core::data::sync::gdrive_credentials_store::GDriveCredentialStore;
use rustayomi_core::data::sync::backup_schedule::timestamp_to_name;
use serde::Serialize;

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
    let file_name = format!("rustayomi-{}.proto.gz", timestamp_to_name(now));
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
    let file_name = format!("rustayomi-{}.proto.gz", timestamp_to_name(now));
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
/// credentials. Mirrors the proven `rustayomi-gdrive -- setup` CLI flow.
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
    let rustayomi_dir = data_dir.join("rustayomi");
    std::fs::create_dir_all(&rustayomi_dir)?;
    let backup_dir = rustayomi_dir.join("backups");
    std::fs::create_dir_all(&backup_dir)?;

    let db_path = rustayomi_dir.join("rustayomi.db");
    let db = Database::open(&db_path).await?;
    rustayomi_core::data::migrate::migrate(db.pool()).await?;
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
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            create_backup,
            pick_backup_file,
            restore_backup,
            sync_now,
            gdrive_connect,
            gdrive_upload_backup,
            gdrive_list_backups,
            gdrive_status,
            gdrive_disconnect,
        ])
        .setup(|app| {
            // Tauri's setup hook runs before a Tokio runtime exists;
            // build a small throwaway runtime for DB init.
            let rt = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");
            let state = rt
                .block_on(init_state(app.handle()))
                .expect("failed to initialize Rustayomi state");
            app.manage(state);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Rustayomi application");
}
