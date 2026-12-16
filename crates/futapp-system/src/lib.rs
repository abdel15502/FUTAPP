//! FUTAPP system services: hardware metrics, processes, installed apps, startup items.

pub mod apps;
pub mod cleaner;
pub mod monitor;
pub mod startup;

pub use apps::{list_installed_apps, recent_launches, uninstall_app, InstalledApp, RecentApp};
pub use cleaner::{clean_selected, scan_temp_files, TempFileReport};
pub use monitor::{CpuInfo, NetIfaceInfo, ProcessInfo, SystemMonitor, SystemSnapshot};
pub use startup::{list_startup_items, set_startup_enabled, StartupItem};
