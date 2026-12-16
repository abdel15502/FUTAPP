//! Live system monitoring built on sysinfo.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::RwLock;
use serde::Serialize;
use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System,
};

#[derive(Debug, Clone, Serialize)]
pub struct CpuInfo {
    pub model: String,
    /// Logical processors reported by the OS.
    pub cores: usize,
    /// Current frequency in MHz; None when the platform does not report it.
    pub freq_mhz: Option<u64>,
    pub usage_percent: f32,
    pub per_core: Vec<f32>,
}

/// Per-interface network counters (cumulative bytes).
#[derive(Debug, Clone, Serialize)]
pub struct NetIfaceInfo {
    pub name: String,
    pub received: u64,
    pub transmitted: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub exe_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemSnapshot {
    pub cpu: CpuInfo,
    pub total_ram: u64,
    pub used_ram: u64,
    pub uptime_seconds: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub processes: Vec<ProcessInfo>,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
    pub net_ifaces: Vec<NetIfaceInfo>,
    pub disks: Vec<DiskUsage>,
    pub battery_percent: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskUsage {
    pub mount: String,
    pub name: String,
    pub total: u64,
    pub used: u64,
    pub free: u64,
    pub read_bytes: u64,
    pub write_bytes: u64,
}

/// Owns sysinfo handles refreshed on demand. Call from a single background task.
pub struct SystemMonitor {
    sys: RwLock<System>,
    disks: RwLock<Disks>,
    networks: RwLock<Networks>,
}

impl SystemMonitor {
    pub fn new() -> Arc<Self> {
        let mut sys = System::new_with_specifics(RefreshKind::everything());
        sys.refresh_cpu_specifics(CpuRefreshKind::everything());
        // Prime CPU counters.
        std::thread::sleep(Duration::from_millis(200));
        sys.refresh_cpu_specifics(CpuRefreshKind::everything());
        Arc::new(Self {
            sys: RwLock::new(sys),
            disks: RwLock::new(Disks::new_with_refreshed_list()),
            networks: RwLock::new(Networks::new_with_refreshed_list()),
        })
    }

    /// Refreshes and returns a snapshot. Blocking; call off the UI thread.
    pub fn snapshot(&self, include_processes: bool) -> SystemSnapshot {
        let mut sys = self.sys.write();
        sys.refresh_specifics(
            RefreshKind::new()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        if include_processes {
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::everything(),
            );
        }

        let global_cpu = sys.global_cpu_usage();
        let per_core: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        let cpu_model = sys
            .cpus()
            .first()
            .map(|c| c.brand().to_string())
            .unwrap_or_else(|| "Unknown CPU".into());

        let mut processes = Vec::new();
        if include_processes {
            let mut procs: Vec<ProcessInfo> = sys
                .processes()
                .values()
                .map(|p| ProcessInfo {
                    pid: p.pid().as_u32(),
                    name: p.name().to_string_lossy().to_string(),
                    cpu_percent: p.cpu_usage(),
                    memory_bytes: p.memory(),
                    exe_path: p.exe().map(|e| e.to_string_lossy().to_string()),
                })
                .collect();
            procs.sort_by_key(|p| std::cmp::Reverse(p.memory_bytes));
            procs.truncate(200);
            processes = procs;
        }

        // Network totals.
        {
            let mut nets = self.networks.write();
            nets.refresh();
        }
        let mut rx = 0u64;
        let mut tx = 0u64;
        let mut ifaces = Vec::new();
        for (name, data) in self.networks.read().list() {
            rx += data.received();
            tx += data.transmitted();
            ifaces.push(NetIfaceInfo {
                name: name.to_string(),
                received: data.received(),
                transmitted: data.transmitted(),
            });
        }

        let disks = {
            let mut d = self.disks.write();
            d.refresh();
            d.list()
                .iter()
                .map(|d| DiskUsage {
                    mount: d.mount_point().to_string_lossy().to_string(),
                    name: d.name().to_string_lossy().to_string(),
                    total: d.total_space(),
                    used: d.total_space().saturating_sub(d.available_space()),
                    free: d.available_space(),
                    // sysinfo 0.32 no longer exposes per-disk I/O counters.
                    read_bytes: 0,
                    write_bytes: 0,
                })
                .collect()
        };

        SystemSnapshot {
            cpu: CpuInfo {
                model: cpu_model,
                cores: sys.cpus().len(),
                freq_mhz: sys.cpus().first().map(|c| c.frequency()).filter(|f| *f > 0),
                usage_percent: global_cpu,
                per_core,
            },
            total_ram: sys.total_memory(),
            used_ram: sys.used_memory(),
            uptime_seconds: System::uptime(),
            swap_total: sys.total_swap(),
            swap_used: sys.used_swap(),
            processes,
            net_rx_bytes: rx,
            net_tx_bytes: tx,
            net_ifaces: ifaces,
            disks,
            battery_percent: None, // Populated via Windows API when available.
        }
    }
}
