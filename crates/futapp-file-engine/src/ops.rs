//! File operations: copy, move, rename, delete (to Recycle Bin), create.
//! All operations are cancellable via a shared `Arc<AtomicBool>` and report progress.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use futapp_core::error::AppError;

pub type CancelFlag = Arc<AtomicBool>;
pub type ProgressFn = Arc<dyn Fn(u64, u64, &str) + Send + Sync>;

pub fn new_cancel() -> CancelFlag {
    Arc::new(AtomicBool::new(false))
}

pub fn cancel_flag(flag: &CancelFlag) {
    flag.store(true, Ordering::SeqCst);
}

fn check_cancel(flag: &CancelFlag) -> Result<(), AppError> {
    if flag.load(Ordering::SeqCst) {
        Err(AppError::Cancelled)
    } else {
        Ok(())
    }
}

fn join_name(dest_dir: &Path, src: &Path) -> PathBuf {
    dest_dir.join(src.file_name().unwrap_or_default())
}

fn unique_dest(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let parent = dest.parent().unwrap_or(Path::new("."));
    let stem = dest
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = dest
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..1000 {
        let cand = parent.join(format!("{} ({}){}", stem, i, ext));
        if !cand.exists() {
            return cand;
        }
    }
    dest.to_path_buf()
}

fn copy_dir_recursive(
    src: &Path,
    dst: &Path,
    flag: &CancelFlag,
    done: &AtomicU64,
    total_hint: u64,
    prog: &ProgressFn,
) -> Result<(), AppError> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        check_cancel(flag)?;
        let entry = entry?;
        let s = entry.path();
        let d = dst.join(entry.file_name());
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            // Copy the link target path as a new symlink only if permitted; otherwise skip.
            // Default: skip symlinks during recursive copy to avoid dangerous chains.
            continue;
        } else if ft.is_dir() {
            copy_dir_recursive(&s, &d, flag, done, total_hint, prog)?;
        } else {
            copy_file(&s, &d, flag, done, total_hint, prog)?;
        }
    }
    Ok(())
}

fn copy_file(
    src: &Path,
    dst: &Path,
    flag: &CancelFlag,
    done: &AtomicU64,
    total_hint: u64,
    prog: &ProgressFn,
) -> Result<(), AppError> {
    check_cancel(flag)?;
    let size = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    let mut r = std::fs::File::open(src)?;
    let mut w = std::fs::File::create(dst)?;
    std::io::copy(&mut r, &mut w)?;
    let d = done.fetch_add(size, Ordering::Relaxed) + size;
    prog(d, total_hint, &src.to_string_lossy());
    Ok(())
}

fn estimate_size(path: &Path) -> u64 {
    // Fast estimate: file size, or sum of immediate children sizes (not recursive).
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() => m.len(),
        Ok(_) => std::fs::read_dir(path)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| e.metadata().ok())
                    .filter(|m| m.is_file())
                    .map(|m| m.len())
                    .sum()
            })
            .unwrap_or(0),
        Err(_) => 0,
    }
}

/// Copies `src` to `dest_dir` (or exact `dest` path if it has an extension/name).
/// If `dest` is an existing directory, the source name is preserved inside it.
pub fn copy_path(
    src: &Path,
    dest: &Path,
    flag: CancelFlag,
    prog: ProgressFn,
) -> Result<PathBuf, AppError> {
    let dest = if dest.is_dir() {
        join_name(dest, src)
    } else {
        unique_dest(dest)
    };
    let total = estimate_size(src);
    let done = AtomicU64::new(0);
    let md = std::fs::metadata(src)?;
    if md.is_dir() {
        copy_dir_recursive(src, &dest, &flag, &done, total, &prog)?;
    } else {
        copy_file(src, &dest, &flag, &done, total, &prog)?;
    }
    check_cancel(&flag)?;
    Ok(dest)
}

/// Moves `src` to `dest`. Falls back to copy+delete across volumes.
pub fn move_path(
    src: &Path,
    dest: &Path,
    flag: CancelFlag,
    prog: ProgressFn,
) -> Result<PathBuf, AppError> {
    check_cancel(&flag)?;
    let dest = if dest.is_dir() {
        join_name(dest, src)
    } else {
        unique_dest(dest)
    };
    match std::fs::rename(src, &dest) {
        Ok(()) => Ok(dest),
        Err(e)
            if e.raw_os_error() == Some(17) || e.kind() == std::io::ErrorKind::CrossesDevices =>
        {
            // Cross-device: copy then delete.
            copy_path(src, &dest, flag.clone(), prog)?;
            delete_paths(&[src.to_path_buf()], flag)?;
            Ok(dest)
        }
        Err(e) => Err(AppError::Io(e)),
    }
}

pub fn rename_path(
    src: &Path,
    new_name: &str,
    flag: CancelFlag,
    prog: ProgressFn,
) -> Result<PathBuf, AppError> {
    check_cancel(&flag)?;
    if new_name.is_empty() || new_name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err(AppError::InvalidInput("invalid file name".into()));
    }
    let parent = src
        .parent()
        .ok_or_else(|| AppError::InvalidInput("no parent".into()))?;
    let dest = unique_dest(&parent.join(new_name));
    move_path(src, &dest, flag, prog)
}

/// Deletes paths by moving them to the Recycle Bin. Returns errors per-path.
pub fn delete_paths(
    paths: &[PathBuf],
    flag: CancelFlag,
) -> Result<Vec<(PathBuf, String)>, AppError> {
    let mut errors = Vec::new();
    for p in paths {
        check_cancel(&flag)?;
        match trash::delete(p) {
            Ok(()) => {}
            Err(e) => errors.push((p.clone(), e.to_string())),
        }
    }
    Ok(errors)
}

pub fn new_folder(parent: &Path, name: &str) -> Result<PathBuf, AppError> {
    if name.is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err(AppError::InvalidInput("invalid folder name".into()));
    }
    let dest = unique_dest(&parent.join(name));
    std::fs::create_dir_all(&dest)?;
    Ok(dest)
}

pub fn new_file(parent: &Path, name: &str) -> Result<PathBuf, AppError> {
    if name.is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err(AppError::InvalidInput("invalid file name".into()));
    }
    let dest = unique_dest(&parent.join(name));
    std::fs::File::create(&dest)?;
    Ok(dest)
}
