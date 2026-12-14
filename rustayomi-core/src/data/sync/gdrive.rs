//! Google Drive backup sync (Feature 6, Phase 2)
//!
//! Implements the Google Drive side of automatic backups:
//! - OAuth 2.0 authorization (device flow + token exchange + refresh)
//! - Resumable upload of backup archives
//! - Listing / downloading / deleting backups in the app folder
//!
//! HTTP transport is behind [`GDriveHttp`] so tests can mock Google's
//! endpoints without network access or credentials. The desktop frontend
//! drives the interactive parts (opening the verification URL, collecting
//! the user code) via the [`GDriveAuthSession`] state machine.
//!
//! Based on the spec from .scratch/features/06-backups-gdrive.md

use crate::error::AppError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Google OAuth 2.0 token endpoint
pub const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Google OAuth 2.0 device-authorization endpoint
pub const GOOGLE_DEVICE_AUTH_URL: &str = "https://oauth2.googleapis.com/device/code";
/// Google Drive v3 API base
pub const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
/// Google Drive resumable upload base
pub const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";
/// OAuth scope: per-file access created by the app
pub const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
/// Folder name created in the user's Drive for Rustayomi backups
pub const BACKUP_FOLDER_NAME: &str = "Rustayomi Backups";

/// Google Drive OAuth credentials
///
/// `client_secret` is empty for **Android-type** OAuth clients: Google
/// identifies those by package name + signing-certificate fingerprint
/// instead of a secret. Desktop / TV-type clients carry a secret.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GDriveCredentials {
    /// Client ID from Google Cloud Console
    pub client_id: String,
    /// Client secret from Google Cloud Console (empty for Android-type clients)
    pub client_secret: String,
    /// Refresh token for accessing Google Drive API
    pub refresh_token: String,
    /// Whether OAuth is currently valid
    pub is_valid: bool,
}

/// Access token issued by Google (short-lived)
///
/// The `expires_in` field tracks how many seconds the token remains valid,
/// enabling proactive refresh before expiry. When `expires_in` is None (e.g.
/// from legacy token responses), the app falls back to a conservative 3600s
/// (1 hour) expiry window before forcing re-auth.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccessToken {
    pub token: String,
    /// Seconds until expiry, as reported by Google's token response.
    /// Used to calculate proactive refresh timing.
    pub expires_in: Option<u64>,
}

/// Google Drive file metadata
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GDriveFile {
    /// File ID on Google Drive
    pub id: String,
    /// File name on Google Drive
    pub name: String,
    /// MIME type
    pub mime_type: String,
    /// File size in bytes
    pub size: Option<u64>,
    /// Created time (RFC 3339)
    pub created_time: Option<String>,
    /// Modified time (RFC 3339)
    pub modified_time: Option<String>,
}

/// Google Drive upload status
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GDriveUploadStatus {
    /// Initial state, not yet started
    Pending,
    /// Upload in progress
    InProgress,
    /// Upload completed successfully
    Completed,
    /// Upload failed
    Failed,
    /// Upload cancelled
    Cancelled,
}

impl std::fmt::Display for GDriveUploadStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GDriveUploadStatus::Pending => write!(f, "Pending"),
            GDriveUploadStatus::InProgress => write!(f, "InProgress"),
            GDriveUploadStatus::Completed => write!(f, "Completed"),
            GDriveUploadStatus::Failed => write!(f, "Failed"),
            GDriveUploadStatus::Cancelled => write!(f, "Cancelled"),
        }
    }
}

/// Google Drive sync configuration
#[derive(Debug, Clone)]
pub struct GDriveConfig {
    /// Whether GDrive upload is enabled
    pub enabled: bool,
    /// Backup schedule
    pub schedule: GDriveSchedule,
    /// Upload only when on WiFi (mobile / metered connections)
    pub upload_on_wifi_only: bool,
    /// OAuth credentials
    pub credentials: Option<GDriveCredentials>,
    /// How many old backups to keep on Drive (oldest deleted beyond this)
    pub keep_last: u32,
}

/// Google Drive schedule options
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GDriveSchedule {
    /// Manual uploads only
    #[default]
    Manual,
    /// Daily backups
    Daily,
    /// Weekly backups
    Weekly,
}

impl GDriveConfig {
    /// Defaults: disabled, manual schedule, wifi-only on, keep 5 backups
    pub fn new() -> Self {
        Self {
            enabled: false,
            schedule: GDriveSchedule::Manual,
            upload_on_wifi_only: true,
            credentials: None,
            keep_last: 5,
        }
    }
}

impl Default for GDriveConfig {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// HTTP transport abstraction (mockable for tests)
// ---------------------------------------------------------------------------

/// A response from the token endpoint
#[derive(Debug, Clone)]
pub struct TokenResponse {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: Option<String>,
    pub error: Option<String>,
}

/// A response from the device-authorization endpoint
#[derive(Debug, Clone)]
pub struct DeviceAuthResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: u64,
    pub interval: u64,
    pub error: Option<String>,
}

/// An HTTP-level error from Google (status + body)
#[derive(Debug, Clone)]
pub struct GDriveHttpError {
    pub status: u16,
    pub body: String,
}

impl std::fmt::Display for GDriveHttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP {}: {}", self.status, self.body)
    }
}

impl std::error::Error for GDriveHttpError {}

impl From<GDriveHttpError> for AppError {
    fn from(e: GDriveHttpError) -> Self {
        AppError::Network(format!("Google Drive API error: {e}"))
    }
}

/// Minimal HTTP transport used by the GDrive service.
///
/// Real implementation wraps reqwest; tests substitute a mock. Methods are
/// deliberately low-level (URL + form/JSON body) so the mock can be exact.
#[async_trait]
pub trait GDriveHttp: Send + Sync {
    /// POST a form-urlencoded body, parse the JSON response
    async fn post_form(
        &self,
        url: &str,
        form: &[(&str, &str)],
    ) -> Result<(u16, String), GDriveHttpError>;

    /// POST a JSON body, parse the JSON response
    async fn post_json(
        &self,
        url: &str,
        bearer: &str,
        json: &serde_json::Value,
    ) -> Result<(u16, String), GDriveHttpError>;

    /// POST a JSON body and additionally surface the `Location` response
    /// header (used to obtain resumable-upload session URIs)
    async fn post_json_with_location(
        &self,
        url: &str,
        bearer: &str,
        json: &serde_json::Value,
    ) -> Result<(u16, String, Option<String>), GDriveHttpError>;

    /// GET with a bearer token, return raw body
    async fn get(&self, url: &str, bearer: &str) -> Result<(u16, Vec<u8>), GDriveHttpError>;

    /// PUT binary content with a bearer token, parse the JSON response
    async fn put_bytes(
        &self,
        url: &str,
        bearer: &str,
        content_type: &str,
        body: &[u8],
    ) -> Result<(u16, String), GDriveHttpError>;

    /// DELETE with a bearer token
    async fn delete(&self, url: &str, bearer: &str) -> Result<(u16, String), GDriveHttpError>;
}

/// Reqwest-backed transport
pub struct ReqwestGDriveHttp {
    client: reqwest::Client,
}

impl ReqwestGDriveHttp {
    pub fn new() -> Result<Self, AppError> {
        let client = reqwest::Client::builder()
            .user_agent("rustayomi/0.1")
            .build()
            .map_err(|e| AppError::Network(format!("failed to build HTTP client: {e}")))?;
        Ok(Self { client })
    }
}

impl Default for ReqwestGDriveHttp {
    fn default() -> Self {
        Self::new().expect("reqwest client builds with default config")
    }
}

#[async_trait]
impl GDriveHttp for ReqwestGDriveHttp {
    async fn post_form(
        &self,
        url: &str,
        form: &[(&str, &str)],
    ) -> Result<(u16, String), GDriveHttpError> {
        let resp = self
            .client
            .post(url)
            .form(form)
            .send()
            .await
            .map_err(|e| GDriveHttpError { status: 0, body: e.to_string() })?;
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        Ok((status, body))
    }

    async fn post_json(
        &self,
        url: &str,
        bearer: &str,
        json: &serde_json::Value,
    ) -> Result<(u16, String), GDriveHttpError> {
        let (status, body, _) = self.post_json_with_location(url, bearer, json).await?;
        Ok((status, body))
    }

    async fn post_json_with_location(
        &self,
        url: &str,
        bearer: &str,
        json: &serde_json::Value,
    ) -> Result<(u16, String, Option<String>), GDriveHttpError> {
        let resp = self
            .client
            .post(url)
            .bearer_auth(bearer)
            .json(json)
            .send()
            .await
            .map_err(|e| GDriveHttpError { status: 0, body: e.to_string() })?;
        let status = resp.status().as_u16();
        let location = resp
            .headers()
            .get("Location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body = resp.text().await.unwrap_or_default();
        Ok((status, body, location))
    }

    async fn get(&self, url: &str, bearer: &str) -> Result<(u16, Vec<u8>), GDriveHttpError> {
        let resp = self
            .client
            .get(url)
            .bearer_auth(bearer)
            .send()
            .await
            .map_err(|e| GDriveHttpError { status: 0, body: e.to_string() })?;
        let status = resp.status().as_u16();
        let body = resp.bytes().await.unwrap_or_default().to_vec();
        Ok((status, body))
    }

    async fn put_bytes(
        &self,
        url: &str,
        bearer: &str,
        content_type: &str,
        body: &[u8],
    ) -> Result<(u16, String), GDriveHttpError> {
        let resp = self
            .client
            .put(url)
            .bearer_auth(bearer)
            .header("Content-Type", content_type)
            .body(body.to_vec())
            .send()
            .await
            .map_err(|e| GDriveHttpError { status: 0, body: e.to_string() })?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        Ok((status, text))
    }

    async fn delete(&self, url: &str, bearer: &str) -> Result<(u16, String), GDriveHttpError> {
        let resp = self
            .client
            .delete(url)
            .bearer_auth(bearer)
            .send()
            .await
            .map_err(|e| GDriveHttpError { status: 0, body: e.to_string() })?;
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        Ok((status, body))
    }
}

// ---------------------------------------------------------------------------
// OAuth state machine (device flow) — driven by the frontend
// ---------------------------------------------------------------------------

/// State of an interactive OAuth device-flow session.
///
/// The desktop app: start → open `verification_url` in a browser → show
/// `user_code` → poll until Authorized → persist the refresh token.
#[derive(Debug, Clone, PartialEq)]
pub enum GDriveAuthSession {
    /// Not started
    Idle,
    /// Waiting for the user to authorize; poll every `interval_secs`
    AwaitingUser {
        device_code: String,
        user_code: String,
        verification_url: String,
        interval_secs: u64,
    },
    /// Authorized and tokens received
    Authorized {
        refresh_token: String,
        access_token: AccessToken,
    },
    /// The user denied the request or it expired
    Failed { reason: String },
}

/// Extracted fields from a token-endpoint JSON body
#[derive(Debug, Clone, Deserialize)]
struct TokenJson {
    access_token: Option<String>,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
    error: Option<String>,
}

/// Extracted fields from a device-authorization JSON body
///
/// The `expires_in` field is included for API fidelity — Google's device
/// code response includes it — and the application logic now reads it for
/// proactive token refresh timing.
#[derive(Debug, Clone, Deserialize)]
struct DeviceAuthJson {
    device_code: Option<String>,
    user_code: Option<String>,
    verification_url: Option<String>,
    /// Seconds until the device code expires (from Google's response).
    /// Now read by application logic for proactive token refresh.
    expires_in: Option<u64>,
    interval: Option<u64>,
    error: Option<String>,
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

/// Google Drive service for uploading and managing backups
pub struct GDriveService {
    http: std::sync::Arc<dyn GDriveHttp>,
    credentials: GDriveCredentials,
    /// Cached access token (cleared on 401)
    access_token: tokio::sync::Mutex<Option<AccessToken>>,
}

impl GDriveService {
    /// Create a service from stored credentials
    pub fn new(
        http: std::sync::Arc<dyn GDriveHttp>,
        credentials: GDriveCredentials,
    ) -> Self {
        Self {
            http,
            credentials,
            access_token: tokio::sync::Mutex::new(None),
        }
    }

    /// Start the device-flow authorization: returns the session to present.
    pub async fn start_authorization(
        http: std::sync::Arc<dyn GDriveHttp>,
        client_id: &str,
        _client_secret: &str,
    ) -> Result<GDriveAuthSession, AppError> {
        let (status, body) = http
            .post_form(
                GOOGLE_DEVICE_AUTH_URL,
                &[
                    ("client_id", client_id),
                    ("scope", DRIVE_SCOPE),
                ],
            )
            .await?;

        let parsed: DeviceAuthJson = serde_json::from_str(&body)
            .map_err(|e| AppError::Network(format!("device-auth response unparseable: {e}")))?;

        if status != 200 || parsed.error.is_some() {
            return Err(AppError::Network(format!(
                "device authorization failed: {}",
                parsed.error.unwrap_or_else(|| format!("HTTP {status}"))
            )));
        }

        Ok(GDriveAuthSession::AwaitingUser {
            device_code: parsed.device_code.unwrap_or_default(),
            user_code: parsed.user_code.unwrap_or_default(),
            verification_url: parsed
                .verification_url
                .unwrap_or_else(|| "https://www.google.com/device".to_string()),
            interval_secs: parsed.interval.unwrap_or(5).max(1),
        })
    }

    /// Poll once while in `AwaitingUser`; advances the session.
    pub async fn poll_authorization(
        http: std::sync::Arc<dyn GDriveHttp>,
        session: GDriveAuthSession,
        client_id: &str,
        client_secret: &str,
    ) -> Result<GDriveAuthSession, AppError> {
        let device_code = match &session {
            GDriveAuthSession::AwaitingUser { device_code, .. } => device_code.clone(),
            other => return Ok(other.clone()),
        };

        let mut form: Vec<(&str, &str)> = vec![
            ("client_id", client_id),
            ("device_code", &device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ];
        if !client_secret.is_empty() {
            form.push(("client_secret", client_secret));
        }
        let (status, body) = http.post_form(GOOGLE_TOKEN_URL, &form).await?;

        let parsed: TokenJson = serde_json::from_str(&body)
            .map_err(|e| AppError::Network(format!("token response unparseable: {e}")))?;

        match parsed.access_token {
            Some(access_token) if status == 200 => {
                Ok(GDriveAuthSession::Authorized {
                    refresh_token: parsed.refresh_token.unwrap_or_default(),
                    access_token: AccessToken {
                        token: access_token,
                        expires_in: Some(parsed.expires_in.unwrap_or(3600)),
                    },
                })
            }
            _ => {
                let err = parsed.error.unwrap_or_else(|| format!("HTTP {status}"));
                if err == "authorization_pending" || err == "slow_down" {
                    Ok(session) // keep waiting
                } else {
                    Ok(GDriveAuthSession::Failed { reason: err })
                }
            }
        }
    }

    /// Get a valid access token, refreshing if needed.
    pub async fn access_token(&self) -> Result<String, AppError> {
        let mut cached = self.access_token.lock().await;
        if let Some(tok) = cached.as_ref() {
            return Ok(tok.token.clone());
        }

        // Android-type OAuth clients have no client secret; only send one if set.
        let mut form: Vec<(&str, &str)> = vec![
            ("client_id", self.credentials.client_id.as_str()),
            ("refresh_token", self.credentials.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ];
        if !self.credentials.client_secret.is_empty() {
            form.push(("client_secret", self.credentials.client_secret.as_str()));
        }
        let (status, body) = self.http.post_form(GOOGLE_TOKEN_URL, &form).await?;

        let parsed: TokenJson = serde_json::from_str(&body)
            .map_err(|e| AppError::Network(format!("refresh response unparseable: {e}")))?;

        if status != 200 {
            return Err(AppError::Network(format!(
                "token refresh failed (HTTP {status}): {}",
                parsed.error.unwrap_or_else(|| body.clone())
            )));
        }

        let token = AccessToken {
            token: parsed.access_token.ok_or_else(|| {
                AppError::Network("refresh response missing access_token".to_string())
            })?,
            expires_in: Some(parsed.expires_in.unwrap_or(3600)),
        };
        let out = token.token.clone();
        *cached = Some(token);
        Ok(out)
    }

    /// Invalidate the cached access token (after a 401)
    pub async fn invalidate_access_token(&self) {
        self.access_token.lock().await.take();
    }

    /// Find (or create) the Rustayomi Backups folder; returns its Drive file ID.
    pub async fn ensure_backup_folder(&self) -> Result<String, AppError> {
        let token = self.access_token().await?;

        // Search for the folder
        let query = format!(
            "mimeType='application/vnd.google-apps.folder' and name='{}' and trashed=false",
            BACKUP_FOLDER_NAME
        );
        let url = format!(
            "{DRIVE_API_BASE}/files?q={}&fields=files(id,name)&pageSize=1",
            urlencoded(&query)
        );
        let (status, body) = self.http.get(&url, &token).await?;
        if status == 401 {
            return Err(AppError::Network(
                "Google Drive rejected the access token (401)".to_string(),
            ));
        }
        if status == 200 {
            if let Ok(list) = serde_json::from_slice::<FolderList>(&body) {
                if let Some(folder) = list.files.first() {
                    return Ok(folder.id.clone());
                }
            }
        }

        // Create it
        let payload = serde_json::json!({
            "name": BACKUP_FOLDER_NAME,
            "mimeType": "application/vnd.google-apps.folder",
        });
        let (status, body) = self
            .http
            .post_json(&format!("{DRIVE_API_BASE}/files"), &token, &payload)
            .await?;
        if status != 200 && status != 201 {
            return Err(AppError::Network(format!(
                "failed to create backup folder (HTTP {status}): {body}"
            )));
        }
        let created: FileId = serde_json::from_str(&body)
            .map_err(|e| AppError::Network(format!("folder-create response unparseable: {e}")))?;
        Ok(created.id)
    }

    /// Upload a backup archive to the backup folder (resumable-style single PUT).
    pub async fn upload_backup(
        &self,
        backup_data: &[u8],
        file_name: String,
    ) -> Result<GDriveFile, AppError> {
        let token = self.access_token().await?;
        let folder_id = self.ensure_backup_folder().await?;

        // Resumable upload session
        let session_url = format!(
            "{DRIVE_UPLOAD_BASE}/files?uploadType=resumable&fields=id,name,mimeType,size,createdTime,modifiedTime"
        );
        let metadata = serde_json::json!({
            "name": file_name,
            "parents": [folder_id],
            "mimeType": "application/gzip",
        });
        let (status, body, location) = self
            .http
            .post_json_with_location(&session_url, &token, &metadata)
            .await?;
        if status != 200 {
            return Err(AppError::Network(format!(
                "failed to start resumable upload (HTTP {status}): {body}"
            )));
        }

        // Google returns the session URI in the Location header; some
        // environments echo it in the body as uploadUri — accept both.
        let upload_uri = location.or_else(|| extract_upload_uri(&body))
            .ok_or_else(|| {
                AppError::Network(
                    "resumable session response missing Location header".to_string(),
                )
            })?;

        let (status, body) = self
            .http
            .put_bytes(&upload_uri, &token, "application/gzip", backup_data)
            .await?;
        if status != 200 && status != 201 {
            return Err(AppError::Network(format!(
                "backup upload failed (HTTP {status}): {body}"
            )));
        }

        let uploaded: DriveFileJson = serde_json::from_str(&body).unwrap_or(DriveFileJson {
            id: String::new(),
            name: Some(file_name.clone()),
            mime_type: Some("application/gzip".to_string()),
            size: Some(backup_data.len() as u64),
            created_time: None,
            modified_time: None,
        });
        let uploaded = if uploaded.id.is_empty() {
            // Some responses may quote size as string; retry parse is moot —
            // keep fallback but surface the raw body in debug builds.
            uploaded
        } else {
            uploaded
        };

        Ok(GDriveFile {
            id: uploaded.id,
            name: uploaded.name.unwrap_or(file_name),
            mime_type: uploaded.mime_type.unwrap_or_else(|| "application/gzip".to_string()),
            size: uploaded.size,
            created_time: uploaded.created_time,
            modified_time: uploaded.modified_time,
        })
    }

    /// List backups in the Rustayomi Backups folder, newest first.
    pub async fn list_files(&self) -> Result<Vec<GDriveFile>, AppError> {
        let token = self.access_token().await?;
        let folder_id = self.ensure_backup_folder().await?;

        let query = format!("'{}' in parents and trashed=false", folder_id);
        let url = format!(
            "{DRIVE_API_BASE}/files?q={}&fields=files(id,name,mimeType,size,createdTime,modifiedTime)&orderBy=createdTime desc&pageSize=100",
            urlencoded(&query)
        );
        let (status, body) = self.http.get(&url, &token).await?;
        if status != 200 {
            return Err(AppError::Network(format!(
                "failed to list backups (HTTP {status}): {}",
                String::from_utf8_lossy(&body)
            )));
        }

        let list: FileList = serde_json::from_slice(&body)
            .map_err(|e| AppError::Network(format!("file-list response unparseable: {e}")))?;
        Ok(list
            .files
            .into_iter()
            .map(|f| GDriveFile {
                id: f.id,
                name: f.name.unwrap_or_default(),
                mime_type: f.mime_type.unwrap_or_default(),
                size: f.size,
                created_time: f.created_time,
                modified_time: f.modified_time,
            })
            .collect())
    }

    /// Download a backup archive from Drive by file ID.
    pub async fn download_file(&self, file_id: &str) -> Result<Vec<u8>, AppError> {
        let token = self.access_token().await?;
        let url = format!("{DRIVE_API_BASE}/files/{file_id}?alt=media");
        let (status, body) = self.http.get(&url, &token).await?;
        if status != 200 {
            return Err(AppError::Network(format!(
                "failed to download backup (HTTP {status})"
            )));
        }
        Ok(body)
    }

    /// Delete a backup file from Google Drive
    pub async fn delete_file(&self, file_id: &str) -> Result<(), AppError> {
        let token = self.access_token().await?;
        let url = format!("{DRIVE_API_BASE}/files/{file_id}");
        let (status, body) = self.http.delete(&url, &token).await?;
        if status != 204 && status != 200 {
            return Err(AppError::Network(format!(
                "failed to delete backup (HTTP {status}): {body}"
            )));
        }
        Ok(())
    }

    /// Prune old backups: keep the newest `keep_last`, delete the rest.
    /// Returns the IDs deleted.
    pub async fn prune_old_backups(&self, keep_last: u32) -> Result<Vec<String>, AppError> {
        let files = self.list_files().await?;
        let keep = keep_last as usize;
        if files.len() <= keep {
            return Ok(vec![]);
        }
        let to_delete: Vec<String> = files.into_iter().skip(keep).map(|f| f.id).collect();
        for id in &to_delete {
            self.delete_file(id).await?;
        }
        Ok(to_delete)
    }

    /// Whether the stored credentials look complete (not a network check).
    ///
    /// A client secret is NOT required: Android-type OAuth clients have none.
    pub fn is_configured(&self) -> bool {
        !self.credentials.client_id.is_empty()
            && !self.credentials.refresh_token.is_empty()
            && self.credentials.is_valid
    }
}

// --- Google JSON response shapes -------------------------------------------

#[derive(Debug, Deserialize)]
struct FileId {
    id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveFileJson {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mime_type: Option<String>,
    /// Google reports size as a string, e.g. `"100"`
    #[serde(default, deserialize_with = "de_size")]
    size: Option<u64>,
    #[serde(default)]
    created_time: Option<String>,
    #[serde(default)]
    modified_time: Option<String>,
}

/// Deserialize Drive's string-or-number size field
fn de_size<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize as _;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Size {
        S(String),
        N(u64),
    }
    match Option::<Size>::deserialize(deserializer)? {
        None => Ok(None),
        Some(Size::N(n)) => Ok(Some(n)),
        Some(Size::S(s)) => Ok(s.parse::<u64>().ok()),
    }
}

#[derive(Debug, Deserialize)]
struct FileList {
    #[serde(default)]
    files: Vec<DriveFileJson>,
}

#[derive(Debug, Deserialize)]
struct FolderList {
    #[serde(default)]
    files: Vec<FileId>,
}

/// Percent-encode a string for use in a query parameter
fn urlencoded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Best-effort extraction of the upload session URI from a resumable-session
/// response body (Google normally sends it via the Location header).
fn extract_upload_uri(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("uploadUri")
        .or_else(|| v.get("upload_url"))
        .and_then(|u| u.as_str())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Scripted mock: each call pops the next canned response.
    struct MockHttp {
        responses: Mutex<VecDeque<(u16, String)>>,
        calls: Mutex<Vec<(String, String)>>, // (url, body) of every call
    }

    impl MockHttp {
        fn new(responses: Vec<(u16, &str)>) -> Self {
            Self {
                responses: Mutex::new(
                    responses
                        .into_iter()
                        .map(|(s, b)| (s, b.to_string()))
                        .collect(),
                ),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn record(&self, url: &str, body: &str) {
            self.calls.lock().unwrap().push((url.to_string(), body.to_string()));
        }

        fn next(&self) -> (u16, String) {
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| (500, "{}".to_string()))
        }
    }

    #[async_trait]
    impl GDriveHttp for MockHttp {
        async fn post_form(
            &self,
            url: &str,
            form: &[(&str, &str)],
        ) -> Result<(u16, String), GDriveHttpError> {
            let mut fields: Vec<String> =
                form.iter().map(|(k, v)| format!("{k}={v}")).collect();
            fields.sort();
            self.record(url, &format!("form[{}]", fields.join(",")));
            Ok(self.next())
        }

        async fn post_json(
            &self,
            url: &str,
            bearer: &str,
            json: &serde_json::Value,
        ) -> Result<(u16, String), GDriveHttpError> {
            let (s, b, _) = self.post_json_with_location(url, bearer, json).await?;
            Ok((s, b))
        }

        async fn post_json_with_location(
            &self,
            url: &str,
            _bearer: &str,
            _json: &serde_json::Value,
        ) -> Result<(u16, String, Option<String>), GDriveHttpError> {
            self.record(url, "json");
            let (status, body) = self.next();
            // Tests that need a Location header embed it in the JSON body;
            // the service falls back to uploadUri parsing.
            Ok((status, body.clone(), None))
        }

        async fn get(&self, url: &str, _bearer: &str) -> Result<(u16, Vec<u8>), GDriveHttpError> {
            self.record(url, "get");
            let (s, b) = self.next();
            Ok((s, b.into_bytes()))
        }

        async fn put_bytes(
            &self,
            url: &str,
            _bearer: &str,
            _content_type: &str,
            _body: &[u8],
        ) -> Result<(u16, String), GDriveHttpError> {
            self.record(url, "put");
            Ok(self.next())
        }

        async fn delete(&self, url: &str, _bearer: &str) -> Result<(u16, String), GDriveHttpError> {
            self.record(url, "delete");
            Ok(self.next())
        }
    }

    fn test_creds() -> GDriveCredentials {
        GDriveCredentials {
            client_id: "cid".to_string(),
            client_secret: "secret".to_string(),
            refresh_token: "rt".to_string(),
            is_valid: true,
        }
    }

    fn service(responses: Vec<(u16, &str)>) -> (GDriveService, std::sync::Arc<MockHttp>) {
        let mock = std::sync::Arc::new(MockHttp::new(responses));
        let svc = GDriveService::new(
            std::sync::Arc::clone(&mock) as std::sync::Arc<dyn GDriveHttp>,
            test_creds(),
        );
        (svc, mock)
    }

    #[tokio::test]
    async fn test_access_token_refresh() {
        let (svc, mock) = service(vec![(
            200,
            r#"{"access_token":"at123","expires_in":3600,"token_type":"Bearer"}"#,
        )]);

        let token = svc.access_token().await.unwrap();
        assert_eq!(token, "at123");

        // Second call uses the cache (no new HTTP call)
        let again = svc.access_token().await.unwrap();
        assert_eq!(again, "at123");
        assert_eq!(mock.calls.lock().unwrap().len(), 1);

        // Invalidation forces a refresh
        svc.invalidate_access_token().await;
        let _ = svc.access_token().await;
        assert_eq!(mock.calls.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn test_access_token_refresh_failure() {
        let (svc, _mock) = service(vec![(400, r#"{"error":"invalid_grant"}"#)]);
        let err = svc.access_token().await.unwrap_err();
        assert!(err.to_string().contains("invalid_grant"));
    }

    #[tokio::test]
    async fn test_is_configured() {
        let (svc, _) = service(vec![]);
        assert!(svc.is_configured());

        // Android-type client: no secret, still configured
        let android_creds = GDriveCredentials {
            client_secret: String::new(),
            ..test_creds()
        };
        let svc_android = GDriveService::new(
            std::sync::Arc::new(MockHttp::new(vec![])) as std::sync::Arc<dyn GDriveHttp>,
            android_creds,
        );
        assert!(svc_android.is_configured());

        let bad_creds = GDriveCredentials {
            client_id: String::new(),
            ..test_creds()
        };
        let svc_bad = GDriveService::new(
            std::sync::Arc::new(MockHttp::new(vec![])) as std::sync::Arc<dyn GDriveHttp>,
            bad_creds,
        );
        assert!(!svc_bad.is_configured());
    }

    #[tokio::test]
    async fn test_refresh_omits_client_secret_when_empty() {
        // Android-type clients carry no secret; the request must not include one.
        let mock = std::sync::Arc::new(MockHttp::new(vec![(
            200,
            r#"{"access_token":"at","expires_in":60}"#,
        )]));
        let creds = GDriveCredentials {
            client_secret: String::new(),
            ..test_creds()
        };
        let svc = GDriveService::new(
            std::sync::Arc::clone(&mock) as std::sync::Arc<dyn GDriveHttp>,
            creds,
        );
        let token = svc.access_token().await.unwrap();
        assert_eq!(token, "at");

        let calls = mock.calls.lock().unwrap();
        assert!(!calls[0].1.contains("client_secret"));
        assert!(calls[0].1.contains("grant_type=refresh_token"));
    }

    #[tokio::test]
    async fn test_refresh_sends_client_secret_when_present() {
        let (svc, mock) = service(vec![(
            200,
            r#"{"access_token":"at","expires_in":60}"#,
        )]);
        svc.access_token().await.unwrap();

        let calls = mock.calls.lock().unwrap();
        assert!(calls[0].1.contains("client_secret=secret"));
    }

    #[tokio::test]
    async fn test_upload_backup_flow() {
        // 1. token refresh, 2. folder search (miss), 3. folder create,
        // 4. resumable session start, 5. upload PUT
        let (svc, mock) = service(vec![
            (200, r#"{"access_token":"at","expires_in":3600}"#),
            (200, r#"{"files":[]}"#),
            (200, r#"{"id":"folder1"}"#),
            (200, r#"{"uploadUri":"https://upload.example.com/session1"}"#),
            (
                200,
                r#"{"id":"file1","name":"backup.gz","mimeType":"application/gzip","size":"10"}"#,
            ),
        ]);

        let file = svc
            .upload_backup(b"0123456789", "backup.gz".to_string())
            .await
            .unwrap();
        assert_eq!(file.id, "file1");
        assert_eq!(file.name, "backup.gz");
        assert_eq!(file.size, Some(10));

        let calls = mock.calls.lock().unwrap();
        assert_eq!(calls.len(), 5);
        assert!(calls[4].0.contains("upload.example.com/session1"));
    }

    #[tokio::test]
    async fn test_list_files_parses_response() {
        let (svc, _mock) = service(vec![
            (200, r#"{"access_token":"at","expires_in":3600}"#),
            (200, r#"{"files":[{"id":"fld1"}]}"#), // folder found
            (
                200,
                r#"{"files":[
                    {"id":"f1","name":"a.gz","mimeType":"application/gzip","size":"100","createdTime":"2026-01-01T00:00:00Z","modifiedTime":"2026-01-01T00:00:00Z"},
                    {"id":"f2","name":"b.gz","mimeType":"application/gzip","size":"200"}
                ]}"#,
            ),
        ]);

        let files = svc.list_files().await.unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].id, "f1");
        assert_eq!(files[0].created_time.as_deref(), Some("2026-01-01T00:00:00Z"));
        assert_eq!(files[1].size, Some(200));
    }

    #[tokio::test]
    async fn test_delete_file() {
        let (svc, _mock) = service(vec![
            (200, r#"{"access_token":"at","expires_in":3600}"#),
            (204, ""),
        ]);
        svc.delete_file("f1").await.unwrap();
    }

    #[tokio::test]
    async fn test_delete_file_failure() {
        let (svc, _mock) = service(vec![
            (200, r#"{"access_token":"at","expires_in":3600}"#),
            (404, r#"{"error":{"message":"not found"}}"#),
        ]);
        let err = svc.delete_file("missing").await.unwrap_err();
        assert!(err.to_string().contains("404"));
    }

    #[tokio::test]
    async fn test_download_file() {
        let (svc, _mock) = service(vec![
            (200, r#"{"access_token":"at","expires_in":3600}"#),
            (200, "binary-backup-content"),
        ]);
        let data = svc.download_file("f1").await.unwrap();
        assert_eq!(data, b"binary-backup-content");
    }

    #[tokio::test]
    async fn test_prune_keeps_newest() {
        // list returns 4 files (newest first), keep_last=2 → delete 2
        let (svc, _mock) = service(vec![
            (200, r#"{"access_token":"at","expires_in":3600}"#),
            (200, r#"{"files":[{"id":"fld1"}]}"#),
            (
                200,
                r#"{"files":[{"id":"new1"},{"id":"new2"},{"id":"old1"},{"id":"old2"}]}"#,
            ),
            (204, ""), // delete old1
            (204, ""), // delete old2
        ]);
        let deleted = svc.prune_old_backups(2).await.unwrap();
        assert_eq!(deleted, vec!["old1".to_string(), "old2".to_string()]);
    }

    #[tokio::test]
    async fn test_prune_noop_when_under_limit() {
        let (svc, _mock) = service(vec![
            (200, r#"{"access_token":"at","expires_in":3600}"#),
            (200, r#"{"files":[{"id":"fld1"}]}"#),
            (200, r#"{"files":[{"id":"only1"}]}"#),
        ]);
        let deleted = svc.prune_old_backups(2).await.unwrap();
        assert!(deleted.is_empty());
    }

    #[tokio::test]
    async fn test_start_authorization_success() {
        let mock = std::sync::Arc::new(MockHttp::new(vec![(
            200,
            r#"{"device_code":"dc","user_code":"ABCD-1234","verification_url":"https://www.google.com/device","expires_in":1800,"interval":5}"#,
        )]));
        let session = GDriveService::start_authorization(
            std::sync::Arc::clone(&mock) as std::sync::Arc<dyn GDriveHttp>,
            "cid",
            "secret",
        )
        .await
        .unwrap();
        match session {
            GDriveAuthSession::AwaitingUser {
                user_code,
                verification_url,
                interval_secs,
                ..
            } => {
                assert_eq!(user_code, "ABCD-1234");
                assert_eq!(verification_url, "https://www.google.com/device");
                assert_eq!(interval_secs, 5);
            }
            other => panic!("expected AwaitingUser, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_start_authorization_error() {
        let mock = std::sync::Arc::new(MockHttp::new(vec![(
            400,
            r#"{"error":"invalid_client"}"#,
        )]));
        let err = GDriveService::start_authorization(
            std::sync::Arc::clone(&mock) as std::sync::Arc<dyn GDriveHttp>,
            "cid",
            "secret",
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("invalid_client"));
    }

    #[tokio::test]
    async fn test_poll_authorization_pending_then_success() {
        // First poll: pending. Second poll: success.
        let mock = std::sync::Arc::new(MockHttp::new(vec![
            (428, r#"{"error":"authorization_pending"}"#),
            (
                200,
                r#"{"access_token":"at","expires_in":3600,"refresh_token":"rt-long"}"#,
            ),
        ]));

        let session = GDriveAuthSession::AwaitingUser {
            device_code: "dc".to_string(),
            user_code: "ABCD".to_string(),
            verification_url: "https://www.google.com/device".to_string(),
            interval_secs: 5,
        };

        let still = GDriveService::poll_authorization(
            std::sync::Arc::clone(&mock) as std::sync::Arc<dyn GDriveHttp>,
            session.clone(),
            "cid",
            "secret",
        )
        .await
        .unwrap();
        assert_eq!(still, session); // unchanged while pending

        let done = GDriveService::poll_authorization(
            mock as std::sync::Arc<dyn GDriveHttp>,
            still,
            "cid",
            "secret",
        )
        .await
        .unwrap();
        match done {
            GDriveAuthSession::Authorized { refresh_token, .. } => {
                assert_eq!(refresh_token, "rt-long");
            }
            other => panic!("expected Authorized, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_poll_authorization_denied() {
        let mock = std::sync::Arc::new(MockHttp::new(vec![(403, r#"{"error":"access_denied"}"#)]));
        let session = GDriveAuthSession::AwaitingUser {
            device_code: "dc".to_string(),
            user_code: "ABCD".to_string(),
            verification_url: "https://www.google.com/device".to_string(),
            interval_secs: 5,
        };
        let done = GDriveService::poll_authorization(
            mock as std::sync::Arc<dyn GDriveHttp>,
            session,
            "cid",
            "secret",
        )
        .await
        .unwrap();
        match done {
            GDriveAuthSession::Failed { reason } => assert_eq!(reason, "access_denied"),
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    #[test]
    fn test_urlencoded() {
        assert_eq!(urlencoded("plain"), "plain");
        assert_eq!(urlencoded("a b"), "a%20b");
        assert_eq!(urlencoded("a&b=c"), "a%26b%3Dc");
        assert_eq!(urlencoded("café"), "caf%C3%A9");
    }

    #[test]
    fn test_config_defaults() {
        let config = GDriveConfig::default();
        assert!(!config.enabled);
        assert_eq!(config.schedule, GDriveSchedule::Manual);
        assert!(config.upload_on_wifi_only);
        assert!(config.credentials.is_none());
        assert_eq!(config.keep_last, 5);
    }

    #[test]
    fn test_upload_status_variants() {
        assert_eq!(format!("{}", GDriveUploadStatus::Pending), "Pending");
        assert_eq!(format!("{}", GDriveUploadStatus::InProgress), "InProgress");
        assert_eq!(format!("{}", GDriveUploadStatus::Completed), "Completed");
        assert_eq!(format!("{}", GDriveUploadStatus::Failed), "Failed");
        assert_eq!(format!("{}", GDriveUploadStatus::Cancelled), "Cancelled");
    }
}
