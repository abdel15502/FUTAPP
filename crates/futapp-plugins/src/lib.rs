//! FUTAPP plugin system: manifest parsing, registry, capability permissions.
//! Plugins run out-of-process (separate executables) and communicate over IPC;
//! no arbitrary DLLs are loaded into the main process.

use std::path::PathBuf;

pub mod ipc;
pub mod manifest;
pub mod permissions;
pub mod registry;

pub use manifest::{PluginKind, PluginManifest};
pub use permissions::{Permission, PermissionSet};
pub use registry::{PluginInfo, PluginRegistry};

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("manifest error: {0}")]
    Manifest(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid plugin: {0}")]
    Invalid(String),
    #[error("incompatible api version {found}, need {required}")]
    Incompatible { found: u32, required: u32 },
}

pub const CURRENT_API_VERSION: u32 = 1;
pub const MAX_API_VERSION: u32 = 1;

/// Default plugins directory.
pub fn plugins_dir() -> PathBuf {
    futapp_core::paths::data_dir()
        .map(|d| d.join("plugins"))
        .unwrap_or_else(|_| PathBuf::from("plugins"))
}
