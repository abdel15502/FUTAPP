# Third-Party Licenses

FUTAPP is licensed under MIT OR Apache-2.0. This file lists the notable
dependencies and their licenses. The authoritative list is `Cargo.lock`
plus `cargo about` / `cargo deny` output (planned in CI scripts).

## Core stack

| Crate | License | Use |
|-------|---------|-----|
| slint | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR Apache-2.0 OR MIT | UI framework (Royalty-free license applies to FUTAPP's usage) |
| tokio | MIT | async runtime |
| serde / serde_json | MIT / Apache-2.0 | serialization |
| sqlx | MIT / Apache-2.0 | SQLite |
| sysinfo | MIT | system metrics |
| image | MIT OR Apache-2.0 | image decode/encode |
| rodio | MIT OR Apache-2.0 | audio playback |
| reqwest | MIT OR Apache-2.0 | HTTP downloads |
| windows / windows-core | MIT OR Apache-2.0 | Win32 FFI |
| windows-registry | MIT OR Apache-2.0 | registry access |
| zip / tar / flate2 / bzip2 / xz2 | MIT / Apache-2.0 | archives |
| kamadak-exif | MIT OR Apache-2.0 | EXIF metadata |
| sha2 | MIT OR Apache-2.0 | hashing |
| chrono | MIT OR Apache-2.0 | time |
| uuid | MIT OR Apache-2.0 / Apache-2.0 | IDs |
| tracing / tracing-subscriber | MIT | logging |
| rfd | MIT | file dialogs |
| arboard | Apache-2.0 | clipboard |
| screenshots | MIT | screen capture |
| trash | MIT | Recycle Bin deletes |
| walkdir / notify | Unlicense / CC0-1.0 / MIT-0 / Apache-2.0 | fs traversal / watch |
| dirs | MIT / Apache-2.0 | known folders |
| parking_lot | MIT OR Apache-2.0 | locks |
| rayon | MIT OR Apache-2.0 | CPU parallelism |
| toml | MIT OR Apache-2.0 | config |
| anyhow / thiserror | MIT OR Apache-2.0 | errors |

## Notes

- FFmpeg (when bundled for conversion) is LGPL/GPL — FUTAPP will invoke it
  as an external process and will NOT link it, keeping FUTAPP's license
  clean. Binary redistribution requires the corresponding license texts
  (planned in `THIRD_PARTY_LICENSES.md` generation script).
- libmpv (planned) is LGPL — will be dynamically loaded, not linked.
- No proprietary SDKs or paid services are used.
