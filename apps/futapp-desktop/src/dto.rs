//! Plain data transfer objects sent from the backend thread to the UI thread.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RowDto {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub icon: String,
    pub kind: String,
    pub size: String,
    pub modified: String,
    pub path: String,
}

impl RowDto {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: String::new(),
            icon: "•".into(),
            kind: "info".into(),
            size: String::new(),
            modified: String::new(),
            path: String::new(),
        }
    }

    pub fn id(mut self, i: impl Into<String>) -> Self {
        self.id = i.into();
        self
    }
    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = d.into();
        self
    }
    pub fn icon(mut self, i: impl Into<String>) -> Self {
        self.icon = i.into();
        self
    }
    pub fn kind(mut self, k: impl Into<String>) -> Self {
        self.kind = k.into();
        self
    }
    pub fn size(mut self, s: impl Into<String>) -> Self {
        self.size = s.into();
        self
    }
    pub fn modified(mut self, m: impl Into<String>) -> Self {
        self.modified = m.into();
        self
    }
    pub fn path(mut self, p: impl Into<String>) -> Self {
        self.path = p.into();
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatDto {
    pub label: String,
    pub value: String,
}

/// Drive card data for the dashboard and Drives center.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveDto {
    pub id: String,
    pub letter: String,
    pub label: String,
    pub kind: String,
    pub bus: String,
    pub filesystem: String,
    pub serial: String,
    pub total: String,
    pub used: String,
    pub free: String,
    pub pct: f32,
    pub pct_text: String,
    pub low: bool,
    pub removable: bool,
}

/// Messages sent backend → UI.
#[derive(Debug)]
pub enum UiMsg {
    Rows(&'static str, Vec<RowDto>),
    Stat(&'static str, Vec<StatDto>),
    Drives(&'static str, Vec<DriveDto>),
    Floats(&'static str, Vec<f32>),
    Text(&'static str, String),
    Float(&'static str, f32),
    Bool(&'static str, bool),
    ImageTo(&'static str, u32, u32, Vec<u8>),
    Status(String),
    Fullscreen(bool),
    FullscreenToggle,
    Quit,
}

/// Commands sent UI → backend.
#[derive(Debug)]
pub enum Cmd {
    Raw(String),
}
