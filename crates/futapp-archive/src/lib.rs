//! FUTAPP archive manager: safe listing/extraction for ZIP, TAR, gzip/bzip2/xz.
//! Extraction is hardened against Zip Slip, path traversal, symlink attacks and bombs.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ArchiveEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub compressed_size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtractReport {
    pub extracted: u64,
    pub skipped: u64,
    pub errors: Vec<String>,
}

/// Hard limits to mitigate archive bombs.
const MAX_ENTRY_SIZE: u64 = 8 * 1024 * 1024 * 1024; // 8 GiB per file
const MAX_TOTAL_SIZE: u64 = 64 * 1024 * 1024 * 1024; // 64 GiB total
const MAX_ENTRIES: usize = 500_000;
const MAX_RATIO: u64 = 200; // compression ratio guard

fn has_unsafe_component(p: &Path) -> bool {
    p.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) || p.is_absolute()
}

fn sanitize_entry_name(name: &str) -> Option<PathBuf> {
    // Normalize separators, reject traversal and absolute paths.
    let normalized = name.replace('\\', "/");
    let path = Path::new(&normalized);
    if has_unsafe_component(path) {
        return None;
    }
    // Reject names containing drive letters or UNC.
    if normalized.contains(':') || normalized.starts_with("//") {
        return None;
    }
    Some(path.to_path_buf())
}

pub fn is_archive(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_lowercase().as_str(),
                "zip" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" | "7z"
            )
        })
        .unwrap_or(false)
}

/// Lists entries of a supported archive.
pub fn list_archive(path: &Path) -> Result<Vec<ArchiveEntry>, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "zip" => list_zip(path),
        "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" => list_tar(path),
        "7z" => Err("7z listing requires an external backend (e.g. 7-Zip); install p7zip or use the CLI integration".into()),
        _ => Err(format!("unsupported archive type: {}", ext)),
    }
}

fn list_zip(path: &Path) -> Result<Vec<ArchiveEntry>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let Ok(f) = archive.by_index(i) else { continue };
        let name = f.name().to_string();
        out.push(ArchiveEntry {
            name,
            size: f.size(),
            is_dir: f.is_dir() || f.name().ends_with('/'),
            compressed_size: f.compressed_size(),
        });
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    Ok(out)
}

fn open_tar_decoder(path: &Path) -> Result<Box<dyn std::io::Read + Send>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "tar" => Ok(Box::new(file)),
        "gz" | "tgz" => Ok(Box::new(flate2::read::GzDecoder::new(file))),
        "bz2" | "tbz2" => Ok(Box::new(bzip2::read::BzDecoder::new(file))),
        "xz" | "txz" => Ok(Box::new(xz2::read::XzDecoder::new(file))),
        _ => Err(format!("unsupported tar variant: {}", ext)),
    }
}

fn list_tar(path: &Path) -> Result<Vec<ArchiveEntry>, String> {
    let decoder = open_tar_decoder(path)?;
    let mut archive = tar::Archive::new(decoder);
    let mut out = Vec::new();
    let entries = archive.entries().map_err(|e| e.to_string())?;
    for e in entries.flatten() {
        let header = e.header();
        let name = header.as_bytes().to_vec();
        let name = String::from_utf8_lossy(&name).to_string();
        let size = header.size().unwrap_or(0);
        let is_dir = header.entry_type().is_dir();
        out.push(ArchiveEntry {
            name,
            size,
            is_dir,
            compressed_size: size,
        });
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    Ok(out)
}

/// Extracts an archive to `dest` with full traversal/bomb protection.
pub fn extract_archive(path: &Path, dest: &Path) -> Result<ExtractReport, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    match ext.as_str() {
        "zip" => extract_zip(path, dest),
        "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" => extract_tar(path, dest),
        _ => Err(format!("unsupported archive type: {}", ext)),
    }
}

fn safe_join(dest: &Path, name: &str) -> Option<PathBuf> {
    let rel = sanitize_entry_name(name)?;
    let joined = dest.join(&rel);
    // Final guard: must remain under dest.
    if joined.starts_with(dest) {
        Some(joined)
    } else {
        None
    }
}

fn extract_zip(path: &Path, dest: &Path) -> Result<ExtractReport, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut report = ExtractReport {
        extracted: 0,
        skipped: 0,
        errors: Vec::new(),
    };
    let mut total: u64 = 0;

    for i in 0..archive.len() {
        if i >= MAX_ENTRIES {
            report.errors.push("entry limit reached".into());
            break;
        }
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(e.to_string());
                continue;
            }
        };
        let name = entry.name().to_string();
        let Some(out_path) = safe_join(dest, &name) else {
            report.skipped += 1;
            continue;
        };
        if entry.is_dir() {
            let _ = std::fs::create_dir_all(&out_path);
            continue;
        }
        // Symlink/hardlink entries: skip entirely (safest).
        if entry
            .unix_mode()
            .map(|m| m & 0o170000 == 0o120000)
            .unwrap_or(false)
        {
            report.skipped += 1;
            continue;
        }
        let size = entry.size();
        if size > MAX_ENTRY_SIZE {
            report.skipped += 1;
            report.errors.push(format!("entry too large: {}", name));
            continue;
        }
        if size > 0
            && entry.compressed_size() > 0
            && size / entry.compressed_size().max(1) > MAX_RATIO
        {
            report
                .errors
                .push(format!("possible bomb (ratio): {}", name));
            report.skipped += 1;
            continue;
        }
        total += size;
        if total > MAX_TOTAL_SIZE {
            report
                .errors
                .push("total extraction size limit reached".into());
            break;
        }
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = match std::fs::File::create(&out_path) {
            Ok(f) => f,
            Err(e) => {
                report.errors.push(format!("{}: {}", name, e));
                continue;
            }
        };
        match std::io::copy(&mut entry, &mut out) {
            Ok(_) => report.extracted += 1,
            Err(e) => {
                report.errors.push(format!("{}: {}", name, e));
                let _ = std::fs::remove_file(&out_path);
            }
        }
    }
    Ok(report)
}

fn extract_tar(path: &Path, dest: &Path) -> Result<ExtractReport, String> {
    let decoder = open_tar_decoder(path)?;
    let mut archive = tar::Archive::new(decoder);
    let mut report = ExtractReport {
        extracted: 0,
        skipped: 0,
        errors: Vec::new(),
    };
    let mut total: u64 = 0;

    let entries = archive.entries().map_err(|e| e.to_string())?;
    for e in entries {
        let mut entry = match e {
            Ok(en) => en,
            Err(err) => {
                report.errors.push(err.to_string());
                continue;
            }
        };
        let header = entry.header();
        let name = header.as_bytes().to_vec();
        let name = String::from_utf8_lossy(&name).to_string();
        let entry_type = header.entry_type();

        // Reject symlinks/hardlinks/devices entirely.
        if !entry_type.is_file()
            && !entry_type.is_dir()
            && !entry_type.is_gnu_longname()
            && !entry_type.is_gnu_longlink()
        {
            report.skipped += 1;
            continue;
        }
        let Some(out_path) = safe_join(dest, &name) else {
            report.skipped += 1;
            continue;
        };
        if entry_type.is_dir() {
            let _ = std::fs::create_dir_all(&out_path);
            continue;
        }
        if entry_type.is_gnu_longname() || entry_type.is_gnu_longlink() {
            continue; // handled implicitly by tar crate
        }
        let size = header.size().unwrap_or(0);
        if size > MAX_ENTRY_SIZE {
            report.skipped += 1;
            report.errors.push(format!("entry too large: {}", name));
            continue;
        }
        total += size;
        if total > MAX_TOTAL_SIZE {
            report
                .errors
                .push("total extraction size limit reached".into());
            break;
        }
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = match std::fs::File::create(&out_path) {
            Ok(f) => f,
            Err(e) => {
                report.errors.push(format!("{}: {}", name, e));
                continue;
            }
        };
        match std::io::copy(&mut entry, &mut out) {
            Ok(_) => report.extracted += 1,
            Err(e) => {
                report.errors.push(format!("{}: {}", name, e));
                let _ = std::fs::remove_file(&out_path);
            }
        }
    }
    Ok(report)
}

/// Creates a ZIP archive from a list of files.
pub fn create_zip(files: &[PathBuf], out: &Path) -> Result<(), String> {
    let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for f in files {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut fh = std::fs::File::open(f).map_err(|e| e.to_string())?;
        zip.start_file(&name, opts).map_err(|e| e.to_string())?;
        std::io::copy(&mut fh, &mut zip).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}
