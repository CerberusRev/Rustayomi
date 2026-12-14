//! Result types for Rustayomi

use anyhow::Result;

/// Application-specific result type alias
pub type AppResult<T = ()> = Result<T>;