use std::path::Path;

use futapp_core::error::AppResult;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Properties {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub size_human: String,
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    pub readonly: bool,
    pub hidden: bool,
    pub extension: Option<String>,
    pub mime_guess: Option<String>,
}

fn to_unix(t: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
}

pub fn file_properties(path: &Path) -> AppResult<Properties> {
    let md = std::fs::symlink_metadata(path)?;
    let ft = md.file_type();
    let is_dir = ft.is_dir();
    let size = if is_dir { 0 } else { md.len() };
    #[cfg(windows)]
    let hidden = {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes() & 0x2 != 0 // FILE_ATTRIBUTE_HIDDEN
    };
    #[cfg(not(windows))]
    let hidden = path
        .file_name()
        .map(|n| n.to_string_lossy().starts_with('.'))
        .unwrap_or(false);
    Ok(Properties {
        path: path.to_string_lossy().to_string(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        is_dir,
        size,
        size_human: futapp_core::paths::human_size(size),
        created: to_unix(md.created()),
        modified: to_unix(md.modified()),
        accessed: to_unix(md.accessed()),
        readonly: md.permissions().readonly(),
        hidden,
        extension: path.extension().map(|e| e.to_string_lossy().to_string()),
        mime_guess: mime_guess::from_path(path).first().map(|m| m.to_string()),
    })
}
