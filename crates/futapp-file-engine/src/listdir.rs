use std::path::{Path, PathBuf};

use futapp_core::error::{AppError, AppResult};
use futapp_core::paths::is_symlink_or_reparse;
use futapp_core::types::{FileEntry, FileKind};

pub struct DirListing {
    pub entries: Vec<FileEntry>,
    pub path: PathBuf,
    pub error: Option<String>,
    pub truncated: bool,
}

const MAX_ENTRIES: usize = 20_000;

fn entry_from(path: &Path, name: String) -> FileEntry {
    let md = std::fs::symlink_metadata(path);
    let (kind, size, modified, is_hidden, is_readonly) = match &md {
        Ok(m) => {
            let ft = m.file_type();
            let kind = if ft.is_symlink() {
                FileKind::Symlink
            } else if ft.is_dir() {
                FileKind::Directory
            } else if ft.is_file() {
                FileKind::File
            } else {
                FileKind::Other
            };
            let modified = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            #[cfg(windows)]
            let is_hidden = {
                use std::os::windows::fs::MetadataExt;
                m.file_attributes() & 0x2 != 0 // FILE_ATTRIBUTE_HIDDEN
            };
            #[cfg(not(windows))]
            let is_hidden = name.starts_with('.');
            (
                kind,
                m.len(),
                modified,
                is_hidden,
                m.permissions().readonly(),
            )
        }
        Err(_) => (FileKind::Other, 0, None, false, false),
    };
    FileEntry {
        name,
        path: path.to_string_lossy().to_string(),
        kind,
        size,
        modified,
        is_hidden,
        is_readonly,
    }
}

/// Lists a directory's immediate children. Never follows symlinked dirs.
pub fn list_dir(dir: &Path, show_hidden: bool) -> AppResult<DirListing> {
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) => {
            return Ok(DirListing {
                entries: vec![],
                path: dir.to_path_buf(),
                error: Some(format!("{}: {}", dir.display(), e)),
                truncated: false,
            })
        }
    };
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in rd.flatten() {
        if entries.len() >= MAX_ENTRIES {
            truncated = true;
            break;
        }
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        // Skip reparse points unless they are plain symlinks we still display as links.
        let e = entry_from(&path, name);
        if !show_hidden && e.is_hidden {
            continue;
        }
        entries.push(e);
    }
    // Directories first, then name.
    entries.sort_by(|a, b| {
        let ad = matches!(a.kind, FileKind::Directory | FileKind::Symlink);
        let bd = matches!(b.kind, FileKind::Directory | FileKind::Symlink);
        bd.cmp(&ad)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(DirListing {
        entries,
        path: dir.to_path_buf(),
        error: None,
        truncated,
    })
}

/// Resolves the parent directory of `path`, or the path itself if it's a dir.
pub fn parent_or_self(path: &Path) -> AppResult<PathBuf> {
    let md = std::fs::metadata(path).map_err(AppError::Io)?;
    if md.is_dir() {
        Ok(path.to_path_buf())
    } else {
        path.parent()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| AppError::InvalidInput("path has no parent".into()))
    }
}

pub fn is_reparse(path: &Path) -> bool {
    is_symlink_or_reparse(path)
}
