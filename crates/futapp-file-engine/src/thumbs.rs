//! Thumbnail generation with an on-disk cache.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use image::imageops::FilterType;

use futapp_core::error::{AppError, AppResult};
use futapp_core::paths::data_dir;

fn cache_dir() -> AppResult<PathBuf> {
    let d = data_dir()?.join("thumbnails");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn cache_key(path: &Path, size: u32) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(path.to_string_lossy().as_bytes());
    if let Ok(md) = std::fs::metadata(path) {
        h.update(md.len().to_le_bytes());
        if let Ok(m) = md.modified() {
            if let Ok(d) = m.duration_since(std::time::UNIX_EPOCH) {
                h.update(d.as_secs().to_le_bytes());
            }
        }
    }
    format!("{}_{:x}.png", size, h.finalize())
}

static SUPPORTED: OnceLock<Vec<String>> = OnceLock::new();

fn supported_exts() -> &'static [String] {
    SUPPORTED.get_or_init(|| {
        vec![
            "jpg", "jpeg", "png", "bmp", "webp", "gif", "tif", "tiff", "ico",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    })
}

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| supported_exts().iter().any(|s| s.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

/// Returns a cached thumbnail path (PNG, `size` x `size` max dimension), generating if needed.
pub fn thumbnail(path: &Path, size: u32) -> AppResult<PathBuf> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !supported_exts().iter().any(|s| s == &ext) {
        return Err(AppError::Unsupported(format!("thumbnail for .{}", ext)));
    }
    let key = cache_key(path, size);
    let out = cache_dir()?.join(key);
    if out.exists() {
        return Ok(out);
    }
    let img = image::open(path).map_err(|e| AppError::Other(format!("decode: {}", e)))?;
    let thumb = img.thumbnail(size, size);
    thumb
        .save(&out)
        .map_err(|e| AppError::Io(std::io::Error::other(e)))?;
    Ok(out)
}

/// Decodes a full image and returns RGBA pixels + dimensions for the UI.
pub fn decode_rgba(path: &Path) -> AppResult<(u32, u32, Vec<u8>)> {
    let img = image::open(path).map_err(|e| AppError::Other(format!("decode: {}", e)))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((w, h, rgba.into_raw()))
}

/// Applies a filter chain (brightness/contrast) and encodes to PNG bytes.
pub fn apply_adjustments(
    path: &Path,
    brightness: f32,
    contrast: f32,
    saturate: f32,
) -> AppResult<Vec<u8>> {
    use image::imageops::{brighten as img_brighten, contrast as img_contrast};
    let img = image::open(path).map_err(|e| AppError::Other(format!("decode: {}", e)))?;
    let mut img = img.to_rgba8();
    let b = (brightness * 100.0) as i32; // -100..100
    let c = contrast * 100.0;
    img = img_brighten(&img, b.clamp(-100, 100));
    img = img_contrast(&img, c.clamp(-100.0, 100.0));
    let _ = saturate;
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(buf.into_inner())
}

/// Resizes an image to exact dimensions.
pub fn resize_image(path: &Path, w: u32, h: u32) -> AppResult<Vec<u8>> {
    let img = image::open(path).map_err(|e| AppError::Other(format!("decode: {}", e)))?;
    let resized = img.resize_exact(w.max(1), h.max(1), FilterType::Lanczos3);
    let mut buf = std::io::Cursor::new(Vec::new());
    resized
        .write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(buf.into_inner())
}
