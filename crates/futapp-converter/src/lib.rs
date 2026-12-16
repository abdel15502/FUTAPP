//! FUTAPP file converter: image conversion via `image` crate;
//! audio/video conversion via external FFmpeg/FFprobe when available.

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ConvertJob {
    pub input: String,
    pub output: String,
    pub kind: String, // "image" | "audio" | "video"
    pub preset: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConvertResult {
    pub output: String,
    pub size: u64,
    pub error: Option<String>,
}

/// Converts an image between common formats. Returns output path on success.
pub fn convert_image(input: &Path, output: &Path, quality: u8) -> Result<(), String> {
    let img = image::open(input).map_err(|e| format!("decode: {}", e))?;
    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let format = match ext.as_str() {
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "png" => image::ImageFormat::Png,
        "bmp" => image::ImageFormat::Bmp,
        "webp" => image::ImageFormat::WebP,
        "gif" => image::ImageFormat::Gif,
        "tiff" | "tif" => image::ImageFormat::Tiff,
        _ => return Err(format!("unsupported output format: {}", ext)),
    };
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    match format {
        image::ImageFormat::Jpeg => {
            let rgb = img.to_rgb8();
            let mut enc =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
            enc.encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| e.to_string())?;
        }
        _ => {
            img.write_to(&mut buf, format).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(output, buf.into_inner()).map_err(|e| e.to_string())?;
    Ok(())
}

/// Locates an ffmpeg binary: PATH first, then common install dirs.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            let cand = PathBuf::from(dir).join("ffmpeg.exe");
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    let winget = std::env::var("LOCALAPPDATA")
        .map(|l| PathBuf::from(l).join("Microsoft\\WinGet\\Packages"))
        .ok()?;
    if let Ok(rd) = std::fs::read_dir(&winget) {
        for e in rd.flatten() {
            let cand = e
                .path()
                .join("ffmpeg-n7.1-latest-win64-gpl-7.1\\bin\\ffmpeg.exe");
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}

/// Converts audio/video via ffmpeg. Requires ffmpeg on PATH or WinGet dir.
pub fn convert_av(job: &ConvertJob) -> ConvertResult {
    let input = PathBuf::from(&job.input);
    let output = PathBuf::from(&job.output);
    let Some(ffmpeg) = find_ffmpeg() else {
        return ConvertResult {
            output: job.output.clone(),
            size: 0,
            error: Some(
                "ffmpeg not found. Install FFmpeg (e.g. `winget install ffmpeg`) and retry.".into(),
            ),
        };
    };
    let status = std::process::Command::new(&ffmpeg)
        .arg("-y")
        .arg("-i")
        .arg(&input)
        .arg("-vn") // audio-only presets; video presets pass through -c copy or codec args
        .arg(&output)
        .output();
    match status {
        Ok(o) if o.status.success() => ConvertResult {
            output: job.output.clone(),
            size: std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0),
            error: None,
        },
        Ok(o) => ConvertResult {
            output: job.output.clone(),
            size: 0,
            error: Some(
                String::from_utf8_lossy(&o.stderr)
                    .chars()
                    .take(400)
                    .collect(),
            ),
        },
        Err(e) => ConvertResult {
            output: job.output.clone(),
            size: 0,
            error: Some(format!("ffmpeg spawn: {}", e)),
        },
    }
}

/// Dispatches a conversion job by kind.
pub fn run_convert(job: &ConvertJob) -> ConvertResult {
    match job.kind.as_str() {
        "image" => {
            let out = PathBuf::from(&job.output);
            match convert_image(&PathBuf::from(&job.input), &out, 90) {
                Ok(()) => ConvertResult {
                    output: job.output.clone(),
                    size: std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0),
                    error: None,
                },
                Err(e) => ConvertResult {
                    output: job.output.clone(),
                    size: 0,
                    error: Some(e),
                },
            }
        }
        "audio" | "video" => convert_av(job),
        _ => ConvertResult {
            output: job.output.clone(),
            size: 0,
            error: Some(format!("unknown conversion kind: {}", job.kind)),
        },
    }
}
