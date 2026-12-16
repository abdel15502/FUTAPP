//! Recursive filename search with cancellation and bounded concurrency.

use std::path::PathBuf;

use rayon::prelude::*;
use walkdir::WalkDir;

use futapp_core::error::{AppError, AppResult};
use futapp_core::paths::is_symlink_or_reparse;
use futapp_core::types::FileEntry;
use futapp_core::types::FileKind;

#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub root: PathBuf,
    pub pattern: String,
    /// Max results; 0 = unlimited.
    pub limit: usize,
    pub include_hidden: bool,
    pub max_depth: Option<usize>,
    /// Skip reparse points entirely.
    pub skip_links: bool,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
            pattern: String::new(),
            limit: 0,
            include_hidden: false,
            max_depth: None,
            skip_links: true,
        }
    }
}

/// Runs a recursive search. For large trees prefer the indexed search in `futapp-search`.
pub fn search_files(
    q: &SearchQuery,
    cancel: &std::sync::atomic::AtomicBool,
) -> AppResult<Vec<FileEntry>> {
    let pat = q.pattern.to_lowercase();
    let walker = WalkDir::new(&q.root)
        .follow_links(false)
        .max_depth(q.max_depth.unwrap_or(usize::MAX))
        .into_iter()
        .filter_entry(|e| {
            if !q.include_hidden {
                if let Some(name) = e.file_name().to_str() {
                    if name.starts_with('.') {
                        return false;
                    }
                }
            }
            !(q.skip_links && e.file_type().is_symlink())
        });

    let results: Vec<FileEntry> = walker
        .par_bridge()
        .filter_map(|e| {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            let e = e.ok()?;
            if e.depth() == 0 {
                return None;
            }
            let path = e.path();
            if is_symlink_or_reparse(path) && q.skip_links {
                return None;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if !pat.is_empty() && !name.to_lowercase().contains(&pat) {
                return None;
            }
            let is_hidden = name.starts_with('.');
            let md = e.metadata().ok()?;
            let modified = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            Some(FileEntry {
                name,
                path: path.to_string_lossy().to_string(),
                kind: if md.is_dir() {
                    FileKind::Directory
                } else {
                    FileKind::File
                },
                size: if md.is_dir() { 0 } else { md.len() },
                modified,
                is_hidden,
                is_readonly: md.permissions().readonly(),
            })
        })
        .collect();

    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(AppError::Cancelled);
    }
    let mut results = results;
    if q.limit > 0 {
        results.truncate(q.limit);
    }
    Ok(results)
}
