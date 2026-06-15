use std::fs;
use std::path::PathBuf;

const BUNDLED_FONT: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

/// Prepare display environment for Linux/WSL before Floem/winit starts.
///
/// - Unsets `WAYLAND_DISPLAY` when the compositor socket is missing (common in WSL)
/// - Installs a bundled monospace font when system fonts are unavailable
pub fn prepare_display() {
    if let Ok(wayland_display) = std::env::var("WAYLAND_DISPLAY") {
        if !wayland_display.is_empty() {
            let runtime = std::env::var("XDG_RUNTIME_DIR")
                .unwrap_or_else(|_| "/run/user/1000".into());
            let socket = PathBuf::from(runtime).join(&wayland_display);
            if !socket.exists() {
                // SAFETY: called before any threads are spawned, at process startup.
                unsafe {
                    std::env::remove_var("WAYLAND_DISPLAY");
                }
            }
        }
    }

    let _ = prepare_fonts();
}

fn prepare_fonts() -> std::io::Result<PathBuf> {
    let font_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("~/.local/share"))
        .join("chrono-console")
        .join("fonts");
    fs::create_dir_all(&font_dir)?;

    let font_path = font_dir.join("JetBrainsMono-Regular.ttf");
    if !font_path.exists() {
        fs::write(&font_path, BUNDLED_FONT)?;
    }

    let conf_path = font_dir.join("fonts.conf");
    let conf = format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <dir>{}</dir>
  <match target="pattern">
    <test qual="any" name="family"><string>monospace</string></test>
    <edit name="family" mode="assign" binding="same"><string>JetBrains Mono</string></edit>
  </match>
  <match target="pattern">
    <test qual="any" name="family"><string>sans-serif</string></test>
    <edit name="family" mode="assign" binding="same"><string>JetBrains Mono</string></edit>
  </match>
</fontconfig>
"#,
        font_dir.display()
    );
    fs::write(&conf_path, conf)?;
    // SAFETY: called before Floem spawns threads, at process startup.
    unsafe {
        std::env::set_var("FONTCONFIG_FILE", &conf_path);
    }
    Ok(conf_path)
}
