//! FUTAPP cloud storage: provider-independent interface.
//! Implemented now: WebDAV (fully functional). Google Drive / OneDrive / Dropbox
//! share a common OAuth2 trait; they require per-app client credentials which are
//! user-supplied at runtime — never hardcoded.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub mod oauth;
pub mod oauth_impl;
pub mod transfers;
pub mod webdav;

pub use oauth::{load_token, secure_store_token, OAuthConfig, OAuthTokens};
pub use transfers::{Transfer, TransferManager, TransferStatus};
pub use webdav::WebDavProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    WebDav,
    GoogleDrive,
    OneDrive,
    Dropbox,
}

impl ProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::WebDav => "webdav",
            ProviderKind::GoogleDrive => "google_drive",
            ProviderKind::OneDrive => "one_drive",
            ProviderKind::Dropbox => "dropbox",
        }
    }
}

/// Common cloud file entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<i64>,
}

/// Provider trait — all cloud ops are async and return plain data.
#[async_trait::async_trait]
pub trait CloudProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    fn account_id(&self) -> &str;
    async fn list(&self, path: &str) -> Result<Vec<CloudEntry>, String>;
    async fn download(&self, remote: &str, local: &std::path::Path) -> Result<u64, String>;
    async fn upload(&self, local: &std::path::Path, remote: &str) -> Result<(), String>;
    async fn quota(&self) -> Result<Option<(u64, u64)>, String> {
        Ok(None)
    }
    fn disconnect(&self) {}
}

pub type SharedProvider = Arc<dyn CloudProvider>;
