use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PickerStyle {
    #[default]
    MidnightVinyl,
    SwissMono,
    CoverFlow,
    HiFiVfd,
    SplitStage,
}

impl PickerStyle {
    pub const ALL: [PickerStyle; 5] = [
        PickerStyle::MidnightVinyl,
        PickerStyle::SwissMono,
        PickerStyle::CoverFlow,
        PickerStyle::HiFiVfd,
        PickerStyle::SplitStage,
    ];

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&s| s == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn parse_loose(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "midnightvinyl" | "midnight-vinyl" | "vinyl" | "c" => Some(Self::MidnightVinyl),
            "swissmono" | "swiss-mono" | "swiss" | "d" => Some(Self::SwissMono),
            "coverflow" | "cover-flow" | "cover" | "e" => Some(Self::CoverFlow),
            "hifivfd" | "hi-fi-vfd" | "vfd" | "f" => Some(Self::HiFiVfd),
            "splitstage" | "split-stage" | "split" | "h" => Some(Self::SplitStage),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::MidnightVinyl => "midnight-vinyl",
            Self::SwissMono => "swiss-mono",
            Self::CoverFlow => "cover-flow",
            Self::HiFiVfd => "hi-fi-vfd",
            Self::SplitStage => "split-stage",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AppLanguage {
    #[default]
    Auto,
    English,
    Chinese,
}

impl AppLanguage {
    pub const ALL: [AppLanguage; 3] = [
        AppLanguage::Auto,
        AppLanguage::English,
        AppLanguage::Chinese,
    ];

    pub fn is_english(self) -> bool {
        match self {
            AppLanguage::English => true,
            AppLanguage::Chinese => false,
            AppLanguage::Auto => !system_locale_is_chinese(),
        }
    }
}

fn system_locale_is_chinese() -> bool {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            return trimmed.to_ascii_lowercase().starts_with("zh");
        }
    }
    false
}

pub const PHONE_SOURCE: &str = "nectarlink";

fn default_blacklist() -> Vec<String> {
    vec![PHONE_SOURCE.to_string()]
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub picker_style: PickerStyle,
    #[serde(default)]
    pub language: AppLanguage,
    #[serde(default = "default_true")]
    pub single_playback: bool,
    #[serde(default = "default_true")]
    pub double_tap_next_source: bool,
    #[serde(default = "default_true")]
    pub playing_first: bool,
    #[serde(default = "default_true")]
    pub evdev_enabled: bool,
    #[serde(default)]
    pub evdev_grab: bool,
    #[serde(default = "default_true")]
    pub auto_manage_gnome_keys: bool,
    #[serde(default = "default_blacklist")]
    pub blacklist: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            picker_style: PickerStyle::MidnightVinyl,
            language: AppLanguage::Auto,
            single_playback: true,
            double_tap_next_source: true,
            playing_first: true,
            evdev_enabled: true,
            evdev_grab: false,
            auto_manage_gnome_keys: true,
            blacklist: default_blacklist(),
        }
    }
}

impl Config {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("holdon").join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&content).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "config directory unavailable")
        })?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }
}

pub fn autostart_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart").join("holdon.desktop"))
}

pub fn is_autostart_enabled() -> bool {
    let Some(path) = autostart_path() else {
        return false;
    };
    let Ok(content) = fs::read_to_string(path) else {
        return false;
    };
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Hidden=") {
            if rest.trim().eq_ignore_ascii_case("true") {
                return false;
            }
        }
    }
    content.lines().any(|l| l.starts_with("Exec="))
}

pub fn set_autostart(enabled: bool) -> std::io::Result<()> {
    let path = autostart_path().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "autostart directory unavailable",
        )
    })?;
    if !enabled {
        if path.exists() {
            fs::remove_file(path)?;
        }
        return Ok(());
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let exe = std::env::current_exe()?;
    let exe_str = exe.to_string_lossy();
    let exec_line = if exe_str.contains(' ') {
        format!("\"{}\"", exe_str.replace('"', "\\\""))
    } else {
        exe_str.into_owned()
    };

    let desktop = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=HoldOn\n\
         Comment=Predictable Play/Pause controller for Linux media sessions\n\
         Exec={exec_line}\n\
         Icon=holdon\n\
         Terminal=false\n\
         Categories=AudioVideo;Utility;\n\
         X-GNOME-Autostart-enabled=true\n"
    );
    fs::write(path, desktop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_cycle_and_parse_roundtrip() {
        let mut s = PickerStyle::MidnightVinyl;
        for expected in [
            PickerStyle::SwissMono,
            PickerStyle::CoverFlow,
            PickerStyle::HiFiVfd,
            PickerStyle::SplitStage,
            PickerStyle::MidnightVinyl,
        ] {
            s = s.next();
            assert_eq!(s, expected);
            assert_eq!(PickerStyle::parse_loose(s.id()), Some(s));
        }
    }

    #[test]
    fn old_configs_ignore_phone_media_and_explicit_opt_in_survives_restart() {
        let mut cfg: Config = serde_json::from_str(r#"{"single_playback":false}"#).unwrap();
        assert_eq!(cfg.blacklist, ["nectarlink"]);
        assert!(!cfg.single_playback);
        cfg.blacklist.clear();
        let restored: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert!(restored.blacklist.is_empty());
    }

    #[test]
    fn config_json_roundtrip() {
        let cfg = Config::default();
        let json = serde_json::to_string(&cfg).expect("serialize");
        let back: Config = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.picker_style, PickerStyle::MidnightVinyl);
        assert!(back.single_playback);
        assert!(back.double_tap_next_source);
        assert!(back.playing_first);
        assert!(back.evdev_enabled);
        assert!(!back.evdev_grab);
    }
}
