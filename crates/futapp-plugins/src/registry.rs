//! Plugin registry: discovers plugin.toml manifests under the plugins dir
//! and mirrors state into the database.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;

use crate::manifest::PluginManifest;
use crate::permissions::PermissionSet;
use crate::plugins_dir;
use futapp_database::Db;

#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    pub description: String,
    pub author: String,
    pub enabled: bool,
    pub path: String,
    pub permissions: Vec<String>,
    pub api_version: u32,
    pub error: Option<String>,
}

pub struct PluginRegistry {
    db: Arc<Db>,
}

impl PluginRegistry {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    /// Scans the plugins directory for plugin.toml manifests.
    pub fn discover(&self) -> Vec<(PluginManifest, PathBuf, Option<String>)> {
        let dir = plugins_dir();
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return out;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let manifest_path = p.join("plugin.toml");
            if let Ok(text) = std::fs::read_to_string(&manifest_path) {
                match PluginManifest::parse(&text) {
                    Ok(m) => out.push((m, p.clone(), None)),
                    Err(e) => {
                        // Still surface broken plugins so the UI can show the error.
                        out.push((
                            PluginManifest {
                                id: p
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default(),
                                name: p
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default(),
                                version: "?".into(),
                                api_version: 0,
                                kind: crate::manifest::PluginKind::Tool,
                                description: String::new(),
                                author: String::new(),
                                homepage: None,
                                entrypoint: String::new(),
                                permissions: vec![],
                                theme_file: None,
                                min_app_version: None,
                            },
                            p.clone(),
                            Some(e.to_string()),
                        ));
                    }
                }
            }
        }
        out
    }

    /// Installs (registers) a plugin directory into the database.
    pub async fn install(&self, dir: &Path) -> Result<String, String> {
        let text = std::fs::read_to_string(dir.join("plugin.toml")).map_err(|e| e.to_string())?;
        let m = PluginManifest::parse(&text).map_err(|e| e.to_string())?;
        let perms = PermissionSet::from_strings(&m.permissions)
            .granted
            .iter()
            .map(|p| p.as_str().to_string())
            .collect::<Vec<_>>();
        sqlx::query(
            "INSERT INTO plugins (id, name, version, api_version, path, enabled, permissions)
             VALUES (?, ?, ?, ?, ?, 0, ?)
             ON CONFLICT(id) DO UPDATE SET version=excluded.version, path=excluded.path, permissions=excluded.permissions",
        )
        .bind(&m.id)
        .bind(&m.name)
        .bind(&m.version)
        .bind(m.api_version as i64)
        .bind(dir.to_string_lossy().to_string())
        .bind(serde_json::to_string(&perms).unwrap_or_default())
        .execute(&self.db.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(m.id)
    }

    pub async fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        sqlx::query("UPDATE plugins SET enabled = ? WHERE id = ?")
            .bind(enabled as i64)
            .bind(id)
            .execute(&self.db.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn remove(&self, id: &str) -> Result<(), String> {
        sqlx::query("DELETE FROM plugins WHERE id = ?")
            .bind(id)
            .execute(&self.db.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Lists registered plugins merged with discovered manifests.
    pub async fn list(&self) -> Result<Vec<PluginInfo>, String> {
        let discovered = self.discover();
        let mut out = Vec::new();
        for (m, path, err) in discovered {
            let enabled: Option<i64> =
                sqlx::query_scalar("SELECT enabled FROM plugins WHERE id = ?")
                    .bind(&m.id)
                    .fetch_optional(&self.db.pool)
                    .await
                    .map_err(|e| e.to_string())?;
            let installed = enabled.is_some();
            out.push(PluginInfo {
                id: m.id.clone(),
                name: if m.name.is_empty() {
                    m.id.clone()
                } else {
                    m.name.clone()
                },
                version: m.version.clone(),
                kind: format!("{:?}", m.kind).to_lowercase(),
                description: m.description.clone(),
                author: m.author.clone(),
                enabled: enabled.unwrap_or(0) == 1,
                path: path.to_string_lossy().to_string(),
                permissions: m.permissions.clone(),
                api_version: m.api_version,
                error: err.or(if installed {
                    None
                } else {
                    Some("not installed".into())
                }),
            });
        }
        Ok(out)
    }
}
