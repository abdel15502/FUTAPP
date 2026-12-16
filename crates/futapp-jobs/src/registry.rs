use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use parking_lot::RwLock;
use tokio::sync::broadcast;

use futapp_core::types::{JobProgress, JobStatus};

/// Cancellation token shared between a job and the engine.
#[derive(Clone)]
pub struct CancelToken {
    pub(crate) inner: Arc<tokio::sync::watch::Sender<bool>>,
}

impl CancelToken {
    pub fn cancel(&self) {
        let _ = self.inner.send(true);
    }
    pub fn is_cancelled(&self) -> bool {
        *self.inner.borrow()
    }
    pub async fn cancelled(&self) {
        let mut rx = self.inner.subscribe();
        loop {
            if *rx.borrow() {
                return;
            }
            if rx.changed().await.is_err() {
                return;
            }
        }
    }
}

pub(crate) fn new_cancel_token() -> (CancelToken, tokio::sync::watch::Receiver<bool>) {
    let (tx, rx) = tokio::sync::watch::channel(false);
    (
        CancelToken {
            inner: Arc::new(tx),
        },
        rx,
    )
}

struct JobEntry {
    id: String,
    #[allow(dead_code)]
    kind: String,
    status: JobStatus,
    progress: f32,
    message: String,
    started: Option<Instant>,
    finished: Option<Instant>,
    result: Option<String>,
    error: Option<String>,
}

/// Tracks all jobs and broadcasts progress updates.
pub struct JobRegistry {
    jobs: RwLock<HashMap<String, JobEntry>>,
    tx: broadcast::Sender<JobProgress>,
}

impl JobRegistry {
    pub fn new() -> Arc<Self> {
        let (tx, _) = broadcast::channel(256);
        Arc::new(Self {
            jobs: RwLock::new(HashMap::new()),
            tx,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<JobProgress> {
        self.tx.subscribe()
    }

    pub fn register(&self, id: &str, kind: &str) {
        self.jobs.write().insert(
            id.to_string(),
            JobEntry {
                id: id.to_string(),
                kind: kind.to_string(),
                status: JobStatus::Queued,
                progress: 0.0,
                message: String::new(),
                started: None,
                finished: None,
                result: None,
                error: None,
            },
        );
        self.emit(id);
    }

    pub fn update(&self, id: &str, status: JobStatus, progress: f32, message: impl Into<String>) {
        let mut jobs = self.jobs.write();
        if let Some(j) = jobs.get_mut(id) {
            j.status = status;
            j.progress = progress.clamp(0.0, 1.0);
            j.message = message.into();
            if status == JobStatus::Running && j.started.is_none() {
                j.started = Some(Instant::now());
            }
            if matches!(
                status,
                JobStatus::Succeeded | JobStatus::Failed | JobStatus::Cancelled
            ) {
                j.finished = Some(Instant::now());
            }
        }
        drop(jobs);
        self.emit(id);
    }

    pub fn finish(&self, id: &str, result: Option<String>, error: Option<String>) {
        let mut jobs = self.jobs.write();
        if let Some(j) = jobs.get_mut(id) {
            j.result = result;
            j.error = error;
            if j.status == JobStatus::Running {
                j.status = JobStatus::Failed;
            }
            j.finished = Some(Instant::now());
        }
        drop(jobs);
        self.emit(id);
    }

    pub fn snapshot(&self) -> Vec<JobProgress> {
        self.jobs
            .read()
            .values()
            .map(|j| JobProgress {
                job_id: j.id.clone(),
                status: j.status,
                progress: j.progress,
                message: j.message.clone(),
                error: j.error.clone(),
            })
            .collect()
    }

    fn emit(&self, id: &str) {
        let jobs = self.jobs.read();
        if let Some(j) = jobs.get(id) {
            let _ = self.tx.send(JobProgress {
                job_id: j.id.clone(),
                status: j.status,
                progress: j.progress,
                message: j.message.clone(),
                error: j.error.clone(),
            });
        }
    }
}
