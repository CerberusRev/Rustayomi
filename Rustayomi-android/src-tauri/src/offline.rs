use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize, Serialize)]
pub struct Manga {
    id: String,
    title: String,
}

#[derive(Deserialize, Serialize)]
pub struct Chapter {
    id: String,
    label: String,
    title: String,
}
