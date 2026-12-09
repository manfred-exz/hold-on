using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;

namespace HoldOn;

internal enum MediaInput { Tap, OpenPicker, Up, Down, Left, Right, Confirm, Cancel }

internal sealed class MediaKeyHook : IDisposable
{
    private const int PlayPause = 0xB3;
    private const int HoldMilliseconds = 500;
    private const uint TimerMessage = 0x0113;
    private const uint QuitMessage = 0x0012;
    private const uint RefreshMessage = 0x8001; // Private to the hook thread's queue.
    private const uint KeyDown = 0x0100;
    private const uint KeyUp = 0x0101;
    private const uint SystemKeyDown = 0x0104;
    private const uint SystemKeyUp = 0x0105;
    private const uint Injected = 0x10;
    private const nuint ReplayTag = 0x484F4C44;

    private readonly Action<MediaInput, long> post;
    private readonly Thread thread;
    private readonly uint threadId;
    private volatile bool pickerOpen;
    private bool mediaKeyDown;
    private bool longPress;
    private long pressStarted;
    private nuint timerId;
    private int navigationDown;
    private int capturedNavigation;

    internal MediaKeyHook(Action<MediaInput, long> post)
    {
        this.post = post;
        var ready = new TaskCompletionSource<uint>();
        thread = new Thread(() => Run(ready)) { IsBackground = true, Name = "HoldOn media keys" };
        thread.Start();
        threadId = ready.Task.GetAwaiter().GetResult();
    }

    internal bool PickerOpen { set => pickerOpen = value; }

    internal void RefreshRegistration(bool afterResume = false) =>
        PostThreadMessageW(threadId, RefreshMessage, afterResume ? 1u : 0u, 0);

    private void Run(TaskCompletionSource<uint> ready)
    {
        PeekMessageW(out _, 0, 0, 0, 0); // Creates the thread queue before Dispose can post WM_QUIT.
        HookProcedure callback = OnKeyboard;
        var module = GetModuleHandleW(null);
        var hook = SetWindowsHookExW(13, callback, module, 0);
        if (hook == 0)
        {
            ready.SetException(new Win32Exception(Marshal.GetLastWin32Error()));
            return;
        }

        try
        {
            ready.SetResult(GetCurrentThreadId());
            while (GetMessageW(out var message, 0, 0, 0) > 0)
            {
                if (message.Id == RefreshMessage)
                {
                    if (message.WParam != 0)
                    {
                        // Key-up events may have been lost during sleep.
                        StopTimer();
                        mediaKeyDown = longPress = false;
                        navigationDown = capturedNavigation = 0;
                    }
                    // Newest hook runs first. Keep the old one if replacement fails.
                    var replacement = SetWindowsHookExW(13, callback, module, 0);
                    if (replacement != 0)
                    {
                        UnhookWindowsHookEx(hook);
                        hook = replacement;
                    }
                    continue;
                }
                if (message.Id == TimerMessage && message.WParam == timerId && HoldElapsed())
                    OpenPicker();
            }
        }
        finally
        {
            StopTimer();
            UnhookWindowsHookEx(hook);
            GC.KeepAlive(callback);
        }
    }

    private unsafe nint OnKeyboard(int code, nuint message, nint data)
    {
        if (code != 0 || message is not (KeyDown or KeyUp or SystemKeyDown or SystemKeyUp))
            return CallNextHookEx(0, code, message, data);

        var key = (KeyboardEvent*)data;
        if ((key->Flags & Injected) != 0 && key->ExtraInfo == ReplayTag)
            return CallNextHookEx(0, code, message, data);

        var down = message is KeyDown or SystemKeyDown;
        if (key->VirtualKey == PlayPause)
        {
            if (down && !mediaKeyDown)
            {
                mediaKeyDown = true;
                longPress = false;
                pressStarted = Stopwatch.GetTimestamp();
                timerId = SetTimer(0, 0, HoldMilliseconds, 0);
            }
            else if (!down && mediaKeyDown)
            {
                if (!longPress)
                {
                    if (HoldElapsed()) OpenPicker();
                    else post(MediaInput.Tap, pressStarted);
                }
                mediaKeyDown = false;
                StopTimer();
            }
            return 1;
        }

        var input = key->VirtualKey switch
        {
            0x25 => MediaInput.Left,
            0x26 => MediaInput.Up,
            0x27 => MediaInput.Right,
            0x28 => MediaInput.Down,
            0x0D => MediaInput.Confirm,
            0x1B => MediaInput.Cancel,
            _ => (MediaInput?)null,
        };
        if (input is { } action && CaptureNavigation(action, down)) return 1;
        return CallNextHookEx(0, code, message, data);
    }

    private bool CaptureNavigation(MediaInput input, bool down)
    {
        var bit = 1 << (int)input;
        var captured = (capturedNavigation & bit) != 0;
        if (!down)
        {
            navigationDown &= ~bit;
            capturedNavigation &= ~bit;
            return captured;
        }

        var repeat = (navigationDown & bit) != 0;
        navigationDown |= bit;
        if (pickerOpen && (!repeat || (captured && input is MediaInput.Up or MediaInput.Down or MediaInput.Left or MediaInput.Right)))
        {
            capturedNavigation |= bit;
            post(input, 0);
            return true;
        }
        return captured;
    }

    private bool HoldElapsed() => Stopwatch.GetElapsedTime(pressStarted).TotalMilliseconds >= HoldMilliseconds;

    private void OpenPicker()
    {
        longPress = true;
        StopTimer();
        post(MediaInput.OpenPicker, 0);
    }

    private void StopTimer()
    {
        if (timerId == 0) return;
        KillTimer(0, timerId);
        timerId = 0;
    }

    internal static unsafe bool ReplayTap()
    {
        NativeInput* events = stackalloc NativeInput[2];
        events[0] = new NativeInput { Type = 1 };
        events[0].Data.Keyboard = new KeyboardInput { VirtualKey = PlayPause, Flags = 1, ExtraInfo = ReplayTag };
        events[1] = events[0];
        events[1].Data.Keyboard.Flags |= 2;
        return SendInput(2, events, sizeof(NativeInput)) != 0;
    }

    public void Dispose()
    {
        PostThreadMessageW(threadId, QuitMessage, 0, 0);
        thread.Join();
    }

    private delegate nint HookProcedure(int code, nuint message, nint data);

    [StructLayout(LayoutKind.Sequential)]
    private struct KeyboardEvent
    {
        public uint VirtualKey, ScanCode, Flags, Time;
        public nuint ExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeMessage
    {
        public nint Window;
        public uint Id;
        public nuint WParam;
        public nint LParam;
        public uint Time;
        public int X, Y;
        public uint Private;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeInput
    {
        public uint Type;
        public InputData Data;
    }

    [StructLayout(LayoutKind.Explicit)]
    private struct InputData
    {
        [FieldOffset(0)] public KeyboardInput Keyboard;
        [FieldOffset(0)] public MouseInput Mouse; // Determines the Win32 INPUT union size and alignment.
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct KeyboardInput
    {
        public ushort VirtualKey, ScanCode;
        public uint Flags, Time;
        public nuint ExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MouseInput
    {
        public int X, Y;
        public uint Data, Flags, Time;
        public nuint ExtraInfo;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern nint GetModuleHandleW(string? name);

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    [DllImport("user32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern nint SetWindowsHookExW(int type, HookProcedure callback, nint module, uint thread);

    [DllImport("user32.dll")]
    private static extern bool UnhookWindowsHookEx(nint hook);

    [DllImport("user32.dll")]
    private static extern nint CallNextHookEx(nint hook, int code, nuint message, nint data);

    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern int GetMessageW(out NativeMessage message, nint window, uint minimum, uint maximum);

    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern bool PeekMessageW(out NativeMessage message, nint window, uint minimum, uint maximum, uint remove);

    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern bool PostThreadMessageW(uint thread, uint message, nuint wParam, nint lParam);

    [DllImport("user32.dll")]
    private static extern nuint SetTimer(nint window, nuint id, uint interval, nint callback);

    [DllImport("user32.dll")]
    private static extern bool KillTimer(nint window, nuint id);

    [DllImport("user32.dll")]
    private static extern unsafe uint SendInput(uint count, NativeInput* events, int size);
}
