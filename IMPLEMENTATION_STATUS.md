# FUTAPP Implementation Status

_Last updated: Premium UI / Liquid Glass / Dashboard & Drives upgrade._

## Legend

- ✅ implemented and compiling
- 🟡 partially implemented
- ⬜ not started

## Phase 1 — Foundation

| Item | Status | Notes |
|------|--------|-------|
| Cargo workspace | ✅ | 15 crates + desktop app, `cargo check --workspace` clean |
| Slint shell | ✅ | Sidebar nav for all 21 modules, page router, topbar, status bar |
| Themes | 🟡 | Dark/light/accent/system-detect; custom theme files not yet loaded |
| Config | ✅ | TOML, atomic save, module visibility map |
| Database | ✅ | SQLite WAL + versioned migrations (all required tables) |
| Job engine | ✅ | Bounded concurrency, cancel tokens, progress broadcast |
| i18n | ⬜ | en/fr/ar files not yet wired at runtime |
| Shortcuts | ⬜ | configurable shortcut map not yet implemented |

## Module backends (all compile)

| Module | Backend | UI page | Status |
|--------|---------|---------|--------|
| Files | ✅ listdir/ops/hash/thumbs | ✅ | 🟡 ops wired: nav, copy/move/delete/rename prompt, hidden toggle |
| Images | ✅ decode_rgba, EXIF | ✅ | 🟡 viewer works; rotate/flip route to editor |
| Image editor | ✅ basic ops → new PNG | ✅ | 🟡 rotate/flip-h/v/grayscale/crop/resize; no undo/sliders yet |
| Music | ✅ library scan + rodio | ✅ | 🟡 play/pause/stop/shuffle/prev-next; no EQ/visualizer/lyrics |
| Videos | 🟡 system-player handoff | ✅ | ⬜ embedded player pending (libmpv) |
| Storage | ✅ drives + analyzer job | ✅ | 🟡 scan-all works; no treemap yet |
| Duplicates | ✅ 3-stage hash pipeline | ✅ | 🟡 scan/export; per-file select/delete pending |
| System | ✅ sysinfo snapshot | ✅ | 🟡 CPU/RAM/swap/uptime/net/procs |
| Applications | ✅ registry uninstall enum | ✅ | 🟡 list/launch; uninstall prompt pending |
| Cleaner | ✅ safe-root scan/delete | ✅ | 🟡 category scan + clean |
| Archives | ✅ zip/tar/gz/bz2/xz | ✅ | 🟡 browse/extract/create |
| Documents | ✅ text formats | ✅ | 🟡 txt/md/csv/json/xml/log; PDF placeholder text |
| Screenshots | ✅ `screenshots` crate | ✅ | 🟡 full/region/window/delay → PNG file |
| Clipboard | ✅ arboard | ✅ | 🟡 manual copy/paste; monitoring opt-in flag stored |
| Downloads | ✅ reqwest stream + progress | ✅ | 🟡 add/cancel; pause/resume/hash pending |
| Converter | 🟡 image crate + ffmpeg probe | ✅ | 🟡 queue/run; presets minimal |
| Fonts | ✅ registry inventory + install | ✅ | 🟡 list/install/preview-status |
| Network | ✅ ifaces/ping/dns/speed | ✅ | 🟡 working |
| Plugins | ✅ manifest/registry/IPC core | ✅ | 🟡 install/list; example plugin pending |
| Cloud | ✅ provider trait + WebDAV + CredMan | 🟡 | ⬜ accounts UI pending |
| Search | ✅ FTS5 indexer | ✅ | 🟡 submit/open wired |

## Premium UI / Liquid Glass / Dashboard & Drives upgrade

| Item | Status | Notes |
|------|--------|-------|
| Liquid Glass design system | ✅ | `ui/glass.slint`: GlassPanel/Card/Button/IconButton/Input/ProgressBar/MetricCard/Dialog/Tooltip/Sidebar + FutSpark; translucent surfaces over gradient backdrop, radius tokens, dark+light themes, custom accent preserved |
| Rounded folder icons | ✅ | `FolderIcon` component (rounded folder glyph, tone variants: dir/file/warn/media/app), used in file rows + tile views |
| File Manager display modes | ✅ | Details / list / tiles (grid+gallery) views, density (compact/comfortable/large) + icon-scale config, sortable columns, persisted via `files_view` settings |
| Home dashboard | ✅ | Live CPU (model/cores/freq/%/history sparkline), RAM (used/total/%/sparkline), uptime (days/h:m + boot time), drives overview, network throughput (down/up rates, RX/TX totals, iface, status, normalized history), recent apps |
| Recent apps | ✅ | Real data from `HKCU\...\UserAssist` ROT13 launch history (name/path/last-run/run-count); honest empty state when unavailable |
| Drives management center | ✅ | New "Drives" page: overview cards + detail panel (label/fs/serial/bus/mount/ro/removable), storage analysis job (top folders, largest files, ext distribution, recent large files, empty folders) with progress + cancel |
| Drive health honesty | ✅ | SMART/temp/perf counters shown as "Not available" — only real Windows volume/bus/serial data displayed |
| Drive notifications | ✅ | Low-space (configurable 80/90/95%), new-drive, disconnect, scan-done alerts → in-app banner; toggles in Settings |
| Dashboard plumbing | ✅ | `UiMsg::Floats` model, background tick (120ms UI drain, metrics on slower cadence), no UI-thread blocking |
| Tests | ✅ | 8 unit tests: history bounding, drive DTO/low-space/kind labels, density scale, ROT13, drive enumeration smoke, usage math |
| Safety | ✅ | Analysis is read-only + cancellable; no format/delete/partition/eject-destructive ops added |

## Known limitations (honest list)

- Video playback uses the system default player — no embedded engine yet.
- PDF viewing shows a placeholder — no PDF renderer bundled.
- RAR unsupported (no legally-compatible backend bundled).
- Image editor lacks undo/redo and slider-based adjustments.
- Clipboard monitoring stores history only when enabled; image clipboard entries not yet captured.
- Downloads: no pause/resume or hash verification UI yet.
- Installer/portable packaging **verified end-to-end**: silent install,
  app launch, silent uninstall (files/shortcuts/registry all cleaned,
  `%APPDATA%\FUTAPP` data preserved), portable ZIP auto-detects `./data`
  and keeps `futapp.db`/cache inside it.
- Dashboard widget drag/resize/reorder not implemented (fixed responsive grid);
  widget hide/show and refresh interval not yet configurable.
- Drives center: no SMART/temperature/perf counters (shown as "Not available");
  no treemap view, no drive eject tool yet; scan covers top-level aggregation
  (full recursive detail deferred for very large drives).
- File Manager: column resize/reorder, grouping, tabs/split view, context menus
  and drag-and-drop feedback still pending; view modes cover details/list/tiles.
- `cargo clippy --workspace --all-targets -- -D warnings` passes for code;
  cargo manifest "unused dependency" warnings remain (informational only).
- Localization files exist as structure; runtime switching partially wired.

## Build verification

- `cargo check --workspace` — clean.
- `cargo fmt --all` — applied.
- `cargo clippy --workspace --all-targets -- -D warnings` — **passes** (only
  informational cargo manifest unused-dependency warnings remain).
- `cargo test --workspace` — **8 tests pass** (drive DTOs, history bounds,
  density scale, ROT13, drive enumeration smoke).
- `cargo build -p futapp-desktop` — **succeeds** (~11 min cold, ~1.5 min incremental).
  Binary: `target/debug/futapp-desktop.exe` (~840 MB debug, windows-gnu).
- Smoke test — app launches, main window stays up (verified 2×).
- `cargo build --release -p futapp-desktop` — **succeeds** (~12 min cold,
  ~4 min incremental). Binary: `target/release/futapp-desktop.exe` (~28 MB).
- **Dist artifacts verified**: `dist/FUTAPP_Setup_1.0.0_x64.exe` (8.9 MB,
  NSIS silent install → files/Start Menu shortcut/registry OK; silent
  uninstall cleans all, preserves user data), `dist/FUTAPP_Portable_1.0.0_x64.zip`
  (12.6 MB; extracted copy runs and writes `futapp.db`+cache into `./data`),
  `dist/FUTAPP_Checksums.txt` (SHA-256), `dist/FUTAPP_Release_Notes.md`.
- Portable mode: `futapp_core::paths::data_dir()` auto-detects `./data/`
  next to the exe (or `FUTAPP_PORTABLE` env var) → self-contained portable
  package; installed mode keeps using `%APPDATA%\FUTAPP`.

## Packaging

- `installer/futapp.nsi` — NSIS per-user installer (no admin), Start Menu +
  optional desktop shortcut, Add/Remove Programs entry, working uninstaller
  that preserves `%APPDATA%\FUTAPP` user data. MUI2, EN/FR/AR languages.
- `scripts/build.ps1` — release build + staging (`dist/staging/FUTAPP.exe`,
  docs, empty `data/` marker dir for portable mode).
- `scripts/build-portable.ps1` — `dist/FUTAPP_Portable_1.0.0_x64.zip` +
  SHA-256 checksums + release notes.
- `scripts/build-installer.ps1` — `dist/FUTAPP_Setup_1.0.0_x64.exe` via
  bundled portable NSIS (`tools/nsis`, `scripts/bootstrap-nsis.ps1`).
- `scripts/check-dependencies.ps1` — toolchain check (rustc/cargo/gcc/
  makensis/ffmpeg/git).

## Session checkpoint

Phase 1 compile-fix loop is **complete**: every crate and the full Slint UI
compile, link and run on `x86_64-pc-windows-gnu`. All 21 module pages are
wired to real backend services through the channel bridge. Remaining work is
depth per module (see Known limitations) plus tests.
