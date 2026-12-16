//! Plugin manifest format (plugin.toml).

use serde::{Deserialize, Serialize};

use crate::{PluginError, CURRENT_API_VERSION};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginKind {
    Tool,
    FileHandler,
    MediaIntegration,
    ImageExtension,
    CloudProvider,
    SearchProvider,
    Theme,
    DashboardWidget,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub kind: PluginKind,
    pub description: String,
    pub author: String,
    pub homepage: Option<String>,
    /// Executable entry point relative to the plugin dir.
    pub entrypoint: String,
    /// Requested capabilities (permissions).
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Optional theme file for Theme plugins.
    pub theme_file: Option<String>,
    /// Minimum FUTAPP version required.
    pub min_app_version: Option<String>,
}

impl PluginManifest {
    pub fn parse(toml_text: &str) -> Result<Self, PluginError> {
        let m: PluginManifest =
            toml::from_str(toml_text).map_err(|e| PluginError::Manifest(e.to_string()))?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<(), PluginError> {
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(PluginError::Invalid("bad plugin id".into()));
        }
        if self.entrypoint.is_empty() || self.entrypoint.contains("..") {
            return Err(PluginError::Invalid("bad entrypoint".into()));
        }
        if self.api_version > crate::MAX_API_VERSION {
            return Err(PluginError::Incompatible {
                found: self.api_version,
                required: CURRENT_API_VERSION,
            });
        }
        Ok(())
    }
}
