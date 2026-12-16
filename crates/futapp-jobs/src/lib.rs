//! FUTAPP background job engine: centralized, cancellable async tasks with progress.

mod engine;
mod registry;

pub use engine::{JobContext, JobEngine, JobHandle};
pub use futapp_core::types::{JobProgress, JobStatus};
pub use registry::JobRegistry;
