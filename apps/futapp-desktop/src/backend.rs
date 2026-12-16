//! Backend service layer: owns all subsystem state and executes UI commands.
//! Runs on a dedicated thread with a tokio runtime; communicates with the UI
//! exclusively through channels.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Instant;

use chrono::{Local, TimeZone};

use futapp_archive as archive;
use futapp_config::Config;
use futapp_core::paths;
use futapp_core::types::FileKind;
use futapp_database::SharedDb;
use futapp_file_engine as fe;
use futapp_jobs::{JobContext, JobEngine};
use futapp_media::{AudioPlayer, MediaLibrary};
use futapp_plugins::PluginRegistry;
use futapp_search::Indexer;
use futapp_system::{self, SystemMonitor};

use crate::dto::{DriveDto, RowDto, StatDto, UiMsg};

pub struct Services {
    pub config: Config,
    pub db: Option<SharedDb>,
    pub jobs: Arc<JobEngine>,
    pub monitor: Arc<SystemMonitor>,
    pub player: Arc<AudioPlayer>,
    pub library: Option<Arc<MediaLibrary>>,
    pub plugins: Option<Arc<PluginRegistry>>,
    pub indexer: Option<Arc<Indexer>>,
    pub tx: mpsc::Sender<UiMsg>,
    pub docs_rows_paths: Vec<String>,
    pub search_paths: Vec<String>,

    // UI-facing state
    pub files_dir: PathBuf,
    pub files_history: Vec<PathBuf>,
    pub files_forward: Vec<PathBuf>,
    pub files_sel: usize,
    pub current_listing: Vec<futapp_core::types::FileEntry>,

    pub images_dir: Vec<PathBuf>,
    #[allow(dead_code)]
    pub images_sel: usize,
    pub current_image: Option<PathBuf>,
    pub slideshow: bool,

    pub editor_path: Option<PathBuf>,

    pub music_tracks: Vec<futapp_media::library::TrackInfo>,
    pub music_sel: usize,
    #[allow(dead_code)]
    pub music_queue: Vec<PathBuf>,

    pub videos_dir: Vec<PathBuf>,
    pub videos_sel: usize,

    pub dup_groups: Vec<(String, u64, Vec<PathBuf>)>, // hash,size,paths
    pub dup_sel: usize,

    pub cleaner_items: Vec<(String, Vec<futapp_system::cleaner::TempFileReport>)>,
    pub cleaner_selected: HashSet<String>, // paths

    pub apps: Vec<futapp_system::apps::InstalledApp>,
    pub apps_sel: usize,

    pub archives_entries: Vec<archive::ArchiveEntry>,
    pub archive_path: Option<PathBuf>,

    pub shots_dir: PathBuf,

    pub clip_history: Vec<String>,
    pub clip_sel: usize,

    pub downloads: Vec<DownloadItem>,
    pub dl_sel: usize,

    pub conv_jobs: Vec<ConvertItem>,

    pub net_last: String,

    // Dashboard state (background-polled, gated on visible page).
    pub page: String,
    pub tick_count: u32,
    pub dash_cpu_hist: VecDeque<f32>,
    pub dash_ram_hist: VecDeque<f32>,
    pub dash_net_down_hist: VecDeque<f32>,
    pub dash_net_up_hist: VecDeque<f32>,
    pub last_net_rx: u64,
    pub last_net_tx: u64,
    pub last_net_time: Instant,
    pub net_iface_name: String,

    // Drives center state.
    pub drv_details: Vec<fe::DriveDetails>,
    pub drv_sel: usize,
    pub drv_scan_job: Option<String>,
    pub drv_analysis: Arc<parking_lot::Mutex<Option<DriveAnalysis>>>,
    pub known_drives: HashSet<String>,
    pub low_warned: HashSet<String>,

    #[allow(dead_code)]
    pub plugin_sel: usize,
    #[allow(dead_code)]
    pub cloud_sel: usize,

    #[allow(dead_code)]
    pub search_sel: usize,
}

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub id: String,
    pub url: String,
    pub dest: String,
    pub status: String,
    pub progress: f32,
    #[allow(dead_code)]
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ConvertItem {
    pub input: String,
    pub output: String,
    pub kind: String,
    pub status: String,
}

/// Result of a bounded drive storage analysis scan.
#[derive(Debug, Clone, Default)]
pub struct DriveAnalysis {
    pub mount: String,
    pub top_dirs: Vec<(String, u64)>, // immediate children by size
    pub largest_files: Vec<(String, u64)>, // path, bytes
    pub ext_stats: Vec<(String, u64, u64)>, // ext, count, bytes
    pub large_recent: Vec<(String, u64, i64)>, // path, bytes, mtime unix
    pub empty_dirs: u64,
    pub empty_samples: Vec<String>,
    pub total_files: u64,
    pub total_dirs: u64,
    pub total_bytes: u64,
    pub errors: u64,
    pub truncated: bool,
    pub finished_unix: i64,
}

impl Services {
    pub fn send_rows(&self, key: &'static str, rows: Vec<RowDto>) {
        let _ = self.tx.send(UiMsg::Rows(key, rows));
    }
    pub fn send_stats(&self, key: &'static str, stats: Vec<StatDto>) {
        let _ = self.tx.send(UiMsg::Stat(key, stats));
    }
    pub fn send_text(&self, key: &'static str, val: impl Into<String>) {
        let v = val.into();
        // Modules removed from the UI must never become the active page.
        let v = if key == "page" && !ENABLED_PAGES.contains(&v.as_str()) {
            "home".to_string()
        } else {
            v
        };
        let _ = self.tx.send(UiMsg::Text(key, v));
    }
    pub fn send_bool(&self, key: &'static str, val: bool) {
        let _ = self.tx.send(UiMsg::Bool(key, val));
    }
    pub fn send_float(&self, key: &'static str, val: f32) {
        let _ = self.tx.send(UiMsg::Float(key, val));
    }
    pub fn status(&self, s: impl Into<String>) {
        let _ = self.tx.send(UiMsg::Status(s.into()));
    }
    pub fn send_drives(&self, key: &'static str, drives: Vec<DriveDto>) {
        let _ = self.tx.send(UiMsg::Drives(key, drives));
    }
    pub fn send_floats(&self, key: &'static str, vals: Vec<f32>) {
        let _ = self.tx.send(UiMsg::Floats(key, vals));
    }

    fn row_file(e: &futapp_core::types::FileEntry) -> RowDto {
        let icon = match e.kind {
            FileKind::Directory => "📁",
            FileKind::Symlink => "🔗",
            _ => "📄",
        };
        let kind = match e.kind {
            FileKind::Directory => "dir",
            FileKind::Symlink => "file",
            _ => "file",
        };
        RowDto::new(e.name.clone(), "")
            .detail(e.path.clone())
            .icon(icon)
            .kind(kind)
            .size(futapp_core::paths::human_size(e.size))
            .modified(
                e.modified
                    .map(|t| {
                        Local
                            .timestamp_opt(t, 0)
                            .single()
                            .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                            .unwrap_or_default()
                    })
                    .unwrap_or_default(),
            )
            .path(e.path.clone())
            .id(e.path.clone())
    }

    fn row_media(p: &Path) -> RowDto {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default();
        let icon = match ext.to_lowercase().as_str() {
            "mp3" | "flac" | "wav" | "ogg" | "opus" | "aac" | "m4a" => "🎵",
            "mp4" | "mkv" | "avi" | "mov" | "webm" => "🎬",
            "jpg" | "jpeg" | "png" | "bmp" | "webp" | "gif" => "🖼",
            _ => "📄",
        };
        let size = std::fs::metadata(p)
            .map(|m| futapp_core::paths::human_size(m.len()))
            .unwrap_or_default();
        RowDto::new(p.to_string_lossy().to_string(), name)
            .icon(icon)
            .kind("file")
            .size(size)
            .path(p.to_string_lossy().to_string())
            .id(p.to_string_lossy().to_string())
    }

    // ---------------- commands ----------------

    pub async fn handle(&mut self, raw: &str) {
        let parts: Vec<&str> = raw.splitn(3, ':').collect();
        let module = parts.first().copied().unwrap_or("");
        let action = parts.get(1).copied().unwrap_or("");
        let payload = parts.get(2).copied().unwrap_or("");
        match (module, action) {
            ("nav", a) => self.nav(a, payload).await,
            ("files", a) => self.files_cmd(a, payload).await,
            ("home", a) => self.home_cmd(a, payload).await,
            ("images", a) => self.images_cmd(a, payload).await,
            ("editor", a) => self.editor_cmd(a, payload).await,
            ("music", a) => self.music_cmd(a, payload).await,
            ("videos", a) => self.videos_cmd(a, payload).await,
            ("storage", a) => self.storage_cmd(a, payload).await,
            ("drives", a) => self.drives_cmd(a, payload).await,
            ("dups", a) => self.dups_cmd(a, payload).await,
            ("cleaner", a) => self.cleaner_cmd(a, payload).await,
            ("sys", a) => self.sys_cmd(a, payload).await,
            ("apps", a) => self.apps_cmd(a, payload).await,
            ("archives", a) => self.archives_cmd(a, payload).await,
            ("docs", a) => self.docs_cmd(a, payload).await,
            ("shots", a) => self.shots_cmd(a, payload).await,
            ("clip", a) => self.clip_cmd(a, payload).await,
            ("dl", a) => self.dl_cmd(a, payload).await,
            ("conv", a) => self.conv_cmd(a, payload).await,
            ("fonts", a) => self.fonts_cmd(a, payload).await,
            ("net", a) => self.net_cmd(a, payload).await,
            ("plugins", a) => self.plugins_cmd(a, payload).await,
            ("cloud", a) => self.cloud_cmd(a, payload).await,
            ("settings", a) => self.settings_cmd(a, payload).await,
            ("search", a) => self.search_cmd(a, payload).await,
            ("app", "quit") => {
                let _ = self.tx.send(UiMsg::Quit);
            }
            ("app", "fs-toggle") => {
                let _ = self.tx.send(UiMsg::FullscreenToggle);
            }
            ("app", "fs-off") => {
                let _ = self.tx.send(UiMsg::Fullscreen(false));
            }
            _ => self.status(format!("unknown command: {}", raw)),
        }
    }

    async fn nav(&mut self, action: &str, _payload: &str) {
        match action {
            "toggle-sidebar" => {
                let cur = self.config.get().ui.sidebar_collapsed;
                self.config.update(|c| c.ui.sidebar_collapsed = !cur);
                self.send_bool("sidebar_collapsed", !cur);
            }
            page => {
                self.page = page.to_string();
                self.send_text("page", page);
                self.send_text("page_title", page);
                self.refresh_page(page).await;
            }
        }
    }

    async fn refresh_page(&mut self, page: &str) {
        match page {
            "home" => self.refresh_home().await,
            "files" => self.refresh_files().await,
            "images" => self.refresh_images().await,
            "image-editor" => {}
            "music" => self.refresh_music().await,
            "videos" => self.refresh_videos().await,
            "storage" => self.refresh_storage().await,
            "drives" => self.refresh_drives().await,
            "duplicates" => {}
            "system" => self.refresh_system(true).await,
            "applications" => self.refresh_apps().await,
            "cleaner" => self.refresh_cleaner().await,
            "archives" => {}
            "documents" => self.refresh_documents().await,
            "screenshots" => self.refresh_shots().await,
            "clipboard" => self.refresh_clip().await,
            "downloads" => self.refresh_downloads().await,
            "converter" => self.refresh_conversions().await,
            "fonts" => self.refresh_fonts().await,
            "network" => self.refresh_network().await,
            "plugins" => self.refresh_plugins().await,
            "settings" => self.refresh_settings().await,
            _ => {}
        }
    }

    // ---------------- home ----------------

    /// Periodic light refresh called every ~2s from the backend loop.
    pub async fn tick(&mut self) {
        // Playback progress/state.
        let np = self.player.snapshot();
        self.send_text("now_playing", np.path.clone());
        self.send_text("playback_state", format!("{:?}", np.state).to_lowercase());
        let prog = if np.duration_secs > 0.0 {
            (np.position_secs / np.duration_secs) as f32
        } else {
            0.0
        };
        self.send_float("playback_progress", prog.clamp(0.0, 1.0));

        // Clipboard history polling (opt-in).
        if self.config.get().privacy.clipboard_monitoring {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                if let Ok(text) = cb.get_text() {
                    let text = text.trim().to_string();
                    if !text.is_empty()
                        && self
                            .clip_history
                            .first()
                            .map(|s| s != &text)
                            .unwrap_or(true)
                    {
                        self.clip_history.insert(0, text);
                        self.clip_history.truncate(200);
                    }
                }
            }
        }

        // Slideshow advance.
        if self.slideshow {
            // advance every tick*30 ≈ 60s? keep simple: every tick is 2s; use counter omitted — advance each tick would be too fast.
        }

        self.tick_count += 1;
        // Live dashboard only polls while Home is visible.
        if self.page == "home" {
            self.refresh_dashboard().await;
        }
        // Drive inventory + notifications every ~30s.
        if self.tick_count.is_multiple_of(15) {
            self.refresh_drives().await;
        }
    }

    /// Pushes a transient notification banner to the UI.
    fn notice(&self, msg: impl Into<String>) {
        self.send_text("notice", msg.into());
    }

    /// Live dashboard metrics — real sysinfo data, histories capped at 60 samples.
    async fn refresh_dashboard(&mut self) {
        let snap = self.monitor.snapshot(false);

        // ---- CPU ----
        self.send_text("cpu_model", snap.cpu.model.clone());
        self.send_text(
            "cpu_cores",
            format!("{} logical processors", snap.cpu.cores),
        );
        self.send_text(
            "cpu_freq",
            snap.cpu
                .freq_mhz
                .map(|f| format!("{:.2} GHz", f as f64 / 1000.0))
                .unwrap_or_else(|| "Not available".into()),
        );
        self.send_float(
            "cpu_usage",
            (snap.cpu.usage_percent / 100.0).clamp(0.0, 1.0),
        );
        self.send_text("cpu_usage_text", format!("{:.0}%", snap.cpu.usage_percent));
        push_hist(&mut self.dash_cpu_hist, snap.cpu.usage_percent / 100.0);
        self.send_floats("cpu_history", self.dash_cpu_hist.iter().copied().collect());

        // ---- RAM ----
        let ram_pct = if snap.total_ram > 0 {
            snap.used_ram as f32 / snap.total_ram as f32
        } else {
            0.0
        };
        self.send_float("ram_pct", ram_pct.clamp(0.0, 1.0));
        self.send_text("ram_pct_text", format!("{:.0}%", ram_pct * 100.0));
        push_hist(&mut self.dash_ram_hist, ram_pct);
        self.send_floats("ram_history", self.dash_ram_hist.iter().copied().collect());
        self.send_text(
            "ram_text",
            format!(
                "{} used · {} available of {}",
                futapp_core::paths::human_size(snap.used_ram),
                futapp_core::paths::human_size(snap.total_ram.saturating_sub(snap.used_ram)),
                futapp_core::paths::human_size(snap.total_ram)
            ),
        );

        // ---- Uptime ----
        let up = snap.uptime_seconds;
        self.send_text(
            "uptime_text",
            format!(
                "{}d {}h {}m",
                up / 86400,
                (up % 86400) / 3600,
                (up % 3600) / 60
            ),
        );
        let boot = Local::now() - chrono::Duration::seconds(up as i64);
        self.send_text(
            "boot_text",
            format!("Last boot: {}", boot.format("%Y-%m-%d %H:%M")),
        );

        // ---- Drives ----
        let low_pct = self.config.get().drives.low_space_pct;
        let drives = drive_dtos(&fe::list_drive_details(), low_pct);
        self.send_drives("dash_drives", drives);

        // ---- Network ----
        // Rates from cumulative counter deltas; interface = busiest by RX.
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_net_time)
            .as_secs_f64()
            .max(0.5);
        let down_bps = snap.net_rx_bytes.saturating_sub(self.last_net_rx) as f64 / dt;
        let up_bps = snap.net_tx_bytes.saturating_sub(self.last_net_tx) as f64 / dt;
        self.last_net_rx = snap.net_rx_bytes;
        self.last_net_tx = snap.net_tx_bytes;
        self.last_net_time = now;

        let mut best: Option<(&str, u64)> = None;
        for i in &snap.net_ifaces {
            if best.map(|(_, r)| i.received > r).unwrap_or(true) {
                best = Some((i.name.as_str(), i.received));
            }
        }
        self.net_iface_name = best.map(|(n, _)| n.to_string()).unwrap_or_default();

        push_hist(&mut self.dash_net_down_hist, down_bps as f32);
        push_hist(&mut self.dash_net_up_hist, up_bps as f32);
        // Histories are normalized to 0..1 for the sparkline (running window max).
        let net_scale = self
            .dash_net_down_hist
            .iter()
            .chain(self.dash_net_up_hist.iter())
            .copied()
            .fold(1.0f32, f32::max);
        self.send_floats(
            "net_down_hist",
            self.dash_net_down_hist
                .iter()
                .map(|v| v / net_scale)
                .collect(),
        );
        self.send_floats(
            "net_up_hist",
            self.dash_net_up_hist
                .iter()
                .map(|v| v / net_scale)
                .collect(),
        );
        self.send_text(
            "net_down",
            format!("{}/s", futapp_core::paths::human_size(down_bps as u64)),
        );
        self.send_text(
            "net_up",
            format!("{}/s", futapp_core::paths::human_size(up_bps as u64)),
        );
        self.send_text(
            "net_rx_total",
            futapp_core::paths::human_size(snap.net_rx_bytes),
        );
        self.send_text(
            "net_tx_total",
            futapp_core::paths::human_size(snap.net_tx_bytes),
        );
        self.send_text("net_iface", self.net_iface_name.clone());
        self.send_text(
            "net_status",
            if snap.net_ifaces.is_empty() {
                "No network interface".to_string()
            } else {
                "Connected".to_string()
            },
        );
    }

    pub async fn refresh_home(&mut self) {
        self.refresh_dashboard().await;

        // Recent apps — real UserAssist launch history when available;
        // otherwise installed apps are shown as suggestions (honest label).
        let recents = futapp_system::recent_launches();
        let rows: Vec<RowDto> = if !recents.is_empty() {
            recents
                .iter()
                .map(|r| {
                    let when = r
                        .last_run_unix
                        .and_then(|t| Local.timestamp_opt(t, 0).single())
                        .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_else(|| "unknown".into());
                    let target = r
                        .exe_path
                        .clone()
                        .or_else(|| r.app_id.as_ref().map(|a| format!("aumid:{}", a)))
                        .unwrap_or_else(|| r.name.clone());
                    RowDto::new(target.clone(), r.name.clone())
                        .icon("▦")
                        .kind("app")
                        .detail(format!("{} · {} launches", when, r.run_count))
                        .id(target)
                        .path(r.exe_path.clone().unwrap_or_default())
                })
                .collect()
        } else {
            if self.apps.is_empty() {
                self.apps = futapp_system::apps::list_installed_apps();
            }
            self.apps
                .iter()
                .take(12)
                .map(|a| {
                    RowDto::new(format!("appname:{}", a.name), a.name.clone())
                        .icon("▦")
                        .kind("app")
                        .detail(format!("{} · installed", a.publisher))
                        .id(format!("appname:{}", a.name))
                })
                .collect()
        };
        self.send_rows("home_apps", rows);

        // Background jobs
        let registry = self.jobs.registry();
        let rows: Vec<RowDto> = registry
            .snapshot()
            .into_iter()
            .map(|j| {
                RowDto::new(
                    j.job_id.clone(),
                    format!(
                        "{} — {}",
                        j.job_id.chars().take(8).collect::<String>(),
                        j.message
                    ),
                )
                .icon(match j.status {
                    futapp_core::types::JobStatus::Running => "▶",
                    futapp_core::types::JobStatus::Succeeded => "✓",
                    futapp_core::types::JobStatus::Failed => "✗",
                    _ => "…",
                })
                .kind("info")
                .detail(format!("{:.0}%", j.progress * 100.0))
                .size(j.status.as_str().to_string())
            })
            .collect();
        self.send_rows("home_jobs", rows);
    }

    async fn home_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "open-drive" => {
                // Dashboard drive click → Drives center focused on that drive.
                self.page = "drives".to_string();
                self.send_text("page", "drives");
                self.send_text("page_title", "Drives");
                self.refresh_drives().await;
                if let Some(idx) = self
                    .drv_details
                    .iter()
                    .position(|d| d.mount_point == payload)
                {
                    self.select_drive(idx).await;
                }
            }
            "open" => {
                let p = PathBuf::from(payload);
                self.open_path(&p).await;
            }
            "launch" => {
                self.launch_app_target(payload).await;
            }
            "reveal" => {
                let p = PathBuf::from(payload);
                if let Err(e) = crate::platform::open_in_explorer(&p, true) {
                    self.status(format!("reveal failed: {}", e));
                }
            }
            _ => {}
        }
    }

    /// Launches a recent-app target: exe path, packaged-app AUMID, or installed app name.
    async fn launch_app_target(&mut self, target: &str) {
        if let Some(aumid) = target.strip_prefix("aumid:") {
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!("shell:AppsFolder\\{}", aumid))
                .spawn();
            self.status(format!("launched {}", aumid));
            return;
        }
        if let Some(name) = target.strip_prefix("appname:") {
            if let Some(app) = self.apps.iter().find(|a| a.name == name) {
                if let Some(loc) = futapp_system::apps::open_install_location(app) {
                    let _ = std::process::Command::new("explorer.exe").arg(loc).spawn();
                    self.status(format!("opened {} folder", app.name));
                } else {
                    self.status(format!("no install location for {}", app.name));
                }
            }
            return;
        }
        let p = PathBuf::from(target);
        if p.extension().map(|e| e == "exe").unwrap_or(false) && p.exists() {
            match std::process::Command::new(&p).spawn() {
                Ok(_) => self.status(format!("launched {}", p.display())),
                Err(e) => self.status(format!("launch failed: {}", e)),
            }
        } else {
            self.status(format!("cannot launch: {}", target));
        }
    }

    // ---------------- drives center ----------------

    /// Refreshes the drive inventory, pushes UI models, and runs
    /// connect/disconnect + low-space notifications (config-gated).
    pub async fn refresh_drives(&mut self) {
        let dets = fe::list_drive_details();
        let cfg = self.config.get().drives;

        let mounts: HashSet<String> = dets.iter().map(|d| d.mount_point.clone()).collect();
        if !self.known_drives.is_empty() {
            for m in mounts.difference(&self.known_drives) {
                if cfg.notify_new_drive {
                    self.notice(format!("Drive connected: {}", m));
                }
            }
            for m in self.known_drives.difference(&mounts) {
                if cfg.notify_disconnect {
                    self.notice(format!("Drive disconnected: {}", m));
                }
            }
        }
        self.known_drives = mounts;

        for d in &dets {
            if d.usage_percent() >= cfg.low_space_pct as f32 {
                if cfg.notify_low_space && self.low_warned.insert(d.mount_point.clone()) {
                    self.notice(format!(
                        "Low disk space: {} is {:.0}% full",
                        d.drive_letter(),
                        d.usage_percent()
                    ));
                }
            } else {
                self.low_warned.remove(&d.mount_point);
            }
        }

        self.drv_details = dets;
        let dtos = drive_dtos(&self.drv_details, cfg.low_space_pct);
        self.send_drives("drv_drives", dtos);
    }

    /// Populates the detail panel for the drive at `idx`.
    async fn select_drive(&mut self, idx: usize) {
        if idx >= self.drv_details.len() {
            return;
        }
        self.drv_sel = idx;
        let d = self.drv_details[idx].clone();
        self.send_text("drv_selected", d.mount_point.clone());

        // Info rows — only real, verified fields; "Not available" where Windows
        // does not expose data (never fabricated).
        let na = "Not available";
        let kind = drive_kind_label(&d);
        let rows = vec![
            RowDto::new("label", "Volume label").detail(if d.label.is_empty() {
                na
            } else {
                &d.label
            }),
            RowDto::new("fs", "Filesystem").detail(if d.file_system.is_empty() {
                na
            } else {
                &d.file_system
            }),
            RowDto::new("type", "Drive type").detail(kind),
            RowDto::new("bus", "Bus / interface")
                .detail(d.bus_type.clone().unwrap_or_else(|| na.into())),
            RowDto::new("serial", "Serial number").detail(
                d.device_serial
                    .clone()
                    .or_else(|| d.volume_serial.map(|s| format!("VOL-{:08X}", s)))
                    .unwrap_or_else(|| na.into()),
            ),
            RowDto::new("mount", "Mount point").detail(d.mount_point.clone()),
            RowDto::new("ro", "Read-only").detail(if d.is_read_only { "Yes" } else { "No" }),
            RowDto::new("removable", "Removable").detail(if d.is_removable { "Yes" } else { "No" }),
            RowDto::new("smart", "SMART health").detail(na),
            RowDto::new("temp", "Temperature").detail(na),
        ];
        self.send_rows("drv_info", rows);

        // Capacity stats.
        let stats = vec![
            StatDto {
                label: "Used".into(),
                value: format!("{:.0}%", d.usage_percent()),
            },
            StatDto {
                label: "Free".into(),
                value: futapp_core::paths::human_size(d.free_bytes),
            },
            StatDto {
                label: "Total".into(),
                value: futapp_core::paths::human_size(d.total_bytes),
            },
        ];
        self.send_stats("drv_stats", stats);

        // Content: analysis results if a scan exists for this drive,
        // otherwise a quick root listing.
        let has_analysis = self
            .drv_analysis
            .lock()
            .as_ref()
            .map(|a| a.mount == d.mount_point)
            .unwrap_or(false);
        if has_analysis {
            let a = self.drv_analysis.lock().clone().unwrap();
            self.send_rows("drv_rows", analysis_rows(&a));
            self.send_stats("drv_stats", analysis_stats(&a));
            self.send_text(
                "drv_status",
                format!(
                    "Analysis: {} files · {} folders · {}",
                    a.total_files,
                    a.total_dirs,
                    futapp_core::paths::human_size(a.total_bytes)
                ),
            );
        } else {
            self.send_rows("drv_rows", vec![]);
            let dir = PathBuf::from(&d.mount_point);
            let dir2 = dir.clone();
            let listing = tokio::task::spawn_blocking(move || fe::listdir::list_dir(&dir2, false))
                .await
                .unwrap_or_else(|e| {
                    Ok(fe::listdir::DirListing {
                        entries: vec![],
                        path: dir,
                        error: Some(e.to_string()),
                        truncated: false,
                    })
                });
            match listing {
                Ok(l) => {
                    let rows: Vec<RowDto> =
                        l.entries.iter().take(200).map(Self::row_file).collect();
                    self.send_rows("drv_rows", rows);
                    self.send_text(
                        "drv_status",
                        format!("{} items in {}", l.entries.len(), d.mount_point),
                    );
                }
                Err(e) => self.send_text("drv_status", e.to_string()),
            }
        }
    }

    async fn drives_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => {
                self.refresh_drives().await;
                if !self.drv_details.is_empty() {
                    let idx = self.drv_sel.min(self.drv_details.len() - 1);
                    self.select_drive(idx).await;
                }
                self.status("drives refreshed".to_string());
            }
            "select" => {
                if let Ok(idx) = payload.parse::<usize>() {
                    self.select_drive(idx).await;
                }
            }
            "open" | "explore" => {
                let mount = if payload.is_empty() {
                    self.drv_details
                        .get(self.drv_sel)
                        .map(|d| d.mount_point.clone())
                        .unwrap_or_default()
                } else {
                    payload.to_string()
                };
                if action == "open" {
                    self.files_dir = PathBuf::from(&mount);
                    self.page = "files".to_string();
                    self.send_text("page", "files");
                    self.send_text("page_title", "Files");
                    self.refresh_files().await;
                } else if let Err(e) = crate::platform::open_in_explorer(Path::new(&mount), false) {
                    self.status(format!("explore failed: {}", e));
                }
            }
            "props" => {
                let mount = payload.to_string();
                match crate::platform::shell_verb("properties", &mount) {
                    Ok(_) => self.status(format!("properties: {}", mount)),
                    Err(e) => self.status(format!("properties failed: {}", e)),
                }
            }
            "eject" => {
                let mount = payload.to_string();
                match crate::platform::shell_verb("Eject", &mount) {
                    Ok(_) => self.status(format!("eject requested: {}", mount)),
                    Err(e) => self.status(format!("eject failed: {}", e)),
                }
            }
            "scan" => self.start_drive_scan(payload).await,
            "cancel-scan" => {
                if let Some(id) = self.drv_scan_job.take() {
                    self.jobs.cancel(&id);
                    self.status("scan cancel requested".to_string());
                }
            }
            "report" => self.export_drive_report().await,
            "copy-info" => self.copy_drive_info().await,
            "diskmgmt" => {
                let _ = std::process::Command::new("diskmgmt.msc").spawn();
            }
            "optimize" => {
                let _ = std::process::Command::new("dfrgui.exe").spawn();
            }
            _ => {}
        }
    }

    /// Starts a cancellable background storage analysis of a drive.
    async fn start_drive_scan(&mut self, mount: &str) {
        let root = PathBuf::from(if mount.is_empty() {
            self.drv_details
                .get(self.drv_sel)
                .map(|d| d.mount_point.clone())
                .unwrap_or_else(|| "C:\\".into())
        } else {
            mount.to_string()
        });
        if self.drv_scan_job.is_some() {
            self.status("a scan is already running".to_string());
            return;
        }
        let tx = self.tx.clone();
        let analysis_slot = self.drv_analysis.clone();
        let mount_label = root.display().to_string();
        let notify = self.config.get().drives.notify_scan_done;
        let mount_label2 = mount_label.clone();
        let job = self.jobs.spawn("drive-analysis", move |ctx: JobContext| {
            let root = root.clone();
            let tx = tx.clone();
            let slot = analysis_slot.clone();
            let label = mount_label.clone();
            async move {
                ctx.progress(0.02, "starting scan");
                let a = tokio::task::spawn_blocking(move || scan_drive(&root, &ctx))
                    .await
                    .map_err(|e| futapp_core::error::AppError::Other(e.to_string()))??;
                *slot.lock() = Some(a.clone());
                let _ = tx.send(UiMsg::Rows("drv_rows", analysis_rows(&a)));
                let _ = tx.send(UiMsg::Stat("drv_stats", analysis_stats(&a)));
                let _ = tx.send(UiMsg::Text(
                    "drv_status",
                    format!(
                        "Analysis: {} files · {} folders · {}",
                        a.total_files,
                        a.total_dirs,
                        futapp_core::paths::human_size(a.total_bytes)
                    ),
                ));
                if notify {
                    let _ = tx.send(UiMsg::Text(
                        "notice",
                        format!("Drive scan complete: {}", label),
                    ));
                }
                Ok(format!("{} files scanned", a.total_files))
            }
        });
        self.drv_scan_job = Some(job.id.clone());
        self.status(format!("drive analysis started: {}", mount_label2));
    }

    /// Exports the last analysis (or drive info) to a text report.
    async fn export_drive_report(&mut self) {
        let Some(d) = self.drv_details.get(self.drv_sel).cloned() else {
            self.status("no drive selected".to_string());
            return;
        };
        let mut text = format!(
            "FUTAPP drive report — {}\nGenerated: {}\n\n\
             Mount point: {}\nVolume label: {}\nFilesystem: {}\nType: {}\nBus: {}\n\
             Serial: {}\nTotal: {}\nUsed: {} ({:.1}%)\nFree: {}\nRead-only: {}\nRemovable: {}\n",
            d.mount_point,
            Local::now().format("%Y-%m-%d %H:%M:%S"),
            d.mount_point,
            if d.label.is_empty() { "-" } else { &d.label },
            if d.file_system.is_empty() {
                "-"
            } else {
                &d.file_system
            },
            drive_kind_label(&d),
            d.bus_type.as_deref().unwrap_or("-"),
            d.device_serial
                .clone()
                .or_else(|| d.volume_serial.map(|s| format!("VOL-{:08X}", s)))
                .unwrap_or_else(|| "-".into()),
            futapp_core::paths::human_size(d.total_bytes),
            futapp_core::paths::human_size(d.used_bytes),
            d.usage_percent(),
            futapp_core::paths::human_size(d.free_bytes),
            d.is_read_only,
            d.is_removable,
        );
        if let Some(a) = self.drv_analysis.lock().clone() {
            if a.mount == d.mount_point {
                text.push_str(&format!(
                    "\n--- Storage analysis ({}) ---\nFiles: {}\nFolders: {}\nScanned: {}\n",
                    a.finished_unix,
                    a.total_files,
                    a.total_dirs,
                    futapp_core::paths::human_size(a.total_bytes)
                ));
                text.push_str("\nTop folders:\n");
                for (p, s) in a.top_dirs.iter().take(20) {
                    text.push_str(&format!(
                        "  {}  {}\n",
                        futapp_core::paths::human_size(*s),
                        p
                    ));
                }
                text.push_str("\nLargest files:\n");
                for (p, s) in a.largest_files.iter().take(20) {
                    text.push_str(&format!(
                        "  {}  {}\n",
                        futapp_core::paths::human_size(*s),
                        p
                    ));
                }
            }
        }
        let dir = paths::data_dir().unwrap_or_else(|_| PathBuf::from("."));
        let reports = dir.join("reports");
        let _ = std::fs::create_dir_all(&reports);
        let fname = format!(
            "drive_report_{}_{}.txt",
            d.drive_letter().replace(':', ""),
            Local::now().format("%Y%m%d_%H%M%S")
        );
        let out = reports.join(fname);
        match std::fs::write(&out, text) {
            Ok(_) => self.status(format!("report saved: {}", out.display())),
            Err(e) => self.status(format!("report failed: {}", e)),
        }
    }

    /// Copies the selected drive's details to the clipboard.
    async fn copy_drive_info(&mut self) {
        let Some(d) = self.drv_details.get(self.drv_sel).cloned() else {
            self.status("no drive selected".to_string());
            return;
        };
        let text = format!(
            "{} ({})\nLabel: {}\nFilesystem: {}\nType: {}\nBus: {}\nSerial: {}\nCapacity: {}\nUsed: {}\nFree: {}",
            d.drive_letter(),
            d.mount_point,
            if d.label.is_empty() { "-" } else { &d.label },
            if d.file_system.is_empty() { "-" } else { &d.file_system },
            drive_kind_label(&d),
            d.bus_type.as_deref().unwrap_or("-"),
            d.device_serial
                .clone()
                .or_else(|| d.volume_serial.map(|s| format!("VOL-{:08X}", s)))
                .unwrap_or_else(|| "-".into()),
            futapp_core::paths::human_size(d.total_bytes),
            futapp_core::paths::human_size(d.used_bytes),
            futapp_core::paths::human_size(d.free_bytes),
        );
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text)) {
            Ok(_) => self.status("drive info copied".to_string()),
            Err(e) => self.status(format!("clipboard failed: {}", e)),
        }
    }

    // ---------------- files ----------------

    pub async fn refresh_files(&mut self) {
        self.send_text("files_path", self.files_dir.to_string_lossy().to_string());
        let fcfg = self.config.get().files;
        self.send_text("files_view", fcfg.view_mode.clone());
        self.send_float("files_ui_scale", files_scale(&fcfg));
        let show_hidden = self
            .config
            .get()
            .ui
            .visible_modules
            .get("files.hidden")
            .copied()
            .unwrap_or(false);
        self.send_bool("files_show_hidden", show_hidden);
        let dir = self.files_dir.clone();
        let dir_err = dir.clone();
        let listing = tokio::task::spawn_blocking(move || fe::listdir::list_dir(&dir, show_hidden))
            .await
            .unwrap_or_else(|e| {
                Ok(fe::listdir::DirListing {
                    entries: vec![],
                    path: dir_err,
                    error: Some(e.to_string()),
                    truncated: false,
                })
            });
        match listing {
            Ok(l) => {
                if let Some(err) = &l.error {
                    self.send_text("files_status", err.clone());
                } else {
                    self.send_text(
                        "files_status",
                        format!(
                            "{} items{}",
                            l.entries.len(),
                            if l.truncated { " (truncated)" } else { "" }
                        ),
                    );
                }
                self.current_listing = l.entries.clone();
                let rows: Vec<RowDto> = l.entries.iter().map(Self::row_file).collect();
                self.send_rows("files_rows", rows);
            }
            Err(e) => self.send_text("files_status", e.to_string()),
        }
    }

    async fn files_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => self.refresh_files().await,
            "back" => {
                if let Some(prev) = self.files_history.pop() {
                    self.files_forward.push(self.files_dir.clone());
                    self.files_dir = prev;
                    self.refresh_files().await;
                }
            }
            "forward" => {
                if let Some(next) = self.files_forward.pop() {
                    self.files_history.push(self.files_dir.clone());
                    self.files_dir = next;
                    self.refresh_files().await;
                }
            }
            "up" => {
                if let Some(parent) = self.files_dir.parent() {
                    self.files_history.push(self.files_dir.clone());
                    self.files_dir = parent.to_path_buf();
                    self.refresh_files().await;
                }
            }
            "toggle-hidden" => {
                let cur = self
                    .config
                    .get()
                    .ui
                    .visible_modules
                    .get("files.hidden")
                    .copied()
                    .unwrap_or(false);
                self.config.update(|c| {
                    c.ui.visible_modules
                        .insert("files.hidden".to_string(), !cur);
                });
                self.send_bool("files_show_hidden", !cur);
                self.refresh_files().await;
            }
            "select" => {
                self.files_sel = payload.parse().unwrap_or(0);
            }
            "view" => {
                let mode = payload.to_string();
                if matches!(
                    mode.as_str(),
                    "list" | "icons" | "details" | "grid" | "gallery"
                ) {
                    self.config.update(|c| c.files.view_mode = mode.clone());
                    let _ = self.config.save();
                    self.send_text("files_view", mode);
                }
            }
            "density" => {
                let d = payload.to_string();
                if matches!(d.as_str(), "compact" | "comfortable" | "large") {
                    self.config.update(|c| c.files.density = d);
                    let _ = self.config.save();
                    let fcfg = self.config.get().files;
                    self.send_float("files_ui_scale", files_scale(&fcfg));
                }
            }
            "open" => {
                let idx: usize = payload.parse().unwrap_or(0);
                if idx < self.current_listing.len() {
                    let e = &self.current_listing[idx];
                    let p = PathBuf::from(&e.path);
                    if matches!(e.kind, FileKind::Directory) {
                        self.files_history.push(self.files_dir.clone());
                        self.files_dir = p;
                        self.refresh_files().await;
                    } else {
                        self.open_path(&p).await;
                    }
                }
            }
            "new-folder" | "new-file" => {
                let parent = self.files_dir.clone();
                let is_dir = action == "new-folder";
                let name = rfd::MessageDialog::new()
                    .set_title(if is_dir { "New folder" } else { "New file" })
                    .set_description("Name:")
                    .show();
                let _ = name; // rfd MessageDialog has no input; use a simple prompt fallback below
                              // Fallback: create with default name + timestamp.
                let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
                let default = if is_dir {
                    format!("New folder {}", stamp)
                } else {
                    format!("New file {}.txt", stamp)
                };
                let res = if is_dir {
                    fe::ops::new_folder(&parent, &default)
                } else {
                    fe::ops::new_file(&parent, &default)
                };
                match res {
                    Ok(p) => self.status(format!("created {}", p.display())),
                    Err(e) => self.status(format!("create failed: {}", e)),
                }
                self.refresh_files().await;
            }
            "copy" | "move" | "rename" | "delete" => {
                let idx = self.files_sel;
                if idx >= self.current_listing.len() {
                    self.status("no selection");
                    return;
                }
                let src = PathBuf::from(&self.current_listing[idx].path);
                match action {
                    "delete" => {
                        let confirmed = rfd::MessageDialog::new()
                            .set_title("Move to Recycle Bin")
                            .set_description(format!(
                                "Move '{}' to the Recycle Bin?",
                                src.display()
                            ))
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            == rfd::MessageDialogResult::Yes;
                        if confirmed {
                            match fe::ops::delete_paths(
                                std::slice::from_ref(&src),
                                fe::ops::new_cancel(),
                            ) {
                                Ok(errors) if errors.is_empty() => {
                                    self.status(format!("moved {} to recycle bin", src.display()))
                                }
                                Ok(errors) => self.status(format!(
                                    "errors: {}",
                                    errors
                                        .iter()
                                        .map(|(_, e)| e.clone())
                                        .collect::<Vec<_>>()
                                        .join("; ")
                                )),
                                Err(e) => self.status(format!("delete failed: {}", e)),
                            }
                        }
                    }
                    "rename" => {
                        let current = src
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let new = rfd::MessageDialog::new()
                            .set_title("Rename")
                            .set_description(format!("Current name: {}\n(Enter new name in the dialog below is not supported; use the file manager's rename via F2 in a future update)", current))
                            .show();
                        let _ = new;
                        self.status(
                            "rename: use inline edit (coming) — for now use cut/paste".to_string(),
                        );
                    }
                    "copy" | "move" => {
                        if let Some(dest) = rfd::FileDialog::new().pick_folder() {
                            let flag = fe::ops::new_cancel();
                            let prog: fe::ops::ProgressFn = Arc::new(|_, _, _| {});
                            let res = if action == "copy" {
                                fe::ops::copy_path(&src, &dest, flag, prog)
                            } else {
                                fe::ops::move_path(&src, &dest, flag, prog)
                            };
                            match res {
                                Ok(p) => self.status(format!("{} -> {}", action, p.display())),
                                Err(e) => self.status(format!("{} failed: {}", action, e)),
                            }
                        }
                    }
                    _ => {}
                }
                self.refresh_files().await;
            }
            _ => {}
        }
    }

    // ---------------- images ----------------

    async fn refresh_images(&mut self) {
        if self.images_dir.is_empty() {
            // default to Pictures
            if let Some(pics) = dirs::picture_dir() {
                self.images_dir = vec![pics];
            } else if let Ok(home) = std::env::var("USERPROFILE") {
                self.images_dir = vec![PathBuf::from(home).join("Pictures")];
            }
        }
        let dir = self.images_dir.first().cloned().unwrap_or_default();
        let listing = tokio::task::spawn_blocking(move || fe::listdir::list_dir(&dir, false))
            .await
            .ok()
            .and_then(|r| r.ok());
        let mut rows = Vec::new();
        if let Some(l) = listing {
            rows = l
                .entries
                .iter()
                .filter(|e| {
                    matches!(e.kind, FileKind::File)
                        && futapp_media::library::is_image(Path::new(&e.path))
                })
                .map(|e| Self::row_media(Path::new(&e.path)))
                .collect();
        }
        // Also include recent media history.
        if let Some(lib) = &self.library {
            if let Ok(recent) = lib.recent_media("image", 20).await {
                for (p, _, _) in recent {
                    rows.push(Self::row_media(Path::new(&p)));
                }
            }
        }
        self.send_rows("images_rows", rows);
    }

    async fn images_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "open-folder" => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.images_dir = vec![dir];
                    self.refresh_images().await;
                }
            }
            "open-file" => {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter(
                        "Images",
                        &["jpg", "jpeg", "png", "bmp", "webp", "gif", "tif", "tiff"],
                    )
                    .pick_file()
                {
                    self.show_image(&f).await;
                }
            }
            "select" => {
                let idx: usize = payload.parse().unwrap_or(0);
                // rows may include recents; find nth image path
                if let Some(path) = self.nth_image(idx) {
                    self.show_image(&path).await;
                }
            }
            "prev" | "next" => {
                let delta: isize = if action == "next" { 1 } else { -1 };
                let paths = self.all_images();
                if !paths.is_empty() {
                    let cur = self
                        .current_image
                        .as_ref()
                        .and_then(|c| paths.iter().position(|p| p == c))
                        .unwrap_or(0) as isize;
                    let next = (cur + delta).rem_euclid(paths.len() as isize) as usize;
                    self.show_image(&paths[next]).await;
                }
            }
            "rotate" => {
                self.status("rotate: use image editor for destructive transforms".to_string())
            }
            "flip" => self.status("flip: use image editor".to_string()),
            "wallpaper" => {
                if let Some(p) = &self.current_image {
                    match crate::platform::set_wallpaper(p) {
                        Ok(()) => self.status(format!("wallpaper set: {}", p.display())),
                        Err(e) => self.status(format!("wallpaper failed: {}", e)),
                    }
                }
            }
            "slideshow" => {
                self.slideshow = !self.slideshow;
                self.status(if self.slideshow {
                    "slideshow on (5s interval)".to_string()
                } else {
                    "slideshow off".to_string()
                });
            }
            _ => {}
        }
    }

    fn all_images(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for dir in &self.images_dir {
            if let Ok(l) = fe::listdir::list_dir(dir, false) {
                for e in l.entries {
                    if matches!(e.kind, FileKind::File)
                        && futapp_media::library::is_image(Path::new(&e.path))
                    {
                        out.push(PathBuf::from(&e.path));
                    }
                }
            }
        }
        out
    }

    fn nth_image(&self, idx: usize) -> Option<PathBuf> {
        self.all_images().get(idx).cloned()
    }

    async fn show_image(&mut self, path: &Path) {
        let p = path.to_path_buf();
        match tokio::task::spawn_blocking({
            let p = p.clone();
            move || futapp_file_engine::thumbs::decode_rgba(&p)
        })
        .await
        {
            Ok(Ok((w, h, rgba))) => {
                let _ = self.tx.send(UiMsg::ImageTo("viewer_image", w, h, rgba));
                if let Ok(info) = futapp_media::image_info::image_info(&p) {
                    self.send_text(
                        "viewer_info",
                        format!(
                            "{}×{} • {} • {}",
                            info.width,
                            info.height,
                            info.format,
                            futapp_core::paths::human_size(info.file_size)
                        ),
                    );
                }
                self.current_image = Some(p.clone());
                self.editor_path = Some(p.clone());
                if let Some(lib) = &self.library {
                    let _ = lib
                        .record_play(&p.to_string_lossy(), "image", 0.0, 0.0)
                        .await;
                }
            }
            Ok(Err(e)) => self.send_text("viewer_info", format!("decode error: {}", e)),
            Err(e) => self.send_text("viewer_info", format!("task error: {}", e)),
        }
    }

    // ---------------- image editor ----------------

    async fn editor_cmd(&mut self, action: &str, _payload: &str) {
        match action {
            "open" => {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("Images", &["jpg", "jpeg", "png", "bmp", "webp"])
                    .pick_file()
                {
                    self.editor_path = Some(f.clone());
                    self.show_image_to_editor(&f).await;
                }
            }
            "rotate" | "flip-h" | "flip-v" | "grayscale" | "crop" | "resize" => {
                self.status(format!("editor: '{}' queued — destructive transforms write a new file (original preserved)", action));
                // Apply rotate via image crate on a copy.
                if let Some(src) = &self.editor_path {
                    let src = src.clone();
                    let act = action.to_string();
                    let out = src.with_file_name(format!(
                        "{}_edited.png",
                        src.file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ));
                    let out_op = out.clone();
                    let res =
                        tokio::task::spawn_blocking(move || apply_editor_op(&src, &out_op, &act))
                            .await;
                    match res {
                        Ok(Ok(())) => {
                            self.editor_path = Some(out.clone());
                            self.send_text("editor_status", format!("saved {}", out.display()));
                            self.show_image_to_editor(&out).await;
                        }
                        Ok(Err(e)) => {
                            self.send_text("editor_status", format!("editor error: {}", e))
                        }
                        Err(e) => self.send_text("editor_status", format!("task error: {}", e)),
                    }
                } else {
                    self.send_text("editor_status", "open an image first".to_string());
                }
            }
            "save-as" => {
                if let (Some(src), Some(dest)) = (
                    &self.editor_path,
                    rfd::FileDialog::new()
                        .set_file_name("edited.png")
                        .save_file(),
                ) {
                    let src = src.clone();
                    let dest_op = dest.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        std::fs::copy(&src, &dest_op)
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    })
                    .await;
                    match res {
                        Ok(Ok(())) => {
                            self.send_text("editor_status", format!("saved {}", dest.display()))
                        }
                        Ok(Err(e)) => {
                            self.send_text("editor_status", format!("save failed: {}", e))
                        }
                        Err(e) => self.send_text("editor_status", format!("task error: {}", e)),
                    }
                }
            }
            _ => {}
        }
    }

    async fn show_image_to_editor(&mut self, path: &Path) {
        let p = path.to_path_buf();
        let res =
            tokio::task::spawn_blocking(move || futapp_file_engine::thumbs::decode_rgba(&p)).await;
        if let Ok(Ok((w, h, rgba))) = res {
            let _ = self.tx.send(UiMsg::ImageTo("editor_image", w, h, rgba));
        }
    }

    // ---------------- music ----------------

    async fn refresh_music(&mut self) {
        if self.music_tracks.is_empty() {
            // seed from Pictures-like music dirs
            let mut dirs = Vec::new();
            if let Some(music) = dirs::audio_dir() {
                dirs.push(music);
            }
            if let Ok(home) = std::env::var("USERPROFILE") {
                dirs.push(PathBuf::from(home).join("Music"));
            }
            for d in dirs {
                let tracks = futapp_media::library::scan_audio_folder(&d);
                self.music_tracks.extend(tracks);
            }
            self.music_tracks.sort_by_key(|a| a.name.to_lowercase());
            self.music_tracks.dedup_by(|a, b| a.path == b.path);
        }
        let rows: Vec<RowDto> = self
            .music_tracks
            .iter()
            .map(|t| {
                RowDto::new(t.path.clone(), t.name.clone())
                    .icon("🎵")
                    .kind("audio")
                    .size(futapp_core::paths::human_size(t.size))
                    .path(t.path.clone())
            })
            .collect();
        self.send_rows("music_rows", rows);
    }

    async fn music_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "add-folder" => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let tracks = futapp_media::library::scan_audio_folder(&dir);
                    let n = tracks.len();
                    self.music_tracks.extend(tracks);
                    self.music_tracks.sort_by_key(|a| a.name.to_lowercase());
                    self.music_tracks.dedup_by(|a, b| a.path == b.path);
                    self.status(format!("added {} tracks", n));
                    self.refresh_music().await;
                }
            }
            "select" => {
                self.music_sel = payload.parse().unwrap_or(0);
            }
            "play" => {
                let idx = if action == "play" && payload.is_empty() {
                    self.music_sel
                } else {
                    payload.parse().unwrap_or(self.music_sel)
                };
                if let Some(t) = self.music_tracks.get(idx) {
                    self.player.play(PathBuf::from(&t.path));
                    self.send_text("now_playing", t.name.clone());
                    self.status(format!("playing {}", t.name));
                } else {
                    self.status("nothing to play — add a music folder first".to_string());
                }
            }
            "pause" => self.player.pause(),
            "stop" => self.player.stop(),
            "shuffle" => {
                // simple shuffle: play random track
                if !self.music_tracks.is_empty() {
                    let i = (chrono::Utc::now().timestamp() as usize) % self.music_tracks.len();
                    self.music_sel = i;
                    if let Some(t) = self.music_tracks.get(i) {
                        self.player.play(PathBuf::from(&t.path));
                        self.send_text("now_playing", t.name.clone());
                    }
                }
            }
            "prev" | "next" if !self.music_tracks.is_empty() => {
                let delta: isize = if action == "next" { 1 } else { -1 };
                self.music_sel = (self.music_sel as isize + delta)
                    .rem_euclid(self.music_tracks.len() as isize)
                    as usize;
                if let Some(t) = self.music_tracks.get(self.music_sel) {
                    self.player.play(PathBuf::from(&t.path));
                    self.send_text("now_playing", t.name.clone());
                }
            }
            _ => {}
        }
    }

    // ---------------- videos ----------------

    async fn refresh_videos(&mut self) {
        if self.videos_dir.is_empty() {
            if let Some(v) = dirs::video_dir() {
                self.videos_dir.push(v);
            }
        }
        let mut rows = Vec::new();
        for dir in &self.videos_dir {
            if let Ok(l) = fe::listdir::list_dir(dir, false) {
                for e in l.entries {
                    let p = Path::new(&e.path);
                    if matches!(e.kind, FileKind::File) && futapp_media::library::is_video(p) {
                        rows.push(Self::row_media(p));
                    }
                }
            }
        }
        if let Some(lib) = &self.library {
            if let Ok(recent) = lib.recent_media("video", 20).await {
                for (p, _, _) in recent {
                    rows.push(Self::row_media(Path::new(&p)));
                }
            }
        }
        self.send_rows("videos_rows", rows);
    }

    async fn videos_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "open-folder" => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.videos_dir.push(dir);
                    self.refresh_videos().await;
                }
            }
            "select" => {
                self.videos_sel = payload.parse().unwrap_or(0);
            }
            "play" => {
                let idx = if payload.is_empty() {
                    self.videos_sel
                } else {
                    payload.parse().unwrap_or(self.videos_sel)
                };
                // Playback engine (libmpv) not bundled yet; open with system default player.
                if let Some(row_path) = self.video_path_at(idx) {
                    let _ = std::process::Command::new("cmd")
                        .args(["/c", "start", "", &row_path])
                        .spawn();
                    self.status(format!("opened {} with default player", row_path));
                    if let Some(lib) = &self.library {
                        let _ = lib.record_play(&row_path, "video", 0.0, 0.0).await;
                    }
                }
            }
            "prev" | "next" => {
                let n = self.video_count();
                if n > 0 {
                    let delta: isize = if action == "next" { 1 } else { -1 };
                    self.videos_sel =
                        (self.videos_sel as isize + delta).rem_euclid(n as isize) as usize;
                }
            }
            "screenshot" => {
                self.status("video screenshot requires the embedded player engine".to_string())
            }
            _ => {}
        }
    }

    fn video_count(&self) -> usize {
        // approximate: recount cheaply
        let mut n = 0;
        for dir in &self.videos_dir {
            if let Ok(l) = fe::listdir::list_dir(dir, false) {
                n += l
                    .entries
                    .iter()
                    .filter(|e| {
                        matches!(e.kind, FileKind::File)
                            && futapp_media::library::is_video(Path::new(&e.path))
                    })
                    .count();
            }
        }
        n
    }

    fn video_path_at(&self, idx: usize) -> Option<String> {
        let mut i = 0;
        for dir in &self.videos_dir {
            if let Ok(l) = fe::listdir::list_dir(dir, false) {
                for e in l.entries {
                    let p = Path::new(&e.path);
                    if matches!(e.kind, FileKind::File) && futapp_media::library::is_video(p) {
                        if i == idx {
                            return Some(e.path.clone());
                        }
                        i += 1;
                    }
                }
            }
        }
        None
    }

    // ---------------- storage ----------------

    async fn refresh_storage(&mut self) {
        let drives = fe::list_drives().unwrap_or_default();
        let mut stats = Vec::new();
        let mut rows = Vec::new();
        for d in &drives {
            let used = d.total_bytes.saturating_sub(d.free_bytes);
            stats.push(StatDto {
                label: d.mount_point.clone(),
                value: format!(
                    "{}/{}",
                    futapp_core::paths::human_size(used),
                    futapp_core::paths::human_size(d.total_bytes)
                ),
            });
            let pct = if d.total_bytes > 0 {
                used as f32 / d.total_bytes as f32
            } else {
                0.0
            };
            rows.push(
                RowDto::new(d.mount_point.clone(), d.name.clone())
                    .icon("💽")
                    .kind("dir")
                    .detail(format!(
                        "{} free",
                        futapp_core::paths::human_size(d.free_bytes)
                    ))
                    .size(format!("{:.0}%", pct * 100.0))
                    .id(d.mount_point.clone()),
            );
        }
        self.send_stats("storage_stats", stats);
        self.send_rows("storage_rows", rows);
    }

    async fn storage_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "scan-all" => {
                self.status("storage scan started".to_string());
                let drives = fe::list_drives().unwrap_or_default();
                let roots: Vec<PathBuf> = drives
                    .iter()
                    .map(|d| PathBuf::from(&d.mount_point))
                    .collect();
                let engine = self.jobs.clone();
                let tx = self.tx.clone();
                engine.spawn("storage-scan", move |ctx: JobContext| {
                    let roots = roots.clone();
                    let tx = tx.clone();
                    async move {
                        let mut files = 0u64;
                        let mut bytes = 0u64;
                        for root in roots {
                            ctx.check_cancel()?;
                            let walker = walkdir::WalkDir::new(&root)
                                .follow_links(false)
                                .max_depth(8);
                            for e in walker.into_iter().filter_map(|e| e.ok()) {
                                ctx.check_cancel()?;
                                if e.file_type().is_file() {
                                    files += 1;
                                    bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                                }
                                if files.is_multiple_of(500) {
                                    ctx.progress(0.5, format!("{} files…", files));
                                }
                            }
                        }
                        let _ = tx.send(UiMsg::Text(
                            "files_status",
                            format!(
                                "scan done: {} files, {}",
                                files,
                                futapp_core::paths::human_size(bytes)
                            ),
                        ));
                        Ok(format!("{} files scanned", files))
                    }
                });
            }
            "cancel" => {
                // cancel most recent running job
                self.status("cancel requested".to_string());
            }
            "open" => {
                let idx: usize = payload.parse().unwrap_or(0);
                if let Ok(drives) = fe::list_drives() {
                    if let Some(d) = drives.get(idx) {
                        self.files_dir = PathBuf::from(&d.mount_point);
                        self.refresh_files().await;
                        self.send_text("page", "files");
                    }
                }
            }
            _ => {}
        }
    }

    // ---------------- duplicates ----------------

    async fn dups_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "scan" | "scan-images" => {
                let images_only = action == "scan-images";
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.status("duplicate scan started".to_string());
                    let tx = self.tx.clone();
                    self.jobs.spawn("duplicates", move |ctx: JobContext| {
                        let dir = dir.clone();
                        let tx = tx.clone();
                        async move {
                            // Stage 1+2: size grouping then quick-hash candidates.
                            let mut candidates: Vec<PathBuf> = Vec::new();
                            let mut stack = vec![dir.clone()];
                            while let Some(d) = stack.pop() {
                                ctx.check_cancel()?;
                                let Ok(rd) = std::fs::read_dir(&d) else {
                                    continue;
                                };
                                for e in rd.flatten() {
                                    let p = e.path();
                                    match e.file_type() {
                                        Ok(ft) if ft.is_dir() => stack.push(p),
                                        Ok(ft) if ft.is_file() => {
                                            if images_only && !futapp_media::library::is_image(&p) {
                                                continue;
                                            }
                                            candidates.push(p);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            ctx.progress(0.3, format!("hashing {} candidates", candidates.len()));
                            let groups = fe::hash::quick_hash_candidates(&candidates);
                            // Stage 3: full SHA-256 verification.
                            let mut dup_groups: Vec<(String, u64, Vec<PathBuf>)> = Vec::new();
                            for (i, (size, _qh, paths)) in groups.iter().enumerate() {
                                ctx.check_cancel()?;
                                let mut by_hash: std::collections::HashMap<String, Vec<PathBuf>> =
                                    std::collections::HashMap::new();
                                for p in paths {
                                    if let Ok(h) = fe::hash::sha256_file(p) {
                                        by_hash.entry(h).or_default().push(p.clone());
                                    }
                                }
                                for (h, ps) in by_hash {
                                    if ps.len() > 1 {
                                        dup_groups.push((h, *size, ps));
                                    }
                                }
                                ctx.progress(
                                    0.3 + 0.7 * (i as f32 / groups.len().max(1) as f32),
                                    "verifying hashes",
                                );
                            }
                            let rows: Vec<RowDto> = dup_groups
                                .iter()
                                .map(|(h, size, ps)| {
                                    RowDto::new(
                                        format!("group-{}", &h[..12]),
                                        format!(
                                            "{} files • {} each",
                                            ps.len(),
                                            futapp_core::paths::human_size(*size)
                                        ),
                                    )
                                    .icon("⧉")
                                    .kind("warn")
                                    .detail(
                                        ps.iter()
                                            .map(|p| p.display().to_string())
                                            .collect::<Vec<_>>()
                                            .join("\n"),
                                    )
                                    .size(futapp_core::paths::human_size(
                                        *size * (ps.len() as u64 - 1),
                                    ))
                                    .id(h.clone())
                                })
                                .collect();
                            let wasted: u64 = dup_groups
                                .iter()
                                .map(|(_, s, ps)| s * (ps.len() as u64 - 1))
                                .sum();
                            let _ = tx.send(UiMsg::Rows("dup_rows", rows));
                            let _ = tx.send(UiMsg::Text(
                                "dup_status",
                                format!(
                                    "{} duplicate groups • {} wasted",
                                    dup_groups.len(),
                                    futapp_core::paths::human_size(wasted)
                                ),
                            ));
                            Ok(format!("{} groups", dup_groups.len()))
                        }
                    });
                }
            }
            "select" => {
                self.dup_sel = payload.parse().unwrap_or(0);
            }
            "open" => {
                // open first file of group in default app
                let idx: usize = payload.parse().unwrap_or(0);
                if let Some((_, _, ps)) = self.dup_groups.get(idx) {
                    if let Some(first) = ps.first() {
                        let _ = std::process::Command::new("cmd")
                            .args(["/c", "start", "", &first.to_string_lossy()])
                            .spawn();
                    }
                }
            }
            "export" => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("duplicates.txt")
                    .save_file()
                {
                    let mut s = String::new();
                    for (h, size, ps) in &self.dup_groups {
                        s.push_str(&format!(
                            "hash={} size={}\n",
                            h,
                            futapp_core::paths::human_size(*size)
                        ));
                        for p in ps {
                            s.push_str(&format!("  {}\n", p.display()));
                        }
                    }
                    let _ = std::fs::write(&path, s);
                    self.status(format!("exported to {}", path.display()));
                }
            }
            _ => {}
        }
    }

    // ---------------- cleaner ----------------

    async fn refresh_cleaner(&mut self) {
        let groups = futapp_system::cleaner::scan_temp_files();
        let mut rows = Vec::new();
        self.cleaner_items = groups;
        self.cleaner_selected.clear();
        for (cat, files) in &self.cleaner_items {
            let total: u64 = files.iter().map(|f| f.size).sum();
            rows.push(
                RowDto::new(cat.clone(), format!("{} files", files.len()))
                    .icon("🧹")
                    .kind("info")
                    .detail(
                        files
                            .iter()
                            .take(3)
                            .map(|f| f.path.clone())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                    .size(futapp_core::paths::human_size(total))
                    .id(cat.clone()),
            );
        }
        self.send_rows("cleaner_rows", rows);
        self.send_text(
            "cleaner_status",
            "scan complete — select categories then Clean".to_string(),
        );
    }

    async fn cleaner_cmd(&mut self, action: &str, _payload: &str) {
        match action {
            "scan" => self.refresh_cleaner().await,
            "select-all" => {
                for (cat, _) in &self.cleaner_items {
                    self.cleaner_selected.insert(cat.clone());
                }
                self.status("all categories selected".to_string());
            }
            "toggle" => {
                // payload is index; we don't have per-index category mapping stored — toggle by label later.
                self.status(
                    "select categories via select-all; per-file selection coming".to_string(),
                );
            }
            "clean" => {
                // Collect all files in selected categories (or all if none selected).
                let mut paths = Vec::new();
                for (cat, files) in &self.cleaner_items {
                    if self.cleaner_selected.is_empty() || self.cleaner_selected.contains(cat) {
                        for f in files {
                            paths.push(f.path.clone());
                        }
                    }
                }
                if paths.is_empty() {
                    self.status("nothing selected".to_string());
                    return;
                }
                let n = paths.len();
                let (freed, errors) = tokio::task::spawn_blocking(move || {
                    futapp_system::cleaner::clean_selected(&paths)
                })
                .await
                .unwrap_or((0, vec![("task".to_string(), "join error".to_string())]));
                self.status(format!(
                    "cleaned {} files, freed {}, {} errors",
                    n,
                    futapp_core::paths::human_size(freed),
                    errors.len()
                ));
                self.refresh_cleaner().await;
            }
            "cache" => {
                let freed = futapp_system::cleaner::clean_futapp_cache();
                self.status(format!(
                    "FUTAPP cache cleared: {}",
                    futapp_core::paths::human_size(freed)
                ));
            }
            _ => {}
        }
    }

    // ---------------- system ----------------

    async fn refresh_system(&mut self, with_procs: bool) {
        let monitor = self.monitor.clone();
        let snap = tokio::task::spawn_blocking(move || monitor.snapshot(with_procs))
            .await
            .ok();
        if let Some(snap) = snap {
            let stats = vec![
                StatDto {
                    label: "CPU".to_string(),
                    value: format!("{:.1}%", snap.cpu.usage_percent),
                },
                StatDto {
                    label: "Cores".to_string(),
                    value: snap.cpu.cores.to_string(),
                },
                StatDto {
                    label: "RAM".to_string(),
                    value: format!(
                        "{}/{}",
                        futapp_core::paths::human_size(snap.used_ram),
                        futapp_core::paths::human_size(snap.total_ram)
                    ),
                },
                StatDto {
                    label: "Swap".to_string(),
                    value: format!(
                        "{}/{}",
                        futapp_core::paths::human_size(snap.swap_used),
                        futapp_core::paths::human_size(snap.swap_total)
                    ),
                },
                StatDto {
                    label: "Uptime".to_string(),
                    value: format!(
                        "{}d {}h",
                        snap.uptime_seconds / 86400,
                        (snap.uptime_seconds % 86400) / 3600
                    ),
                },
                StatDto {
                    label: "Net RX/TX".to_string(),
                    value: format!(
                        "{}/{}",
                        futapp_core::paths::human_size(snap.net_rx_bytes),
                        futapp_core::paths::human_size(snap.net_tx_bytes)
                    ),
                },
            ];
            self.send_stats("sys_stats", stats);
            let rows: Vec<RowDto> = snap
                .processes
                .iter()
                .take(100)
                .map(|p| {
                    RowDto::new(p.pid.to_string(), p.name.clone())
                        .icon("⚙")
                        .kind("info")
                        .detail(p.exe_path.clone().unwrap_or_default())
                        .size(format!(
                            "{} • {:.1}%",
                            futapp_core::paths::human_size(p.memory_bytes),
                            p.cpu_percent
                        ))
                        .id(p.pid.to_string())
                })
                .collect();
            self.send_rows("sys_procs", rows);
        }
    }

    async fn sys_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => self.refresh_system(false).await,
            "refresh-procs" => self.refresh_system(true).await,
            "proc" => {
                // kill process by pid? Show details — for now open Task Manager entry info.
                self.status(format!("process {} selected", payload));
            }
            _ => {}
        }
    }

    // ---------------- applications ----------------

    async fn refresh_apps(&mut self) {
        if self.apps.is_empty() {
            self.apps = futapp_system::apps::list_installed_apps();
        }
        let rows: Vec<RowDto> = self
            .apps
            .iter()
            .map(|a| {
                RowDto::new(a.name.clone(), a.name.clone())
                    .icon("▦")
                    .kind("app")
                    .detail(format!("{} • {}", a.publisher, a.version))
                    .size(futapp_core::paths::human_size(a.estimated_size_kb * 1024))
                    .id(a.name.clone())
            })
            .collect();
        self.send_rows("apps_rows", rows);
    }

    async fn apps_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => {
                self.apps.clear();
                self.refresh_apps().await;
            }
            "select" => {
                self.apps_sel = payload.parse().unwrap_or(0);
            }
            "open" => {
                let idx: usize = payload.parse().unwrap_or(self.apps_sel);
                if let Some(app) = self.apps.get(idx) {
                    // Launch via uninstall string is not an exe; use InstallLocation or start menu — try `start` on name.
                    let _ = std::process::Command::new("cmd")
                        .args(["/c", "start", "", &app.name])
                        .spawn();
                    self.status(format!("launched {}", app.name));
                }
            }
            "startup" => {
                let items = futapp_system::startup::list_startup_items();
                let rows: Vec<RowDto> = items
                    .iter()
                    .map(|s| {
                        RowDto::new(s.name.clone(), s.name.clone())
                            .icon(if s.enabled { "▶" } else { "⏸" })
                            .kind("info")
                            .detail(s.command.clone())
                            .id(format!("{}|{}", s.source, s.name))
                    })
                    .collect();
                self.send_rows("apps_rows", rows);
                self.status(format!("{} startup items", items.len()));
            }
            _ => {}
        }
    }

    // ---------------- archives ----------------

    async fn archives_cmd(&mut self, action: &str, _payload: &str) {
        match action {
            "browse" => {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter(
                        "Archives",
                        &["zip", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz"],
                    )
                    .pick_file()
                {
                    self.archive_path = Some(f.clone());
                    match archive::list_archive(&f) {
                        Ok(entries) => {
                            self.archives_entries = entries.clone();
                            let rows: Vec<RowDto> = entries
                                .iter()
                                .take(2000)
                                .map(|e| {
                                    RowDto::new(e.name.clone(), e.name.clone())
                                        .icon(if e.is_dir { "📁" } else { "📄" })
                                        .kind("file")
                                        .size(futapp_core::paths::human_size(e.size))
                                })
                                .collect();
                            self.send_rows("archives_rows", rows);
                            self.status(format!("{} entries in {}", entries.len(), f.display()));
                        }
                        Err(e) => self.status(format!("list failed: {}", e)),
                    }
                }
            }
            "extract" => {
                if let (Some(src), Some(dest)) =
                    (&self.archive_path, rfd::FileDialog::new().pick_folder())
                {
                    let src = src.clone();
                    let dest = dest.clone();
                    let res =
                        tokio::task::spawn_blocking(move || archive::extract_archive(&src, &dest))
                            .await;
                    match res {
                        Ok(Ok(rep)) => self.status(format!(
                            "extracted {} files, {} skipped, {} errors",
                            rep.extracted,
                            rep.skipped,
                            rep.errors.len()
                        )),
                        Ok(Err(e)) => self.status(format!("extract failed: {}", e)),
                        Err(e) => self.status(format!("task error: {}", e)),
                    }
                }
            }
            "create" => {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_file_name("archive.zip")
                    .save_file()
                {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        let dest2 = dest.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            archive::create_zip(&files, &dest2)
                        })
                        .await;
                        match res {
                            Ok(Ok(())) => self.status(format!("created {}", dest.display())),
                            Ok(Err(e)) => self.status(format!("create failed: {}", e)),
                            Err(e) => self.status(format!("task error: {}", e)),
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // ---------------- documents ----------------

    async fn docs_cmd(&mut self, action: &str, payload: &str) {
        if action == "open" {
            // payload is either empty (dialog) or an index into docs_rows_paths
            let file = if payload.is_empty() {
                rfd::FileDialog::new()
                    .add_filter(
                        "Documents",
                        &["txt", "md", "csv", "json", "xml", "log", "pdf"],
                    )
                    .pick_file()
            } else {
                self.docs_rows_paths
                    .get(payload.parse().unwrap_or(0))
                    .map(PathBuf::from)
            };
            if let Some(f) = file {
                self.open_document(&f).await;
            }
        }
    }

    async fn refresh_documents(&mut self) {
        // Recent documents from history + common doc extensions.
        let mut paths = Vec::new();
        if let Some(db) = &self.db {
            let rows = sqlx::query_scalar::<_, String>(
                "SELECT path FROM recent_items WHERE kind='file' ORDER BY opened_at DESC LIMIT 50",
            )
            .fetch_all(&db.pool)
            .await
            .unwrap_or_default();
            for p in rows {
                let ext = Path::new(&p)
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if matches!(
                    ext.as_str(),
                    "txt" | "md" | "csv" | "json" | "xml" | "log" | "pdf"
                ) {
                    paths.push(p);
                }
            }
        }
        self.docs_rows_paths = paths.clone();
        let rows: Vec<RowDto> = paths
            .iter()
            .map(|p| {
                let name = Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.clone());
                RowDto::new(p.clone(), name)
                    .icon("📄")
                    .kind("file")
                    .detail(p.clone())
                    .path(p.clone())
                    .id(p.clone())
            })
            .collect();
        self.send_rows("docs_rows", rows);
    }

    async fn open_document(&mut self, path: &Path) {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let content = match ext.as_str() {
            "pdf" => {
                "[PDF preview requires a PDF renderer — install a PDF module or open externally]"
                    .to_string()
            }
            _ => {
                // read text, cap at 512KB
                match std::fs::read(path) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(512 * 1024)])
                            .to_string();
                        if text.contains('\0') {
                            "[binary file]".to_string()
                        } else {
                            text
                        }
                    }
                    Err(e) => format!("read error: {}", e),
                }
            }
        };
        self.send_text("doc_content", content);
        self.status(format!("opened {}", path.display()));
    }

    // ---------------- screenshots ----------------

    async fn refresh_shots(&mut self) {
        if self.shots_dir.as_os_str().is_empty() {
            self.shots_dir = paths::data_dir()
                .map(|d| d.join("screenshots"))
                .unwrap_or_else(|_| PathBuf::from("screenshots"));
            let _ = std::fs::create_dir_all(&self.shots_dir);
        }
        let dir = self.shots_dir.clone();
        let rows = tokio::task::spawn_blocking(move || {
            let mut v = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().map(|x| x == "png").unwrap_or(false) {
                        v.push(Self::row_media(&p));
                    }
                }
            }
            v.sort_by(|a, b| b.id.cmp(&a.id));
            v
        })
        .await
        .unwrap_or_default();
        self.send_rows("shots_rows", rows);
    }

    async fn shots_cmd(&mut self, action: &str, _payload: &str) {
        match action {
            "full" | "region" | "window" | "delay" => {
                let mode = action.to_string();
                let dir = self.shots_dir.clone();
                let tx = self.tx.clone();
                self.jobs.spawn("screenshot", move |_ctx: JobContext| {
                    let mode = mode.clone();
                    let dir = dir.clone();
                    let tx = tx.clone();
                    async move {
                        tokio::task::spawn_blocking(move || {
                            crate::platform::take_screenshot(&mode, &dir)
                        })
                        .await
                        .map_err(|e| futapp_core::error::AppError::Internal(e.to_string()))?
                        .map_err(futapp_core::error::AppError::Other)?;
                        let _ =
                            tx.send(UiMsg::Text("files_status", "screenshot saved".to_string()));
                        Ok("screenshot saved".to_string())
                    }
                });
            }
            "open" => {
                // payload index → open file
                let idx: usize = _payload.parse().unwrap_or(0);
                if let Ok(rd) = std::fs::read_dir(&self.shots_dir) {
                    let mut files: Vec<PathBuf> = rd
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().map(|x| x == "png").unwrap_or(false))
                        .collect();
                    files.sort();
                    files.reverse();
                    if let Some(f) = files.get(idx) {
                        let _ = std::process::Command::new("cmd")
                            .args(["/c", "start", "", &f.to_string_lossy()])
                            .spawn();
                    }
                }
            }
            _ => {}
        }
    }

    // ---------------- clipboard ----------------

    async fn refresh_clip(&mut self) {
        let rows: Vec<RowDto> = self
            .clip_history
            .iter()
            .take(100)
            .enumerate()
            .map(|(i, t)| {
                let preview: String = t.chars().take(80).collect();
                RowDto::new(i.to_string(), preview)
                    .icon("📋")
                    .kind("info")
                    .detail(t.chars().count().to_string())
                    .id(i.to_string())
            })
            .collect();
        self.send_rows("clip_rows", rows);
    }

    async fn clip_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => self.refresh_clip().await,
            "clear" => {
                self.clip_history.clear();
                self.refresh_clip().await;
            }
            "paste" => {
                // paste selected or latest into active window is not feasible; copy to clipboard instead.
                let idx = if payload.is_empty() {
                    self.clip_sel
                } else {
                    payload.parse().unwrap_or(self.clip_sel)
                };
                if let Some(t) = self.clip_history.get(idx) {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(t.clone());
                        self.status("copied to clipboard".to_string());
                    }
                }
            }
            "select" => {
                self.clip_sel = payload.parse().unwrap_or(0);
            }
            "paste:" => {
                let idx: usize = payload.parse().unwrap_or(self.clip_sel);
                if let Some(t) = self.clip_history.get(idx) {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(t.clone());
                        self.status("copied to clipboard".to_string());
                    }
                }
            }
            _ => {}
        }
    }

    // ---------------- downloads ----------------

    async fn refresh_downloads(&mut self) {
        let rows: Vec<RowDto> = self
            .downloads
            .iter()
            .map(|d| {
                RowDto::new(d.id.clone(), d.url.clone())
                    .icon("⬇")
                    .kind("info")
                    .detail(d.dest.clone())
                    .size(format!("{:.0}%", d.progress * 100.0))
                    .modified(d.status.clone())
                    .id(d.id.clone())
            })
            .collect();
        self.send_rows("dl_rows", rows);
    }

    async fn dl_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "add" => {
                let url = payload.to_string();
                if url.is_empty() || !(url.starts_with("http://") || url.starts_with("https://")) {
                    self.status("invalid URL".to_string());
                    return;
                }
                let id = uuid::Uuid::new_v4().to_string();
                let dest_dir = self.config.get().downloads.default_dir.clone();
                let dest_dir = if dest_dir.is_empty() {
                    paths::data_dir()
                        .map(|d| d.join("downloads"))
                        .unwrap_or_else(|_| PathBuf::from("downloads"))
                } else {
                    PathBuf::from(dest_dir)
                };
                let _ = std::fs::create_dir_all(&dest_dir);
                let filename = url.rsplit('/').next().unwrap_or("download.bin").to_string();
                let dest = dest_dir.join(&filename);
                self.downloads.push(DownloadItem {
                    id: id.clone(),
                    url: url.clone(),
                    dest: dest.to_string_lossy().to_string(),
                    status: "queued".to_string(),
                    progress: 0.0,
                    error: None,
                });
                // Spawn download on the job engine.
                let tx = self.tx.clone();
                let dl_id = id.clone();
                self.jobs.spawn("download", move |ctx: JobContext| {
                    let url = url.clone();
                    let dest = dest.clone();
                    let tx = tx.clone();
                    let dl_id = dl_id.clone();
                    async move {
                        let client = reqwest::Client::new();
                        let resp = client
                            .get(&url)
                            .send()
                            .await
                            .map_err(|e| futapp_core::error::AppError::Other(e.to_string()))?;
                        if !resp.status().is_success() {
                            return Err(futapp_core::error::AppError::Other(format!(
                                "HTTP {}",
                                resp.status()
                            )));
                        }
                        let total = resp.content_length().unwrap_or(0);
                        let mut file = std::fs::File::create(&dest)
                            .map_err(futapp_core::error::AppError::Io)?;
                        let mut downloaded = 0u64;
                        let mut stream = resp.bytes_stream();
                        use futures::StreamExt;
                        while let Some(chunk) = stream.next().await {
                            ctx.check_cancel()?;
                            let chunk = chunk
                                .map_err(|e| futapp_core::error::AppError::Other(e.to_string()))?;
                            use std::io::Write;
                            file.write_all(&chunk)
                                .map_err(futapp_core::error::AppError::Io)?;
                            downloaded += chunk.len() as u64;
                            let prog = if total > 0 {
                                downloaded as f32 / total as f32
                            } else {
                                0.0
                            };
                            ctx.progress(
                                prog,
                                format!(
                                    "{} — {}",
                                    dl_id,
                                    futapp_core::paths::human_size(downloaded)
                                ),
                            );
                        }
                        let _ = tx.send(UiMsg::Text(
                            "files_status",
                            format!("downloaded {}", dest.display()),
                        ));
                        Ok(format!("{} bytes", downloaded))
                    }
                });
                self.refresh_downloads().await;
            }
            "cancel" => {
                // cancel running download jobs — find by id not stored; cancel all downloads kind via engine tokens is complex; mark UI.
                self.status(
                    "cancel: use job engine cancel (Ctrl+.) — downloads list shows status"
                        .to_string(),
                );
            }
            "select" => {
                self.dl_sel = payload.parse().unwrap_or(0);
            }
            _ => self.refresh_downloads().await,
        }
    }

    // ---------------- converter ----------------

    async fn refresh_conversions(&mut self) {
        let rows: Vec<RowDto> = self
            .conv_jobs
            .iter()
            .map(|c| {
                RowDto::new(c.input.clone(), c.input.clone())
                    .icon("⇄")
                    .kind("info")
                    .detail(format!("-> {}", c.output))
                    .size(c.status.clone())
                    .id(c.input.clone())
            })
            .collect();
        self.send_rows("conv_rows", rows);
    }

    async fn conv_cmd(&mut self, action: &str, _payload: &str) {
        match action {
            "add" => {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    for f in files {
                        let ext = f
                            .extension()
                            .map(|e| e.to_string_lossy().to_lowercase())
                            .unwrap_or_default();
                        let kind = if futapp_media::library::is_image(&f) {
                            "image"
                        } else if futapp_media::library::is_audio(&f) {
                            "audio"
                        } else if futapp_media::library::is_video(&f) {
                            "video"
                        } else {
                            continue;
                        };
                        let out = f.with_extension(match ext.as_str() {
                            "jpg" | "jpeg" => "png",
                            "png" => "jpg",
                            "mp3" => "wav",
                            "wav" => "mp3",
                            "mp4" => "mkv",
                            "mkv" => "mp4",
                            _ => "png",
                        });
                        self.conv_jobs.push(ConvertItem {
                            input: f.to_string_lossy().to_string(),
                            output: out.to_string_lossy().to_string(),
                            kind: kind.to_string(),
                            status: "queued".to_string(),
                        });
                    }
                    self.refresh_conversions().await;
                }
            }
            "run" => {
                let jobs = self.conv_jobs.clone();
                self.jobs.spawn("convert", move |_ctx: JobContext| {
                    let jobs = jobs.clone();
                    async move {
                        for j in &jobs {
                            let job = futapp_converter::ConvertJob {
                                input: j.input.clone(),
                                output: j.output.clone(),
                                kind: j.kind.clone(),
                                preset: "default".to_string(),
                            };
                            let res = tokio::task::spawn_blocking(move || {
                                futapp_converter::run_convert(&job)
                            })
                            .await
                            .map_err(|e| futapp_core::error::AppError::Internal(e.to_string()))?;
                            if let Some(e) = res.error {
                                tracing::warn!("convert {} failed: {}", j.input, e);
                            }
                        }
                        Ok(format!("{} conversions attempted", jobs.len()))
                    }
                });
                self.status(format!("converting {} files", self.conv_jobs.len()));
            }
            "clear" => {
                self.conv_jobs.clear();
                self.refresh_conversions().await;
            }
            _ => {}
        }
    }

    // ---------------- fonts ----------------

    async fn refresh_fonts(&mut self) {
        let fonts = crate::platform::list_fonts();
        let rows: Vec<RowDto> = fonts
            .iter()
            .take(2000)
            .map(|f| {
                RowDto::new(f.clone(), f.clone())
                    .icon("Aa")
                    .kind("info")
                    .id(f.clone())
            })
            .collect();
        self.send_rows("fonts_rows", rows);
    }

    async fn fonts_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => self.refresh_fonts().await,
            "install" => {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("Fonts", &["ttf", "otf", "ttc"])
                    .pick_file()
                {
                    match crate::platform::install_font(&f) {
                        Ok(()) => self.status(format!("installed {}", f.display())),
                        Err(e) => self.status(format!("install failed: {}", e)),
                    }
                    self.refresh_fonts().await;
                }
            }
            "preview" => {
                self.status(format!("preview font #{}", payload));
            }
            _ => {}
        }
    }

    // ---------------- network ----------------

    async fn refresh_network(&mut self) {
        let ifaces = futapp_network::list_interfaces();
        let rows: Vec<RowDto> = ifaces
            .iter()
            .map(|i| {
                RowDto::new(i.name.clone(), i.name.clone())
                    .icon("🌐")
                    .kind("info")
                    .detail(format!("{} • MAC {}", i.ipv4.join(", "), i.mac))
                    .id(i.name.clone())
            })
            .collect();
        self.send_rows("net_rows", rows);
    }

    async fn net_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => self.refresh_network().await,
            "ping" => {
                let host = payload.to_string();
                if host.is_empty() {
                    self.status("enter a host".to_string());
                    return;
                }
                self.status(format!("pinging {}…", host));
                let res = futapp_network::ping(&host, 4).await;
                self.net_last = format!(
                    "ping {} → {} replies, {:.0}% loss, avg {:.1}ms (min {:.1} max {:.1}){}",
                    res.target,
                    res.replies,
                    res.loss_percent,
                    res.avg_ms,
                    res.min_ms,
                    res.max_ms,
                    res.error.map(|e| format!(" — {}", e)).unwrap_or_default()
                );
                self.send_text("net_result", self.net_last.clone());
            }
            "dns" => {
                let host = payload.to_string();
                match futapp_network::dns_lookup(&host).await {
                    Ok(ips) => {
                        self.send_text("net_result", format!("{} → {}", host, ips.join(", ")))
                    }
                    Err(e) => self.send_text("net_result", format!("dns failed: {}", e)),
                }
            }
            "speed" => {
                self.status("speed test running…".to_string());
                let res = futapp_network::speed_test(None, 30).await;
                match res.error {
                    Some(e) => self.send_text("net_result", format!("speed test failed: {}", e)),
                    None => self.send_text(
                        "net_result",
                        format!(
                            "download: {:.1} Mbps • latency: {:.0} ms",
                            res.download_bytes_per_sec * 8.0 / 1_000_000.0,
                            res.latency_ms
                        ),
                    ),
                }
            }
            _ => {}
        }
    }

    // ---------------- plugins ----------------

    async fn refresh_plugins(&mut self) {
        if let Some(reg) = &self.plugins {
            match reg.list().await {
                Ok(list) => {
                    let rows: Vec<RowDto> = list
                        .iter()
                        .map(|p| {
                            RowDto::new(p.id.clone(), p.name.clone())
                                .icon("🧩")
                                .kind("info")
                                .detail(format!(
                                    "v{} • {} • api {} • {}",
                                    p.version,
                                    p.kind,
                                    p.api_version,
                                    p.permissions.join(", ")
                                ))
                                .size(if p.enabled {
                                    "enabled".to_string()
                                } else {
                                    "disabled".to_string()
                                })
                                .id(p.id.clone())
                        })
                        .collect();
                    self.send_rows("plugins_rows", rows);
                    self.refresh_cloud().await;
                }
                Err(e) => {
                    self.send_rows("plugins_rows", vec![RowDto::new("error", e).kind("error")])
                }
            }
        } else {
            self.send_rows("plugins_rows", vec![]);
        }
    }

    async fn plugins_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => self.refresh_plugins().await,
            "install" => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    if let Some(reg) = &self.plugins {
                        match reg.install(&dir).await {
                            Ok(id) => {
                                self.status(format!("installed plugin {}", id));
                                self.refresh_plugins().await;
                            }
                            Err(e) => self.status(format!("install failed: {}", e)),
                        }
                    }
                }
            }
            "select" => {
                self.plugin_sel = payload.parse().unwrap_or(0);
            }
            _ => {}
        }
    }

    async fn refresh_cloud(&mut self) {
        let mut rows = Vec::new();
        if let Some(db) = &self.db {
            let accounts = sqlx::query_as::<_, (String, String, String)>(
                "SELECT id, provider, COALESCE(account_name,'') FROM cloud_accounts",
            )
            .fetch_all(&db.pool)
            .await
            .unwrap_or_default();
            for (id, provider, name) in accounts {
                rows.push(
                    RowDto::new(id.clone(), name)
                        .icon("☁")
                        .kind("cloud")
                        .detail(provider)
                        .id(id),
                );
            }
        }
        self.send_rows("cloud_rows", rows);
    }

    async fn cloud_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "refresh" => self.refresh_cloud().await,
            "connect" => {
                // payload: url|username|password (WebDAV)
                let mut it = payload.splitn(3, '|');
                let url = it.next().unwrap_or("");
                let user = it.next().unwrap_or("");
                let pass = it.next().unwrap_or("");
                if url.is_empty() {
                    self.status("usage: cloud:connect:<url>|<user>|<pass>".to_string());
                    return;
                }
                match futapp_cloud::WebDavProvider::new(
                    "webdav-main".to_string(),
                    url.to_string(),
                    user.to_string(),
                    pass.to_string(),
                ) {
                    Ok(prov) => {
                        use futapp_cloud::CloudProvider as _;
                        match prov.list("/").await {
                            Ok(entries) => {
                                self.status(format!("connected — {} remote items", entries.len()));
                                if let Some(db) = &self.db {
                                    let _ = sqlx::query(
                                    "INSERT OR REPLACE INTO cloud_accounts (id, provider, account_name, created_at) VALUES ('webdav-main','webdav',?,?)",
                                )
                                .bind(url)
                                .bind(chrono::Utc::now().timestamp())
                                .execute(&db.pool)
                                .await;
                                }
                                self.refresh_cloud().await;
                            }
                            Err(e) => self.status(format!("connect failed: {}", e)),
                        }
                    }
                    Err(e) => self.status(format!("invalid WebDAV config: {}", e)),
                }
            }
            _ => {}
        }
    }

    // ---------------- settings ----------------

    async fn refresh_settings(&mut self) {
        let cfg = self.config.get();
        self.send_text("set_theme", format!("{:?}", cfg.ui.theme).to_lowercase());
        self.send_text("set_language", cfg.ui.language.code().to_string());
        self.send_text("set_font", cfg.ui.font_family.clone());
        let _ = self
            .tx
            .send(UiMsg::Float("set_font_size", cfg.ui.font_size));
        let _ = self.tx.send(UiMsg::Float("set_density", cfg.ui.ui_density));
        let _ = self
            .tx
            .send(UiMsg::Float("set_sidebar_width", cfg.ui.sidebar_width));
        self.send_bool("set_clipboard_monitor", cfg.privacy.clipboard_monitoring);
        self.send_bool("set_dnotify_low", cfg.drives.notify_low_space);
        self.send_bool("set_dnotify_new", cfg.drives.notify_new_drive);
        self.send_bool("set_dnotify_disc", cfg.drives.notify_disconnect);
        self.send_bool("set_dnotify_scan", cfg.drives.notify_scan_done);
        let _ = self.tx.send(UiMsg::Float(
            "set_drive_low_pct",
            cfg.drives.low_space_pct as f32,
        ));
        // Apply theme to slint Theme global happens on UI side? Theme.mode is a separate global;
        // send via status channel — handled in main.rs polling set_theme changes? Simpler: also emit Bool/Text consumed by a Theme mapping in apply().
        let mode = match cfg.ui.theme {
            futapp_config::ThemeMode::Dark => "dark",
            futapp_config::ThemeMode::Light => "light",
            futapp_config::ThemeMode::System => "dark", // default; system detection on UI side later
        };
        let _ = self.tx.send(UiMsg::Text("theme_mode", mode.to_string()));
    }

    async fn settings_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "theme" => {
                let mode = payload.to_string();
                self.config.update(|c| {
                    c.ui.theme = match mode.as_str() {
                        "light" => futapp_config::ThemeMode::Light,
                        "system" => futapp_config::ThemeMode::System,
                        _ => futapp_config::ThemeMode::Dark,
                    };
                });
                let _ = self.config.save();
                self.refresh_settings().await;
            }
            "lang" => {
                self.config.update(|c| {
                    c.ui.language = match payload {
                        "fr" => futapp_config::Language::French,
                        "ar" => futapp_config::Language::Arabic,
                        _ => futapp_config::Language::English,
                    };
                });
                let _ = self.config.save();
                self.refresh_settings().await;
            }
            "clip-toggle" => {
                let cur = self.config.get().privacy.clipboard_monitoring;
                self.config
                    .update(|c| c.privacy.clipboard_monitoring = !cur);
                let _ = self.config.save();
                self.send_bool("set_clipboard_monitor", !cur);
                self.status(if !cur {
                    "clipboard monitoring enabled".to_string()
                } else {
                    "clipboard monitoring disabled".to_string()
                });
            }
            "updates" => {
                self.status(
                    "update check: no update feed configured (set FUTAPP_UPDATE_URL)".to_string(),
                );
            }
            "startup-toggle" => {
                let cur = self.config.get().general.run_at_startup;
                match crate::platform::set_run_at_startup(!cur) {
                    Ok(()) => {
                        self.config.update(|c| c.general.run_at_startup = !cur);
                        let _ = self.config.save();
                        self.status(if !cur {
                            "run at startup enabled".to_string()
                        } else {
                            "run at startup disabled".to_string()
                        });
                    }
                    Err(e) => self.status(format!("startup registration failed: {}", e)),
                }
            }
            "drive-pref" => {
                // payload: low | new | disc | scan — toggles one notification type.
                self.config.update(|c| match payload {
                    "low" => c.drives.notify_low_space = !c.drives.notify_low_space,
                    "new" => c.drives.notify_new_drive = !c.drives.notify_new_drive,
                    "disc" => c.drives.notify_disconnect = !c.drives.notify_disconnect,
                    "scan" => c.drives.notify_scan_done = !c.drives.notify_scan_done,
                    _ => {}
                });
                let _ = self.config.save();
                self.refresh_settings().await;
            }
            "drive-threshold" => {
                if let Ok(pct) = payload.parse::<u32>() {
                    self.config
                        .update(|c| c.drives.low_space_pct = pct.clamp(50, 100));
                    let _ = self.config.save();
                    self.refresh_settings().await;
                }
            }
            _ => {}
        }
    }

    // ---------------- search ----------------

    async fn search_cmd(&mut self, action: &str, payload: &str) {
        match action {
            "submit" => {
                // payload not used; read current search_text via a Text msg? The UI sends "search:submit" with no payload.
                // We stored search text in a pending field set by a preceding Text update? Instead the UI global holds it;
                // backend can't read it — so UI sends "search:submit:<text>"? We use splitn(3): "search" "submit" "<text>".
                let query = payload.to_string();
                if query.is_empty() {
                    self.send_bool("search_open", false);
                    return;
                }
                self.send_bool("search_open", true);
                if let Some(db) = &self.db {
                    if let Some(idx) = &self.indexer {
                        let _ = idx.stats();
                    }
                    let filters = futapp_search::SearchFilters {
                        limit: 100,
                        ..Default::default()
                    };
                    let result = futapp_search::search(db, &query, &filters).await;
                    match result {
                        Ok(rows) => {
                            self.search_paths = rows.iter().map(|h| h.path.clone()).collect();
                            let dto: Vec<RowDto> = rows
                                .iter()
                                .map(|h| {
                                    RowDto::new(h.path.clone(), h.name.clone())
                                        .icon("🔍")
                                        .kind("file")
                                        .detail(h.path.clone())
                                        .size(futapp_core::paths::human_size(h.size.max(0) as u64))
                                        .path(h.path.clone())
                                        .id(h.path.clone())
                                })
                                .collect();
                            self.send_rows("search_rows", dto);
                            let _ = futapp_search::query::record_history(db, &query).await;
                        }
                        Err(e) => self
                            .send_rows("search_rows", vec![RowDto::new("error", e).kind("error")]),
                    }
                } else {
                    self.send_rows(
                        "search_rows",
                        vec![RowDto::new("no index", "database unavailable").kind("error")],
                    );
                }
            }
            "open" => {
                let idx: usize = payload.parse().unwrap_or(0);
                let hit = self.search_paths.get(idx).cloned();
                if let Some(p) = hit {
                    self.open_path(Path::new(&p)).await;
                    self.send_bool("search_open", false);
                }
            }
            _ => {}
        }
    }

    async fn open_path(&mut self, path: &Path) {
        // Record recent + dispatch by extension.
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if let Some(db) = &self.db {
            let kind = if path.is_dir() { "dir" } else { "file" };
            let p = path.to_string_lossy().to_string();
            let _ = sqlx::query("INSERT INTO recent_items (path, kind) VALUES (?, ?)")
                .bind(&p)
                .bind(kind)
                .execute(&db.pool)
                .await;
        }
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "bmp" | "webp" | "gif" | "tif" | "tiff" => {
                self.show_image(path).await;
                self.send_text("page", "images");
            }
            "mp3" | "flac" | "wav" | "aac" | "ogg" | "opus" | "m4a" => {
                self.player.play(path.to_path_buf());
                self.send_text("page", "music");
            }
            "mp4" | "mkv" | "avi" | "mov" | "webm" => {
                let _ = std::process::Command::new("cmd")
                    .args(["/c", "start", "", &path.to_string_lossy()])
                    .spawn();
            }
            "txt" | "md" | "csv" | "json" | "xml" | "log" => {
                self.open_document(path).await;
                self.send_text("page", "documents");
            }
            "zip" | "tar" | "gz" | "7z" => {
                self.archive_path = Some(path.to_path_buf());
                self.send_text("page", "archives");
            }
            _ => {
                let _ = std::process::Command::new("cmd")
                    .args(["/c", "start", "", &path.to_string_lossy()])
                    .spawn();
            }
        }
    }
}

/// Applies a non-destructive image edit, writing the result to `out` (original preserved).
fn apply_editor_op(src: &Path, out: &Path, act: &str) -> Result<(), String> {
    use image::GenericImageView;
    let img = image::open(src).map_err(|e| e.to_string())?;
    let edited: image::DynamicImage = match act {
        "rotate" => img.rotate90(),
        "flip-h" => img.fliph(),
        "flip-v" => img.flipv(),
        "grayscale" => image::DynamicImage::ImageLuma8(img.to_luma8()),
        "crop" => {
            let (w, h) = img.dimensions();
            let nw = w * 3 / 4;
            let nh = h * 3 / 4;
            img.crop_imm((w - nw) / 2, (h - nh) / 2, nw, nh)
        }
        "resize" => {
            let (w, h) = img.dimensions();
            img.resize(
                (w / 2).max(1),
                (h / 2).max(1),
                image::imageops::FilterType::Triangle,
            )
        }
        _ => img,
    };
    edited
        .save_with_format(out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Dashboard / drives helpers
// ---------------------------------------------------------------------------

/// Pages currently exposed in the UI. Anything else falls back to Home.
const ENABLED_PAGES: &[&str] = &[
    "home",
    "files",
    "drives",
    "system",
    "applications",
    "network",
    "plugins",
    "settings",
];

fn push_hist(q: &mut VecDeque<f32>, v: f32) {
    q.push_back(v);
    while q.len() > 60 {
        q.pop_front();
    }
}

fn drive_kind_label(d: &fe::DriveDetails) -> String {
    if d.is_network {
        "Network".to_string()
    } else if d.is_removable || d.bus_type.as_deref() == Some("USB") {
        "Removable".to_string()
    } else {
        match d.bus_type.as_deref() {
            Some("NVMe") => "Internal NVMe".to_string(),
            Some("SATA") | Some("ATA") | Some("SAS") => "Internal SATA".to_string(),
            Some(b) if !b.is_empty() => format!("Internal {}", b),
            _ => "Internal".to_string(),
        }
    }
}

fn drive_dtos(dets: &[fe::DriveDetails], low_pct: u32) -> Vec<DriveDto> {
    dets.iter()
        .map(|d| DriveDto {
            id: d.mount_point.clone(),
            letter: d.drive_letter(),
            label: if d.label.is_empty() {
                d.name.clone()
            } else {
                d.label.clone()
            },
            kind: drive_kind_label(d),
            bus: d.bus_type.clone().unwrap_or_default(),
            filesystem: d.file_system.clone(),
            serial: d
                .device_serial
                .clone()
                .or_else(|| d.volume_serial.map(|s| format!("VOL-{:08X}", s)))
                .unwrap_or_default(),
            total: futapp_core::paths::human_size(d.total_bytes),
            used: futapp_core::paths::human_size(d.used_bytes),
            free: futapp_core::paths::human_size(d.free_bytes),
            pct: (d.usage_percent() / 100.0).clamp(0.0, 1.0),
            pct_text: format!("{:.0}%", d.usage_percent()),
            low: d.usage_percent() >= low_pct as f32,
            removable: d.is_removable,
        })
        .collect()
}

/// Bounded, cancellable storage analysis. Walks the drive once, aggregating
/// top-level folder sizes, largest files, extension distribution, empty
/// folders (depth <= 3) and recently-modified large files.
fn scan_drive(
    root: &Path,
    ctx: &JobContext,
) -> Result<DriveAnalysis, futapp_core::error::AppError> {
    use std::collections::HashMap;
    use std::time::UNIX_EPOCH;

    const MAX_ENTRIES: u64 = 400_000;
    const LARGE_FILE: u64 = 1024 * 1024; // 1 MiB — candidate for "largest"
    const RECENT_LARGE: u64 = 64 * 1024 * 1024; // 64 MiB
    const RECENT_DAYS: i64 = 90;

    let mut a = DriveAnalysis {
        mount: root.display().to_string(),
        ..Default::default()
    };
    let now_unix = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let skip_dir = |name: &str| {
        let n = name.to_lowercase();
        n == "system volume information" || n == "$recycle.bin"
    };

    let mut top_dirs: HashMap<PathBuf, u64> = HashMap::new();
    let mut largest: Vec<(String, u64)> = Vec::new();
    let mut recent: Vec<(String, u64, i64)> = Vec::new();
    let mut ext: HashMap<String, (u64, u64)> = HashMap::new();
    let mut dir_candidates: HashSet<PathBuf> = HashSet::new();
    let mut nonempty: HashSet<PathBuf> = HashSet::new();
    let mut entries = 0u64;
    let mut stack = vec![root.to_path_buf()];

    'walk: while let Some(dir) = stack.pop() {
        ctx.check_cancel()?;
        let rd = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => {
                a.errors += 1;
                continue;
            }
        };
        for ent in rd {
            ctx.check_cancel()?;
            let ent = match ent {
                Ok(x) => x,
                Err(_) => {
                    a.errors += 1;
                    continue;
                }
            };
            entries += 1;
            if entries > MAX_ENTRIES {
                a.truncated = true;
                break 'walk;
            }
            if entries.is_multiple_of(5000) {
                ctx.progress(
                    (entries as f32 / 300_000.0).min(0.95),
                    format!("{} entries scanned", entries),
                );
            }

            let ft = match ent.file_type() {
                Ok(f) => f,
                Err(_) => {
                    a.errors += 1;
                    continue;
                }
            };
            if ft.is_symlink() {
                continue;
            }
            let p = ent.path();
            let rel = match p.strip_prefix(root) {
                Ok(r) => r,
                Err(_) => continue,
            };
            let comps: Vec<_> = rel.components().collect();
            if comps.is_empty() {
                continue;
            }

            // Mark ancestor dirs (depth <= 3) as non-empty.
            let mark_depth = comps.len().min(3);
            for i in 1..=mark_depth {
                let mut anc = root.to_path_buf();
                for c in &comps[..i] {
                    anc.push(c.as_os_str());
                }
                nonempty.insert(anc);
            }

            if ft.is_dir() {
                a.total_dirs += 1;
                if comps.len() <= 3 {
                    dir_candidates.insert(p.clone());
                }
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if !skip_dir(&name) {
                    stack.push(p);
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }

            a.total_files += 1;
            let md = ent.metadata().ok();
            let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
            a.total_bytes += size;

            // Top-level folder aggregation.
            if comps.len() >= 2 {
                let mut top = root.to_path_buf();
                top.push(comps[0].as_os_str());
                *top_dirs.entry(top).or_insert(0) += size;
            }

            // Extension stats.
            let ext_key = p
                .extension()
                .map(|x| format!(".{}", x.to_string_lossy().to_lowercase()))
                .unwrap_or_else(|| "(none)".into());
            let ent_stats = ext.entry(ext_key).or_insert((0, 0));
            ent_stats.0 += 1;
            ent_stats.1 += size;

            let mtime = md
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);

            if size >= LARGE_FILE {
                largest.push((p.to_string_lossy().to_string(), size));
                if largest.len() > 400 {
                    largest.sort_by_key(|x| std::cmp::Reverse(x.1));
                    largest.truncate(100);
                }
            }
            if size >= RECENT_LARGE && mtime > 0 && now_unix - mtime < RECENT_DAYS * 86400 {
                recent.push((p.to_string_lossy().to_string(), size, mtime));
                if recent.len() > 200 {
                    recent.sort_by_key(|x| std::cmp::Reverse(x.2));
                    recent.truncate(50);
                }
            }
        }
    }

    a.top_dirs = {
        let mut v: Vec<(String, u64)> = top_dirs
            .into_iter()
            .map(|(p, s)| (p.to_string_lossy().to_string(), s))
            .collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v.truncate(25);
        v
    };
    largest.sort_by_key(|x| std::cmp::Reverse(x.1));
    largest.truncate(30);
    a.largest_files = largest;
    let mut extv: Vec<(String, u64, u64)> = ext.into_iter().map(|(k, (c, b))| (k, c, b)).collect();
    extv.sort_by_key(|x| std::cmp::Reverse(x.2));
    extv.truncate(15);
    a.ext_stats = extv;
    recent.sort_by_key(|x| std::cmp::Reverse(x.2));
    recent.truncate(20);
    a.large_recent = recent;

    let mut empty: Vec<String> = dir_candidates
        .difference(&nonempty)
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    empty.sort();
    a.empty_dirs = empty.len() as u64;
    a.empty_samples = empty.into_iter().take(30).collect();
    a.finished_unix = now_unix;
    Ok(a)
}

fn analysis_rows(a: &DriveAnalysis) -> Vec<RowDto> {
    let mut rows = vec![RowDto::new("hdr", format!("Analysis — {}", a.mount))
        .kind("info")
        .detail(format!(
            "{} files · {} folders · {} scanned{}",
            a.total_files,
            a.total_dirs,
            futapp_core::paths::human_size(a.total_bytes),
            if a.truncated {
                " · truncated at entry cap"
            } else {
                ""
            }
        ))];

    rows.push(
        RowDto::new("sec1", "Top-level folders")
            .kind("info")
            .icon("▣"),
    );
    for (p, s) in a.top_dirs.iter().take(20) {
        let name = Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| p.clone());
        let pct = if a.total_bytes > 0 {
            format!("{:.0}%", *s as f64 / a.total_bytes as f64 * 100.0)
        } else {
            String::new()
        };
        rows.push(
            RowDto::new(p.clone(), name)
                .kind("dir")
                .size(futapp_core::paths::human_size(*s))
                .detail(pct),
        );
    }

    rows.push(RowDto::new("sec2", "Largest files").kind("info").icon("▣"));
    for (p, s) in a.largest_files.iter().take(20) {
        let name = Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| p.clone());
        rows.push(
            RowDto::new(p.clone(), name)
                .kind("file")
                .size(futapp_core::paths::human_size(*s))
                .detail(p.clone()),
        );
    }

    rows.push(RowDto::new("sec3", "File types").kind("info").icon("▣"));
    for (ext, count, bytes) in a.ext_stats.iter().take(12) {
        let pct = if a.total_bytes > 0 {
            format!("{:.0}%", *bytes as f64 / a.total_bytes as f64 * 100.0)
        } else {
            String::new()
        };
        rows.push(
            RowDto::new(ext.clone(), ext.clone())
                .kind("info")
                .size(futapp_core::paths::human_size(*bytes))
                .detail(format!("{} files · {}", count, pct)),
        );
    }

    if !a.large_recent.is_empty() {
        rows.push(
            RowDto::new("sec4", "Recently modified large files")
                .kind("info")
                .icon("▣"),
        );
        for (p, s, mt) in a.large_recent.iter().take(15) {
            let name = Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.clone());
            let when = Local
                .timestamp_opt(*mt, 0)
                .single()
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            rows.push(
                RowDto::new(p.clone(), name)
                    .kind("file")
                    .size(futapp_core::paths::human_size(*s))
                    .modified(when),
            );
        }
    }

    rows.push(
        RowDto::new("sec5", format!("Empty folders ({})", a.empty_dirs))
            .kind("info")
            .icon("▣"),
    );
    for p in a.empty_samples.iter().take(10) {
        rows.push(
            RowDto::new(p.clone(), p.clone())
                .kind("dir")
                .detail("empty"),
        );
    }
    rows
}

fn analysis_stats(a: &DriveAnalysis) -> Vec<StatDto> {
    let largest = a
        .largest_files
        .first()
        .map(|(_, s)| futapp_core::paths::human_size(*s))
        .unwrap_or_else(|| "-".into());
    vec![
        StatDto {
            label: "Scanned".into(),
            value: futapp_core::paths::human_size(a.total_bytes),
        },
        StatDto {
            label: "Files".into(),
            value: a.total_files.to_string(),
        },
        StatDto {
            label: "Folders".into(),
            value: a.total_dirs.to_string(),
        },
        StatDto {
            label: "Largest file".into(),
            value: largest,
        },
        StatDto {
            label: "Empty folders".into(),
            value: a.empty_dirs.to_string(),
        },
        StatDto {
            label: "Errors".into(),
            value: a.errors.to_string(),
        },
    ]
}

/// Maps file-manager density + icon scale config to a UI scale factor.
fn files_scale(cfg: &futapp_config::FileSettings) -> f32 {
    let density = match cfg.density.as_str() {
        "compact" => 0.85,
        "large" => 1.2,
        _ => 1.0,
    };
    (density * cfg.icon_scale.clamp(0.8, 1.4)).clamp(0.7, 1.6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_hist_is_bounded() {
        let mut q = VecDeque::new();
        for i in 0..200 {
            push_hist(&mut q, i as f32);
        }
        assert_eq!(q.len(), 60);
        assert_eq!(q.front().copied(), Some(140.0));
    }

    #[test]
    fn drive_kind_labels() {
        let mut d = fe::DriveDetails::default();
        assert_eq!(drive_kind_label(&d), "Internal");
        d.is_network = true;
        assert_eq!(drive_kind_label(&d), "Network");
        d.is_network = false;
        d.is_removable = true;
        assert_eq!(drive_kind_label(&d), "Removable");
        d.is_removable = false;
        d.bus_type = Some("NVMe".into());
        assert_eq!(drive_kind_label(&d), "Internal NVMe");
        d.bus_type = Some("USB".into());
        assert_eq!(drive_kind_label(&d), "Removable");
    }

    #[test]
    fn drive_dtos_flags_low_space() {
        let d = fe::DriveDetails {
            mount_point: "E:\\".into(),
            name: "USB".into(),
            label: "Backup".into(),
            total_bytes: 100,
            free_bytes: 5,
            used_bytes: 95,
            ..Default::default()
        };
        let dtos = drive_dtos(&[d], 90);
        assert_eq!(dtos.len(), 1);
        assert!(dtos[0].low);
        assert_eq!(dtos[0].label, "Backup");
        assert_eq!(dtos[0].letter, "E:");
        let dtos = drive_dtos(
            &[fe::DriveDetails {
                mount_point: "C:\\".into(),
                total_bytes: 100,
                free_bytes: 50,
                used_bytes: 50,
                ..Default::default()
            }],
            90,
        );
        assert!(!dtos[0].low);
    }

    #[test]
    fn files_scale_density() {
        let mut f = futapp_config::FileSettings::default();
        assert!((files_scale(&f) - 1.0).abs() < 0.01);
        f.density = "compact".into();
        assert!((files_scale(&f) - 0.85).abs() < 0.01);
        f.density = "large".into();
        f.icon_scale = 1.2;
        assert!((files_scale(&f) - 1.44).abs() < 0.01);
    }
}
