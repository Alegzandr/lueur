//! Launch at login.
//!
//! Built exactly as the Tauri autostart plugin builds it (`auto-launch`,
//! named after the product, with `--minimized`, a LaunchAgent on macOS), so
//! the login item one version of Lueur wrote is the one the next reads and
//! rewrites, whichever shell draws its window.

use crate::MINIMIZED_ARG;
use auto_launch::{AutoLaunch, AutoLaunchBuilder};

/// The name the login item carries: the product's, as the plugin used.
const APP_NAME: &str = "Lueur";

/// The path the login item starts: the AppImage rather than the copy it
/// mounted, the executable elsewhere.
fn app_path() -> std::io::Result<String> {
    let exe = std::env::current_exe()?;
    // Trusted only when this process really runs from the mounted image, so
    // a stray variable cannot point the login item elsewhere.
    #[cfg(target_os = "linux")]
    if let Some(image) = crate::update::appimage() {
        return Ok(image.display().to_string());
    }
    #[cfg(target_os = "macos")]
    let exe = exe.canonicalize()?;
    Ok(exe.display().to_string())
}

/// `path` as the login item's command line must hold it.
///
/// Windows reads the Run value, and Linux the `.desktop` file's `Exec` key,
/// as a command line, and the library writes the path into it as is: left
/// bare, a path with a space (`C:\Users\Jane Doe\…`) would start whatever
/// program its first word names, if there is one, rather than Lueur. A
/// LaunchAgent lists the path on its own, and the library checks that it
/// exists, so on macOS it is left as it is.
fn command_path(path: &str) -> Result<String, String> {
    if cfg!(windows) {
        Ok(windows_quoted(path))
    } else if cfg!(target_os = "linux") {
        desktop_quoted(path).ok_or_else(|| format!("unusable path {path:?}"))
    } else {
        Ok(path.to_string())
    }
}

/// A Windows path between double quotes. No Windows path can hold a double
/// quote itself, so nothing inside needs escaping.
fn windows_quoted(path: &str) -> String {
    format!("\"{path}\"")
}

/// A path quoted as the Desktop Entry specification asks of an `Exec`
/// argument: between double quotes, with `"`, `` ` ``, `$` and `\` escaped by
/// a backslash, that backslash escaped again as every string value's is, and
/// `%` doubled so it is not read as a field code. A path holding a control
/// character (a line break would start a new key) is refused.
fn desktop_quoted(path: &str) -> Option<String> {
    if path.chars().any(char::is_control) {
        return None;
    }
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    Some(out)
}

fn launcher() -> Result<AutoLaunch, String> {
    let mut builder = AutoLaunchBuilder::new();
    builder.set_app_name(APP_NAME);
    builder.set_args(&[MINIMIZED_ARG]);
    builder.set_app_path(&command_path(&app_path().map_err(|e| e.to_string())?)?);
    #[cfg(target_os = "macos")]
    builder.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
    builder.build().map_err(|e| e.to_string())
}

/// Whether Lueur opens at login.
pub fn is_enabled() -> bool {
    launcher().and_then(|l| l.is_enabled().map_err(|e| e.to_string())) == Ok(true)
}

/// Open Lueur at login, or stop doing so.
pub fn set(enabled: bool) -> Result<(), String> {
    let l = launcher()?;
    if enabled { l.enable() } else { l.disable() }.map_err(|e| e.to_string())
}

/// An install or an update may have moved the executable: point an enabled
/// login item at where it is now.
pub fn refresh() {
    if is_enabled()
        && let Err(e) = set(true)
    {
        log::warn!("cannot update the login item: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_path_with_a_space_is_one_word() {
        assert_eq!(
            windows_quoted(r"C:\Users\Jane Doe\AppData\Local\Lueur\lueur-app.exe"),
            r#""C:\Users\Jane Doe\AppData\Local\Lueur\lueur-app.exe""#
        );
    }

    #[test]
    fn a_desktop_entry_path_is_quoted_and_escaped() {
        assert_eq!(
            desktop_quoted("/home/jane/My Apps/Lueur.AppImage").as_deref(),
            Some(r#""/home/jane/My Apps/Lueur.AppImage""#)
        );
        assert_eq!(
            desktop_quoted(r#"/a "b" $c `d` 100% e\f"#).as_deref(),
            Some(r#""/a \"b\" \$c \`d\` 100%% e\\\\f""#)
        );
        // A line break would add a key of its own to the file.
        assert_eq!(desktop_quoted("/tmp/x\nExec=/bin/sh"), None);
    }
}
