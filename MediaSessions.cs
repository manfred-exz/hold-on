using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using Windows.Media.Control;
using Windows.Storage.Streams;
using MediaManager = Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager;
using MediaSession = Windows.Media.Control.GlobalSystemMediaTransportControlsSession;
using PlaybackStatus = Windows.Media.Control.GlobalSystemMediaTransportControlsSessionPlaybackStatus;

namespace HoldOn;

internal sealed class MediaChoice : IDisposable
{
    internal MediaChoice(
        MediaSession session,
        string title,
        string artist,
        string appName,
        string sourceId,
        bool playing,
        Bitmap? thumbnail,
        Color accentColor)
    {
        Session = session;
        Title = title;
        Artist = artist;
        AppName = appName;
        SourceId = sourceId;
        Playing = playing;
        Thumbnail = thumbnail;
        AccentColor = accentColor;
    }

    internal MediaSession Session { get; }
    internal string Title { get; }
    internal string Artist { get; }
    internal string AppName { get; }
    internal string SourceId { get; }
    internal bool Playing { get; }
    internal Bitmap? Thumbnail { get; }
    internal Color AccentColor { get; }

    internal string Subtitle => string.IsNullOrWhiteSpace(Artist) ? AppName : $"{Artist} · {AppName}";
    internal string ShortLabel => string.IsNullOrWhiteSpace(Title) || Title == AppName ? AppName : $"{AppName} · {Title}";

    public void Dispose() => Thumbnail?.Dispose();
}

internal static class MediaSessions
{
    private enum Command { None, Toggle, Play, Pause }

    private static readonly (string Key, string DisplayZh, string DisplayEn)[] KnownApps =
    [
        ("spotify", "Spotify", "Spotify"),
        ("chrome", "Chrome", "Chrome"),
        ("msedge", "Edge", "Edge"),
        ("firefox", "Firefox", "Firefox"),
        ("brave", "Brave", "Brave"),
        ("arc", "Arc", "Arc"),
        ("opera", "Opera", "Opera"),
        ("vivaldi", "Vivaldi", "Vivaldi"),
        ("cloudmusic", "网易云音乐", "NetEase Music"),
        ("qqmusic", "QQ 音乐", "QQ Music"),
        ("kugou", "酷狗音乐", "KuGou Music"),
        ("kuwo", "酷我音乐", "KuWo Music"),
        ("applemusic", "Apple Music", "Apple Music"),
        ("itunes", "iTunes", "iTunes"),
        ("zunemusic", "Media Player", "Media Player"),
        ("mediaplayer", "Media Player", "Media Player"),
        ("foobar2000", "foobar2000", "foobar2000"),
        ("musicbee", "MusicBee", "MusicBee"),
        ("potplayer", "PotPlayer", "PotPlayer"),
        ("vlc", "VLC", "VLC"),
        ("mpv", "mpv", "mpv"),
        ("bilibili", "哔哩哔哩", "Bilibili"),
        ("douyin", "抖音", "Douyin"),
        ("telegram", "Telegram", "Telegram"),
        ("discord", "Discord", "Discord"),
        ("wechat", "微信", "WeChat"),
        ("weixin", "微信", "WeChat"),
        ("yesplaymusic", "YesPlayMusic", "YesPlayMusic"),
        ("lx-music", "落雪音乐", "LX Music"),
    ];

    private static readonly Color[] FallbackPalette =
    [
        Color.FromArgb(255, 56, 189, 248),
        Color.FromArgb(255, 242, 184, 75),
        Color.FromArgb(255, 244, 63, 94),
        Color.FromArgb(255, 168, 85, 247),
        Color.FromArgb(255, 34, 197, 94),
        Color.FromArgb(255, 249, 115, 22),
    ];

    internal static bool Contains(MediaManager manager, MediaSession target)
    {
        var sessions = manager.GetSessions();
        for (var i = 0; i < sessions.Count; i++)
        {
            if (sessions[i] == target) return true;
        }
        return false;
    }

    internal static Task<MediaChoice?[]> GetChoicesAsync(MediaManager manager)
    {
        var sessions = manager.GetSessions();
        var reads = new Task<MediaChoice?>[sessions.Count];
        for (var i = 0; i < reads.Length; i++) reads[i] = DescribeAsync(sessions[i]);
        return Task.WhenAll(reads);
    }

    internal static async Task<bool> ToggleAsync(MediaSession session) => GetCommand(session.GetPlaybackInfo()) switch
    {
        Command.Toggle => await session.TryTogglePlayPauseAsync(),
        Command.Play => await session.TryPlayAsync(),
        Command.Pause => await session.TryPauseAsync(),
        _ => false,
    };

    internal static async Task<bool> TryEnsurePlayingAsync(MediaSession session)
    {
        try
        {
            var info = session.GetPlaybackInfo();
            if (GetCommand(info) == Command.None) return false;
            if (info!.PlaybackStatus == PlaybackStatus.Playing) return true;
            if (info.Controls.IsPlayEnabled) return await session.TryPlayAsync();
            return info.Controls.IsPlayPauseToggleEnabled && await session.TryTogglePlayPauseAsync();
        }
        catch (Exception error) when (IsSessionError(error)) { return false; }
    }

    internal static async Task<bool> PauseAsync(MediaSession session)
    {
        var info = session.GetPlaybackInfo();
        if (info?.Controls is not { } controls || info.PlaybackStatus != PlaybackStatus.Playing)
            return false;
        if (controls.IsPauseEnabled) return await session.TryPauseAsync();
        if (controls.IsPlayPauseToggleEnabled) return await session.TryTogglePlayPauseAsync();
        return false;
    }

    internal static PlaybackStatus? TryGetStatus(MediaSession session)
    {
        try
        {
            return session.GetPlaybackInfo()?.PlaybackStatus;
        }
        catch (Exception error) when (IsSessionError(error))
        {
            return null;
        }
    }

    internal static bool IsPlaying(MediaSession session) => TryGetStatus(session) == PlaybackStatus.Playing;

    internal static bool CanControl(MediaSession session)
    {
        try
        {
            return GetCommand(session.GetPlaybackInfo()) != Command.None;
        }
        catch (Exception error) when (IsSessionError(error))
        {
            return false;
        }
    }

    internal static MediaSession? FindPlayingSession(MediaManager manager, MediaSession? preferred = null)
    {
        if (preferred is not null && Contains(manager, preferred) && IsPlaying(preferred) && CanControl(preferred))
            return preferred;

        var sessions = manager.GetSessions();
        for (var i = 0; i < sessions.Count; i++)
        {
            var session = sessions[i];
            if (IsPlaying(session) && CanControl(session))
                return session;
        }
        return null;
    }

    internal static async Task<string> GetShortLabelAsync(MediaSession session)
    {
        var appName = FormatAppName(session.SourceAppUserModelId);
        try
        {
            var props = await session.TryGetMediaPropertiesAsync();
            var title = props?.Title?.Trim();
            return string.IsNullOrWhiteSpace(title) || title == appName ? appName : $"{appName} · {title}";
        }
        catch (Exception error) when (IsSessionError(error))
        {
            return appName;
        }
    }

    private static Command GetCommand(GlobalSystemMediaTransportControlsSessionPlaybackInfo? info)
    {
        if (info?.Controls is not { } controls || info.PlaybackStatus == PlaybackStatus.Closed)
            return Command.None;
        if (controls.IsPlayPauseToggleEnabled) return Command.Toggle;
        if (info.PlaybackStatus == PlaybackStatus.Playing)
            return controls.IsPauseEnabled ? Command.Pause : Command.None;
        return info.PlaybackStatus != PlaybackStatus.Changing && controls.IsPlayEnabled ? Command.Play : Command.None;
    }

    private static async Task<MediaChoice?> DescribeAsync(MediaSession session)
    {
        bool playing;
        string source;
        try
        {
            var playback = session.GetPlaybackInfo();
            if (GetCommand(playback) == Command.None) return null;
            playing = playback!.PlaybackStatus == PlaybackStatus.Playing;
            source = session.SourceAppUserModelId ?? "";
        }
        catch (Exception error) when (IsSessionError(error))
        {
            return null;
        }

        string? title = null;
        string? artist = null;
        Bitmap? thumbnail = null;
        try
        {
            var properties = await session.TryGetMediaPropertiesAsync();
            title = properties?.Title?.Trim();
            artist = properties?.Artist?.Trim();
            if (properties?.Thumbnail is { } thumbRef)
                thumbnail = await LoadThumbnailAsync(thumbRef);
        }
        catch (Exception error) when (IsSessionError(error) || error is IOException or ArgumentException)
        {
            // A session can provide transport controls without media metadata or valid thumbnail.
        }

        var appName = FormatAppName(source);
        var resolvedTitle = string.IsNullOrWhiteSpace(title) ? appName : title;
        var accent = ExtractAccentColor(thumbnail, appName);
        return new MediaChoice(session, resolvedTitle, artist ?? "", appName, source, playing, thumbnail, accent);
    }

    internal static string FormatAppName(string? sourceId)
    {
        if (string.IsNullOrWhiteSpace(sourceId)) return Strings.UnknownApp;

        var normalized = sourceId.Trim();
        var lower = normalized.ToLowerInvariant();
        foreach (var (key, displayZh, displayEn) in KnownApps)
        {
            if (lower.Contains(key, StringComparison.Ordinal))
                return Strings.IsEnglish ? displayEn : displayZh;
        }

        // Strip UWP "!App" suffix and package publisher hash
        var bang = normalized.IndexOf('!');
        if (bang > 0) normalized = normalized[..bang];
        var underscore = normalized.IndexOf('_');
        if (underscore > 0) normalized = normalized[..underscore];

        // Keep filename if path-like
        var slash = normalized.LastIndexOfAny(['\\', '/']);
        if (slash >= 0 && slash < normalized.Length - 1)
            normalized = normalized[(slash + 1)..];

        if (normalized.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
            normalized = normalized[..^4];

        // If dotted package name like "Microsoft.Windows.Foo", take the last readable segment
        var dot = normalized.LastIndexOf('.');
        if (dot >= 0 && dot < normalized.Length - 1)
            normalized = normalized[(dot + 1)..];

        if (string.IsNullOrWhiteSpace(normalized)) return sourceId;
        return char.ToUpperInvariant(normalized[0]) + normalized[1..];
    }

    private static async Task<Bitmap?> LoadThumbnailAsync(IRandomAccessStreamReference reference)
    {
        try
        {
            using var winrtStream = await reference.OpenReadAsync().AsTask();
            using var netStream = winrtStream.AsStreamForRead();
            using var memory = new MemoryStream();
            await netStream.CopyToAsync(memory);
            if (memory.Length == 0) return null;

            memory.Position = 0;
            using var source = new Bitmap(memory);
            if (source.Width <= 0 || source.Height <= 0) return null;

            const int targetSize = 144;
            var square = Math.Min(source.Width, source.Height);
            var crop = new Rectangle((source.Width - square) / 2, (source.Height - square) / 2, square, square);

            var result = new Bitmap(targetSize, targetSize, PixelFormat.Format32bppPArgb);
            using var g = Graphics.FromImage(result);
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.SmoothingMode = SmoothingMode.HighQuality;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.CompositingQuality = CompositingQuality.HighQuality;
            g.DrawImage(source, new Rectangle(0, 0, targetSize, targetSize), crop, GraphicsUnit.Pixel);
            return result;
        }
        catch
        {
            return null;
        }
    }

    private static Color ExtractAccentColor(Bitmap? bitmap, string appName)
    {
        if (bitmap is not null)
        {
            double rSum = 0, gSum = 0, bSum = 0, weightSum = 0;
            var step = Math.Max(4, bitmap.Width / 12);
            for (var y = step / 2; y < bitmap.Height; y += step)
            {
                for (var x = step / 2; x < bitmap.Width; x += step)
                {
                    var p = bitmap.GetPixel(x, y);
                    if (p.A < 128) continue;
                    var max = Math.Max(p.R, Math.Max(p.G, p.B));
                    var min = Math.Min(p.R, Math.Min(p.G, p.B));
                    var sat = max == 0 ? 0.0 : (max - min) / (double)max;
                    var luma = (0.299 * p.R + 0.587 * p.G + 0.114 * p.B) / 255.0;
                    if (luma < 0.12 || luma > 0.92) continue;
                    var weight = 0.25 + sat * sat * 2.5;
                    rSum += p.R * weight;
                    gSum += p.G * weight;
                    bSum += p.B * weight;
                    weightSum += weight;
                }
            }

            if (weightSum > 0.5)
            {
                var r = (int)Math.Clamp(rSum / weightSum, 0, 255);
                var g = (int)Math.Clamp(gSum / weightSum, 0, 255);
                var b = (int)Math.Clamp(bSum / weightSum, 0, 255);
                // Gently lift dark colors so the ambient glow remains luminous
                var peak = Math.Max(r, Math.Max(g, b));
                if (peak is > 0 and < 165)
                {
                    var boost = 165.0 / peak;
                    r = (int)Math.Min(255, r * boost);
                    g = (int)Math.Min(255, g * boost);
                    b = (int)Math.Min(255, b * boost);
                }
                return Color.FromArgb(255, r, g, b);
            }
        }

        unchecked
        {
            var hash = 17;
            foreach (var ch in appName) hash = hash * 31 + ch;
            return FallbackPalette[(hash & 0x7FFFFFFF) % FallbackPalette.Length];
        }
    }

    internal static bool IsSessionError(Exception error) => error is COMException or ObjectDisposedException;
}
