//! User agent - manages HTTP user agent strings

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAgent {
    pub user_agent: String,
    pub version: String,
    pub platform: String,
}