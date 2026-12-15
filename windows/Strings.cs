using System.Globalization;

namespace HoldOn;

internal enum AppLanguage
{
    Auto,
    English,
    Chinese,
}

internal static class Strings
{
    internal static AppLanguage CurrentLanguage { get; set; } = AppLanguage.Auto;

    internal static bool IsEnglish => CurrentLanguage switch
    {
        AppLanguage.English => true,
        AppLanguage.Chinese => false,
        _ => !CultureInfo.CurrentUICulture.TwoLetterISOLanguageName.Equals("zh", StringComparison.OrdinalIgnoreCase),
    };

    internal static AppLanguage ParseLanguage(string? value) => value switch
    {
        nameof(AppLanguage.English) => AppLanguage.English,
        nameof(AppLanguage.Chinese) => AppLanguage.Chinese,
        _ => AppLanguage.Auto,
    };

    private static string T(string zh, string en) => IsEnglish ? en : zh;

    // App / Startup
    internal static string StartupFailed(string detail) => T($"无法启动 HoldOn。\n{detail}", $"Unable to start HoldOn.\n{detail}");
    internal static string PickerWindowTitle => T("HoldOn · 选择媒体", "HoldOn · Select Media");

    // Tray Menu
    internal static string TargetDefault => T("当前目标：系统默认", "Target: System Default");
    internal static string TargetAuto(string label) => T($"当前目标：智能跟随（{label}）", $"Target: Auto ({label})");
    internal static string TargetPinned(string label) => T($"当前目标：{label}", $"Target: {label}");
    internal static string ClearLockedTarget => T("解除目标锁定", "Clear Locked Target");
    internal static string OpenMediaPicker => T("打开媒体列表", "Open Media Picker");
    internal static string HoldPlayPauseShortcut => T("长按 ⏯", "Hold ⏯");
    internal static string ThemeMenu => T("界面风格", "Theme");
    internal static string LanguageMenu => T("语言", "Language");
    internal static string LanguageAuto => T("跟随系统", "Follow System");
    internal static string LanguageEnglish => "English";
    internal static string LanguageChinese => "简体中文";
    internal static string SinglePlayback => T("仅允许单个媒体播放", "Single Active Playback");
    internal static string MediaKeyPriority => T("优先接管播放/暂停键", "Prioritize Play/Pause Key");
    internal static string DoubleTapSource => T("连按播放/暂停键切换音频源", "Continuous-Tap for Next Media Source");
    internal static string PlayingFirst => T("播放中的媒体优先", "Playing Media First");
    internal static string StartWithWindows => T("开机自启动", "Start with Windows");
    internal static string ExitApp => T("退出 HoldOn", "Exit HoldOn");

    // Tray Tooltip
    internal static string TrayTooltipDefault => T("HoldOn · 长按 Play/Pause 选择媒体", "HoldOn · Hold Play/Pause to pick media");
    internal static string TrayTooltipLocked(string label) => T($"HoldOn · 已锁定：{label}", $"HoldOn · Locked: {label}");
    internal static string FallbackLockedMedia => T("已锁定媒体", "Locked Media");
    internal static string FallbackMediaSession => T("媒体会话", "Media Session");

    // Style Names
    internal static string StyleName(PickerStyle style) => style switch
    {
        PickerStyle.MidnightVinyl => T("黑胶暗夜 (C)", "Midnight Vinyl (C)"),
        PickerStyle.SwissMono => T("瑞士极简 (D)", "Swiss Mono (D)"),
        PickerStyle.CoverFlow => T("横向唱片墙 (E)", "Cover Flow (E)"),
        PickerStyle.HiFiVfd => T("复古荧光屏 (F)", "Hi-Fi VFD (F)"),
        PickerStyle.SplitStage => T("双栏大封面 (H)", "Split Stage (H)"),
        _ => T("黑胶暗夜 (C)", "Midnight Vinyl (C)"),
    };

    // Picker Messages
    internal static string LoadingSessions => T("正在读取媒体会话…", "Loading media sessions…");
    internal static string NoMediaSessions => T("暂无可播放或暂停的媒体。", "No controllable media sessions.");
    internal static string ReadSessionsError => T("无法读取 Windows 媒体会话。", "Unable to read Windows media sessions.");
    internal static string SessionClosedRefreshing => T("媒体已关闭，正在更新列表…", "Session closed, refreshing list…");

    // Warnings
    internal static string WarnCannotToggleSelected => T("所选媒体无法执行播放／暂停。", "The selected media cannot be played or paused.");
    internal static string WarnSelectedClosed => T("所选媒体已关闭。", "The selected media session has closed.");
    internal static string WarnCannotForwardKey => T("无法转发播放／暂停键。", "Unable to forward the Play/Pause key.");
    internal static string WarnToggleFailed => T("无法执行播放／暂停。", "Unable to toggle playback.");
    internal static string WarnSaveSortFailed => T("无法保存排序设置。", "Unable to save sort preference.");
    internal static string WarnSaveSinglePlaybackFailed => T("无法保存单媒体播放设置。", "Unable to save single playback preference.");
    internal static string WarnSaveMediaKeyPriorityFailed => T("无法保存播放/暂停键优先设置。", "Unable to save Play/Pause key priority.");
    internal static string WarnSaveDoubleTapFailed => T("无法保存连按换源设置。", "Unable to save the continuous-tap preference.");
    internal static string WarnSaveThemeFailed => T("无法保存界面风格设置。", "Unable to save theme preference.");
    internal static string WarnSaveLanguageFailed => T("无法保存语言设置。", "Unable to save language preference.");
    internal static string WarnSaveStartupFailed => T("无法保存开机自启动设置。", "Unable to save startup preference.");

    // Session & Renderer Labels
    internal static string UnknownApp => T("未知应用", "Unknown App");
    internal static string Playing => T("正在播放", "Playing");
    internal static string Paused => T("已暂停", "Paused");
    internal static string Locked => T("已锁定", "Locked");
    internal static string TargetShort => T("目标", "Pin");
    internal static string SelectMediaHeader => T("选择要控制的媒体", "Select media to control");
    internal static string SelectMediaProgress(int current, int total) => T($"{current} / {total} · 选择媒体", $"{current} / {total} · Select");
    internal static string SessionCount(int count) => IsEnglish
        ? (count == 1 ? "1 session" : $"{count} sessions")
        : $"{count} 个会话";
    internal static string SplitRailHeader => T("HoldOn · 媒体轨道", "HoldOn · Sessions");
    internal static string PlayingWithTarget => T("正在播放 · 目标", "Playing · Pinned");
    internal static string PausedWithTarget => T("已暂停 · 目标", "Paused · Pinned");
    internal static string LockedSuffix => T(" · 已锁定", " · Locked");

    // Footer Hints
    internal static string SwitchStyleButton => T("风格", "Theme");
    internal static string HintSelect => T("选择", "Select");
    internal static string HintToggleAndLock => T("播放／暂停并锁定", "Toggle & Pin");
    internal static string HintToggleShort => T("播控并锁定", "Toggle & Pin");
    internal static string HintClose => T("关闭", "Close");
    internal static string HintCancel => T("取消", "Cancel");
    internal static string HintCoverNav => T("切", "Nav");
    internal static string HintCoverToggle => T("播控", "Toggle");
    internal static string HintSplitFooter => T("↑↓ 选择 · Enter 播控并锁定", "↑↓ Select · Enter Toggle & Pin");
    internal static string HintSplitEsc => T("Esc 关闭", "Esc Close");
}
