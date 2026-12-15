use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

pub const UDEV_RULE_PATH: &str = "/etc/udev/rules.d/72-holdon-input.rules";

/// Priority 72 runs right before systemd's 73-seat-late.rules, which applies
/// `TAG+="uaccess"` ACLs immediately to the active desktop user with no logout needed.
pub const UDEV_RULE_CONTENT: &str = r#"# HoldOn: grant active local desktop user access to media-key evdev devices
# (applied immediately via systemd-logind uaccess; no logout or reboot required)
SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_KEY}=="1", TAG+="uaccess"
SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_KEYBOARD}=="1", TAG+="uaccess"
SUBSYSTEM=="input", KERNEL=="event*", ATTRS{name}=="keyd virtual keyboard", TAG+="uaccess"
# Optional exclusive grab mode (holdon --evdev-grab)
KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess"
"#;

pub fn is_udev_rule_installed() -> bool {
    Path::new(UDEV_RULE_PATH).exists()
}

pub fn is_gnome_session() -> bool {
    for var in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(val) = std::env::var(var) {
            if val.to_ascii_lowercase().contains("gnome") {
                return true;
            }
        }
    }
    false
}

/// Unbinds GNOME's built-in Play/Pause media keys so passive evdev doesn't double-trigger.
/// Returns true if keys were modified (or already empty in a GNOME session).
pub fn unbind_gnome_play_keys() -> bool {
    if !is_gnome_session() {
        return false;
    }
    let ok1 = Command::new("gsettings")
        .args([
            "set",
            "org.gnome.settings-daemon.plugins.media-keys",
            "play",
            "[]",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let ok2 = Command::new("gsettings")
        .args([
            "set",
            "org.gnome.settings-daemon.plugins.media-keys",
            "play-static",
            "[]",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    ok1 || ok2
}

/// Restores GNOME's default Play/Pause media keys.
pub fn restore_gnome_play_keys() -> bool {
    if !is_gnome_session() {
        return false;
    }
    let ok1 = Command::new("gsettings")
        .args([
            "reset",
            "org.gnome.settings-daemon.plugins.media-keys",
            "play",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let ok2 = Command::new("gsettings")
        .args([
            "reset",
            "org.gnome.settings-daemon.plugins.media-keys",
            "play-static",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    ok1 || ok2
}

/// Installs `/etc/udev/rules.d/72-holdon-input.rules` and triggers udev so the active
/// desktop user gets immediate ACL access to `/dev/input/event*` (no logout needed).
pub fn install_udev_rule(prefer_gui: bool) -> Result<(), String> {
    if is_root() {
        fs::write(UDEV_RULE_PATH, UDEV_RULE_CONTENT)
            .map_err(|e| format!("Failed to write {UDEV_RULE_PATH}: {e}"))?;
        reload_udev_as_root()?;
        return Ok(());
    }

    let tmp_path = std::env::temp_dir().join(format!("holdon-udev-{}.rules", std::process::id()));
    fs::write(&tmp_path, UDEV_RULE_CONTENT)
        .map_err(|e| format!("Failed to write temporary udev rule: {e}"))?;
    let tmp_str = tmp_path.to_string_lossy().into_owned();

    let script = format!(
        "install -Dm644 '{}' '{}' && udevadm control --reload-rules && udevadm trigger --subsystem-match=input --action=change && (udevadm trigger --name-match=uinput --action=change || true)",
        shell_escape(&tmp_str),
        UDEV_RULE_PATH
    );

    let result = run_privileged_sh(&script, prefer_gui);
    let _ = fs::remove_file(&tmp_path);
    result
}

/// Removes `/etc/udev/rules.d/72-holdon-input.rules` and reloads udev.
pub fn remove_udev_rule(prefer_gui: bool) -> Result<(), String> {
    if !is_udev_rule_installed() {
        return Ok(());
    }
    if is_root() {
        let _ = fs::remove_file(UDEV_RULE_PATH);
        reload_udev_as_root()?;
        return Ok(());
    }

    let script = format!(
        "rm -f '{}' && udevadm control --reload-rules && udevadm trigger --subsystem-match=input --action=change",
        UDEV_RULE_PATH
    );
    run_privileged_sh(&script, prefer_gui)
}

fn reload_udev_as_root() -> Result<(), String> {
    let st = Command::new("udevadm")
        .args(["control", "--reload-rules"])
        .status()
        .map_err(|e| format!("Failed to run udevadm: {e}"))?;
    if !st.success() {
        return Err("udevadm control --reload-rules failed".to_string());
    }
    let _ = Command::new("udevadm")
        .args(["trigger", "--subsystem-match=input", "--action=change"])
        .status();
    let _ = Command::new("udevadm")
        .args(["trigger", "--name-match=uinput", "--action=change"])
        .status();
    Ok(())
}

fn run_privileged_sh(script: &str, prefer_gui: bool) -> Result<(), String> {
    let has_pkexec = command_exists("pkexec");
    let has_sudo = command_exists("sudo");

    let (prog, args): (&str, Vec<&str>) = if prefer_gui && has_pkexec {
        ("pkexec", vec!["sh", "-c", script])
    } else if has_sudo {
        ("sudo", vec!["sh", "-c", script])
    } else if has_pkexec {
        ("pkexec", vec!["sh", "-c", script])
    } else {
        return Err("Neither pkexec nor sudo is available to install udev rules.".to_string());
    };

    let output = Command::new(prog)
        .args(&args)
        .output()
        .map_err(|e| format!("Failed to launch {prog}: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err(format!("{prog} exited with status {}", output.status))
        } else {
            Err(stderr)
        }
    }
}

fn command_exists(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| dir.join(name).is_file())
    })
}

fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

fn shell_escape(s: &str) -> String {
    s.replace('\'', "'\"'\"'")
}
