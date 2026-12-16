# FUTAPP User Guide

## Getting around

The left sidebar lists every module. The top bar shows the current page and
the global search box (Ctrl+F). The status bar shows the last operation
result and background job states.

## Home

Dashboard with live CPU/RAM stats, drive cards, recent files and apps,
favorite folders and running background jobs. Data refreshes automatically.

## Files

- Navigate with Back / Forward / Up buttons or breadcrumbs.
- Click a folder to enter it; click a file to open it with its associated
  module (images → viewer, audio → player, docs → viewer).
- Select an item, then use the action buttons: Copy, Move, Rename, Delete
  (moves to the Recycle Bin after confirmation), New folder/file.
- Toggle hidden files with the eye button.

## Images & Image Editor

- Images: open a folder or file, navigate with prev/next, set wallpaper,
  start a slideshow.
- Editor: open an image, apply Rotate / Flip / Grayscale / Crop / Resize.
  Every operation writes a **new** `*_edited.png` — the original is never
overwritten. Use Save As to choose a destination.

## Music & Videos

- Music: add folders, pick a track, use Play/Pause/Stop/Shuffle/Prev/Next.
  The now-playing label shows the current track.
- Videos: add folders and play — videos open in your default player until
  the embedded engine ships.

## Storage, Duplicates, Cleaner

- Storage: drive overview + Scan all (background job with progress).
- Duplicates: pick a folder → staged scan (size → quick hash → SHA-256).
  Review groups and Export the report. Nothing is deleted automatically.
- Cleaner: scan safe temp/cache locations, then Clean selected categories.
  Only allow-listed roots are ever touched.

## System & Applications

- System: live CPU/RAM/swap/uptime/network stats and the process list.
- Applications: installed software from the registry; launch or inspect.
  The Startup view lists boot items; Settings can register FUTAPP itself
  to run at login (opt-in).

## Utilities

- Archives: browse zip/tar/gz/bz2/xz, extract (safe: no path traversal),
  or create a zip from selected files.
- Documents: open txt/md/csv/json/xml/log files; content shown in-app.
- Screenshots: Full / Region / Window / Delay — saves PNG to
  `%APPDATA%/FUTAPP/screenshots`.
- Clipboard: paste history (monitoring is opt-in in Settings → Privacy).
- Downloads: paste an http(s) URL to queue a download with live progress.
- Converter: add media files and run conversions (image built-in;
  audio/video need FFmpeg on PATH).
- Fonts: installed font inventory, preview, install .ttf/.otf for your user.
- Network: interfaces, ping, DNS lookup, speed test.

## Settings

Theme (dark/light/system), accent color, language (en/fr/ar), font,
sidebar width, clipboard monitoring, run-at-startup, update check.

## Privacy notes

- No telemetry. Nothing leaves your machine.
- Clipboard history is off by default.
- Deletes go to the Recycle Bin unless you explicitly empty it via the
  Cleaner (which only touches temp/cache locations).
