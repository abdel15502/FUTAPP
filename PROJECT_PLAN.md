# FUTAPP Project Plan

Phased delivery. Every phase must end in a working, compiling build.

## Phase 1 — Foundation ✅ (in progress)

- [x] Cargo workspace (`apps/futapp-desktop` + 14 library crates)
- [x] Slint shell: sidebar navigation, topbar, status bar, page router
- [x] Theme system (dark/light/accent, system detection)
- [x] TOML config with atomic save (`futapp-config`)
- [x] SQLite database + migrations (`futapp-database`)
- [x] Background job engine (`futapp-jobs`)
- [x] Backend service layer + channel bridge (`backend.rs`, `ui.rs`)
- [x] Windows platform integrations (`platform.rs`)
- [ ] Localization runtime (en/fr/ar string tables)
- [ ] Configurable keyboard shortcuts
- [ ] Documentation set

## Phase 2 — File management

- [x] File engine: listdir, copy/move/rename/delete (Recycle Bin), hash, thumbs
- [x] File manager UI shell (navigation, breadcrumbs, selection, operations)
- [ ] Multiple tabs, split-pane mode
- [ ] Drag and drop, context menus
- [ ] Batch rename, file/folder compare, folder sync
- [ ] File tags, favorites, network drives polish

## Phase 3 — Media

- [x] Image decode pipeline (`decode_rgba`), viewer page, EXIF info
- [x] Image editor ops (rotate/flip/grayscale/crop/resize → new file)
- [x] Music library scan, library DB, rodio playback engine
- [x] Video page (system-player handoff; embedded engine pending)
- [ ] Slideshow, equalizer, media keys, playback history/resume
- [ ] libmpv embedded playback (video + music)

## Phase 4 — Storage

- [x] Drive enumeration + storage page
- [x] Storage analyzer scan job (bounded walk, progress)
- [x] Duplicate finder (size → quick-hash → SHA-256 staging)
- [x] Disk cleaner (temp/cache scan, safe-root deletion)
- [x] Advanced Drives center (per-drive details, bus/serial/fs, analysis
  job with progress+cancel, low-space/new-drive notifications)
- [ ] Interactive treemap, scan history, export reports
- [ ] Large/old/empty file discovery polish
- [ ] Drive health metrics (SMART/temp/perf) where Windows exposes them

## Phase 5 — System

- [x] System monitor (CPU/RAM/swap/uptime/net via sysinfo 0.32)
- [x] Process list, installed-app enumeration (registry uninstall keys)
- [x] Startup item listing, run-at-startup registration
- [ ] GPU info, battery, disk activity detail
- [ ] Uninstall integration (explicit user confirmation)

## Phase 6 — Utilities

- [x] Archive manager (zip/tar/gz/bz2/xz, safe extraction)
- [x] Document viewer (txt/md/csv/json/xml/log; PDF placeholder)
- [x] Screenshot capture (full/region/window/delay via `screenshots`)
- [x] Clipboard history (opt-in monitoring)
- [x] Download manager (reqwest streaming, progress, cancel)
- [x] File converter (image via `image`; A/V/V via ffmpeg when present)
- [x] Font manager (inventory, preview, install via HKCU + AddFontResourceW)
- [x] Network tools (interfaces, ping, DNS, speed test)

## Phase 7 — Advanced

- [x] Global search index (SQLite FTS5, `futapp-search`)
- [x] Plugin system core (manifest, permissions, IPC, registry)
- [x] Cloud provider abstraction + WebDAV + Credential Manager tokens
- [ ] Google Drive / OneDrive / Dropbox OAuth flows
- [ ] Cloud transfer queue UI
- [ ] Custom theme editor, automatic updates (signed packages)

## Phase 8 — Production

- [ ] Integration pass, security audit, performance pass
- [ ] `scripts/build*.ps1` + Inno Setup installer (or documented alternative)
- [ ] Portable ZIP packaging, checksums, release notes
- [ ] Full test suite green, docs finalized
