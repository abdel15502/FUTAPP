//! FUTAPP global search: SQLite FTS5 index over files, apps and settings.

pub mod indexer;
pub mod query;

pub use indexer::{IndexStats, Indexer};
pub use query::{search, SearchFilters, SearchHit};
