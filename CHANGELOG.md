# Changelog

All notable changes to FUTAPP are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- Initial workspace scaffold: 15 crates + Slint desktop shell.
- Phase 1 foundation: config, database+migrations, job engine, themes,
  backend channel bridge, Windows platform integrations.
- Module backends: file engine, storage analyzer, duplicate finder, disk
  cleaner, system monitor, app/startup managers, archive manager,
  document viewer, screenshots, clipboard, downloads, converter, fonts,
  network tools, FTS5 search, plugin core, cloud abstraction (WebDAV +
  Credential Manager).
- Slint UI: 21 module pages, reusable components, dark/light themes.
- UI redesign: semantic theme tokens, elevated card chrome with subtle
  shadows, pill navigation with accent indicator, refined topbar/status
  bar, new indigo accent default (#6e6bff).
- Liquid-glass restyle: translucent gradient surfaces, hairline borders,
  rounder radii; app launches fullscreen (F11 toggles, Escape exits);
  installer + portable ZIP rebuilt.
- Premium Liquid Glass design system (`ui/glass.slint`): reusable
  GlassCard/Panel/Button/IconButton/Input/ProgressBar/MetricCard/Dialog/
  Tooltip/Sidebar components, FutSpark sparklines, radius tokens.
- File Manager: rounded `FolderIcon` glyphs, details/list/tiles (grid +
  gallery) view modes, density + icon-scale settings, sortable columns.
- Home dashboard: live CPU (model/cores/freq/usage history), RAM
  (used/total/%/history), uptime + boot time, drives overview, network
  throughput (rates, RX/TX totals, interface, status, history), recent
  applications from the Windows UserAssist launch history.
- Advanced Drives center: per-drive detail page (label, filesystem,
  volume/device serial, bus type NVMe/SATA/USB, mount, read-only,
  removable), cancellable storage analysis job (top folders, largest
  files, extension distribution, recent large files, empty folders),
  honest "Not available" for SMART/temperature/perf metrics, configurable
  low-space/new-drive/disconnect/scan notifications.
- Tests: 8 unit tests across file-engine, system, and desktop crates;
  `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Product focus narrowed to an Explorer alternative: Files restored as the
  landing page; media/utility modules (images, editor, music, videos,
  storage, duplicates, cleaner, archives, documents, screenshots, clipboard,
  downloads, converter, fonts) removed from the UI. Remaining modules:
  Home, Files, Drives, System, Applications, Network, Plugins, Settings.
  Backend falls back to Home for any deep-link to a removed module.
- Packaging: NSIS per-user installer (`installer/futapp.nsi`), portable ZIP
  support (`./data` auto-detection in `futapp_core::paths`), build scripts
  (`scripts/build*.ps1`, `check-dependencies.ps1`, `bootstrap-nsis.ps1`).

### Known limitations
- See IMPLEMENTATION_STATUS.md — video embedding, PDF rendering, i18n
  runtime, shortcuts pending.
