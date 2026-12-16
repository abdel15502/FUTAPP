//! Capability-based permission model for plugins.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    ReadFiles,
    WriteFiles,
    NetworkAccess,
    SpawnProcesses,
    ClipboardAccess,
    SystemInfo,
    Notifications,
}

impl Permission {
    pub fn as_str(&self) -> &'static str {
        match self {
            Permission::ReadFiles => "read_files",
            Permission::WriteFiles => "write_files",
            Permission::NetworkAccess => "network_access",
            Permission::SpawnProcesses => "spawn_processes",
            Permission::ClipboardAccess => "clipboard_access",
            Permission::SystemInfo => "system_info",
            Permission::Notifications => "notifications",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "read_files" => Permission::ReadFiles,
            "write_files" => Permission::WriteFiles,
            "network_access" => Permission::NetworkAccess,
            "spawn_processes" => Permission::SpawnProcesses,
            "clipboard_access" => Permission::ClipboardAccess,
            "system_info" => Permission::SystemInfo,
            "notifications" => Permission::Notifications,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PermissionSet {
    pub granted: Vec<Permission>,
}

impl PermissionSet {
    pub fn allows(&self, p: Permission) -> bool {
        self.granted.contains(&p)
    }

    pub fn grant(&mut self, p: Permission) {
        if !self.granted.contains(&p) {
            self.granted.push(p);
        }
    }

    pub fn revoke(&mut self, p: Permission) {
        self.granted.retain(|x| *x != p);
    }

    pub fn from_strings(strings: &[String]) -> Self {
        Self {
            granted: strings
                .iter()
                .filter_map(|s| Permission::parse(s))
                .collect(),
        }
    }
}
