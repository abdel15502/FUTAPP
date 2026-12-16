//! Filesystem path helpers and safe-path utilities.

use std::path::{Component, Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Returns the FUTAPP data root.
///
/// Portable mode: when `FUTAPP_PORTABLE` is set or a `data` directory exists
/// next to the executable, data lives in `<exe_dir>/data` instead of the
/// per-user app-data directory. This keeps portable installs self-contained
/// and preserves user data across updates.
pub fn data_dir() -> AppResult<PathBuf> {
    #[cfg(windows)]
    {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.to_path_buf()));
        if let Some(dir) = exe_dir {
            let portable =
                std::env::var_os("FUTAPP_PORTABLE").is_some() || dir.join("data").is_dir();
            if portable {
                return Ok(dir.join("data"));
            }
        }
    }
    let base = dirs::data_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| AppError::Internal("cannot determine user data directory".into()))?;
    Ok(base.join("FUTAPP"))
}

pub fn ensure_data_dirs() -> AppResult<PathBuf> {
    let root = data_dir()?;
    for sub in [
        "",
        "cache",
        "thumbnails",
        "logs",
        "temp",
        "plugins",
        "downloads",
    ] {
        std::fs::create_dir_all(root.join(sub))?;
    }
    Ok(root)
}

pub fn config_file() -> AppResult<PathBuf> {
    Ok(ensure_data_dirs()?.join("config.toml"))
}

pub fn database_file() -> AppResult<PathBuf> {
    Ok(ensure_data_dirs()?.join("futapp.db"))
}

/// Canonicalizes a path if it exists; returns the absolute normalized path otherwise.
pub fn normalize(path: &Path) -> AppResult<PathBuf> {
    if let Ok(c) = path.canonicalize() {
        return Ok(c);
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    Ok(clean_path(&abs))
}

/// Resolves `.` and `..` components lexically without touching the filesystem.
pub fn clean_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Ensures `candidate` stays inside `root` after lexical normalization.
/// Returns the cleaned path or an error on traversal attempts.
pub fn ensure_within(root: &Path, candidate: &Path) -> AppResult<PathBuf> {
    let root_clean = clean_path(&normalize(root)?);
    let cand_clean = if candidate.is_absolute() {
        clean_path(candidate)
    } else {
        clean_path(&root_clean.join(candidate))
    };
    if cand_clean.starts_with(&root_clean) {
        Ok(cand_clean)
    } else {
        Err(AppError::InvalidInput(format!(
            "path escapes allowed root: {}",
            cand_clean.display()
        )))
    }
}

/// Checks whether a path is a reparse point / symbolic link (Windows-aware).
#[cfg(windows)]
pub fn is_symlink_or_reparse(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    match std::fs::symlink_metadata(path) {
        Ok(md) => {
            // FILE_ATTRIBUTE_REPARSE_POINT = 0x400
            md.file_attributes() & 0x400 != 0
        }
        Err(_) => false,
    }
}

#[cfg(not(windows))]
pub fn is_symlink_or_reparse(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Human-readable file size.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes == 0 {
        return "0 B".into();
    }
    let exp = (bytes as f64).log2() as usize / 10;
    let exp = exp.min(UNITS.len() - 1);
    let val = bytes as f64 / 1024f64.powi(exp as i32);
    if exp == 0 {
        format!("{} B", bytes)
    } else {
        format!("{:.1} {}", val, UNITS[exp])
    }
}
