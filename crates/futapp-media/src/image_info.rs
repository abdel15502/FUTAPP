//! Image metadata: dimensions, format, EXIF summary.

use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ImageInfo {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub has_alpha: bool,
    pub file_size: u64,
    pub exif: Vec<(String, String)>,
}

fn exif_summary(path: &Path) -> Vec<(String, String)> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let mut reader = std::io::BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for field in exif.fields() {
        let tag = field.tag.to_string();
        let val = field.display_value().to_string();
        // Only surface a curated set of useful tags.
        let keep = matches!(
            tag.as_str(),
            "ImageWidth"
                | "ImageLength"
                | "Make"
                | "Model"
                | "DateTime"
                | "DateTimeOriginal"
                | "FNumber"
                | "ExposureTime"
                | "ISOSpeedRatings"
                | "FocalLength"
                | "Orientation"
                | "Software"
                | "Artist"
                | "Copyright"
        );
        if keep {
            out.push((tag, val));
        }
        if out.len() >= 24 {
            break;
        }
    }
    out
}

pub fn image_info(path: &Path) -> Result<ImageInfo, String> {
    let img = image::open(path).map_err(|e| format!("cannot decode image: {}", e))?;
    let (w, h) = (img.width(), img.height());
    let mut head = [0u8; 16];
    let n = std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    let format = image::guess_format(&head[..n])
        .map(|f| format!("{:?}", f))
        .unwrap_or_else(|_| "unknown".into());
    Ok(ImageInfo {
        path: path.to_string_lossy().to_string(),
        width: w,
        height: h,
        format,
        has_alpha: img.color().has_alpha(),
        file_size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        exif: exif_summary(path),
    })
}
