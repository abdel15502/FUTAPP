//! FUTAPP database layer: SQLite via SQLx with versioned migrations.

pub mod db;
pub mod migrations;

pub use db::{Db, DbError, DbPool, DbResult, SharedDb};
