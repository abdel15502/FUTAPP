//! Cloud transfer queue with progress tracking.

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

use crate::CloudProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferStatus {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct Transfer {
    pub id: String,
    pub provider: String,
    pub direction: String, // "download" | "upload"
    pub remote_path: String,
    pub local_path: String,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub status: TransferStatus,
    pub error: Option<String>,
}

type ProviderMap = Arc<RwLock<std::collections::HashMap<String, Arc<dyn CloudProvider>>>>;
type TransferList = Arc<RwLock<Vec<Transfer>>>;

/// Manages queued cloud transfers.
pub struct TransferManager {
    providers: ProviderMap,
    transfers: TransferList,
    max_concurrent: usize,
}

impl TransferManager {
    pub fn new(max_concurrent: usize) -> Self {
        Self {
            providers: Arc::new(RwLock::new(std::collections::HashMap::new())),
            transfers: Arc::new(RwLock::new(Vec::new())),
            max_concurrent: max_concurrent.max(1),
        }
    }

    pub fn register_provider(&self, account_id: String, provider: Arc<dyn CloudProvider>) {
        self.providers.write().insert(account_id, provider);
    }

    pub fn list(&self) -> Vec<Transfer> {
        self.transfers.read().clone()
    }

    /// Queues a download. Returns the transfer id.
    pub fn queue_download(&self, provider_id: &str, remote: &str, local: PathBuf) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.transfers.write().push(Transfer {
            id: id.clone(),
            provider: provider_id.to_string(),
            direction: "download".into(),
            remote_path: remote.to_string(),
            local_path: local.to_string_lossy().to_string(),
            total_bytes: 0,
            done_bytes: 0,
            status: TransferStatus::Queued,
            error: None,
        });
        id
    }

    pub fn queue_upload(&self, provider_id: &str, remote: &str, local: PathBuf) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.transfers.write().push(Transfer {
            id: id.clone(),
            provider: provider_id.to_string(),
            direction: "upload".into(),
            remote_path: remote.to_string(),
            local_path: local.to_string_lossy().to_string(),
            total_bytes: std::fs::metadata(&local).map(|m| m.len()).unwrap_or(0),
            done_bytes: 0,
            status: TransferStatus::Queued,
            error: None,
        });
        id
    }

    /// Runs all queued transfers with bounded concurrency.
    pub async fn run_queue(&self) {
        let sem = Arc::new(tokio::sync::Semaphore::new(self.max_concurrent));
        let queued: Vec<Transfer> = self
            .transfers
            .read()
            .iter()
            .filter(|t| t.status == TransferStatus::Queued)
            .cloned()
            .collect();
        let mut handles = Vec::new();
        for t in queued {
            let providers = self.providers.clone();
            let transfers = self.transfers.clone();
            let sem = sem.clone();
            handles.push(tokio::spawn(async move {
                let _permit = sem.acquire().await.unwrap();
                run_one(&providers, &transfers, t).await;
            }));
        }
        for h in handles {
            let _ = h.await;
        }
    }
}

async fn run_one(providers: &ProviderMap, transfers: &TransferList, t: Transfer) {
    {
        let mut list = transfers.write();
        if let Some(slot) = list.iter_mut().find(|x| x.id == t.id) {
            slot.status = TransferStatus::Running;
        }
    }
    let provider = providers.read().get(&t.provider).cloned();
    let result = match provider {
        Some(p) if t.direction == "download" => p
            .download(&t.remote_path, &PathBuf::from(&t.local_path))
            .await
            .map(|_| ()),
        Some(p) => {
            p.upload(&PathBuf::from(&t.local_path), &t.remote_path)
                .await
        }
        None => Err(format!("provider not connected: {}", t.provider)),
    };
    let mut list = transfers.write();
    if let Some(slot) = list.iter_mut().find(|x| x.id == t.id) {
        match result {
            Ok(()) => {
                slot.status = TransferStatus::Done;
                slot.done_bytes = slot.total_bytes;
                slot.error = None;
            }
            Err(e) => {
                slot.status = TransferStatus::Failed;
                slot.error = Some(e);
            }
        }
    }
}
