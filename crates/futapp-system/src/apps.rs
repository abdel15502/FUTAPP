//! Installed application inventory via Windows uninstall registry keys.

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct InstalledApp {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub install_date: String,
    pub install_location: String,
    pub uninstall_string: String,
    pub estimated_size_kb: u64,
    pub is_system: bool,
}

#[cfg(windows)]
fn uninstall_roots() -> Vec<(&'static str, &'static str)> {
    // (display label, registry path relative to hive root)
    vec![
        (
            "HKLM",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            "HKLM32",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            "HKCU",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ]
}

#[cfg(not(windows))]
fn uninstall_roots() -> Vec<(&'static str, &'static str)> {
    Vec::new()
}

#[cfg(windows)]
fn open_uninstall_key(hive: &str, path: &str) -> Option<windows_registry::Key> {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    let root = match hive {
        "HKLM" | "HKLM32" => LOCAL_MACHINE,
        "HKCU" => CURRENT_USER,
        _ => return None,
    };
    root.open(path).ok()
}

#[cfg(not(windows))]
fn open_uninstall_key(_hive: &str, _path: &str) -> Option<()> {
    None
}

fn read_apps_from_key(key: &windows_registry::Key, _hive_label: &str) -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    let subkeys = match key.keys() {
        Ok(k) => k,
        Err(_) => return apps,
    };
    for sub in subkeys {
        let Ok(subkey) = key.open(&sub) else { continue };
        let get = |name: &str| subkey.get_string(name).unwrap_or_default();
        let display = get("DisplayName");
        if display.trim().is_empty() {
            continue;
        }
        // Skip entries that are only upgrade codes / hidden system entries without names is handled above.
        let size_kb: u64 = subkey
            .get_u32("EstimatedSize")
            .map(|v| v as u64)
            .unwrap_or(0);
        let system_comp = subkey
            .get_u32("SystemComponent")
            .map(|v| v == 1)
            .unwrap_or(false);
        apps.push(InstalledApp {
            name: display,
            version: get("DisplayVersion"),
            publisher: get("Publisher"),
            install_date: get("InstallDate"),
            install_location: get("InstallLocation"),
            uninstall_string: get("UninstallString"),
            estimated_size_kb: size_kb,
            is_system: system_comp,
        });
    }
    apps
}

/// Lists installed applications from registry uninstall keys.
/// On non-Windows returns an empty list (honest degradation).
pub fn list_installed_apps() -> Vec<InstalledApp> {
    #[cfg(windows)]
    {
        let mut apps = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (hive, path) in uninstall_roots() {
            let Some(key) = open_uninstall_key(hive, path) else {
                continue;
            };
            for app in read_apps_from_key(&key, hive) {
                let id = format!("{}:{}:{}", hive, path, app.name);
                if seen.insert(id) {
                    apps.push(app);
                }
            }
        }
        apps.sort_by_key(|a| a.name.to_lowercase());
        apps
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Returns the uninstall command string for user confirmation. Never executes it.
pub fn uninstall_app(app: &InstalledApp) -> String {
    app.uninstall_string.clone()
}

/// Returns the install location path, if known.
pub fn open_install_location(app: &InstalledApp) -> Option<PathBuf> {
    if app.install_location.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(&app.install_location))
    }
}

/// A recently launched application recovered from Windows UserAssist data.
#[derive(Debug, Clone, Serialize)]
pub struct RecentApp {
    /// Display name (decoded program name or file name).
    pub name: String,
    /// Absolute exe path when the entry recorded one.
    pub exe_path: Option<String>,
    /// `shell:AppsFolder\<AUMID>` launch target for packaged apps.
    pub app_id: Option<String>,
    /// Last run time as unix seconds, when parseable.
    pub last_run_unix: Option<i64>,
    /// Number of recorded launches.
    pub run_count: u32,
}

fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char,
            'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char,
            _ => c,
        })
        .collect()
}

/// Reads HKCU\...\Explorer\UserAssist\*\Count entries. These are ROT13-encoded
/// program identifiers with a binary blob containing run count and last-run
/// FILETIME. Returns the most recently used entries. Honest degradation: an
/// empty vec when the key is absent or unreadable.
#[cfg(windows)]
pub fn recent_launches() -> Vec<RecentApp> {
    use windows_registry::CURRENT_USER;

    const FILETIME_UNIX_EPOCH_DIFF: i64 = 11_644_473_600_000_000; // 100ns units

    let mut out: Vec<RecentApp> = Vec::new();
    let Ok(ua) =
        CURRENT_USER.open(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\UserAssist")
    else {
        return out;
    };
    let Ok(counters) = ua.keys() else { return out };
    for guid in counters {
        let Ok(gkey) = ua.open(&guid) else { continue };
        let Ok(count_key) = gkey.open("Count") else {
            continue;
        };
        let Ok(values) = count_key.values() else {
            continue;
        };
        for (raw_name, value) in values {
            let name = rot13(&raw_name);
            // Skip Explorer-internal telemetry entries.
            if name.starts_with("UEME") || name.is_empty() {
                continue;
            }
            let bytes: &[u8] = value.as_ref();
            if bytes.len() < 64 {
                continue;
            }
            let run_count = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            let ft = u64::from_le_bytes(bytes[60..68].try_into().unwrap_or([0; 8]));
            let last_run_unix = if ft > FILETIME_UNIX_EPOCH_DIFF as u64 {
                Some((ft as i64 - FILETIME_UNIX_EPOCH_DIFF) / 10_000_000)
            } else {
                None
            };

            // Classify the decoded identifier.
            let lower = name.to_lowercase();
            let is_app_id = name.contains('!');
            let looks_like_exe = lower.ends_with(".exe") || lower.contains(".exe ");
            let path_like = looks_like_exe
                && (name.contains('\\') || name.contains('/'))
                && name
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic())
                    .unwrap_or(false)
                && name.chars().nth(1) == Some(':');
            if !is_app_id && !looks_like_exe {
                continue;
            }

            let exe_path = if path_like { Some(name.clone()) } else { None };
            let display = if is_app_id {
                name.split('!').next().unwrap_or(&name).to_string()
            } else {
                Path::new(&name)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| name.clone())
            };
            out.push(RecentApp {
                name: display,
                exe_path,
                app_id: if is_app_id { Some(name.clone()) } else { None },
                last_run_unix,
                run_count,
            });
        }
    }
    out.sort_by(|a, b| {
        b.last_run_unix
            .unwrap_or(0)
            .cmp(&a.last_run_unix.unwrap_or(0))
            .then(b.run_count.cmp(&a.run_count))
    });
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out.truncate(25);
    out
}

#[cfg(not(windows))]
pub fn recent_launches() -> Vec<RecentApp> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::rot13;

    #[test]
    fn rot13_roundtrip() {
        assert_eq!(rot13("Uryyb"), "Hello");
        assert_eq!(rot13("Hello"), "Uryyb");
        assert_eq!(rot13("a1!"), "n1!");
        assert_eq!(rot13(&rot13("Test123")), "Test123");
    }
}
