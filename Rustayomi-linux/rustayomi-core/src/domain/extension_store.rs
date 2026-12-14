//! Extension store - manages available extensions

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version_code: i64,
    pub version_name: String,
    pub url: String,
    pub size: i64,
    pub md5: Option<String>,
    pub sha256: Option<String>,
}