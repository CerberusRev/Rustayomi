//! OAuth client credentials for the installed-app (Desktop) flow.
//!
//! To prevent leaking sensitive API secrets into version control, defaults
//! are left blank. Provide these credentials using environment variables:
//! - `RUSTAYOMI_GDRIVE_CLIENT_ID`
//! - `RUSTAYOMI_GDRIVE_CLIENT_SECRET`

/// Desktop OAuth client ID (Empty by default to prevent secret scanning leaks).
pub const DEFAULT_CLIENT_ID: &str = "";

/// Desktop OAuth client secret (Empty by default to prevent secret scanning leaks).
pub const DEFAULT_CLIENT_SECRET: &str = "";

/// Environment variable overriding [`DEFAULT_CLIENT_ID`].
pub const ENV_CLIENT_ID: &str = "RUSTAYOMI_GDRIVE_CLIENT_ID";

/// Environment variable overriding [`DEFAULT_CLIENT_SECRET`].
pub const ENV_CLIENT_SECRET: &str = "RUSTAYOMI_GDRIVE_CLIENT_SECRET";

/// Resolve the OAuth client credentials to use.
///
/// Env vars win when set and non-empty; otherwise falls back to the embedded defaults.
pub fn oauth_client_credentials() -> (String, String) {
    let id = std::env::var(ENV_CLIENT_ID)
        .ok()
        .filter(|s| !s.trim().is_empty());
    let secret = std::env::var(ENV_CLIENT_SECRET)
        .ok()
        .filter(|s| !s.trim().is_empty());
    resolve(id, secret)
}

/// Pure resolution logic (testable without touching process env).
fn resolve(id: Option<String>, secret: Option<String>) -> (String, String) {
    (
        id.unwrap_or_else(|| DEFAULT_CLIENT_ID.to_string()),
        secret.unwrap_or_else(|| DEFAULT_CLIENT_SECRET.to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_falls_back_to_defaults() {
        let (id, secret) = resolve(None, None);
        assert_eq!(id, DEFAULT_CLIENT_ID);
        assert_eq!(secret, DEFAULT_CLIENT_SECRET);
    }

    #[test]
    fn test_resolve_prefers_override() {
        let (id, secret) = resolve(
            Some("my-id.apps.googleusercontent.com".to_string()),
            Some("GOCSPX-rotated".to_string()),
        );
        assert_eq!(id, "my-id.apps.googleusercontent.com");
        assert_eq!(secret, "GOCSPX-rotated");
    }

    #[test]
    fn test_resolve_treats_blank_env_as_unset() {
        let (id, secret) = resolve(Some("   ".to_string()), None);
        assert_eq!(id, DEFAULT_CLIENT_ID);
        assert_eq!(secret, DEFAULT_CLIENT_SECRET);
    }
}
