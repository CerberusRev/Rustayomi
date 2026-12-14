//! Rustayomi Core Library
//!
//! Shared Rust core library for Rustayomi manga reader - a local-first rewrite
//! of TachiyomiSY.

pub mod data;
pub mod domain;
pub mod error;
pub mod net;
pub mod ui;
pub mod util;
pub mod viewmodel;

pub use data::{Database, DatabaseConfig};
pub use domain::chapter::{Chapter, ContentAccess};
pub use domain::comic_info::ComicInfo;
pub use domain::extension::{AutoPage, ExtensionFactory, HttpSource, ParsedHttpSource, Response};
pub use domain::extension_store::Extension;
pub use domain::history::History;
pub use domain::manga::{Bookmark, Manga, MangaStatus, UpdateStrategy};
pub use domain::page::Page;
pub use domain::source::{InMemorySource, Lang, Source, SourceFactory, SourceInfo};
pub use domain::user_agent::UserAgent;
pub use domain::category::Category;

pub use error::AppError;
pub use net::{create_extension_server, encode, methods, parse_message, read_message, write_message, RpcError, RpcErrorCode, RpcMessage, RpcNotification, RpcPayload, RpcRequest, RpcResponse, RpcId, RpcServer, RpcServerConfig, ExtensionRegistry};
pub use util::result::AppResult;