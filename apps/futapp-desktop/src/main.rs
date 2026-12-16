mod backend;
mod dto;
mod platform;
mod ui;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use slint::{ComponentHandle, Timer};
use tokio::sync::mpsc;

use backend::Services;
use dto::{Cmd, UiMsg};
use futapp_config::Config;
use futapp_core::paths;
use futapp_database::Db;
use futapp_jobs::{JobEngine, JobRegistry};
use futapp_media::{AudioPlayer, MediaLibrary};
use futapp_plugins::PluginRegistry;
use futapp_search::Indexer;
use futapp_system::SystemMonitor;

slint::include_modules!();

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "futapp=info,warn".into()),
        )
        .init();

    let data = paths::ensure_data_dirs().expect("cannot create data dir");
    tracing::info!("FUTAPP data dir: {}", data.display());

    let config = Config::load(paths::config_file().expect("config path"));

    // UI -> backend commands (tokio unbounded; send is sync & cheap).
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Cmd>();
    // backend -> UI updates (std mpsc; polled by slint timer).
    let (ui_tx, ui_rx) = std::sync::mpsc::channel::<UiMsg>();

    let app = MainWindow::new().expect("failed to create main window");

    {
        let g = app.global::<App>();
        let tx = cmd_tx.clone();
        g.on_command(move |cmd: slint::SharedString| {
            let _ = tx.send(Cmd::Raw(cmd.to_string()));
        });
    }

    apply_theme(&app, &config);

    // Normal windowed launch; F11 toggles fullscreen (handled in the UI).
    app.window().set_fullscreen(false);
    app.global::<App>().set_fullscreen(false);

    let backend_config = config.clone();
    let backend_tx = ui_tx.clone();
    std::thread::Builder::new()
        .name("futapp-backend".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .expect("tokio runtime");
            rt.block_on(backend_main(backend_config, backend_tx, cmd_rx));
        })
        .expect("spawn backend");

    // UI thread: drain backend messages via a timer.
    let weak = app.as_weak();
    let rx = Arc::new(std::sync::Mutex::new(ui_rx));
    let rx2 = rx.clone();
    let timer = Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(120),
        move || {
            let Some(win) = weak.upgrade() else { return };
            let bridge = ui::UiBridge::new(win);
            let guard = rx2.lock().unwrap();
            while let Ok(msg) = guard.try_recv() {
                bridge.apply(msg);
            }
        },
    );

    app.run().expect("slint main loop");
}

fn parse_hex_color(s: &str) -> Option<slint::Color> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(slint::Color::from_rgb_u8(r, g, b))
}

fn apply_theme(app: &MainWindow, config: &Config) {
    let g = app.global::<Theme>();
    let cfg = config.get();
    let mode = match cfg.ui.theme {
        futapp_config::ThemeMode::Dark => "dark",
        futapp_config::ThemeMode::Light => "light",
        futapp_config::ThemeMode::System => detect_system_theme(),
    };
    g.set_mode(mode.into());
    if let Some(c) = parse_hex_color(&cfg.ui.accent_color) {
        g.set_accent(slint::Brush::SolidColor(c));
    }
    app.global::<App>().set_set_theme(mode.into());
}

fn detect_system_theme() -> &'static str {
    #[cfg(windows)]
    {
        if let Ok(key) = windows_registry::CURRENT_USER
            .open(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        {
            if let Ok(v) = key.get_u32("AppsUseLightTheme") {
                return if v == 0 { "dark" } else { "light" };
            }
        }
        "dark"
    }
    #[cfg(not(windows))]
    {
        "dark"
    }
}

async fn backend_main(
    config: Config,
    ui_tx: std::sync::mpsc::Sender<UiMsg>,
    mut cmd_rx: mpsc::UnboundedReceiver<Cmd>,
) {
    let db_path = paths::database_file().unwrap_or_else(|_| PathBuf::from("futapp.db"));
    let db: Option<futapp_database::SharedDb> = match Db::open(&db_path).await {
        Ok(d) => Some(Arc::new(d)),
        Err(e) => {
            tracing::error!("database open failed: {}", e);
            let _ = ui_tx.send(UiMsg::Status(format!("database unavailable: {}", e)));
            None
        }
    };

    let registry = JobRegistry::new();
    let jobs = Arc::new(JobEngine::new(registry, 4));
    let monitor = SystemMonitor::new();
    let player = Arc::new(AudioPlayer::new());
    let library = db.as_ref().map(|d| Arc::new(MediaLibrary::new(d.clone())));
    let plugins = db
        .as_ref()
        .map(|d| Arc::new(PluginRegistry::new(d.clone())));
    let indexer = db.as_ref().map(|d| Arc::new(Indexer::new(d.clone())));

    let mut svc = Services {
        config,
        db,
        jobs,
        monitor,
        player,
        library,
        plugins,
        indexer,
        tx: ui_tx.clone(),
        docs_rows_paths: Vec::new(),
        search_paths: Vec::new(),
        files_dir: dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
        files_history: Vec::new(),
        files_forward: Vec::new(),
        files_sel: 0,
        current_listing: Vec::new(),
        images_dir: Vec::new(),
        images_sel: 0,
        current_image: None,
        slideshow: false,
        editor_path: None,
        music_tracks: Vec::new(),
        music_sel: 0,
        music_queue: Vec::new(),
        videos_dir: Vec::new(),
        videos_sel: 0,
        dup_groups: Vec::new(),
        dup_sel: 0,
        cleaner_items: Vec::new(),
        cleaner_selected: std::collections::HashSet::new(),
        apps: Vec::new(),
        apps_sel: 0,
        archives_entries: Vec::new(),
        archive_path: None,
        shots_dir: PathBuf::new(),
        clip_history: Vec::new(),
        clip_sel: 0,
        downloads: Vec::new(),
        dl_sel: 0,
        conv_jobs: Vec::new(),
        net_last: String::new(),
        page: "files".to_string(),
        tick_count: 0,
        dash_cpu_hist: std::collections::VecDeque::new(),
        dash_ram_hist: std::collections::VecDeque::new(),
        dash_net_down_hist: std::collections::VecDeque::new(),
        dash_net_up_hist: std::collections::VecDeque::new(),
        last_net_rx: 0,
        last_net_tx: 0,
        last_net_time: std::time::Instant::now(),
        net_iface_name: String::new(),
        drv_details: Vec::new(),
        drv_sel: 0,
        drv_scan_job: None,
        drv_analysis: Arc::new(parking_lot::Mutex::new(None)),
        known_drives: std::collections::HashSet::new(),
        low_warned: std::collections::HashSet::new(),
        plugin_sel: 0,
        cloud_sel: 0,
        search_sel: 0,
    };

    if let Some(idx) = &svc.indexer {
        if svc.config.get().privacy.index_user_files {
            if let Some(home) = dirs::home_dir() {
                idx.set_roots(vec![home.join("Documents"), home.join("Desktop")]);
                let idx2 = idx.clone();
                tokio::spawn(async move {
                    if let Err(e) = idx2.run().await {
                        tracing::warn!("indexer: {}", e);
                    }
                });
            }
        }
    }

    svc.send_text("page", "files");
    svc.send_text("page_title", "Files");
    svc.refresh_files().await;

    let mut tick = tokio::time::interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(Cmd::Raw(s)) => svc.handle(&s).await,
                    None => break,
                }
            }
            _ = tick.tick() => {
                svc.tick().await;
            }
        }
    }
}
