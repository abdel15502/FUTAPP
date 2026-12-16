//! Background indexer: walks configured roots and populates the FTS5 table.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use serde::Serialize;
use walkdir::WalkDir;

use futapp_core::paths::is_symlink_or_reparse;
use futapp_database::Db;

#[derive(Debug, Clone, Serialize)]
pub struct IndexStats {
    pub indexed: u64,
    pub skipped: u64,
    pub errors: u64,
    pub running: bool,
}

pub struct Indexer {
    db: Arc<Db>,
    cancel: Arc<AtomicBool>,
    indexed: Arc<AtomicU64>,
    skipped: Arc<AtomicU64>,
    errors: Arc<AtomicU64>,
    running: Arc<AtomicBool>,
    roots: parking_lot::RwLock<Vec<PathBuf>>,
}

impl Indexer {
    pub fn new(db: Arc<Db>) -> Self {
        Self {
            db,
            cancel: Arc::new(AtomicBool::new(false)),
            indexed: Arc::new(AtomicU64::new(0)),
            skipped: Arc::new(AtomicU64::new(0)),
            errors: Arc::new(AtomicU64::new(0)),
            running: Arc::new(AtomicBool::new(false)),
            roots: parking_lot::RwLock::new(Vec::new()),
        }
    }

    pub fn set_roots(&self, roots: Vec<PathBuf>) {
        *self.roots.write() = roots;
    }

    pub fn stats(&self) -> IndexStats {
        IndexStats {
            indexed: self.indexed.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            running: self.running.load(Ordering::Relaxed),
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Incrementally indexes `roots`. Safe to call repeatedly; uses INSERT OR REPLACE.
    pub async fn run(&self) -> Result<(), String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err("indexer already running".into());
        }
        self.cancel.store(false, Ordering::Relaxed);
        let roots = self.roots.read().clone();
        if roots.is_empty() {
            self.running.store(false, Ordering::SeqCst);
            return Ok(());
        }

        // Clear previous index for a clean rebuild.
        sqlx::query("DELETE FROM file_index_fts")
            .execute(&self.db.pool)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM file_index")
            .execute(&self.db.pool)
            .await
            .map_err(|e| e.to_string())?;

        for root in roots {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            self.index_root(&root).await;
        }
        self.running.store(false, Ordering::SeqCst);
        Ok(())
    }

    async fn index_root(&self, root: &PathBuf) {
        let walker = WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                if name.starts_with('.') && e.depth() > 0 {
                    return false;
                }
                !(e.file_type().is_symlink() && self.skip_links())
            });

        for entry in walker.flatten() {
            if self.cancel.load(Ordering::Relaxed) {
                return;
            }
            let path = entry.path();
            if is_symlink_or_reparse(path) {
                self.skipped.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let md = match entry.metadata() {
                Ok(m) => m,
                Err(_) => {
                    self.errors.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
            };
            if !md.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_default();
            let size = md.len() as i64;
            let modified = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            let path_str = path.to_string_lossy().to_string();
            let kind = "file";

            let res = sqlx::query(
                "INSERT INTO file_index (path, name, extension, size, is_dir, modified)
                 VALUES (?, ?, ?, ?, 0, ?)
                 ON CONFLICT(path) DO UPDATE SET name=excluded.name, size=excluded.size, modified=excluded.modified",
            )
            .bind(&path_str)
            .bind(&name)
            .bind(&ext)
            .bind(size)
            .bind(modified)
            .execute(&self.db.pool)
            .await;

            match res {
                Ok(_) => {
                    let _ = sqlx::query(
                        "INSERT INTO file_index_fts (name, path, extension, size, kind) VALUES (?, ?, ?, ?, ?)",
                    )
                    .bind(&name)
                    .bind(&path_str)
                    .bind(&ext)
                    .bind(size)
                    .bind(kind)
                    .execute(&self.db.pool)
                    .await;
                    self.indexed.fetch_add(1, Ordering::Relaxed);
                }
                Err(_) => {
                    self.errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    fn skip_links(&self) -> bool {
        true // never follow links during indexing (safe default)
    }
}
