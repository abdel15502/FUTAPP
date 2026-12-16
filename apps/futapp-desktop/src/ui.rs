//! Applies backend updates to the Slint globals on the UI thread.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::dto::{DriveDto, RowDto, StatDto, UiMsg};
use crate::{App, FutDrive, FutRow, FutStat, MainWindow};

pub struct UiBridge {
    app: MainWindow,
}

impl UiBridge {
    pub fn new(app: MainWindow) -> Self {
        Self { app }
    }

    pub fn apply(&self, msg: UiMsg) {
        let g = self.app.global::<App>();
        match msg {
            UiMsg::Rows(key, rows) => {
                let model = ModelRc::from(Rc::new(VecModel::from(
                    rows.into_iter().map(row_to_slint).collect::<Vec<_>>(),
                )));
                match key {
                    "home_drives" => g.set_home_drives(model),
                    "home_recent" => g.set_home_recent(model),
                    "home_apps" => g.set_home_apps(model),
                    "home_jobs" => g.set_home_jobs(model),
                    "files_rows" => g.set_files_rows(model),
                    "images_rows" => g.set_images_rows(model),
                    "music_rows" => g.set_music_rows(model),
                    "videos_rows" => g.set_videos_rows(model),
                    "storage_rows" => g.set_storage_rows(model),
                    "dup_rows" => g.set_dup_rows(model),
                    "cleaner_rows" => g.set_cleaner_rows(model),
                    "sys_procs" => g.set_sys_procs(model),
                    "apps_rows" => g.set_apps_rows(model),
                    "archives_rows" => g.set_archives_rows(model),
                    "docs_rows" => g.set_docs_rows(model),
                    "shots_rows" => g.set_shots_rows(model),
                    "clip_rows" => g.set_clip_rows(model),
                    "dl_rows" => g.set_dl_rows(model),
                    "conv_rows" => g.set_conv_rows(model),
                    "fonts_rows" => g.set_fonts_rows(model),
                    "net_rows" => g.set_net_rows(model),
                    "plugins_rows" => g.set_plugins_rows(model),
                    "jobs_rows" => g.set_jobs_rows(model),
                    "cloud_rows" => g.set_cloud_rows(model),
                    "fav_rows" => g.set_fav_rows(model),
                    "search_rows" => g.set_search_rows(model),
                    _ => {}
                }
            }
            UiMsg::Drives(key, drives) => {
                let model = ModelRc::from(Rc::new(VecModel::from(
                    drives.into_iter().map(drive_to_slint).collect::<Vec<_>>(),
                )));
                match key {
                    "dash_drives" => g.set_dash_drives(model),
                    "drv_drives" => g.set_drv_drives(model),
                    _ => {}
                }
            }
            UiMsg::Floats(key, vals) => {
                let v = ModelRc::from(Rc::new(slint::VecModel::from(vals)));
                match key {
                    "cpu_history" => g.set_cpu_history(v),
                    "ram_history" => g.set_ram_history(v),
                    "net_down_hist" => g.set_net_down_hist(v),
                    "net_up_hist" => g.set_net_up_hist(v),
                    _ => {}
                }
            }
            UiMsg::Stat(key, stats) => {
                let model = ModelRc::from(Rc::new(VecModel::from(
                    stats.into_iter().map(stat_to_slint).collect::<Vec<_>>(),
                )));
                match key {
                    "home_stats" => g.set_home_stats(model),
                    "storage_stats" => g.set_storage_stats(model),
                    "sys_stats" => g.set_sys_stats(model),
                    _ => {}
                }
            }
            UiMsg::Text(key, val) => match key {
                "files_path" => g.set_files_path(val.into()),
                "files_status" => g.set_files_status(val.into()),
                "viewer_info" => g.set_viewer_info(val.into()),
                "editor_status" => g.set_editor_status(val.into()),
                "now_playing" => g.set_now_playing(val.into()),
                "playback_state" => g.set_playback_state(val.into()),
                "dup_status" => g.set_dup_status(val.into()),
                "cleaner_status" => g.set_cleaner_status(val.into()),
                "doc_content" => g.set_doc_content(val.into()),
                "net_result" => g.set_net_result(val.into()),
                "cpu_model" => g.set_cpu_model(val.into()),
                "cpu_usage_text" => g.set_cpu_usage_text(val.into()),
                "ram_pct_text" => g.set_ram_pct_text(val.into()),
                "cpu_cores" => g.set_cpu_cores(val.into()),
                "cpu_freq" => g.set_cpu_freq(val.into()),
                "ram_text" => g.set_ram_text(val.into()),
                "uptime_text" => g.set_uptime_text(val.into()),
                "boot_text" => g.set_boot_text(val.into()),
                "net_down" => g.set_net_down(val.into()),
                "net_up" => g.set_net_up(val.into()),
                "net_rx_total" => g.set_net_rx_total(val.into()),
                "net_tx_total" => g.set_net_tx_total(val.into()),
                "net_iface" => g.set_net_iface(val.into()),
                "net_status" => g.set_net_status(val.into()),
                "drv_status" => g.set_drv_status(val.into()),
                "drv_selected" => g.set_drv_selected(val.into()),
                "notice" => g.set_notice(val.into()),
                "files_view" => g.set_files_view(val.into()),
                "status_text" => g.set_status_text(val.into()),
                "page" => g.set_page(val.into()),
                "page_title" => g.set_page_title(val.into()),
                "set_theme" => g.set_set_theme(val.into()),
                "set_language" => g.set_set_language(val.into()),
                "set_font" => g.set_set_font(val.into()),
                _ => {}
            },
            UiMsg::Float(key, v) => match key {
                "playback_progress" => g.set_playback_progress(v),
                "files_ui_scale" => g.set_files_ui_scale(v),
                "set_font_size" => g.set_set_font_size(v),
                "set_density" => g.set_set_density(v),
                "set_sidebar_width" => g.set_set_sidebar_width(v),
                "set_drive_low_pct" => g.set_set_drive_low_pct(v),
                _ => {}
            },
            UiMsg::Bool(key, v) => match key {
                "files_show_hidden" => g.set_files_show_hidden(v),
                "search_open" => g.set_search_open(v),
                "sidebar_collapsed" => g.set_sidebar_collapsed(v),
                "set_clipboard_monitor" => g.set_set_clipboard_monitor(v),
                "set_dnotify_low" => g.set_set_dnotify_low(v),
                "set_dnotify_new" => g.set_set_dnotify_new(v),
                "set_dnotify_disc" => g.set_set_dnotify_disc(v),
                "set_dnotify_scan" => g.set_set_dnotify_scan(v),
                _ => {}
            },
            UiMsg::ImageTo(key, w, h, rgba) => {
                if let Some(img) = slint_image(w, h, &rgba) {
                    match key {
                        "viewer_image" => g.set_viewer_image(img),
                        "editor_image" => g.set_editor_image(img),
                        _ => {}
                    }
                }
            }
            UiMsg::Status(s) => g.set_status_text(s.into()),
            UiMsg::Fullscreen(on) => {
                self.app.window().set_fullscreen(on);
                g.set_fullscreen(on);
            }
            UiMsg::FullscreenToggle => {
                let on = !self.app.window().is_fullscreen();
                self.app.window().set_fullscreen(on);
                g.set_fullscreen(on);
            }
            UiMsg::Quit => {
                self.app.hide().ok();
                let _ = slint::quit_event_loop();
            }
        }
    }
}

fn slint_image(w: u32, h: u32, rgba: &[u8]) -> Option<slint::Image> {
    if w == 0 || h == 0 || rgba.len() != w as usize * h as usize * 4 {
        return None;
    }
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba, w, h);
    Some(slint::Image::from_rgba8(buf))
}

fn row_to_slint(r: RowDto) -> FutRow {
    FutRow {
        id: SharedString::from(r.id),
        label: SharedString::from(r.label),
        detail: SharedString::from(r.detail),
        icon: SharedString::from(r.icon),
        kind: SharedString::from(r.kind),
        size: SharedString::from(r.size),
        modified: SharedString::from(r.modified),
        path: SharedString::from(r.path),
    }
}

fn stat_to_slint(s: StatDto) -> FutStat {
    FutStat {
        label: SharedString::from(s.label),
        value: SharedString::from(s.value),
    }
}

fn drive_to_slint(d: DriveDto) -> FutDrive {
    FutDrive {
        id: SharedString::from(d.id),
        letter: SharedString::from(d.letter),
        label: SharedString::from(d.label),
        kind: SharedString::from(d.kind),
        bus: SharedString::from(d.bus),
        filesystem: SharedString::from(d.filesystem),
        serial: SharedString::from(d.serial),
        total: SharedString::from(d.total),
        used: SharedString::from(d.used),
        free: SharedString::from(d.free),
        pct: d.pct,
        pct_text: SharedString::from(d.pct_text),
        low: d.low,
        removable: d.removable,
    }
}
