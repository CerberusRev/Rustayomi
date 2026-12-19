//! Result types for Tetsuyomi

use anyhow::Result;

/// Application-specific result type alias
pub type AppResult<T = ()> = Result<T>;