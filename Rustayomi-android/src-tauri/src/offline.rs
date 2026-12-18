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
}

#[derive(Deserialize, Serialize)]
pub struct Chapter {
    pub id: String,
    pub label: String,
    title: String,
    pub url: Option<String>,
    pub source: Option<Source>,
}
