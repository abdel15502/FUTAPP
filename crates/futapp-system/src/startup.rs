//! Startup application management via Run registry keys.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub enabled: bool,
    pub source: String, // "HKCU" or "HKLM"
}

#[cfg(windows)]
fn run_keys() -> Vec<(&'static str, &'static str)> {
    vec![
        ("HKCU", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"),
        ("HKLM", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"),
        (
            "HKLM32",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
        ),
    ]
}

#[cfg(not(windows))]
fn run_keys() -> Vec<(&'static str, &'static str)> {
    Vec::new()
}

#[cfg(windows)]
fn open_run_key(hive: &str, path: &str) -> Option<windows_registry::Key> {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    let root = match hive {
        "HKLM" | "HKLM32" => LOCAL_MACHINE,
        "HKCU" => CURRENT_USER,
        _ => return None,
    };
    root.open(path).ok()
}

#[cfg(not(windows))]
fn open_run_key(_hive: &str, _path: &str) -> Option<()> {
    None
}

pub fn list_startup_items() -> Vec<StartupItem> {
    #[cfg(windows)]
    {
        let mut items = Vec::new();
        for (hive, path) in run_keys() {
            let Some(key) = open_run_key(hive, path) else {
                continue;
            };
            if let Ok(values) = key.values() {
                for (name, value) in values {
                    // Registry values here are REG_SZ/REG_EXPAND_SZ command lines.
                    let command = String::from_utf16_lossy(value.as_wide())
                        .trim_end_matches('\0')
                        .to_string();
                    // Disabled entries often have a "Disabled" prefix or a companion
                    // "StartupApproved" key; we report enabled = true unless the name
                    // starts with a known disable marker.
                    let enabled = !name.starts_with("disabled_");
                    items.push(StartupItem {
                        name,
                        command,
                        enabled,
                        source: hive.to_string(),
                    });
                }
            }
        }
        items
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Enables/disables a startup item by renaming the registry value with a prefix marker.
/// Full StartupApproved binary handling is a documented limitation; this uses a
/// non-destructive naming convention and never deletes entries silently.
#[cfg(windows)]
pub fn set_startup_enabled(name: &str, source: &str, enabled: bool) -> anyhow::Result<()> {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    let root = match source {
        "HKCU" => CURRENT_USER,
        _ => LOCAL_MACHINE,
    };
    set_run_value(root, name, enabled)
}

#[cfg(windows)]
fn set_run_value(root: &windows_registry::Key, name: &str, enabled: bool) -> anyhow::Result<()> {
    let run_path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    let key = root.create(run_path)?;
    let target_name = if enabled {
        name.trim_start_matches("disabled_").to_string()
    } else {
        format!("disabled_{}", name.trim_start_matches("disabled_"))
    };
    if let Ok(val) = key.get_string(name) {
        key.set_string(&target_name, &val)?;
        if target_name != name {
            let _ = key.remove_value(name);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_startup_enabled(_name: &str, _source: &str, _enabled: bool) -> anyhow::Result<()> {
    anyhow::bail!("startup management is only supported on Windows")
}
