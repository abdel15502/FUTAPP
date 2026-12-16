//! Disk cleaner: scans known safe-to-clean locations and reports candidates.
//! Cleaning is always explicit — this module only lists and deletes what the
//! user selected. It never touches critical Windows files.

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct TempFileReport {
    pub category: String,
    pub path: String,
    pub size: u64,
    pub modified: Option<i64>,
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(ft) if ft.is_dir() => stack.push(p),
                Ok(ft) if ft.is_file() => total += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

/// Scans standard temp/cache locations. Returns grouped reports.
/// Safe categories only: user temp, Windows temp (user-writable files),
/// thumbnail cache, FUTAPP cache. Never scans System32 or WinSxS.
pub fn scan_temp_files() -> Vec<(String, Vec<TempFileReport>)> {
    let mut groups: Vec<(String, Vec<TempFileReport>)> = Vec::new();

    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(tmp) = std::env::temp_dir().canonicalize() {
        candidates.push(("User temp files".into(), tmp));
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(local);
            candidates.push(("Windows temporary internet files".into(), p.join("Temp")));
            candidates.push((
                "Windows thumbnail cache".into(),
                p.join("Microsoft\\Windows\\Explorer"),
            ));
        }
        if let Ok(programdata) = std::env::var("PROGRAMDATA") {
            candidates.push((
                "ProgramData temp".into(),
                PathBuf::from(programdata).join("Microsoft\\Windows\\WER"),
            ));
        }
    }
    if let Ok(data) = futapp_core::paths::data_dir() {
        candidates.push(("FUTAPP cache".into(), data.join("cache")));
        candidates.push(("FUTAPP thumbnails".into(), data.join("thumbnails")));
    }

    for (name, root) in candidates {
        if !root.exists() {
            continue;
        }
        let mut files = Vec::new();
        // Limit recursion depth by only walking 3 levels.
        walk_limited(&root, &mut files, &name, 0, 3);
        if !files.is_empty() {
            groups.push((name, files));
        }
    }
    groups
}

fn walk_limited(
    root: &PathBuf,
    out: &mut Vec<TempFileReport>,
    category: &str,
    depth: u32,
    max_depth: u32,
) {
    if depth >= max_depth {
        return;
    }
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        match entry.file_type() {
            Ok(ft) if ft.is_dir() => walk_limited(&p, out, category, depth + 1, max_depth),
            Ok(ft) if ft.is_file() => {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if size == 0 {
                    continue;
                }
                let modified = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64);
                out.push(TempFileReport {
                    category: category.to_string(),
                    path: p.to_string_lossy().to_string(),
                    size,
                    modified,
                });
            }
            _ => {}
        }
    }
}

/// Deletes explicitly selected files. Returns per-file errors; locked files are reported, not forced.
pub fn clean_selected(paths: &[String]) -> (u64, Vec<(String, String)>) {
    let mut freed = 0u64;
    let mut errors = Vec::new();
    for p in paths {
        let pb = PathBuf::from(p);
        // Safety: refuse to delete anything outside temp-ish roots.
        if !is_safe_to_clean(&pb) {
            errors.push((p.clone(), "refused: outside allowed clean roots".into()));
            continue;
        }
        match std::fs::remove_file(&pb) {
            Ok(()) => {
                freed += std::fs::metadata(&pb).map(|m| m.len()).unwrap_or(0);
            }
            Err(e) => errors.push((p.clone(), e.to_string())),
        }
    }
    (freed, errors)
}

fn is_safe_to_clean(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    let allowed_markers = [
        "\\appdata\\local\\temp",
        "\\appdata\\local\\microsoft\\windows\\explorer",
        "\\appdata\\local\\temp",
        "\\programdata\\microsoft\\windows\\wer",
        "futapp",
    ];
    // Also allow the system temp dir.
    if let Ok(tmp) = std::env::temp_dir().canonicalize() {
        if let Ok(canon) = path.canonicalize() {
            if canon.starts_with(&tmp) {
                return true;
            }
        }
    }
    allowed_markers.iter().any(|m| s.contains(m))
}

/// Empties the FUTAPP cache directory (safe — contains only derived data).
pub fn clean_futapp_cache() -> u64 {
    if let Ok(data) = futapp_core::paths::data_dir() {
        let cache = data.join("cache");
        let freed = dir_size(&cache);
        let _ = std::fs::remove_dir_all(&cache);
        let _ = std::fs::create_dir_all(&cache);
        freed
    } else {
        0
    }
}
