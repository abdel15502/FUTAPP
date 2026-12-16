//! Windows platform integrations: wallpaper, fonts, screenshots, startup registration.

use std::path::{Path, PathBuf};

/// Sets the desktop wallpaper via SystemParametersInfoW (SPI_SETDESKWALLPAPER).
#[cfg(windows)]
pub fn set_wallpaper(image_path: &Path) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
    };

    let wide: Vec<u16> = image_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut core::ffi::c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .map_err(|e| format!("SystemParametersInfoW: {}", e))?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_wallpaper(_image_path: &Path) -> Result<(), String> {
    Err("wallpaper setting is only supported on Windows".into())
}

/// Lists installed font family names from the registry Fonts keys.
pub fn list_fonts() -> Vec<String> {
    #[cfg(windows)]
    {
        let mut fonts = std::collections::BTreeSet::new();
        let keys = [
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion\Fonts",
        ];
        for path in keys {
            if let Ok(key) = windows_registry::LOCAL_MACHINE.open(path) {
                if let Ok(values) = key.values() {
                    for (name, _value) in values {
                        // Registry value names look like "Arial (TrueType)"; strip suffix.
                        let family = name
                            .replace(" (TrueType)", "")
                            .replace(" (OpenType)", "")
                            .replace(" (All res)", "")
                            .trim()
                            .to_string();
                        if !family.is_empty() {
                            fonts.insert(family);
                        }
                    }
                }
            }
        }
        fonts.into_iter().collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Installs a font file for the current user (copies to %LOCALAPPDATA%\Microsoft\Windows\Fonts
/// and registers under HKCU Fonts key).
#[cfg(windows)]
pub fn install_font(font_file: &Path) -> Result<(), String> {
    let local = std::env::var("LOCALAPPDATA").map_err(|_| "LOCALAPPDATA not set".to_string())?;
    let fonts_dir = PathBuf::from(local)
        .join("Microsoft")
        .join("Windows")
        .join("Fonts");
    std::fs::create_dir_all(&fonts_dir).map_err(|e| e.to_string())?;
    let dest = fonts_dir.join(font_file.file_name().ok_or("bad font path")?);
    std::fs::copy(font_file, &dest).map_err(|e| e.to_string())?;

    // Register in HKCU\...\Fonts
    let key_path = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
    let key = windows_registry::CURRENT_USER
        .create(key_path)
        .map_err(|e| e.to_string())?;
    let value_name = font_file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Font".into());
    let reg_value = format!(
        "{} ({})",
        value_name,
        dest.file_name().unwrap_or_default().to_string_lossy()
    );
    key.set_string(&reg_value, dest.to_string_lossy())
        .map_err(|e| e.to_string())?;

    // Notify the system of the font change.
    unsafe {
        use windows::Win32::Graphics::Gdi::AddFontResourceW;
        let wide: Vec<u16> = dest
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        AddFontResourceW(windows::core::PCWSTR(wide.as_ptr()));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn install_font(_font_file: &Path) -> Result<(), String> {
    Err("font installation is only supported on Windows".into())
}

/// Captures the screen using the `screenshots` crate and saves a PNG.
/// `mode` is "full" | "region" | "window" | "delay" (delay = full after 5s handled by caller).
pub fn take_screenshot(mode: &str, out_dir: &Path) -> Result<PathBuf, String> {
    use screenshots::Screen;

    if mode == "delay" {
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    let screens = Screen::all().map_err(|e| e.to_string())?;
    let screen = screens.first().ok_or("no screen found")?;
    let img = screen.capture().map_err(|e| e.to_string())?;
    let name = format!(
        "futapp_{}.png",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    );
    let out = out_dir.join(name);
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    screenshots::image::DynamicImage::ImageRgba8(img)
        .save(&out)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Registers FUTAPP to run at Windows startup (opt-in).
#[cfg(windows)]
pub fn set_run_at_startup(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let key_path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    if enabled {
        let key = windows_registry::CURRENT_USER
            .create(key_path)
            .map_err(|e| e.to_string())?;
        key.set_string("FUTAPP", exe.to_string_lossy())
            .map_err(|e| e.to_string())?;
    } else {
        if let Ok(key) = windows_registry::CURRENT_USER.open(key_path) {
            let _ = key.remove_value("FUTAPP");
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_run_at_startup(_enabled: bool) -> Result<(), String> {
    Err("startup registration is only supported on Windows".into())
}

/// Invokes a shell verb ("properties", "eject", "open", ...) on a path via
/// ShellExecuteW. Returns an error string on failure.
#[cfg(windows)]
pub fn shell_verb(verb: &str, path: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;

    let to_wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let v = to_wide(verb);
    let p = to_wide(path);
    unsafe {
        let r = ShellExecuteW(
            None,
            PCWSTR(v.as_ptr()),
            PCWSTR(p.as_ptr()),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
        // ShellExecute returns an HINSTANCE; values <= 32 are errors.
        if (r.0 as isize) <= 32 {
            return Err(format!("ShellExecute '{}' failed ({})", verb, r.0 as isize));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn shell_verb(_verb: &str, _path: &str) -> Result<(), String> {
    Err("shell verbs are only supported on Windows".into())
}

/// Opens a path in Windows Explorer (optionally selecting the item).
#[cfg(windows)]
pub fn open_in_explorer(path: &Path, select: bool) -> Result<(), String> {
    let arg = if select {
        format!("/select,\"{}\"", path.display())
    } else {
        path.display().to_string()
    };
    std::process::Command::new("explorer.exe")
        .arg(arg)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn open_in_explorer(_path: &Path, _select: bool) -> Result<(), String> {
    Err("explorer is only available on Windows".into())
}
