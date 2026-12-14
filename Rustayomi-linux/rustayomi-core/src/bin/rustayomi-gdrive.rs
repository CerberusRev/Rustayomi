//! Rustayomi Google Drive backup — interactive CLI
//!
//! End-to-end tool for Feature 6: connect a Google account via the loopback
//! OAuth flow, upload a backup from the local database, list and restore
//! Drive backups.
//!
//! Usage:
//!   cargo run --bin rustayomi-gdrive -- setup     # one-time OAuth connect
//!   cargo run --bin rustayomi-gdrive -- upload    # backup + upload now
//!   cargo run --bin rustayomi-gdrive -- list      # list Drive backups
//!   cargo run --bin rustayomi-gdrive -- status    # show stored credentials
//!   cargo run --bin rustayomi-gdrive -- disconnect# remove stored credentials
//!
//! Credentials are stored in the app database (`app_settings` table), the
//! same place the GUI reads them from.

use rustayomi_core::data::db::Database;
use rustayomi_core::data::sync::backup_orchestrator::{run_full_backup, OrchestratorConfig};
use rustayomi_core::data::sync::gdrive::ReqwestGDriveHttp;
use rustayomi_core::data::sync::gdrive_client_config::oauth_client_credentials;
use rustayomi_core::data::sync::gdrive_credentials_store::{
    SqliteGDriveCredentialStore, GDriveCredentialStore,
};
use rustayomi_core::data::sync::gdrive_loopback::{
    credentials_from_exchange, exchange_code, LoopbackAuthServer,
};
use rustayomi_core::data::sync::gdrive::GDriveService;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn db_path() -> PathBuf {
    // Matches AppConfig::new() in rustayomi-desktop
    let data_dir = std::env::var("RUSTAYOMI_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            dirs_data().join("rustayomi")
        });
    let _ = std::fs::create_dir_all(&data_dir);
    data_dir.join("rustayomi.db")
}

fn dirs_data() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        std::env::var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
                PathBuf::from(home).join(".local/share")
            })
    }
    #[cfg(not(target_os = "linux"))]
    {
        PathBuf::from(".")
    }
}


/// Open the app database and ensure schema is current (migrations + app_settings).
async fn open_db() -> Result<Database, Box<dyn std::error::Error>> {
    let db = Database::open(&db_path()).await?;
    rustayomi_core::data::migrate::migrate(db.pool()).await?;
    rustayomi_core::data::sync::gdrive_credentials_store::create_app_settings_table(db.pool())
        .await?;
    Ok(db)
}

async fn connect() -> Result<(), Box<dyn std::error::Error>> {
    println!("Starting Google Drive OAuth (loopback flow)...");
    let (client_id, client_secret) = oauth_client_credentials();

    let server = LoopbackAuthServer::bind().await?;
    let url = server.authorization_url(&client_id);

    println!();
    println!("Opening this URL in your browser (approve access when asked):");
    println!();
    println!("  {url}");
    println!();

    // Best-effort auto-open
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", &url])
        .spawn();

    println!("Waiting for the redirect (timeout: 5 minutes)...");
    let code = server.wait_for_code(Duration::from_secs(300)).await?;
    println!("Authorization code received.");

    let redirect_uri = format!("http://127.0.0.1:{}", server.port);
    let http = ReqwestGDriveHttp::new()?;
    let outcome = exchange_code(&http, &client_id, &client_secret, &code, &redirect_uri).await?;
    println!("Token exchange OK (access token expires in {}s).", outcome.expires_in);

    let creds = credentials_from_exchange(&client_id, &client_secret, &outcome);

    let db = open_db().await?;
    let store = SqliteGDriveCredentialStore::new(db.pool().clone());
    store.save(&creds).await?;
    println!("Credentials saved to {}.", db_path().display());
    println!("Try: cargo run --bin rustayomi-gdrive -- upload");
    Ok(())
}

async fn upload() -> Result<(), Box<dyn std::error::Error>> {
    let db = open_db().await?;
    let store = SqliteGDriveCredentialStore::new(db.pool().clone());

    let Some(creds) = store.load().await? else {
        eprintln!("No stored credentials. Run: cargo run --bin rustayomi-gdrive -- setup");
        std::process::exit(1);
    };

    println!("Creating backup and uploading to Google Drive...");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs() as i64;

    let outcome = run_full_backup(db.pool(), &creds, &OrchestratorConfig::default(), now).await?;

    println!();
    println!("Backup:    {} ({} bytes)", outcome.file_name, outcome.backup_bytes);
    if outcome.uploaded {
        println!("Uploaded:  yes (file id {})", outcome.gdrive_file_id.unwrap_or_default());
        println!("Pruned:    {} old backup(s)", outcome.pruned);
    } else {
        println!("Uploaded:  NO — {}", outcome.upload_error.as_deref().unwrap_or("unknown"));
        println!("The local backup is still intact in the database layer.");
    }
    Ok(())
}

async fn list_backups() -> Result<(), Box<dyn std::error::Error>> {
    let db = open_db().await?;
    let store = SqliteGDriveCredentialStore::new(db.pool().clone());

    let Some(creds) = store.load().await? else {
        eprintln!("No stored credentials. Run: cargo run --bin rustayomi-gdrive -- setup");
        std::process::exit(1);
    };

    let http = Arc::new(ReqwestGDriveHttp::new()?);
    let service = GDriveService::new(http, creds);

    let files = service.list_files().await?;
    if files.is_empty() {
        println!("No backups on Google Drive yet.");
        return Ok(());
    }
    println!("Backups on Google Drive (newest first):");
    for f in files {
        println!(
            "  {:>12}  {:<45} {}",
            f.size.map(|s| s.to_string()).unwrap_or_else(|| "?".into()),
            f.name,
            f.id
        );
    }
    Ok(())
}

async fn status() -> Result<(), Box<dyn std::error::Error>> {
    let db = open_db().await?;
    let store = SqliteGDriveCredentialStore::new(db.pool().clone());

    match store.load().await? {
        Some(creds) => {
            println!("Connected.");
            println!("  client_id:    {}", creds.client_id);
            println!(
                "  client_secret: {}{}",
                &creds.client_secret[..creds.client_secret.len().min(10)],
                "..."
            );
            println!(
                "  refresh_token: {}... ({} chars)",
                &creds.refresh_token[..creds.refresh_token.len().min(8)],
                creds.refresh_token.len()
            );
            println!("  valid: {}", creds.is_valid);
        }
        None => println!("Not connected. Run: cargo run --bin rustayomi-gdrive -- setup"),
    }
    Ok(())
}

async fn disconnect() -> Result<(), Box<dyn std::error::Error>> {
    let db = open_db().await?;
    let store = SqliteGDriveCredentialStore::new(db.pool().clone());
    store.clear().await?;
    println!("Stored credentials removed. (Google-side revocation: myaccount.google.com/permissions)");
    Ok(())
}

#[tokio::main]
async fn main() {
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "status".to_string());
    let result = match cmd.as_str() {
        "setup" => connect().await,
        "upload" => upload().await,
        "list" => list_backups().await,
        "status" => status().await,
        "disconnect" => disconnect().await,
        other => {
            eprintln!("Unknown command: {other}");
            eprintln!("Usage: rustayomi-gdrive [setup|upload|list|status|disconnect]");
            std::process::exit(2);
        }
    };

    if let Err(e) = result {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
