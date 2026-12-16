//! Application context: shared handles to core services.

use std::sync::Arc;

use crate::paths;

/// Top-level application context assembled at startup.
#[derive(Clone)]
pub struct AppContext {
    pub data_dir: std::path::PathBuf,
}

impl AppContext {
    pub fn new() -> crate::error::AppResult<Self> {
        Ok(Self {
            data_dir: paths::ensure_data_dirs()?,
        })
    }

    pub fn cache_dir(&self) -> std::path::PathBuf {
        self.data_dir.join("cache")
    }

    pub fn thumbnail_dir(&self) -> std::path::PathBuf {
        self.data_dir.join("thumbnails")
    }

    pub fn log_dir(&self) -> std::path::PathBuf {
        self.data_dir.join("logs")
    }

    pub fn temp_dir(&self) -> std::path::PathBuf {
        self.data_dir.join("temp")
    }
}

pub type SharedContext = Arc<AppContext>;
