use crate::config::{AppLanguage, PickerStyle};

#[derive(Debug, Clone, Copy)]
pub struct Strings {
    en: bool,
}

impl Strings {
    pub fn for_lang(lang: AppLanguage) -> Self {
        Self {
            en: lang.is_english(),
        }
    }

    #[inline]
    pub fn t<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        if self.en { en } else { zh }
    }

    pub fn picker_window_title(self) -> &'static str {
        self.t("HoldOn · 选择媒体", "HoldOn · Select Media")
    }

    pub fn settings(self) -> &'static str {
        self.t("设置", "Settings")
    }

    // Tray Menu
    pub fn target_default(self) -> &'static str {
        self.t("当前目标：系统默认", "Target: System Default")
    }

    pub fn target_auto(self, label: &str) -> String {
        if self.en {
            format!("Target: Auto ({label})")
        } else {
            format!("当前目标：智能跟随（{label}）")
        }
    }

    pub fn target_pinned(self, label: &str) -> String {
        if self.en {
            format!("Target: {label}")
        } else {
            format!("当前目标：{label}")
        }
    }

    pub fn clear_locked_target(self) -> &'static str {
        self.t("解除目标锁定", "Clear Locked Target")
    }

    pub fn open_media_picker(self) -> &'static str {
        self.t("打开媒体列表", "Open Media Picker")
    }

    pub fn play_pause_now(self) -> &'static str {
        self.t("播放 / 暂停", "Play / Pause")
    }

    pub fn next_media_source(self) -> &'static str {
        self.t("切换下一个媒体源", "Next Media Source")
    }

    pub fn evdev_grab_mode(self) -> &'static str {
        self.t("独占接管媒体键 (uinput)", "Exclusive Key Grab (uinput)")
    }

    pub fn theme_menu(self) -> &'static str {
        self.t("界面风格", "Theme")
    }

    pub fn language_menu(self) -> &'static str {
        self.t("语言", "Language")
    }

    pub fn language_auto(self) -> &'static str {
        self.t("跟随系统", "Follow System")
    }

    pub fn language_english(self) -> &'static str {
        "English"
    }

    pub fn language_chinese(self) -> &'static str {
        "简体中文"
    }

    pub fn single_playback(self) -> &'static str {
        self.t("仅允许单个媒体播放", "Single Active Playback")
    }

    pub fn double_tap_source(self) -> &'static str {
        self.t(
            "连按播放/暂停键切换音频源",
            "Continuous-Tap for Next Media Source",
        )
    }

    pub fn playing_first(self) -> &'static str {
        self.t("播放中的媒体优先", "Playing Media First")
    }

    pub fn evdev_listener(self) -> &'static str {
        self.t("启用 evdev 长按监听", "evdev Long-Press Listener")
    }

    pub fn evdev_status_active(self, count: usize) -> String {
        if self.en {
            format!("evdev: Active ({count} device{})", if count == 1 { "" } else { "s" })
        } else {
            format!("evdev：已启用（{count} 个输入设备）")
        }
    }

    pub fn evdev_status_no_permission(self) -> &'static str {
        self.t(
            "evdev：无权限（点击配置）",
            "evdev: No permission (click Setup)",
        )
    }

    pub fn setup_evdev_action(self) -> &'static str {
        self.t("一键配置 evdev 权限…", "Setup evdev Permissions…")
    }

    pub fn notify_evdev_ready(self, count: usize) -> String {
        if self.en {
            format!("evdev long-press listener enabled ({count} device{} active).", if count == 1 { "" } else { "s" })
        } else {
            format!("evdev 长按监听已就绪（已挂载 {count} 个输入设备）。")
        }
    }

    pub fn notify_evdev_setup_ok_pending(self) -> &'static str {
        self.t(
            "evdev 权限规则已安装。如仍未生效请拔插键盘或重新登录。",
            "evdev rule installed. Replug keyboard or re-login if still inactive.",
        )
    }

    pub fn notify_evdev_setup_failed(self, detail: &str) -> String {
        if self.en {
            format!("Failed to configure evdev permissions: {detail}")
        } else {
            format!("配置 evdev 权限失败：{detail}")
        }
    }

    pub fn evdev_status_no_devices(self) -> &'static str {
        self.t(
            "evdev：未检测到媒体键设备",
            "evdev: No media-key devices found",
        )
    }

    pub fn evdev_status_disabled(self) -> &'static str {
        self.t("evdev：已关闭（使用快捷键/CLI）", "evdev: Off (Shortcut / CLI mode)")
    }

    pub fn start_on_login(self) -> &'static str {
        self.t("登录时自启动", "Start on Login")
    }

    pub fn exit_app(self) -> &'static str {
        self.t("退出 HoldOn", "Exit HoldOn")
    }

    // Tray Tooltip
    pub fn tray_tooltip_default(self) -> &'static str {
        self.t(
            "HoldOn · 控制媒体会话（点击打开列表）",
            "HoldOn · Media session controller (click to pick)",
        )
    }

    pub fn tray_tooltip_locked(self, label: &str) -> String {
        if self.en {
            format!("HoldOn · Locked: {label}")
        } else {
            format!("HoldOn · 已锁定：{label}")
        }
    }

    pub fn fallback_locked_media(self) -> &'static str {
        self.t("已锁定媒体", "Locked Media")
    }

    pub fn fallback_media_session(self) -> &'static str {
        self.t("媒体会话", "Media Session")
    }

    // Style Names
    pub fn style_name(self, style: PickerStyle) -> &'static str {
        match style {
            PickerStyle::MidnightVinyl => self.t("黑胶暗夜 (C)", "Midnight Vinyl (C)"),
            PickerStyle::SwissMono => self.t("瑞士极简 (D)", "Swiss Mono (D)"),
            PickerStyle::CoverFlow => self.t("横向唱片墙 (E)", "Cover Flow (E)"),
            PickerStyle::HiFiVfd => self.t("复古荧光屏 (F)", "Hi-Fi VFD (F)"),
            PickerStyle::SplitStage => self.t("双栏大封面 (H)", "Split Stage (H)"),
        }
    }

    // Picker Messages
    pub fn loading_sessions(self) -> &'static str {
        self.t("正在读取媒体会话…", "Loading media sessions…")
    }

    pub fn no_media_sessions(self) -> &'static str {
        self.t("暂无可播放或暂停的媒体。", "No controllable media sessions.")
    }

    pub fn read_sessions_error(self) -> &'static str {
        self.t("无法读取 MPRIS 媒体会话。", "Unable to read MPRIS media sessions.")
    }

    pub fn session_closed_refreshing(self) -> &'static str {
        self.t("媒体已关闭，正在更新列表…", "Session closed, refreshing list…")
    }

    // Warnings
    pub fn warn_cannot_toggle_selected(self) -> &'static str {
        self.t(
            "所选媒体无法执行播放／暂停。",
            "The selected media cannot be played or paused.",
        )
    }

    pub fn warn_selected_closed(self) -> &'static str {
        self.t("所选媒体已关闭。", "The selected media session has closed.")
    }

    pub fn warn_no_active_session(self) -> &'static str {
        self.t(
            "当前没有可控制的媒体会话。",
            "No controllable media session is currently available.",
        )
    }

    pub fn warn_toggle_failed(self) -> &'static str {
        self.t("无法执行播放／暂停。", "Unable to toggle playback.")
    }

    pub fn warn_save_settings_failed(self) -> &'static str {
        self.t("无法保存设置。", "Unable to save preferences.")
    }

    pub fn warn_save_startup_failed(self) -> &'static str {
        self.t("无法保存自启动设置。", "Unable to save autostart preference.")
    }

    // Session & Renderer Labels
    pub fn playing(self) -> &'static str {
        self.t("正在播放", "Playing")
    }

    pub fn paused(self) -> &'static str {
        self.t("已暂停", "Paused")
    }

    pub fn locked(self) -> &'static str {
        self.t("已锁定", "Locked")
    }

    pub fn target_short(self) -> &'static str {
        self.t("目标", "Pin")
    }

    pub fn select_media_header(self) -> &'static str {
        self.t("选择要控制的媒体", "Select media to control")
    }

    pub fn select_media_progress(self, current: usize, total: usize) -> String {
        if self.en {
            format!("{current} / {total} · Select")
        } else {
            format!("{current} / {total} · 选择媒体")
        }
    }

    pub fn session_count(self, count: usize) -> String {
        if self.en {
            if count == 1 {
                "1 session".to_string()
            } else {
                format!("{count} sessions")
            }
        } else {
            format!("{count} 个会话")
        }
    }

    pub fn split_rail_header(self) -> &'static str {
        self.t("HoldOn · 媒体轨道", "HoldOn · Sessions")
    }

    pub fn playing_with_target(self) -> &'static str {
        self.t("正在播放 · 目标", "Playing · Pinned")
    }

    pub fn paused_with_target(self) -> &'static str {
        self.t("已暂停 · 目标", "Paused · Pinned")
    }

    pub fn locked_suffix(self) -> &'static str {
        self.t(" · 已锁定", " · Locked")
    }

    // Footer Hints
    pub fn switch_style_button(self) -> &'static str {
        self.t("风格", "Theme")
    }

    pub fn hint_select(self) -> &'static str {
        self.t("选择", "Select")
    }

    pub fn hint_toggle_and_lock(self) -> &'static str {
        self.t("播放／暂停并锁定", "Toggle & Pin")
    }

    pub fn hint_toggle_short(self) -> &'static str {
        self.t("播控并锁定", "Toggle & Pin")
    }

    pub fn hint_close(self) -> &'static str {
        self.t("关闭", "Close")
    }

    pub fn hint_cancel(self) -> &'static str {
        self.t("取消", "Cancel")
    }

    pub fn hint_cover_nav(self) -> &'static str {
        self.t("切", "Nav")
    }

    pub fn hint_cover_toggle(self) -> &'static str {
        self.t("播控", "Toggle")
    }
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
