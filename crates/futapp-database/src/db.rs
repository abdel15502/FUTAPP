use std::path::Path;
use std::sync::Arc;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

use crate::migrations::MIGRATOR;

pub type DbPool = SqlitePool;

/// Database handle wrapper.
#[derive(Clone)]
pub struct Db {
    pub pool: DbPool,
}

impl Db {
    /// Opens (or creates) the database at `path`, enables WAL and runs migrations.
    pub async fn open(path: &Path) -> Result<Self, DbError> {
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await?;
        MIGRATOR.run(&pool).await?;
        Ok(Self { pool })
    }

    /// In-memory database for tests.
    pub async fn open_in_memory() -> Result<Self, DbError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        MIGRATOR.run(&pool).await?;
        Ok(Self { pool })
    }

    /// Performs an online backup of the database to `dest`.
    pub async fn backup(&self, dest: &Path) -> Result<(), DbError> {
        let dest_str = dest.to_string_lossy().replace('\\', "/");
        sqlx::query(&format!("VACUUM INTO '{}'", dest_str.replace('\'', "''")))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub fn pool(&self) -> &DbPool {
        &self.pool
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type DbResult<T> = Result<T, DbError>;

/// Shared, cheaply-cloneable handle used across the app.
pub type SharedDb = Arc<Db>;
