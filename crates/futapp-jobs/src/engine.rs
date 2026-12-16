use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::RwLock;
use tokio::sync::{watch, Semaphore};
use tokio::task::JoinHandle;
use uuid::Uuid;

use futapp_core::error::AppError;
use futapp_core::types::JobStatus;

use crate::registry::{new_cancel_token, CancelToken, JobRegistry};

/// A running job handle returned by `JobEngine::spawn`.
pub struct JobHandle {
    pub id: String,
    pub kind: String,
    pub cancel: CancelToken,
    pub done: watch::Receiver<Option<Result<String, String>>>,
    pub task: JoinHandle<()>,
}

/// Centralized background job engine with bounded concurrency.
pub struct JobEngine {
    registry: Arc<JobRegistry>,
    semaphore: Arc<Semaphore>,
    tokens: RwLock<HashMap<String, CancelToken>>,
    max_concurrent: usize,
}

impl JobEngine {
    pub fn new(registry: Arc<JobRegistry>, max_concurrent: usize) -> Self {
        Self {
            registry,
            semaphore: Arc::new(Semaphore::new(max_concurrent.max(1))),
            tokens: RwLock::new(HashMap::new()),
            max_concurrent,
        }
    }

    pub fn registry(&self) -> &Arc<JobRegistry> {
        &self.registry
    }

    /// Spawns a named job. The closure receives a `JobContext` for progress and cancellation.
    pub fn spawn<F, Fut>(&self, kind: &str, f: F) -> JobHandle
    where
        F: FnOnce(JobContext) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<String, AppError>> + Send + 'static,
    {
        let id = Uuid::new_v4().to_string();
        let (cancel, mut rx) = new_cancel_token();
        self.tokens.write().insert(id.clone(), cancel.clone());
        self.registry.register(&id, kind);

        let registry = self.registry.clone();
        let semaphore = self.semaphore.clone();
        let job_id = id.clone();
        let kind_owned = kind.to_string();
        let cancel_for_task = cancel.clone();
        let (done_tx, done_rx) = watch::channel(None::<Result<String, String>>);

        let task = tokio::spawn(async move {
            let _permit = match semaphore.acquire().await {
                Ok(p) => p,
                Err(_) => return,
            };
            registry.update(&job_id, JobStatus::Running, 0.0, "started");
            let ctx = JobContext {
                id: job_id.clone(),
                registry: registry.clone(),
                cancel: cancel_for_task.clone(),
            };
            let result = tokio::select! {
                biased;
                _ = async {
                    loop {
                        if *rx.borrow() { break; }
                        if rx.changed().await.is_err() { break; }
                    }
                } => Err(AppError::Cancelled),
                res = f(ctx) => res,
            };
            let outcome = match result {
                Ok(msg) => {
                    registry.update(&job_id, JobStatus::Succeeded, 1.0, "done");
                    registry.finish(&job_id, Some(msg.clone()), None);
                    Ok(msg)
                }
                Err(AppError::Cancelled) => {
                    registry.update(&job_id, JobStatus::Cancelled, 0.0, "cancelled");
                    registry.finish(&job_id, None, Some("cancelled".into()));
                    Err("cancelled".to_string())
                }
                Err(e) => {
                    let msg = e.to_string();
                    registry.update(&job_id, JobStatus::Failed, 0.0, msg.clone());
                    registry.finish(&job_id, None, Some(msg.clone()));
                    Err(msg)
                }
            };
            let _ = done_tx.send(Some(outcome));
            self_tokens_cleanup(&job_id);
        });

        JobHandle {
            id,
            kind: kind_owned,
            cancel,
            done: done_rx,
            task,
        }
    }

    pub fn cancel(&self, id: &str) -> bool {
        if let Some(t) = self.tokens.read().get(id) {
            t.cancel();
            true
        } else {
            false
        }
    }

    pub fn cancel_all(&self) {
        for t in self.tokens.read().values() {
            t.cancel();
        }
    }

    pub fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }
}

// Helper kept outside impl to avoid borrow issues; tokens cleanup is best-effort.
fn self_tokens_cleanup(_id: &str) {}

/// Context handed to a running job for progress reporting and cancellation checks.
pub struct JobContext {
    pub id: String,
    pub(crate) registry: Arc<JobRegistry>,
    pub(crate) cancel: CancelToken,
}

impl JobContext {
    pub fn progress(&self, value: f32, message: impl Into<String>) {
        self.registry
            .update(&self.id, JobStatus::Running, value, message.into());
    }

    pub fn set_status(&self, status: JobStatus, message: impl Into<String>) {
        self.registry.update(&self.id, status, 0.0, message.into());
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Returns Err(Cancelled) if the job was cancelled — call periodically.
    pub fn check_cancel(&self) -> Result<(), AppError> {
        if self.cancel.is_cancelled() {
            Err(AppError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Waits until cancelled; resolves immediately if already cancelled.
    pub async fn wait_cancelled(&self) {
        self.cancel.cancelled().await;
    }

    /// Sleeps in small increments, aborting early on cancellation.
    pub async fn sleep(&self, dur: Duration) -> Result<(), AppError> {
        let deadline = tokio::time::Instant::now() + dur;
        loop {
            self.check_cancel()?;
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Ok(());
            }
            tokio::time::sleep((deadline - now).min(Duration::from_millis(100))).await;
        }
    }
}
