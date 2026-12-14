//! Source domain entity and trait

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Lang {
    #[default]
    Unknown,
    En,
    Ja,
    Zh,
    Ko,
    Fr,
    De,
    Es,
    It,
    Pt,
    Ru,
    Ar,
    Pl,
    Th,
    Vi,
    Id,
    Tr,
    Ms,
}

impl Lang {
    /// Lowercase language code used for storage and interchange, e.g. `"en"`.
    ///
    /// Unknown sources map to the empty string.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Unknown => "",
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Zh => "zh",
            Lang::Ko => "ko",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::Es => "es",
            Lang::It => "it",
            Lang::Pt => "pt",
            Lang::Ru => "ru",
            Lang::Ar => "ar",
            Lang::Pl => "pl",
            Lang::Th => "th",
            Lang::Vi => "vi",
            Lang::Id => "id",
            Lang::Tr => "tr",
            Lang::Ms => "ms",
        }
    }

    /// Maps a lowercase language code to a `Lang`.
    ///
    /// Unrecognized codes fall back to [`Lang::Unknown`].
    pub fn from_code(code: &str) -> Self {
        match code {
            "en" => Lang::En,
            "ja" => Lang::Ja,
            "zh" => Lang::Zh,
            "ko" => Lang::Ko,
            "fr" => Lang::Fr,
            "de" => Lang::De,
            "es" => Lang::Es,
            "it" => Lang::It,
            "pt" => Lang::Pt,
            "ru" => Lang::Ru,
            "ar" => Lang::Ar,
            "pl" => Lang::Pl,
            "th" => Lang::Th,
            "vi" => Lang::Vi,
            "id" => Lang::Id,
            "tr" => Lang::Tr,
            "ms" => Lang::Ms,
            _ => Lang::Unknown,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceInfo {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub lang: Lang,
    pub api: bool,
}

pub trait Source: Send + Sync {
    fn info(&self) -> &SourceInfo;
    fn name(&self) -> &str {
        &self.info().name
    }
    fn url(&self) -> &str {
        &self.info().url
    }
    fn lang(&self) -> Lang {
        self.info().lang
    }
    fn is_api(&self) -> bool {
        self.info().api
    }
    fn id(&self) -> i64 {
        self.info().id
    }
}

pub trait SourceFactory: Send + Sync {
    fn create(&self) -> Box<dyn Source>;
    fn name(&self) -> &str;
    fn lang(&self) -> Lang;
    fn url(&self) -> &str;
    fn id(&self) -> i64;
}

pub struct InMemorySource {
    info: SourceInfo,
}

impl InMemorySource {
    pub fn new(info: SourceInfo) -> Self {
        Self { info }
    }
}

impl Source for InMemorySource {
    fn info(&self) -> &SourceInfo {
        &self.info
    }
}