use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub package_name: String,
    pub source_id: String,
}

#[derive(Deserialize, Serialize)]
pub struct Manga {
    id: String,
    pub title: String,
    pub url: Option<String>,
    pub source: Option<Source>,
    cover: Option<String>,
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "sourceName")]
    source_name: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Chapter {
    pub id: String,
    pub label: String,
    #[serde(default)]
    title: String,
    pub url: Option<String>,
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scanlator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "dateUpload")]
    date_upload: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "chapterNumber")]
    chapter_number: Option<f32>,
}
