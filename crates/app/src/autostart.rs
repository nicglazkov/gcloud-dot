//! Starting at login, the way each platform expects.
//!
//! Three genuinely different mechanisms, kept behind one two-function
//! interface. Each writes only inside the user's own account, so none of this
//! ever needs administrator rights.

use std::path::PathBuf;

/// The LaunchAgent label, which is also the bundle identifier, shared with the
/// app this one replaces so macOS treats the upgrade as the same application
/// rather than a second one.
///
/// Only macOS has anything to name: Windows uses a Startup shortcut and Linux a
/// desktop entry, neither of which carries an identifier.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const LABEL: &str = "com.nic.gclouddot";

/// Is the app registered to start at login?
pub fn is_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        plist_path().is_some_and(|p| p.exists())
    }
    #[cfg(target_os = "windows")]
    {
        startup_shortcut().is_some_and(|p| p.exists())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        desktop_entry_path().is_some_and(|p| p.exists())
    }
}

pub fn set_enabled(enabled: bool) -> std::io::Result<()> {
    if enabled {
        enable()
    } else {
        disable()
    }
}

fn executable() -> std::io::Result<PathBuf> {
    // Inside an AppImage, current_exe() is a file in the temporary mount
    // (/tmp/.mount_*), which is gone after the app quits. The runtime puts
    // the real file's path in $APPIMAGE.
    let exe = match std::env::var_os("APPIMAGE") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => std::env::current_exe()?,
    };
    if in_temp_dir(&exe) {
        return Err(std::io::Error::other(
            "the app is running from a temporary folder; move it somewhere permanent first",
        ));
    }
    Ok(exe)
}

/// A login item pointing into a shared temp folder runs whatever another
/// user puts there next, so those paths are refused.
fn in_temp_dir(p: &std::path::Path) -> bool {
    [
        "/tmp",
        "/var/tmp",
        "/dev/shm",
        "/private/tmp",
        "/private/var/tmp",
    ]
    .iter()
    .any(|d| p.starts_with(d))
}

// ---------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
fn plist_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| {
        h.join("Library/LaunchAgents")
            .join(format!("{LABEL}.plist"))
    })
}

#[cfg(target_os = "macos")]
fn enable() -> std::io::Result<()> {
    let exe = executable()?;
    let path = plist_path().ok_or_else(|| std::io::Error::other("no home directory"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // RunAtLoad only. No KeepAlive: if the user quits from the menu, the app
    // should stay quit until the next login rather than immediately reappear.
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{}</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#,
        exe.display()
    );
    std::fs::write(&path, plist)
}

#[cfg(target_os = "macos")]
fn disable() -> std::io::Result<()> {
    if let Some(path) = plist_path() {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

// -------------------------------------------------------------- Windows

/// A shortcut in the per-user Startup folder.
///
/// Chosen over a `Run` registry value because it is visible in Task Manager's
/// Startup tab, where a user who wants this gone will look for it first.
#[cfg(target_os = "windows")]
fn startup_shortcut() -> Option<PathBuf> {
    dirs::config_dir().map(|d| {
        d.join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("GCloud Dot.lnk")
    })
}

#[cfg(target_os = "windows")]
fn enable() -> std::io::Result<()> {
    let exe = executable()?;
    let link = startup_shortcut().ok_or_else(|| std::io::Error::other("no config directory"))?;
    if let Some(dir) = link.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Writing a .lnk by hand means implementing the Shell Link binary format;
    // asking the shell to do it is three lines and always correct.
    let script = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.Description = 'GCloud Dot'; \
         $s.Save()",
        link.display(),
        exe.display()
    );
    // A plain, readable command line with the console suppressed. Not
    // `-WindowStyle Hidden` and not `-EncodedCommand`: those two are the shape
    // Defender scores as a dropper, and neither is needed to avoid the flash.
    let status = gcloud_dot_core::proc::quiet("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            "could not create the startup shortcut",
        ))
    }
}

#[cfg(target_os = "windows")]
fn disable() -> std::io::Result<()> {
    if let Some(link) = startup_shortcut() {
        if link.exists() {
            std::fs::remove_file(link)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- Linux

#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_entry_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart").join("gcloud-dot.desktop"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn enable() -> std::io::Result<()> {
    let exe = executable()?;
    let path = desktop_entry_path().ok_or_else(|| std::io::Error::other("no config directory"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let entry = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=GCloud Dot\n\
         Comment=Shows how long your gcloud auth session has left\n\
         Exec=\"{}\"\n\
         Icon=gcloud-dot\n\
         Terminal=false\n\
         Categories=Utility;Development;\n\
         X-GNOME-Autostart-enabled=true\n",
        desktop_exec_quote(&exe.display().to_string())
    );
    std::fs::write(&path, entry)
}

/// Escapes a path for a quoted Exec= value (Desktop Entry spec: backslash,
/// double quote, backtick and dollar get a backslash, and % is doubled).
#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_exec_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '"' | '`' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn disable() -> std::io::Result<()> {
    if let Some(path) = desktop_entry_path() {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_do_not_panic_on_any_platform() {
        let _ = is_enabled();
    }

    #[test]
    fn temp_folders_are_refused() {
        assert!(in_temp_dir(std::path::Path::new(
            "/tmp/.mount_abc/usr/bin/gcloud-dot"
        )));
        assert!(in_temp_dir(std::path::Path::new("/dev/shm/x")));
        assert!(!in_temp_dir(std::path::Path::new(
            "/home/me/Apps/GCloud_Dot.AppImage"
        )));
        assert!(!in_temp_dir(std::path::Path::new("/tmpfoo/x")));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn exec_paths_are_quoted() {
        assert_eq!(
            desktop_exec_quote("/home/me/My Apps/a$b%c"),
            "/home/me/My Apps/a\\$b%%c"
        );
    }

    #[test]
    fn the_label_matches_the_bundle_identifier() {
        // The LaunchAgent label and the bundle id must agree, or macOS will
        // treat a relaunch as a different app and leave two dots in the bar.
        assert_eq!(LABEL, "com.nic.gclouddot");
    }
}
