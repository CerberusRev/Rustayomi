//! Google Drive OAuth loopback flow (Feature 6, Phase 2)
//!
//! Desktop-app OAuth clients use Google's **loopback redirect** flow:
//! the app starts a tiny HTTP listener on `127.0.0.1:<ephemeral port>`,
//! sends the user to the authorization URL, and Google redirects back to
//! the listener with the auth code. Core then exchanges the code for
//! tokens. The desktop frontend only has to open the URL in a browser.
//!
//! (The device flow in `gdrive.rs` remains for TV / limited-input clients.)
//!
//! Flow, step by step:
//! 1. [`LoopbackAuthServer::bind`] — binds `127.0.0.1:0`, picks an ephemeral port
//! 2. [`LoopbackAuthServer::authorization_url`] — build the consent URL
//! 3. Frontend opens the URL; user approves
//! 4. [`LoopbackAuthServer::wait_for_code`] — accepts the redirect GET,
//!    validates `state`, returns the auth code
//! 5. [`exchange_code`] — swaps the code for access + refresh tokens
//! 6. Caller persists via `GDriveCredentialStore`

use crate::data::sync::gdrive::{
    GDriveCredentials, GDriveHttp, GOOGLE_TOKEN_URL, DRIVE_SCOPE,
};
use crate::error::AppError;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Google OAuth 2.0 authorization endpoint
pub const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";

/// Result of a successful code exchange
#[derive(Debug, Clone)]
pub struct ExchangeOutcome {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: String,
}

/// A bound loopback listener awaiting the OAuth redirect.
pub struct LoopbackAuthServer {
    listener: TcpListener,
    pub port: u16,
    /// CSRF token echoed back by Google; validated in `wait_for_code`
    pub state: String,
}

impl LoopbackAuthServer {
    /// Bind a listener to a random free port on 127.0.0.1.
    pub async fn bind() -> Result<Self, AppError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| AppError::Network(format!("failed to bind loopback listener: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| AppError::Network(format!("listener has no local addr: {e}")))?
            .port();
        Ok(Self {
            listener,
            port,
            state: generate_state(),
        })
    }

    /// Build the authorization URL the frontend should open in a browser.
    ///
    /// `access_type=offline` + `prompt=consent` force Google to issue a
    /// refresh token even if the user has authorized the app before.
    pub fn authorization_url(&self, client_id: &str) -> String {
        let redirect_uri = format!("http://127.0.0.1:{}", self.port);
        format!(
            "{GOOGLE_AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={}",
            urlencode(client_id),
            urlencode(&redirect_uri),
            urlencode(DRIVE_SCOPE),
            urlencode(&self.state),
        )
    }

    /// Wait for Google's redirect and extract the auth code.
    ///
    /// Serves a "you may close this window" page to the browser. Multiple
    /// requests are tolerated (favicon pings etc.) — only a request carrying
    /// `code` or `error` finishes the wait. Returns an error on timeout,
    /// state mismatch, or `error=access_denied`.
    pub async fn wait_for_code(&self, timeout: Duration) -> Result<String, AppError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(tokio::time::Instant::now())
                .ok_or_else(|| {
                    AppError::Network("timed out waiting for OAuth redirect".to_string())
                })?;

            let (stream, _) = tokio::time::timeout(remaining, self.listener.accept())
                .await
                .map_err(|_| {
                    AppError::Network("timed out waiting for OAuth redirect".to_string())
                })?
                .map_err(|e| AppError::Network(format!("loopback accept failed: {e}")))?;

            if let Some(outcome) = handle_redirect_connection(stream, &self.state).await? {
                return outcome;
            }
            // Not the auth request (favicon / stray probe): keep waiting.
        }
    }
}

/// Read one HTTP request from the connection, respond, and report whether it
/// carried the auth outcome (`Ok(Some(code))` = success,
/// `Ok(None)` = irrelevant request, `Err` = user denied / state mismatch).
async fn handle_redirect_connection(
    mut stream: tokio::net::TcpStream,
    expected_state: &str,
) -> Result<Option<Result<String, AppError>>, AppError> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 1024];
    // Read until end of headers or the client stops sending.
    loop {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 16 * 1024 {
            break;
        }
    }

    let request = String::from_utf8_lossy(&buf);
    // Request line: "GET /?code=...&state=... HTTP/1.1"
    let path = request.split_whitespace().nth(1).unwrap_or("");

    let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
    let params = parse_query(query);

    // Serve the closing page regardless of outcome.
    let (status_line, body) = if params.contains_key("code") && params.contains_key("state") {
        ("200 OK", closing_page(true))
    } else {
        ("200 OK", closing_page(false))
    };
    let response = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
    let _ = stream.flush().await;

    // CSRF check: state must match what we generated.
    if params.contains_key("code") {
        match params.get("state") {
            Some(s) if s == expected_state => Ok(Some(Ok(params["code"].clone()))),
            _ => Ok(Some(Err(AppError::Network(
                "OAuth state mismatch (possible CSRF)".to_string(),
            )))),
        }
    } else if let Some(err) = params.get("error") {
        Ok(Some(Err(AppError::Network(format!(
            "authorization failed: {err}"
        )))))
    } else {
        Ok(None) // favicon or other noise; keep waiting
    }
}

/// Build the browser-facing closing page in the app's design language
/// (Material Design 3 dark theme matching src-tauri/css/style.css:
/// #121212 surface, #1e1e1e variant surface, #03dac6 accent, Roboto).
fn closing_page(authorized: bool) -> &'static str {
    let (icon, title, message) = if authorized {
        (
            "<svg width=\"64\" height=\"64\" viewBox=\"0 0 24 24\" fill=\"none\"><circle cx=\"12\" cy=\"12\" r=\"11\" stroke=\"#03dac6\" stroke-width=\"1.5\"/><path d=\"M7.5 12.5L10.5 15.5L16.5 9.5\" stroke=\"#03dac6\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>",
            "Authorization complete",
            "Rustayomi can now back up to your Google Drive. You can close this window and return to the app.",
        )
    } else {
        (
            "<svg width=\"64\" height=\"64\" viewBox=\"0 0 24 24\" fill=\"none\"><circle cx=\"12\" cy=\"12\" r=\"11\" stroke=\"#b0b0b0\" stroke-width=\"1.5\"/><path d=\"M12 7V13\" stroke=\"#b0b0b0\" stroke-width=\"2\" stroke-linecap=\"round\"/><circle cx=\"12\" cy=\"16.5\" r=\"1.2\" fill=\"#b0b0b0\"/></svg>",
            "Waiting for authorization…",
            "Finish approving access in the Google window. This page updates when you're done.",
        )
    };

    Box::leak(
        format!(
            r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Rustayomi — Google Drive</title>
<style>
  :root {{
    --surface: #121212;
    --surface-variant: #1e1e1e;
    --on-surface: #e0e0e0;
    --on-surface-variant: #b0b0b0;
    --accent: #03dac6;
  }}
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  body {{
    font-family: 'Roboto', 'Roboto Draft', sans-serif;
    background-color: var(--surface);
    color: var(--on-surface);
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }}
  .card {{
    background-color: var(--surface-variant);
    border-radius: 12px;
    padding: 40px 48px;
    max-width: 420px;
    width: 100%;
    text-align: center;
  }}
  .icon {{ margin-bottom: 24px; }}
  h1 {{
    font-size: 22px;
    font-weight: 500;
    margin-bottom: 12px;
    color: var(--on-surface);
  }}
  p {{
    font-size: 14px;
    line-height: 1.6;
    color: var(--on-surface-variant);
  }}
  .accent-line {{
    width: 48px;
    height: 3px;
    border-radius: 2px;
    background-color: var(--accent);
    margin: 20px auto 0;
  }}
</style>
</head>
<body>
  <div class="card">
    <div class="icon">{icon}</div>
    <h1>{title}</h1>
    <p>{message}</p>
    <div class="accent-line"></div>
  </div>
</body>
</html>
"#
        )
        .into_boxed_str(),
    )
}

/// Exchange the auth code for tokens at Google's token endpoint.
///
/// `redirect_uri` must be the exact loopback URI used in the authorization
/// request (`http://127.0.0.1:<port>`).
pub async fn exchange_code(
    http: &dyn GDriveHttp,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<ExchangeOutcome, AppError> {
    let (status, body) = http
        .post_form(
            GOOGLE_TOKEN_URL,
            &[
                ("client_id", client_id),
                ("client_secret", client_secret),
                ("code", code),
                ("grant_type", "authorization_code"),
                ("redirect_uri", redirect_uri),
            ],
        )
        .await?;

    #[derive(serde::Deserialize)]
    struct TokenJson {
        access_token: Option<String>,
        expires_in: Option<u64>,
        refresh_token: Option<String>,
        error: Option<String>,
        error_description: Option<String>,
    }

    let parsed: TokenJson = serde_json::from_str(&body)
        .map_err(|e| AppError::Network(format!("token response unparseable: {e}")))?;

    if status != 200 {
        return Err(AppError::Network(format!(
            "code exchange failed (HTTP {status}): {} {}",
            parsed.error.unwrap_or_default(),
            parsed.error_description.unwrap_or_default()
        )));
    }

    Ok(ExchangeOutcome {
        access_token: parsed.access_token.ok_or_else(|| {
            AppError::Network("token response missing access_token".to_string())
        })?,
        expires_in: parsed.expires_in.unwrap_or(3600),
        refresh_token: parsed.refresh_token.ok_or_else(|| {
            AppError::Network(
                "token response missing refresh_token (was access_type=offline set?)"
                    .to_string(),
            )
        })?,
    }
    )
}

/// Build stored credentials from a successful exchange.
pub fn credentials_from_exchange(
    client_id: &str,
    client_secret: &str,
    outcome: &ExchangeOutcome,
) -> GDriveCredentials {
    GDriveCredentials {
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
        refresh_token: outcome.refresh_token.clone(),
        is_valid: true,
    }
}

// --- helpers ---------------------------------------------------------------

/// Parse `a=1&b=2` into a map, percent-decoding keys and values.
fn parse_query(query: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(urldecode(k), urldecode(v));
    }
    map
}

/// Percent-decode a query component (`+` treated as space).
fn urldecode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() + 1 && i + 2 < bytes.len() + 1 => {
                let hex = bytes.get(i + 1..i + 3);
                match hex.and_then(|h| {
                    std::str::from_utf8(h)
                        .ok()
                        .and_then(|s| u8::from_str_radix(s, 16).ok())
                }) {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                    }
                    None => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encode a query component.
fn urlencode(s: &str) -> String {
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

/// Generate a CSRF state token.
///
/// Localhost-only listener keeps the attack surface tiny; this mixes
/// nanos + pid + address entropy through FNV-1a so concurrent sessions
/// on the same machine still differ.
fn generate_state() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let addr = &nanos as *const u128 as usize; // stack ASLR contributes entropy

    let mut hash: u64 = 0xcbf29ce484222325;
    for input in [nanos.to_le_bytes().as_slice(), pid.to_le_bytes().as_slice(), addr.to_le_bytes().as_slice()] {
        for byte in input {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    format!("{hash:016x}{:016x}", hash.rotate_left(29))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use crate::data::sync::gdrive::GDriveHttpError;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    struct MockHttp {
        responses: Mutex<VecDeque<(u16, String)>>,
        calls: Mutex<Vec<(String, String)>>,
    }

    impl MockHttp {
        fn new(responses: Vec<(u16, &str)>) -> Self {
            Self {
                responses: Mutex::new(
                    responses.into_iter().map(|(s, b)| (s, b.to_string())).collect(),
                ),
                calls: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl GDriveHttp for MockHttp {
        async fn post_form(
            &self,
            url: &str,
            form: &[(&str, &str)],
        ) -> Result<(u16, String), GDriveHttpError> {
            let mut fields: Vec<String> = form.iter().map(|(k, v)| format!("{k}={v}")).collect();
            fields.sort();
            self.calls
                .lock()
                .unwrap()
                .push((url.to_string(), format!("form[{}]", fields.join(","))));
            Ok(self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or((500, "{}".to_string())))
        }

        async fn post_json(
            &self,
            _url: &str,
            _bearer: &str,
            _json: &serde_json::Value,
        ) -> Result<(u16, String), GDriveHttpError> {
            unimplemented!("not used by loopback flow")
        }

        async fn post_json_with_location(
            &self,
            _url: &str,
            _bearer: &str,
            _json: &serde_json::Value,
        ) -> Result<(u16, String, Option<String>), GDriveHttpError> {
            unimplemented!("not used by loopback flow")
        }

        async fn get(&self, _url: &str, _bearer: &str) -> Result<(u16, Vec<u8>), GDriveHttpError> {
            unimplemented!("not used by loopback flow")
        }

        async fn put_bytes(
            &self,
            _url: &str,
            _bearer: &str,
            _content_type: &str,
            _body: &[u8],
        ) -> Result<(u16, String), GDriveHttpError> {
            unimplemented!("not used by loopback flow")
        }

        async fn delete(&self, _url: &str, _bearer: &str) -> Result<(u16, String), GDriveHttpError> {
            unimplemented!("not used by loopback flow")
        }
    }

    #[tokio::test]
    async fn test_bind_picks_free_port() {
        let server = LoopbackAuthServer::bind().await.unwrap();
        assert!(server.port > 0);
        assert!(!server.state.is_empty());
    }

    #[tokio::test]
    async fn test_authorization_url_contents() {
        let server = LoopbackAuthServer::bind().await.unwrap();
        let url = server.authorization_url("my-client-id");

        assert!(url.starts_with(GOOGLE_AUTH_URL));
        assert!(url.contains("client_id=my-client-id"));
        assert!(url.contains(&format!("redirect_uri=http%3A%2F%2F127.0.0.1%3A{}", server.port)));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("prompt=consent"));
        assert!(url.contains(&format!("state={}", server.state)));
        assert!(url.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.file"));
    }

    #[tokio::test]
    async fn test_wait_for_code_receives_redirect() {
        let server = LoopbackAuthServer::bind().await.unwrap();
        let port = server.port;
        let state = server.state.clone();

        // Simulate Google's redirect from a separate task
        let redirect = tokio::spawn(async move {
            // Tiny delay so wait_for_code is already listening
            tokio::time::sleep(Duration::from_millis(50)).await;
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let req = format!(
                "GET /?code=test-auth-code&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.file&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
            );
            s.write_all(req.as_bytes()).await.unwrap();
            let mut resp = Vec::new();
            s.read_to_end(&mut resp).await.unwrap();
            resp
        });

        let code = server
            .wait_for_code(Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(code, "test-auth-code");

        // The fake browser got a 200 with the closing page
        let resp = redirect.await.unwrap();
        let resp = String::from_utf8_lossy(&resp);
        assert!(resp.starts_with("HTTP/1.1 200 OK"));
        assert!(resp.contains("Authorization complete"));
    }

    #[tokio::test]
    async fn test_wait_for_code_rejects_state_mismatch() {
        let server = LoopbackAuthServer::bind().await.unwrap();
        let port = server.port;

        let redirect = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            s.write_all(b"GET /?code=evil&state=wrong-state HTTP/1.1\r\nHost: x\r\n\r\n")
                .await
                .unwrap();
            let mut resp = Vec::new();
            s.read_to_end(&mut resp).await.unwrap();
            resp
        });

        let err = server
            .wait_for_code(Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("state mismatch"));
        let _ = redirect.await.unwrap();
    }

    #[tokio::test]
    async fn test_wait_for_code_user_denied() {
        let server = LoopbackAuthServer::bind().await.unwrap();
        let port = server.port;
        let state = server.state.clone();

        let redirect = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let req = format!("GET /?error=access_denied&state={state} HTTP/1.1\r\nHost: x\r\n\r\n");
            s.write_all(req.as_bytes()).await.unwrap();
            let mut resp = Vec::new();
            s.read_to_end(&mut resp).await.unwrap();
            resp
        });

        let err = server
            .wait_for_code(Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("access_denied"));
        let _ = redirect.await.unwrap();
    }

    #[tokio::test]
    async fn test_wait_for_code_ignores_noise_requests() {
        let server = LoopbackAuthServer::bind().await.unwrap();
        let port = server.port;
        let state = server.state.clone();

        // First: a noise request (favicon). Then: the real redirect.
        let noise_then_redirect = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            s.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: x\r\n\r\n")
                .await
                .unwrap();
            let mut buf = [0u8; 256];
            let _ = s.read(&mut buf).await;

            tokio::time::sleep(Duration::from_millis(50)).await;
            let mut s2 = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let req = format!("GET /?code=real-code&state={state} HTTP/1.1\r\nHost: x\r\n\r\n");
            s2.write_all(req.as_bytes()).await.unwrap();
        });

        let code = server
            .wait_for_code(Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(code, "real-code");
        noise_then_redirect.await.unwrap();
    }

    #[tokio::test]
    async fn test_wait_for_code_times_out() {
        let server = LoopbackAuthServer::bind().await.unwrap();
        let err = server.wait_for_code(Duration::from_millis(100)).await.unwrap_err();
        assert!(err.to_string().contains("timed out"));
    }

    #[tokio::test]
    async fn test_exchange_code_success() {
        let mock = MockHttp::new(vec![(
            200,
            r#"{"access_token":"at","expires_in":3599,"refresh_token":"rt","token_type":"Bearer"}"#,
        )]);
        let outcome = exchange_code(
            &mock,
            "cid",
            "secret",
            "auth-code-1",
            "http://127.0.0.1:41234",
        )
        .await
        .unwrap();
        assert_eq!(outcome.access_token, "at");
        assert_eq!(outcome.refresh_token, "rt");
        assert_eq!(outcome.expires_in, 3599);

        let calls = mock.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].0.contains(GOOGLE_TOKEN_URL));
        assert!(calls[0].1.contains("client_id=cid"));
        assert!(calls[0].1.contains("client_secret=secret"));
        assert!(calls[0].1.contains("code=auth-code-1"));
        assert!(calls[0].1.contains("grant_type=authorization_code"));
        assert!(calls[0].1.contains("redirect_uri=http://127.0.0.1:41234"));
    }

    #[tokio::test]
    async fn test_exchange_code_error() {
        let mock = MockHttp::new(vec![(
            400,
            r#"{"error":"invalid_grant","error_description":"Bad code"}"#,
        )]);
        let err = exchange_code(&mock, "cid", "secret", "bad", "http://127.0.0.1:1")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("invalid_grant"));
        assert!(err.to_string().contains("Bad code"));
    }

    #[tokio::test]
    async fn test_exchange_code_missing_refresh_token() {
        let mock = MockHttp::new(vec![(
            200,
            r#"{"access_token":"at","expires_in":60}"#,
        )]);
        let err = exchange_code(&mock, "cid", "secret", "ok", "http://127.0.0.1:1")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("missing refresh_token"));
    }

    #[test]
    fn test_credentials_from_exchange() {
        let outcome = ExchangeOutcome {
            access_token: "at".to_string(),
            expires_in: 60,
            refresh_token: "rt".to_string(),
        };
        let creds = credentials_from_exchange("cid", "sec", &outcome);
        assert_eq!(creds.client_id, "cid");
        assert_eq!(creds.client_secret, "sec");
        assert_eq!(creds.refresh_token, "rt");
        assert!(creds.is_valid);
    }

    #[test]
    fn test_urldecode() {
        assert_eq!(urldecode("plain"), "plain");
        assert_eq!(urldecode("a%20b"), "a b");
        assert_eq!(urldecode("a+b"), "a b");
        assert_eq!(urldecode("%2F"), "/");
        assert_eq!(urldecode("100%"), "100%"); // truncated escape passes through
    }

    #[test]
    fn test_parse_query() {
        let q = parse_query("code=abc&state=xyz&scope=a%2Fb");
        assert_eq!(q.get("code").map(String::as_str), Some("abc"));
        assert_eq!(q.get("state").map(String::as_str), Some("xyz"));
        assert_eq!(q.get("scope").map(String::as_str), Some("a/b"));
        assert!(q.get("missing").is_none());
    }

    #[test]
    fn test_state_uniqueness() {
        let a = generate_state();
        let b = generate_state();
        assert_ne!(a, b);
        assert_eq!(a.len(), 32); // 16 bytes hex
    }
}
