//! FUTAPP configuration: TOML-backed settings with defaults and persistence.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum ThemeMode {
    Dark,
    Light,
    #[default]
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum Language {
    #[default]
    English,
    French,
    Arabic,
}

impl Language {
    pub fn code(&self) -> &'static str {
        match self {
            Language::English => "en",
            Language::French => "fr",
            Language::Arabic => "ar",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSettings {
    pub theme: ThemeMode,
    pub language: Language,
    pub accent_color: String,
    pub sidebar_collapsed: bool,
    pub sidebar_width: f32,
    pub ui_density: f32,
    pub font_family: String,
    pub font_size: f32,
    pub custom_themes: Vec<String>,
    pub visible_modules: HashMap<String, bool>,
}

impl Default for UiSettings {
    fn default() -> Self {
        let mut visible = HashMap::new();
        for m in MODULE_IDS {
            visible.insert(m.to_string(), true);
        }
        Self {
            theme: ThemeMode::System,
            language: Language::English,
            accent_color: "#6e6bff".into(),
            sidebar_collapsed: false,
            sidebar_width: 240.0,
            ui_density: 1.0,
            font_family: "Segoe UI".into(),
            font_size: 14.0,
            custom_themes: Vec::new(),
            visible_modules: visible,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacySettings {
    pub clipboard_monitoring: bool,
    pub recent_items_limit: u32,
    pub index_user_files: bool,
    pub telemetry: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            clipboard_monitoring: false,
            recent_items_limit: 100,
            index_user_files: true,
            telemetry: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadSettings {
    pub default_dir: String,
    pub max_concurrent: u32,
    pub auto_resume: bool,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            default_dir: String::new(), // empty = data_dir/downloads
            max_concurrent: 3,
            auto_resume: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GeneralSettings {
    #[serde(default)]
    pub run_at_startup: bool,
}

/// File manager view preferences (persisted).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSettings {
    /// list | icons | details | grid | gallery
    pub view_mode: String,
    /// compact | comfortable | large
    pub density: String,
    /// 0.8 .. 1.4 icon/text scale multiplier
    pub icon_scale: f32,
}

impl Default for FileSettings {
    fn default() -> Self {
        Self {
            view_mode: "list".into(),
            density: "comfortable".into(),
            icon_scale: 1.0,
        }
    }
}

/// Drives center notification preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveSettings {
    /// Warn when a drive's used space exceeds this percent.
    pub low_space_pct: u32,
    pub notify_low_space: bool,
    pub notify_new_drive: bool,
    pub notify_disconnect: bool,
    pub notify_scan_done: bool,
}

impl Default for DriveSettings {
    fn default() -> Self {
        Self {
            low_space_pct: 90,
            notify_low_space: true,
            notify_new_drive: true,
            notify_disconnect: true,
            notify_scan_done: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub ui: UiSettings,
    pub privacy: PrivacySettings,
    pub downloads: DownloadSettings,
    #[serde(default)]
    pub general: GeneralSettings,
    #[serde(default)]
    pub files: FileSettings,
    #[serde(default)]
    pub drives: DriveSettings,
    pub first_run: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ui: UiSettings::default(),
            privacy: PrivacySettings::default(),
            downloads: DownloadSettings::default(),
            general: GeneralSettings::default(),
            files: FileSettings::default(),
            drives: DriveSettings::default(),
            first_run: true,
        }
    }
}

/// All module identifiers used for visibility settings.
pub const MODULE_IDS: &[&str] = &[
    "home",
    "files",
    "images",
    "image-editor",
    "music",
    "videos",
    "storage",
    "drives",
    "duplicates",
    "system",
    "applications",
    "cleaner",
    "archives",
    "documents",
    "screenshots",
    "clipboard",
    "downloads",
    "converter",
    "fonts",
    "network",
    "plugins",
    "settings",
];

#[derive(Clone)]
pub struct Config {
    inner: Arc<RwLock<AppConfig>>,
    path: PathBuf,
}

impl Config {
    pub fn load(path: PathBuf) -> Self {
        let cfg = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<AppConfig>(&text).unwrap_or_else(|e| {
                tracing::warn!("config parse failed ({}), using defaults", e);
                AppConfig::default()
            }),
            Err(_) => AppConfig::default(),
        };
        Self {
            inner: Arc::new(RwLock::new(cfg)),
            path,
        }
    }

    pub fn get(&self) -> AppConfig {
        self.inner.read().clone()
    }

    pub fn update(&self, f: impl FnOnce(&mut AppConfig)) {
        f(&mut self.inner.write());
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let cfg = self.inner.read().clone();
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(&cfg)?;
        // Write atomically: temp file then rename.
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}
