//! FUTAPP core: shared error types, application context, paths and utilities.

pub mod context;
pub mod error;
pub mod paths;
pub mod types;

pub use context::AppContext;
pub use error::AppError;
