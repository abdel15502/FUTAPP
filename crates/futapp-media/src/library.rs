//! Music library: folders, playlists, history — persisted in SQLite.

use std::sync::Arc;

use serde::Serialize;

use futapp_database::Db;

#[derive(Debug, Clone, Serialize)]
pub struct TrackInfo {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub item_count: i64,
}

pub struct MediaLibrary {
    db: Arc<Db>,
}

const AUDIO_EXTS: &[&str] = &["mp3", "flac", "wav", "aac", "ogg", "opus", "m4a", "wma"];
const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm", "wmv", "flv", "m4v"];
const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "bmp", "webp", "gif", "tif", "tiff"];

pub fn is_audio(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

pub fn is_video(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

pub fn is_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

/// Scans a folder (one level deep plus common music subfolders) for audio files.
pub fn scan_audio_folder(root: &std::path::Path) -> Vec<TrackInfo> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if visited > 20_000 {
            break;
        }
        visited += 1;
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if let Ok(ft) = e.file_type() {
                if ft.is_symlink() {
                    continue;
                }
                if ft.is_dir() {
                    stack.push(p);
                } else if ft.is_file() && is_audio(&p) {
                    out.push(TrackInfo {
                        path: p.to_string_lossy().to_string(),
                        name: p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        extension: p
                            .extension()
                            .map(|e| e.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        size: e.metadata().map(|m| m.len()).unwrap_or(0),
                    });
                }
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

impl MediaLibrary {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    pub async fn list_playlists(&self) -> Result<Vec<Playlist>, String> {
        let rows = sqlx::query_as::<_, (i64, String, i64)>(
            "SELECT p.id, p.name, COUNT(i.id) FROM playlists p
             LEFT JOIN playlist_items i ON i.playlist_id = p.id
             GROUP BY p.id ORDER BY p.name",
        )
        .fetch_all(&self.db.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|(id, name, item_count)| Playlist {
                id,
                name,
                item_count,
            })
            .collect())
    }

    pub async fn create_playlist(&self, name: &str) -> Result<i64, String> {
        let id =
            sqlx::query_scalar::<_, i64>("INSERT INTO playlists (name) VALUES (?) RETURNING id")
                .bind(name)
                .fetch_one(&self.db.pool)
                .await
                .map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub async fn add_to_playlist(&self, playlist_id: i64, path: &str) -> Result<(), String> {
        let pos: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position)+1, 0) FROM playlist_items WHERE playlist_id = ?",
        )
        .bind(playlist_id)
        .fetch_one(&self.db.pool)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO playlist_items (playlist_id, path, position) VALUES (?, ?, ?)")
            .bind(playlist_id)
            .bind(path)
            .bind(pos)
            .execute(&self.db.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn playlist_items(&self, playlist_id: i64) -> Result<Vec<String>, String> {
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT path FROM playlist_items WHERE playlist_id = ? ORDER BY position",
        )
        .bind(playlist_id)
        .fetch_all(&self.db.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(rows)
    }

    pub async fn record_play(
        &self,
        path: &str,
        kind: &str,
        position: f64,
        duration: f64,
    ) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO media_history (path, kind, position_seconds, duration_seconds) VALUES (?, ?, ?, ?)",
        )
        .bind(path)
        .bind(kind)
        .bind(position)
        .bind(duration)
        .execute(&self.db.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn recent_media(
        &self,
        kind: &str,
        limit: i64,
    ) -> Result<Vec<(String, f64, f64)>, String> {
        let rows = sqlx::query_as::<_, (String, f64, f64)>(
            "SELECT path, COALESCE(position_seconds,0), COALESCE(duration_seconds,0)
             FROM media_history WHERE kind = ?
             GROUP BY path ORDER BY MAX(played_at) DESC LIMIT ?",
        )
        .bind(kind)
        .bind(limit)
        .fetch_all(&self.db.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(rows)
    }
}
