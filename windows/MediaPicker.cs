using System.Diagnostics;
using System.Runtime.InteropServices;
using MediaSession = Windows.Media.Control.GlobalSystemMediaTransportControlsSession;

namespace HoldOn;

internal sealed class MediaPicker : Form
{
    private const int WmMouseActivate = 0x0021;
    private const int MaNoActivate = 3;
    private const int WhMouseLl = 14;
    private const uint WmLButtonDown = 0x0201;
    private const uint WmRButtonDown = 0x0204;
    private const uint WmMButtonDown = 0x0207;
    private const uint WmXButtonDown = 0x020B;
    private const uint EventSystemForeground = 0x0003;
    private const uint WinEventOutOfContext = 0x0000;
    private const double OpenGraceMs = 200;

    private IPickerRenderer renderer;
    private readonly List<MediaChoice> choices = [];
    private readonly System.Windows.Forms.Timer animTimer = new() { Interval = 70 };
    private readonly long openedAt = Stopwatch.GetTimestamp();

    private Rectangle targetWorkArea;
    private nint initialForeground;
    private nint mouseHook;
    private nint foregroundHook;
    private LowLevelMouseProc? mouseCallback;
    private WinEventProc? foregroundCallback;

    private MediaSession? lockedSession;
    private string? statusMessage = Strings.LoadingSessions;
    private bool isLoading = true;
    private int selectedIndex = -1;
    private int hoveredIndex = -1;
    private bool styleButtonHovered;
    private int scrollOffset;
    private int animationTick;
    private bool closingRequested;

    internal event EventHandler? ConfirmRequested;
    internal event EventHandler? StyleCycleRequested;

    internal MediaPicker(PickerStyle style, MediaSession? lockedSession)
    {
        this.lockedSession = lockedSession;
        renderer = PickerStyleInfo.CreateRenderer(style);

        Text = Strings.PickerWindowTitle;
        AutoScaleDimensions = new SizeF(96, 96);
        AutoScaleMode = AutoScaleMode.Dpi;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        TopMost = true;
        DoubleBuffered = true;
        BackColor = renderer.BackdropColor;

        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);

        animTimer.Tick += (_, _) =>
        {
            animationTick++;
            Invalidate();
        };
        animTimer.Start();

        ResizeToFit();
    }

    protected override bool ShowWithoutActivation => true;

    protected override CreateParams CreateParams
    {
        get
        {
            var parameters = base.CreateParams;
            parameters.ExStyle |= 0x08000000; // WS_EX_NOACTIVATE: keep the existing foreground app.
            parameters.ExStyle |= 0x00000080; // WS_EX_TOOLWINDOW: keep out of Alt-Tab.
            return parameters;
        }
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == WmMouseActivate)
        {
            m.Result = MaNoActivate;
            return;
        }
        base.WndProc(ref m);
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        DwmHelper.ApplyWindowFrame(Handle, smallRadius: renderer.UseSmallCornerRadius, extendShadow: true);
    }

    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        initialForeground = GetForegroundWindow();
        var screen = initialForeground != 0 ? Screen.FromHandle(initialForeground) : Screen.FromPoint(Cursor.Position);
        targetWorkArea = screen.WorkingArea;
        ResizeToFit();
        InstallDismissWatchers();
    }

    protected override void OnDeactivate(EventArgs e)
    {
        base.OnDeactivate(e);
        RequestAutoClose();
    }

    protected override void OnDpiChanged(DpiChangedEventArgs e)
    {
        base.OnDpiChanged(e);
        ResizeToFit();
        Invalidate();
    }

    internal MediaChoice? Selection =>
        selectedIndex >= 0 && selectedIndex < choices.Count ? choices[selectedIndex] : null;

    internal void ApplyStyle(PickerStyle style)
    {
        renderer = PickerStyleInfo.CreateRenderer(style);
        BackColor = renderer.BackdropColor;
        hoveredIndex = -1;
        styleButtonHovered = false;
        if (IsHandleCreated)
            DwmHelper.ApplyWindowFrame(Handle, smallRadius: renderer.UseSmallCornerRadius, extendShadow: true);
        EnsureSelectionVisible();
        ResizeToFit();
        Invalidate();
    }

    internal void MoveSelection(int offset)
    {
        if (choices.Count == 0) return;
        selectedIndex = Math.Clamp(selectedIndex + offset, 0, choices.Count - 1);
        EnsureSelectionVisible();
        Invalidate();
    }

    internal void SetMessage(string text, bool loading = false)
    {
        ClearChoices();
        statusMessage = text;
        isLoading = loading;
        UpdateTimerState();
        ResizeToFit();
        Invalidate();
    }

    internal void SetChoices(MediaChoice?[] entries, bool playingFirst, MediaChoice? preferred, MediaSession? locked)
    {
        ClearChoices();
        lockedSession = locked;

        if (playingFirst)
        {
            foreach (var entry in entries)
                if (entry is { Playing: true }) choices.Add(entry);
        }
        foreach (var entry in entries)
            if (entry is not null && (!playingFirst || !entry.Playing)) choices.Add(entry);

        if (choices.Count == 0)
        {
            statusMessage = Strings.NoMediaSessions;
            isLoading = false;
            UpdateTimerState();
            ResizeToFit();
            Invalidate();
            return;
        }

        statusMessage = null;
        isLoading = false;
        selectedIndex = preferred is null ? 0 : choices.IndexOf(preferred);
        if (selectedIndex < 0) selectedIndex = 0;
        scrollOffset = 0;
        EnsureSelectionVisible();
        UpdateTimerState();
        ResizeToFit();
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var state = BuildState();
        renderer.Paint(e.Graphics, ClientRectangle, state, LogicalToDeviceUnits);
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        var onStyleBtn = renderer.GetStyleButtonRect(ClientRectangle, LogicalToDeviceUnits).Contains(e.Location);
        var hit = onStyleBtn ? -1 : renderer.HitTest(e.Location, ClientRectangle, BuildState(), LogicalToDeviceUnits);
        if (hit == hoveredIndex && onStyleBtn == styleButtonHovered) return;
        hoveredIndex = hit;
        styleButtonHovered = onStyleBtn;
        Cursor = (onStyleBtn || hit >= 0) ? Cursors.Hand : Cursors.Default;
        Invalidate();
    }

    protected override void OnMouseLeave(EventArgs e)
    {
        base.OnMouseLeave(e);
        if (hoveredIndex == -1 && !styleButtonHovered) return;
        hoveredIndex = -1;
        styleButtonHovered = false;
        Cursor = Cursors.Default;
        Invalidate();
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        base.OnMouseDown(e);
        if (e.Button != MouseButtons.Left) return;

        if (renderer.GetStyleButtonRect(ClientRectangle, LogicalToDeviceUnits).Contains(e.Location))
        {
            StyleCycleRequested?.Invoke(this, EventArgs.Empty);
            return;
        }

        var hit = renderer.HitTest(e.Location, ClientRectangle, BuildState(), LogicalToDeviceUnits);
        if (hit < 0) return;

        if (hit == selectedIndex)
        {
            ConfirmRequested?.Invoke(this, EventArgs.Empty);
        }
        else
        {
            selectedIndex = hit;
            EnsureSelectionVisible();
            Invalidate();
        }
    }

    protected override void OnMouseWheel(MouseEventArgs e)
    {
        base.OnMouseWheel(e);
        if (choices.Count == 0 || e.Delta == 0) return;
        MoveSelection(e.Delta > 0 ? -1 : 1);
    }

    private void InstallDismissWatchers()
    {
        if (mouseHook == 0)
        {
            mouseCallback = OnLowLevelMouse;
            mouseHook = SetWindowsHookExW(WhMouseLl, mouseCallback, GetModuleHandleW(null), 0);
        }

        if (foregroundHook == 0)
        {
            foregroundCallback = OnForegroundChanged;
            foregroundHook = SetWinEventHook(
                EventSystemForeground,
                EventSystemForeground,
                0,
                foregroundCallback,
                0,
                0,
                WinEventOutOfContext);
        }
    }

    private void UninstallDismissWatchers()
    {
        if (mouseHook != 0)
        {
            _ = UnhookWindowsHookEx(mouseHook);
            mouseHook = 0;
        }
        if (foregroundHook != 0)
        {
            _ = UnhookWinEvent(foregroundHook);
            foregroundHook = 0;
        }
        mouseCallback = null;
        foregroundCallback = null;
    }

    private nint OnLowLevelMouse(int code, nuint wParam, nint lParam)
    {
        if (code >= 0 && !closingRequested && wParam is WmLButtonDown or WmRButtonDown or WmMButtonDown or WmXButtonDown)
        {
            if (Stopwatch.GetElapsedTime(openedAt).TotalMilliseconds >= 100 && IsHandleCreated && GetWindowRect(Handle, out var rect))
            {
                var info = Marshal.PtrToStructure<MouseHookStruct>(lParam);
                var inside = info.X >= rect.Left && info.X < rect.Right && info.Y >= rect.Top && info.Y < rect.Bottom;
                if (!inside) RequestAutoClose();
            }
        }
        return CallNextHookEx(0, code, wParam, lParam);
    }

    private void OnForegroundChanged(nint hook, uint eventType, nint hwnd, int idObject, int idChild, uint eventThread, uint eventTime)
    {
        if (closingRequested || hwnd == 0 || (IsHandleCreated && hwnd == Handle)) return;

        // Opening via the tray menu closes the menu and restores the prior foreground window moments later.
        if (Stopwatch.GetElapsedTime(openedAt).TotalMilliseconds < OpenGraceMs)
        {
            initialForeground = hwnd;
            return;
        }

        if (hwnd != initialForeground) RequestAutoClose();
    }

    private void RequestAutoClose()
    {
        if (closingRequested || IsDisposed) return;
        closingRequested = true;
        try
        {
            if (IsHandleCreated) BeginInvoke((MethodInvoker)Close);
            else Close();
        }
        catch (ObjectDisposedException) { }
    }

    private PickerRenderState BuildState() => new()
    {
        Choices = choices,
        SelectedIndex = selectedIndex,
        HoveredIndex = hoveredIndex,
        StyleButtonHovered = styleButtonHovered,
        ScrollOffset = scrollOffset,
        LockedSession = lockedSession,
        StatusMessage = statusMessage,
        IsLoading = isLoading,
        AnimationTick = animationTick,
    };

    private void EnsureSelectionVisible()
    {
        var capacity = renderer.MaxVisibleItems;
        if (choices.Count <= capacity)
        {
            scrollOffset = 0;
            return;
        }
        if (selectedIndex < scrollOffset) scrollOffset = selectedIndex;
        else if (selectedIndex >= scrollOffset + capacity) scrollOffset = selectedIndex - capacity + 1;
        scrollOffset = Math.Clamp(scrollOffset, 0, Math.Max(0, choices.Count - capacity));
    }

    private void ResizeToFit()
    {
        var hasMsg = !string.IsNullOrEmpty(statusMessage);
        var targetSize = renderer.MeasureSize(choices.Count, hasMsg, LogicalToDeviceUnits);
        ClientSize = targetSize;
        if (targetWorkArea.Width > 0 && targetWorkArea.Height > 0)
        {
            Location = new Point(
                targetWorkArea.X + (targetWorkArea.Width - Width) / 2,
                targetWorkArea.Y + (targetWorkArea.Height - Height) / 2);
        }
    }

    private void UpdateTimerState()
    {
        var shouldAnimate = isLoading || choices.Exists(c => c.Playing);
        if (shouldAnimate && !animTimer.Enabled) animTimer.Start();
        else if (!shouldAnimate && animTimer.Enabled) animTimer.Stop();
    }

    private void ClearChoices()
    {
        foreach (var choice in choices) choice.Dispose();
        choices.Clear();
        selectedIndex = -1;
        hoveredIndex = -1;
        scrollOffset = 0;
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            UninstallDismissWatchers();
            animTimer.Stop();
            animTimer.Dispose();
            ClearChoices();
        }
        base.Dispose(disposing);
    }

    private delegate nint LowLevelMouseProc(int code, nuint wParam, nint lParam);
    private delegate void WinEventProc(nint hook, uint eventType, nint hwnd, int idObject, int idChild, uint eventThread, uint eventTime);

    [StructLayout(LayoutKind.Sequential)]
    private struct MouseHookStruct
    {
        public int X, Y;
        public uint MouseData, Flags, Time;
        public nuint ExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect
    {
        public int Left, Top, Right, Bottom;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern nint GetModuleHandleW(string? name);

    [DllImport("user32.dll")]
    private static extern nint GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern bool GetWindowRect(nint hwnd, out NativeRect rect);

    [DllImport("user32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern nint SetWindowsHookExW(int idHook, LowLevelMouseProc callback, nint module, uint threadId);

    [DllImport("user32.dll")]
    private static extern bool UnhookWindowsHookEx(nint hook);

    [DllImport("user32.dll")]
    private static extern nint CallNextHookEx(nint hook, int code, nuint wParam, nint lParam);

    [DllImport("user32.dll")]
    private static extern nint SetWinEventHook(
        uint eventMin,
        uint eventMax,
        nint hmodWinEventProc,
        WinEventProc lpfnWinEventProc,
        uint idProcess,
        uint idThread,
        uint dwFlags);

    [DllImport("user32.dll")]
    private static extern bool UnhookWinEvent(nint hook);
}
