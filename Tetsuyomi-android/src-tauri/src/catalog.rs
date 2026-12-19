use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::offline::Result;

const MAX_CATALOG_BYTES: usize = 8 * 1024 * 1024;

pub struct CatalogClient(Client);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    name: String,
    signing_key: String,
    extension_list: ExtensionList,
}

#[derive(Deserialize)]
struct ExtensionList {
    extensions: Vec<CatalogExtension>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogExtension {
    name: String,
    package_name: String,
    version_name: String,
    extension_lib: String,
    #[serde(default)]
    content_warning: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nsfw_flag")]
    nsfw: bool,
    resources: Resources,
    sources: Vec<CatalogSource>,
}

fn deserialize_nsfw_flag<'de, D>(deserializer: D) -> std::result::Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    Ok(match val {
        serde_json::Value::Bool(b) => b,
        serde_json::Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
        serde_json::Value::String(s) => matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "nsfw"),
        _ => false,
    })
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Resources {
    apk_url: String,
}

#[derive(Deserialize, Serialize)]
struct CatalogSource {
    id: String,
    name: String,
    language: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    url: String,
    name: String,
    signing_key: String,
    extensions: Vec<CatalogExtension>,
}

impl CatalogClient {
    pub fn new() -> reqwest::Result<Self> {
        Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("Tetsuyomi/", env!("CARGO_PKG_VERSION")))
            .build()
            .map(Self)
    }

    pub async fn fetch(&self, address: &str) -> Result<Catalog> {
        let url = catalog_url(address)?;
        let mut response = self.0.get(url.clone()).send().await
            .map_err(|_| "Could not reach the extension repository.")?;
        if !response.status().is_success() {
            return Err(format!("Repository request failed: {}.", response.status()));
        }
        let mut buffer = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "Could not read the extension index.")? {
            if buffer.len() + chunk.len() > MAX_CATALOG_BYTES {
                return Err("The extension index is too large.".into());
            }
            buffer.extend_from_slice(&chunk);
        }
        let index: Index = serde_json::from_slice(&buffer)
            .map_err(|_| "This URL did not return a supported extension index.")?;
        Ok(Catalog {
            url: url.to_string(),
            name: index.name,
            signing_key: index.signing_key,
            extensions: index.extension_list.extensions.into_iter()
                .filter(|extension| apk_url(&extension.resources.apk_url).is_ok())
                .map(|mut extension| {
                    if let Some(ref cw) = extension.content_warning {
                        if cw.eq_ignore_ascii_case("CONTENT_WARNING_NSFW") {
                            extension.nsfw = true;
                        }
                    }
                    extension
                })
                .collect(),
        })
    }
}

pub fn apk_url(address: &str) -> Result<Url> {
    let url = https_url(address)?;
    if !url.path().ends_with(".apk") {
        return Err("The extension download must point to an APK.".into());
    }
    Ok(url)
}

fn catalog_url(address: &str) -> Result<Url> {
    let mut url = https_url(address)?;
    if let Some(path) = url.path().strip_suffix("/index.pb") {
        // Keiyoushi publishes a JSON counterpart alongside its protobuf index.
        let path = format!("{path}/index.json");
        url.set_path(&path);
    }
    Ok(url)
}

fn https_url(address: &str) -> Result<Url> {
    let url = Url::parse(address.trim()).map_err(|_| "Enter a valid HTTPS URL.")?;
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err("Enter a valid HTTPS URL without credentials.".into());
    }
    Ok(url)
}
