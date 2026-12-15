using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security;
using Microsoft.Win32;
using Windows.Foundation;
using Windows.Media.Control;
using MediaManager = Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager;
using MediaSession = Windows.Media.Control.GlobalSystemMediaTransportControlsSession;
using PlaybackStatus = Windows.Media.Control.GlobalSystemMediaTransportControlsSessionPlaybackStatus;

namespace HoldOn;

internal static class Program
{
    [STAThread]
    private static void Main()
    {
        using var instance = new Mutex(false, @"Local\HoldOn", out var firstInstance);
        if (!firstInstance) return;
        ApplicationConfiguration.Initialize();
        Strings.CurrentLanguage = HoldOnContext.ReadLanguage();
        try
        {
            using var app = new HoldOnContext();
            Application.Run(app);
        }
        catch (Exception error) when (error is Win32Exception || MediaSessions.IsSessionError(error))
        {
            MessageBox.Show(Strings.StartupFailed(error.Message), "HoldOn", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }
}

internal sealed class HoldOnContext : ApplicationContext
{
    private const string SettingsKey = @"Software\HoldOn";
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string RunValueName = "HoldOn";
    private const string PlayingFirstKey = "PlayingFirst";
    private const string SinglePlaybackKey = "SinglePlayback";
    private const string MediaKeyPriorityKey = "MediaKeyPriority";
    private const string DoubleTapSourceKey = "DoubleTapNextSource";
    private const string PickerStyleKey = "PickerStyle";
    private const string LanguageKey = "Language";
    private const double AutoPauseBounceGuardMs = 1200;

    private readonly Control dispatcher = new();
    private readonly ContextMenuStrip menu = new();
    private readonly ToolStripMenuItem targetStatusItem = new() { Enabled = false };
    private readonly ToolStripMenuItem clearLockItem = new();
    private readonly ToolStripMenuItem openPickerItem = new();
    private readonly ToolStripMenuItem styleMenuItem = new();
    private readonly Dictionary<PickerStyle, ToolStripMenuItem> styleItems = [];
    private readonly ToolStripMenuItem languageMenuItem = new();
    private readonly Dictionary<AppLanguage, ToolStripMenuItem> languageItems = [];
    private readonly ToolStripMenuItem singlePlayback = new();
    private readonly ToolStripMenuItem mediaKeyPriority = new();
    private readonly ToolStripMenuItem doubleTapSource = new();
    private readonly System.Windows.Forms.Timer priorityTimer = new() { Interval = 2000 };
    private readonly ToolStripMenuItem playingFirst = new();
    private readonly ToolStripMenuItem startWithWindows = new();
    private readonly ToolStripMenuItem exitItem = new();
    private readonly NotifyIcon tray;
    private readonly MediaKeyHook input;
    private readonly Task<MediaManager> manager = MediaManager.RequestAsync().AsTask();
    private readonly SemaphoreSlim toggleGate = new(1, 1);

    private readonly Dictionary<MediaSession, TypedEventHandler<MediaSession, PlaybackInfoChangedEventArgs>> playbackHandlers = [];
    private readonly Dictionary<MediaSession, PlaybackStatus?> lastKnownStatus = [];
    private readonly Dictionary<MediaSession, long> recentlyAutoPaused = [];

    private MediaManager? watchedManager;
    private Icon? currentTrayIcon;
    private MediaPicker? picker;
    private MediaSession? selected;
    private string? selectedLabel;
    private MediaSession? lastPlayed;
    private string? lastPlayedLabel;
    private long? previousTapStarted;
    private MediaSession? lastTapTarget;
    private PickerStyle pickerStyle;
    private bool disposed;

    internal HoldOnContext()
    {
        pickerStyle = ReadPickerStyle();
        singlePlayback.Checked = ReadBoolSetting(SinglePlaybackKey, defaultValue: true);
        singlePlayback.Click += (_, _) => ChangeSinglePlayback();
        playingFirst.Checked = ReadBoolSetting(PlayingFirstKey, defaultValue: true);
        playingFirst.Click += (_, _) => ChangeSortOrder();
        mediaKeyPriority.Checked = ReadBoolSetting(MediaKeyPriorityKey, defaultValue: true);
        mediaKeyPriority.Click += (_, _) => ChangeMediaKeyPriority();
        doubleTapSource.Checked = ReadBoolSetting(DoubleTapSourceKey, defaultValue: true);
        doubleTapSource.Click += (_, _) => ChangeDoubleTapSource();
        startWithWindows.Checked = ReadStartWithWindows();
        startWithWindows.Click += (_, _) => ChangeStartWithWindows();

        clearLockItem.Click += (_, _) => ClearSelectedTarget();
        openPickerItem.Click += (_, _) => OpenPicker();
        exitItem.Click += (_, _) => ExitThread();

        BuildStyleSubmenu();
        BuildLanguageSubmenu();
        BuildContextMenu();

        tray = new NotifyIcon { ContextMenuStrip = menu };
        tray.MouseUp += OnTrayMouseUp;
        ApplyLocalizedTexts();
        RefreshTrayAppearance();

        _ = dispatcher.Handle;
        SystemEvents.UserPreferenceChanged += OnUserPreferenceChanged;
        input = new MediaKeyHook((action, started) => dispatcher.BeginInvoke((MethodInvoker)(() => HandleInput(action, started))));
        priorityTimer.Tick += (_, _) => input.RefreshRegistration();
        priorityTimer.Enabled = mediaKeyPriority.Checked;
        SystemEvents.PowerModeChanged += OnPowerModeChanged;
        tray.Visible = true;

        _ = InitializeSessionWatcherAsync();
    }

    private void BuildStyleSubmenu()
    {
        VinylMenuRenderer.StyleDropDown(styleMenuItem.DropDown);
        foreach (var style in Enum.GetValues<PickerStyle>())
        {
            var item = new ToolStripMenuItem { Checked = style == pickerStyle };
            item.Click += (_, _) => ChangePickerStyle(style);
            styleItems[style] = item;
            styleMenuItem.DropDownItems.Add(item);
        }
    }

    private void BuildLanguageSubmenu()
    {
        VinylMenuRenderer.StyleDropDown(languageMenuItem.DropDown);
        foreach (var lang in Enum.GetValues<AppLanguage>())
        {
            var item = new ToolStripMenuItem { Checked = lang == Strings.CurrentLanguage };
            item.Click += (_, _) => ChangeLanguage(lang);
            languageItems[lang] = item;
            languageMenuItem.DropDownItems.Add(item);
        }
    }

    private void BuildContextMenu()
    {
        VinylMenuRenderer.StyleDropDown(menu);
        menu.Items.Add(targetStatusItem);
        menu.Items.Add(clearLockItem);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(openPickerItem);
        menu.Items.Add(styleMenuItem);
        menu.Items.Add(languageMenuItem);
        menu.Items.Add(singlePlayback);
        menu.Items.Add(mediaKeyPriority);
        menu.Items.Add(doubleTapSource);
        menu.Items.Add(playingFirst);
        menu.Items.Add(startWithWindows);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(exitItem);
        menu.Opening += (_, _) => RefreshMenuState();
    }

    private void ApplyLocalizedTexts()
    {
        clearLockItem.Text = Strings.ClearLockedTarget;
        openPickerItem.Text = Strings.OpenMediaPicker;
        openPickerItem.ShortcutKeyDisplayString = Strings.HoldPlayPauseShortcut;
        styleMenuItem.Text = Strings.ThemeMenu;
        languageMenuItem.Text = Strings.LanguageMenu;
        singlePlayback.Text = Strings.SinglePlayback;
        playingFirst.Text = Strings.PlayingFirst;
        mediaKeyPriority.Text = Strings.MediaKeyPriority;
        doubleTapSource.Text = Strings.DoubleTapSource;
        startWithWindows.Text = Strings.StartWithWindows;
        exitItem.Text = Strings.ExitApp;

        foreach (var (style, item) in styleItems)
            item.Text = PickerStyleInfo.GetDisplayName(style);

        languageItems[AppLanguage.Auto].Text = Strings.LanguageAuto;
        languageItems[AppLanguage.English].Text = Strings.LanguageEnglish;
        languageItems[AppLanguage.Chinese].Text = Strings.LanguageChinese;

        RefreshMenuState();
    }

    private async Task InitializeSessionWatcherAsync()
    {
        try
        {
            var mgr = await manager;
            if (disposed) return;
            watchedManager = mgr;
            mgr.SessionsChanged += OnSessionsChanged;
            SyncTrackedSessions(mgr, enforceExclusive: false);

            if (MediaSessions.FindPlayingSession(mgr) is { } playing)
                await RememberLastPlayedAsync(playing);
        }
        catch (Exception error) when (MediaSessions.IsSessionError(error))
        {
            // Session watching is best-effort; manual picker & key replay still work.
        }
    }

    private void OnSessionsChanged(MediaManager sender, SessionsChangedEventArgs args)
    {
        if (disposed) return;
        try
        {
            dispatcher.BeginInvoke((MethodInvoker)(() =>
            {
                if (!disposed) SyncTrackedSessions(sender, enforceExclusive: singlePlayback.Checked);
            }));
        }
        catch (ObjectDisposedException) { }
    }

    private void SyncTrackedSessions(MediaManager mgr, bool enforceExclusive)
    {
        IReadOnlyList<MediaSession> currentSessions;
        try
        {
            currentSessions = mgr.GetSessions();
        }
        catch (Exception error) when (MediaSessions.IsSessionError(error))
        {
            return;
        }

        var currentSet = new HashSet<MediaSession>(currentSessions);

        // Detach removed sessions
        foreach (var stale in playbackHandlers.Keys.Where(s => !currentSet.Contains(s)).ToArray())
        {
            try { stale.PlaybackInfoChanged -= playbackHandlers[stale]; }
            catch (Exception error) when (MediaSessions.IsSessionError(error)) { }
            playbackHandlers.Remove(stale);
            lastKnownStatus.Remove(stale);
            recentlyAutoPaused.Remove(stale);
        }

        if (selected is not null && !currentSet.Contains(selected))
        {
            selected = null;
            selectedLabel = null;
            RefreshTrayAppearance();
        }
        if (lastPlayed is not null && !currentSet.Contains(lastPlayed))
        {
            lastPlayed = null;
            lastPlayedLabel = null;
        }

        // Attach new sessions
        MediaSession? newlyPlaying = null;
        foreach (var session in currentSessions)
        {
            if (playbackHandlers.ContainsKey(session)) continue;

            var status = MediaSessions.TryGetStatus(session);
            lastKnownStatus[session] = status;

            TypedEventHandler<MediaSession, PlaybackInfoChangedEventArgs> handler = (s, _) =>
            {
                if (disposed) return;
                try
                {
                    dispatcher.BeginInvoke((MethodInvoker)(() =>
                    {
                        if (!disposed) HandlePlaybackStatusChanged(s);
                    }));
                }
                catch (ObjectDisposedException) { }
            };

            try
            {
                session.PlaybackInfoChanged += handler;
                playbackHandlers[session] = handler;
            }
            catch (Exception error) when (MediaSessions.IsSessionError(error))
            {
                lastKnownStatus.Remove(session);
                continue;
            }

            if (enforceExclusive && status == PlaybackStatus.Playing && MediaSessions.CanControl(session))
                newlyPlaying = session;
        }

        if (newlyPlaying is not null)
        {
            _ = RememberLastPlayedAsync(newlyPlaying);
            _ = PauseOtherSessionsAsync(newlyPlaying);
        }
    }

    private void HandlePlaybackStatusChanged(MediaSession session)
    {
        var currentStatus = MediaSessions.TryGetStatus(session);
        lastKnownStatus.TryGetValue(session, out var previousStatus);
        lastKnownStatus[session] = currentStatus;

        if (previousStatus == PlaybackStatus.Playing || currentStatus != PlaybackStatus.Playing)
            return;

        if (!MediaSessions.CanControl(session))
            return;

        // Ignore brief bounce-backs from a session we just auto-paused.
        if (recentlyAutoPaused.TryGetValue(session, out var pausedAt)
            && Stopwatch.GetElapsedTime(pausedAt).TotalMilliseconds < AutoPauseBounceGuardMs)
        {
            return;
        }
        recentlyAutoPaused.Remove(session);

        _ = RememberLastPlayedAsync(session);

        if (singlePlayback.Checked)
            _ = PauseOtherSessionsAsync(session);
    }

    private async Task PauseOtherSessionsAsync(MediaSession activeSession)
    {
        try
        {
            var mgr = await manager;
            if (disposed || !singlePlayback.Checked) return;

            var sessions = mgr.GetSessions();
            for (var i = 0; i < sessions.Count; i++)
            {
                var other = sessions[i];
                if (other == activeSession) continue;
                if (!MediaSessions.IsPlaying(other) || !MediaSessions.CanControl(other)) continue;

                recentlyAutoPaused[other] = Stopwatch.GetTimestamp();
                try
                {
                    await MediaSessions.PauseAsync(other);
                }
                catch (Exception error) when (MediaSessions.IsSessionError(error))
                {
                    // Skip stubborn or closing sessions without interrupting others.
                }
            }
        }
        catch (Exception error) when (MediaSessions.IsSessionError(error)) { }
    }

    private async Task RememberLastPlayedAsync(MediaSession session)
    {
        lastPlayed = session;
        lastPlayedLabel = await MediaSessions.GetShortLabelAsync(session);
    }

    internal static bool IsContinuousTap(long previous, long started) =>
        Stopwatch.GetElapsedTime(previous, started) <= TimeSpan.FromSeconds(2);

    private async void HandleInput(MediaInput action, long started)
    {
        switch (action)
        {
            case MediaInput.Tap:
                var next = doubleTapSource.Checked && previousTapStarted is long previous
                    && IsContinuousTap(previous, started);
                previousTapStarted = doubleTapSource.Checked ? started : null;
                await HandleShortTapAsync(next);
                break;
            case MediaInput.OpenPicker:
                OpenPicker();
                break;
            case MediaInput.Up:
            case MediaInput.Left:
                picker?.MoveSelection(-1);
                break;
            case MediaInput.Down:
            case MediaInput.Right:
                picker?.MoveSelection(1);
                break;
            case MediaInput.Confirm:
                await ConfirmAsync();
                break;
            case MediaInput.Cancel:
                picker?.Close();
                break;
        }
    }

    private async void OpenPicker()
    {
        previousTapStarted = null;
        if (disposed || picker is not null) return;
        var window = new MediaPicker(pickerStyle, selected);
        window.ConfirmRequested += async (_, _) => await ConfirmAsync();
        window.StyleCycleRequested += (_, _) => CyclePickerStyle();
        window.FormClosed += (_, _) =>
        {
            picker = null;
            input.PickerOpen = false;
        };
        picker = window;
        window.Show();
        input.PickerOpen = true;
        await PopulatePickerAsync(window);
    }

    private async Task PopulatePickerAsync(MediaPicker window)
    {
        try
        {
            var entries = await MediaSessions.GetChoicesAsync(await manager);
            if (picker != window)
            {
                foreach (var entry in entries) entry?.Dispose();
                return;
            }
            MediaChoice? preferred = null;
            var preferredSession = selected ?? lastPlayed;
            if (preferredSession is not null)
            {
                foreach (var entry in entries)
                {
                    if (entry?.Session != preferredSession) continue;
                    preferred = entry;
                    if (selected == preferredSession)
                    {
                        selectedLabel = entry.ShortLabel;
                        RefreshTrayAppearance();
                    }
                    break;
                }
            }
            window.SetChoices(entries, playingFirst.Checked, preferred, selected);
        }
        catch (Exception error) when (MediaSessions.IsSessionError(error))
        {
            if (picker == window) window.SetMessage(Strings.ReadSessionsError);
        }
    }

    private async Task ConfirmAsync()
    {
        if (picker is not { Selection: { } choice } window) return;
        try
        {
            if (!MediaSessions.Contains(await manager, choice.Session))
            {
                window.SetMessage(Strings.SessionClosedRefreshing, loading: true);
                await PopulatePickerAsync(window);
                return;
            }
        }
        catch (Exception error) when (MediaSessions.IsSessionError(error))
        {
            window.SetMessage(Strings.ReadSessionsError);
            return;
        }
        selected = choice.Session;
        selectedLabel = choice.ShortLabel;
        lastPlayed = choice.Session;
        lastPlayedLabel = choice.ShortLabel;
        RefreshTrayAppearance();
        window.Close();
        await toggleGate.WaitAsync();
        try
        {
            if (!disposed) await ToggleTargetAsync(await manager, choice.Session, fallbackToDefault: false);
        }
        catch (Exception error) when (MediaSessions.IsSessionError(error))
        {
            Warn(Strings.WarnToggleFailed);
        }
        finally
        {
            toggleGate.Release();
        }
    }

    private async Task HandleShortTapAsync(bool next)
    {
        await toggleGate.WaitAsync();
        try
        {
            if (disposed) return;
            var mgr = await manager;
            if (next && await TrySwitchSourceAsync(mgr)) return;
            if (!singlePlayback.Checked)
            {
                await ToggleTargetAsync(mgr, selected, fallbackToDefault: true);
                return;
            }

            // 1. If any controllable session is currently playing, pause it cleanly.
            if (MediaSessions.FindPlayingSession(mgr, selected) is { } active)
            {
                lastTapTarget = active;
                lastPlayed = active;
                if (await MediaSessions.PauseAsync(active))
                {
                    _ = RememberLastPlayedAsync(active);
                    return;
                }
                Warn(Strings.WarnCannotToggleSelected);
                return;
            }

            // 2. Nothing is playing: resume the most recently active session, or pinned target.
            MediaSession? resumeTarget = null;
            if (lastPlayed is not null && MediaSessions.Contains(mgr, lastPlayed) && MediaSessions.CanControl(lastPlayed))
                resumeTarget = lastPlayed;
            else if (selected is not null && MediaSessions.Contains(mgr, selected) && MediaSessions.CanControl(selected))
                resumeTarget = selected;
            else if (selected is not null && !MediaSessions.Contains(mgr, selected))
            {
                selected = null;
                selectedLabel = null;
                RefreshTrayAppearance();
            }

            if (resumeTarget is not null)
            {
                lastTapTarget = resumeTarget;
                recentlyAutoPaused.Remove(resumeTarget);
                if (await MediaSessions.ToggleAsync(resumeTarget))
                {
                    _ = RememberLastPlayedAsync(resumeTarget);
                    await PauseOtherSessionsAsync(resumeTarget);
                    return;
                }
                Warn(Strings.WarnCannotToggleSelected);
                return;
            }

            await ReplayDefaultAsync(mgr);
        }
        catch (Exception error) when (MediaSessions.IsSessionError(error))
        {
            Warn(Strings.WarnToggleFailed);
        }
        finally
        {
            toggleGate.Release();
        }
    }

    private async Task<bool> TrySwitchSourceAsync(MediaManager mgr)
    {
        var sessions = mgr.GetSessions();
        var previous = lastTapTarget;
        var index = -1;
        for (var i = 0; i < sessions.Count; i++)
            if (sessions[i] == previous) { index = i; break; }

        for (var offset = 1; offset <= sessions.Count; offset++)
        {
            var candidate = sessions[(index + offset) % sessions.Count];
            if (candidate == previous || !await MediaSessions.TryEnsurePlayingAsync(candidate)) continue;

            lastTapTarget = selected = lastPlayed = candidate;
            recentlyAutoPaused.Remove(candidate);
            selectedLabel = lastPlayedLabel = MediaSessions.FormatAppName(candidate.SourceAppUserModelId);
            RefreshTrayAppearance();
            if (singlePlayback.Checked) await PauseOtherSessionsAsync(candidate);
            else if (previous is not null && MediaSessions.Contains(mgr, previous) && MediaSessions.IsPlaying(previous))
                await MediaSessions.PauseAsync(previous);
            return true;
        }
        return false; // No other playable source: keep ordinary play/pause behavior.
    }

    private async Task ToggleTargetAsync(MediaManager mgr, MediaSession? target, bool fallbackToDefault)
    {
        if (target is not null)
        {
            recentlyAutoPaused.Remove(target);
            if (MediaSessions.Contains(mgr, target) && await MediaSessions.ToggleAsync(target))
            {
                lastTapTarget = target;
                if (singlePlayback.Checked && MediaSessions.IsPlaying(target))
                    await PauseOtherSessionsAsync(target);
                return;
            }
            if (MediaSessions.Contains(mgr, target))
            {
                lastTapTarget = target;
                Warn(Strings.WarnCannotToggleSelected);
                return;
            }
            if (selected == target) ClearSelectedTarget();
        }
        if (fallbackToDefault) await ReplayDefaultAsync(mgr);
        else Warn(Strings.WarnSelectedClosed);
    }

    private async Task ReplayDefaultAsync(MediaManager mgr)
    {
        // A forwarded key has no recipient acknowledgement; use Windows' current session as its anchor.
        lastTapTarget = doubleTapSource.Checked ? mgr.GetCurrentSession() : null;
        if (MediaKeyHook.ReplayTap()) return;
        if ((lastTapTarget ?? mgr.GetCurrentSession()) is { } current && await MediaSessions.ToggleAsync(current)) return;
        Warn(Strings.WarnCannotForwardKey);
    }

    private void ClearSelectedTarget()
    {
        selected = null;
        selectedLabel = null;
        RefreshTrayAppearance();
    }

    private void RefreshMenuState()
    {
        if (selected is not null)
            targetStatusItem.Text = Strings.TargetPinned(Truncate(selectedLabel ?? Strings.FallbackLockedMedia, 26));
        else if (singlePlayback.Checked && lastPlayed is not null && !string.IsNullOrWhiteSpace(lastPlayedLabel))
            targetStatusItem.Text = Strings.TargetAuto(Truncate(lastPlayedLabel, 24));
        else
            targetStatusItem.Text = Strings.TargetDefault;

        clearLockItem.Visible = selected is not null;
        startWithWindows.Checked = ReadStartWithWindows();
    }

    private void RefreshTrayAppearance()
    {
        if (disposed) return;
        var locked = selected is not null;
        var nextIcon = TrayIconFactory.CreateVinylTrayIcon(locked, DwmHelper.IsTaskbarLightTheme());
        var previousIcon = currentTrayIcon;
        currentTrayIcon = nextIcon;
        tray.Icon = nextIcon;
        previousIcon?.Dispose();

        var tooltip = locked
            ? Strings.TrayTooltipLocked(selectedLabel ?? Strings.FallbackMediaSession)
            : Strings.TrayTooltipDefault;
        tray.Text = Truncate(tooltip, 63);
    }

    private void OnUserPreferenceChanged(object? sender, UserPreferenceChangedEventArgs e)
    {
        if (disposed || e.Category is not (UserPreferenceCategory.General or UserPreferenceCategory.Color)) return;
        try
        {
            dispatcher.BeginInvoke((MethodInvoker)RefreshTrayAppearance);
        }
        catch (ObjectDisposedException) { }
    }

    private void OnPowerModeChanged(object sender, PowerModeChangedEventArgs e)
    {
        if (e.Mode != PowerModes.Resume || disposed) return;
        try
        {
            dispatcher.BeginInvoke((MethodInvoker)(() =>
            {
                if (!disposed && mediaKeyPriority.Checked) input.RefreshRegistration(afterResume: true);
            }));
        }
        catch (ObjectDisposedException) { }
    }

    private static bool ReadBoolSetting(string name, bool defaultValue)
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(SettingsKey);
            return key?.GetValue(name) switch
            {
                0 => false,
                1 => true,
                _ => defaultValue,
            };
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            return defaultValue;
        }
    }

    private static PickerStyle ReadPickerStyle()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(SettingsKey);
            return PickerStyleInfo.Parse(key?.GetValue(PickerStyleKey) as string);
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            return PickerStyle.MidnightVinyl;
        }
    }

    internal static AppLanguage ReadLanguage()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(SettingsKey);
            return Strings.ParseLanguage(key?.GetValue(LanguageKey) as string);
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            return AppLanguage.Auto;
        }
    }

    private void ChangeSinglePlayback()
    {
        try
        {
            using var key = Registry.CurrentUser.CreateSubKey(SettingsKey);
            var enabled = !singlePlayback.Checked;
            key.SetValue(SinglePlaybackKey, enabled ? 1 : 0, RegistryValueKind.DWord);
            singlePlayback.Checked = enabled;
            RefreshMenuState();
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            Warn(Strings.WarnSaveSinglePlaybackFailed);
        }
    }

    private void ChangeDoubleTapSource()
    {
        try
        {
            var enabled = !doubleTapSource.Checked;
            using var key = Registry.CurrentUser.CreateSubKey(SettingsKey);
            key.SetValue(DoubleTapSourceKey, enabled ? 1 : 0, RegistryValueKind.DWord);
            doubleTapSource.Checked = enabled;
            previousTapStarted = null;
            lastTapTarget = null;
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            Warn(Strings.WarnSaveDoubleTapFailed);
        }
    }

    private void ChangeMediaKeyPriority()
    {
        try
        {
            var enabled = !mediaKeyPriority.Checked;
            using var key = Registry.CurrentUser.CreateSubKey(SettingsKey);
            key.SetValue(MediaKeyPriorityKey, enabled ? 1 : 0, RegistryValueKind.DWord);
            mediaKeyPriority.Checked = priorityTimer.Enabled = enabled;
            if (enabled) input.RefreshRegistration();
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            Warn(Strings.WarnSaveMediaKeyPriorityFailed);
        }
    }

    private static bool ReadStartWithWindows()
    {
        try
        {
            var exePath = Environment.ProcessPath;
            if (string.IsNullOrWhiteSpace(exePath)) return false;
            using var key = Registry.CurrentUser.OpenSubKey(RunKey);
            if (key?.GetValue(RunValueName) is not string value || string.IsNullOrWhiteSpace(value))
                return false;
            var storedPath = value.Trim().Trim('"');
            return string.Equals(storedPath, exePath, StringComparison.OrdinalIgnoreCase);
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            return false;
        }
    }

    private void ChangeStartWithWindows()
    {
        try
        {
            var exePath = Environment.ProcessPath;
            if (string.IsNullOrWhiteSpace(exePath))
            {
                Warn(Strings.WarnSaveStartupFailed);
                return;
            }
            using var key = Registry.CurrentUser.CreateSubKey(RunKey);
            var enabled = !startWithWindows.Checked;
            if (enabled)
                key.SetValue(RunValueName, $"\"{exePath}\"", RegistryValueKind.String);
            else
                key.DeleteValue(RunValueName, throwOnMissingValue: false);
            startWithWindows.Checked = enabled;
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            Warn(Strings.WarnSaveStartupFailed);
        }
    }

    private void ChangeSortOrder()
    {
        try
        {
            using var key = Registry.CurrentUser.CreateSubKey(SettingsKey);
            var enabled = !playingFirst.Checked;
            key.SetValue(PlayingFirstKey, enabled ? 1 : 0, RegistryValueKind.DWord);
            playingFirst.Checked = enabled;
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            Warn(Strings.WarnSaveSortFailed);
        }
    }

    private void ChangePickerStyle(PickerStyle style)
    {
        pickerStyle = style;
        foreach (var (key, item) in styleItems)
            item.Checked = key == style;

        picker?.ApplyStyle(style);

        try
        {
            using var key = Registry.CurrentUser.CreateSubKey(SettingsKey);
            key.SetValue(PickerStyleKey, style.ToString(), RegistryValueKind.String);
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            Warn(Strings.WarnSaveThemeFailed);
        }
    }

    private void CyclePickerStyle()
    {
        var styles = Enum.GetValues<PickerStyle>();
        var idx = Array.IndexOf(styles, pickerStyle);
        var next = styles[(idx + 1) % styles.Length];
        ChangePickerStyle(next);
    }

    private void OnTrayMouseUp(object? sender, MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left) return;
        var showMenu = typeof(NotifyIcon).GetMethod("ShowContextMenu", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
        if (showMenu is not null)
        {
            showMenu.Invoke(tray, null);
        }
        else
        {
            _ = SetForegroundWindow(dispatcher.Handle);
            menu.Show(Cursor.Position);
        }
    }

    private void ChangeLanguage(AppLanguage language)
    {
        Strings.CurrentLanguage = language;
        foreach (var (key, item) in languageItems)
            item.Checked = key == language;

        ApplyLocalizedTexts();
        RefreshTrayAppearance();

        try
        {
            using var key = Registry.CurrentUser.CreateSubKey(SettingsKey);
            key.SetValue(LanguageKey, language.ToString(), RegistryValueKind.String);
        }
        catch (Exception error) when (IsSettingsError(error))
        {
            Warn(Strings.WarnSaveLanguageFailed);
        }
    }

    private static string Truncate(string text, int maxLength) =>
        text.Length <= maxLength ? text : text[..(maxLength - 1)] + "…";

    private static bool IsSettingsError(Exception error) => error is IOException or UnauthorizedAccessException or SecurityException;

    private void Warn(string message)
    {
        if (!disposed) tray.ShowBalloonTip(3000, "HoldOn", message, ToolTipIcon.Warning);
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing && !disposed)
        {
            disposed = true;
            SystemEvents.UserPreferenceChanged -= OnUserPreferenceChanged;
            SystemEvents.PowerModeChanged -= OnPowerModeChanged;
            priorityTimer.Dispose();
            if (watchedManager is not null)
            {
                try { watchedManager.SessionsChanged -= OnSessionsChanged; }
                catch (Exception error) when (MediaSessions.IsSessionError(error)) { }
            }
            foreach (var (session, handler) in playbackHandlers)
            {
                try { session.PlaybackInfoChanged -= handler; }
                catch (Exception error) when (MediaSessions.IsSessionError(error)) { }
            }
            playbackHandlers.Clear();
            lastKnownStatus.Clear();
            recentlyAutoPaused.Clear();

            input.Dispose();
            picker?.Close();
            tray.Visible = false;
            tray.Dispose();
            currentTrayIcon?.Dispose();
            menu.Dispose();
            dispatcher.Dispose();
            toggleGate.Dispose();
        }
        base.Dispose(disposing);
    }

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(nint hwnd);
}
