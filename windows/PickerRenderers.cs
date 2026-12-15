using System.Drawing.Drawing2D;
using System.Drawing.Text;
using MediaSession = Windows.Media.Control.GlobalSystemMediaTransportControlsSession;

namespace HoldOn;

internal enum PickerStyle
{
    MidnightVinyl,
    SwissMono,
    CoverFlow,
    HiFiVfd,
    SplitStage,
}

internal static class PickerStyleInfo
{
    internal static string GetDisplayName(PickerStyle style) => Strings.StyleName(style);

    internal static PickerStyle Parse(string? value) => value switch
    {
        nameof(PickerStyle.SwissMono) => PickerStyle.SwissMono,
        nameof(PickerStyle.CoverFlow) => PickerStyle.CoverFlow,
        nameof(PickerStyle.HiFiVfd) => PickerStyle.HiFiVfd,
        nameof(PickerStyle.SplitStage) => PickerStyle.SplitStage,
        _ => PickerStyle.MidnightVinyl,
    };

    internal static IPickerRenderer CreateRenderer(PickerStyle style) => style switch
    {
        PickerStyle.SwissMono => new SwissMonoRenderer(),
        PickerStyle.CoverFlow => new CoverFlowRenderer(),
        PickerStyle.HiFiVfd => new HiFiVfdRenderer(),
        PickerStyle.SplitStage => new SplitStageRenderer(),
        _ => new MidnightVinylRenderer(),
    };
}

internal sealed class PickerRenderState
{
    internal required IReadOnlyList<MediaChoice> Choices { get; init; }
    internal required int SelectedIndex { get; init; }
    internal required int HoveredIndex { get; init; }
    internal required bool StyleButtonHovered { get; init; }
    internal required int ScrollOffset { get; init; }
    internal required MediaSession? LockedSession { get; init; }
    internal required string? StatusMessage { get; init; }
    internal required bool IsLoading { get; init; }
    internal required int AnimationTick { get; init; }
}

internal interface IPickerRenderer
{
    bool UseSmallCornerRadius { get; }
    Color BackdropColor { get; }
    int MaxVisibleItems { get; }
    Size MeasureSize(int itemCount, bool hasMessage, Func<int, int> s);
    void Paint(Graphics g, Rectangle bounds, PickerRenderState state, Func<int, int> s);
    int HitTest(Point point, Rectangle bounds, PickerRenderState state, Func<int, int> s);
    RectangleF GetStyleButtonRect(Rectangle bounds, Func<int, int> s);
}

internal static class PaintHelpers
{
    internal static GraphicsPath RoundedRect(RectangleF bounds, float radius)
    {
        var path = new GraphicsPath();
        var r = Math.Max(0.5f, Math.Min(radius, Math.Min(bounds.Width, bounds.Height) / 2f));
        var d = r * 2f;
        path.AddArc(bounds.X, bounds.Y, d, d, 180, 90);
        path.AddArc(bounds.Right - d, bounds.Y, d, d, 270, 90);
        path.AddArc(bounds.Right - d, bounds.Bottom - d, d, d, 0, 90);
        path.AddArc(bounds.X, bounds.Bottom - d, d, d, 90, 90);
        path.CloseFigure();
        return path;
    }

    internal static void FillRoundedRect(Graphics g, Brush brush, RectangleF bounds, float radius)
    {
        using var path = RoundedRect(bounds, radius);
        g.FillPath(brush, path);
    }

    internal static void DrawRoundedRect(Graphics g, Pen pen, RectangleF bounds, float radius)
    {
        using var path = RoundedRect(bounds, radius);
        g.DrawPath(pen, path);
    }

    internal static void DrawAmbientGlow(Graphics g, RectangleF area, Color color, int centerAlpha)
    {
        using var path = new GraphicsPath();
        path.AddEllipse(area);
        using var brush = new PathGradientBrush(path)
        {
            CenterColor = Color.FromArgb(centerAlpha, color.R, color.G, color.B),
            SurroundColors = [Color.FromArgb(0, color.R, color.G, color.B)],
        };
        g.FillPath(brush, path);
    }

    internal static void DrawCoverArt(Graphics g, MediaChoice choice, RectangleF bounds, float radius, Font monogramFont)
    {
        var saved = g.Save();
        using var clipPath = RoundedRect(bounds, radius);
        g.SetClip(clipPath, CombineMode.Intersect);

        if (choice.Thumbnail is { } bmp)
        {
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.DrawImage(bmp, bounds);
        }
        else
        {
            var topColor = Blend(choice.AccentColor, Color.FromArgb(24, 26, 36), 0.45f);
            var bottomColor = Blend(choice.AccentColor, Color.FromArgb(12, 13, 18), 0.78f);
            using (var grad = new LinearGradientBrush(bounds, topColor, bottomColor, 135f))
                g.FillRectangle(grad, bounds);

            // Subtle vinyl ring motif inside fallback art
            var ring = bounds.Width * 0.62f;
            using (var ringPen = new Pen(Color.FromArgb(40, 255, 255, 255), Math.Max(1f, bounds.Width * 0.025f)))
                g.DrawEllipse(ringPen, bounds.X + (bounds.Width - ring) / 2f, bounds.Y + (bounds.Height - ring) / 2f, ring, ring);

            var initial = string.IsNullOrWhiteSpace(choice.AppName) ? "♪" : choice.AppName[..1].ToUpperInvariant();
            using var fmt = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
            using var textBrush = new SolidBrush(Color.FromArgb(220, 245, 242, 235));
            g.DrawString(initial, monogramFont, textBrush, bounds, fmt);
        }

        g.Restore(saved);
    }

    internal static void DrawEqualizer(Graphics g, float x, float y, float width, float height, Color color, int tick)
    {
        var barW = Math.Max(2f, width * 0.23f);
        var gap = (width - barW * 3f) / 2f;
        ReadOnlySpan<double> phases = [0.0, 2.1, 4.2];
        using var brush = new SolidBrush(color);
        for (var i = 0; i < 3; i++)
        {
            var wave = 0.32 + 0.68 * (0.5 + 0.5 * Math.Sin(tick * 0.42 + phases[i]));
            var h = Math.Max(barW, (float)(height * wave));
            var bx = x + i * (barW + gap);
            var by = y + height - h;
            FillRoundedRect(g, brush, new RectangleF(bx, by, barW, h), barW / 2f);
        }
    }

    internal static void DrawSpinner(Graphics g, float cx, float cy, float radius, Color trackColor, Color arcColor, int tick)
    {
        var rect = new RectangleF(cx - radius, cy - radius, radius * 2f, radius * 2f);
        var stroke = Math.Max(2f, radius * 0.2f);
        using (var track = new Pen(trackColor, stroke))
            g.DrawEllipse(track, rect);
        using var arc = new Pen(arcColor, stroke) { StartCap = LineCap.Round, EndCap = LineCap.Round };
        g.DrawArc(arc, rect, (tick * 24) % 360, 105);
    }

    internal static void DrawKeyBadge(Graphics g, string text, Font font, float x, float y, float height, Color bg, Color border, Color fg, out float nextX, Func<int, int> s)
    {
        var padX = s(6);
        var measured = TextRenderer.MeasureText(text, font, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
        var w = Math.Max(height, measured.Width + padX * 2);
        var rect = new RectangleF(x, y, w, height);
        using (var bgBrush = new SolidBrush(bg))
            FillRoundedRect(g, bgBrush, rect, s(4));
        using (var borderPen = new Pen(border))
            DrawRoundedRect(g, borderPen, rect, s(4));
        TextRenderer.DrawText(g, text, font, Rectangle.Round(rect), fg,
            TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
        nextX = x + w;
    }

    internal static float MeasureKeyBadgeWidth(string text, Font font, float minHeight, Func<int, int> s)
    {
        var padX = s(6);
        var measured = TextRenderer.MeasureText(text, font, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
        return Math.Max(minHeight, measured.Width + padX * 2);
    }

    internal static Color Blend(Color a, Color b, float t) => Color.FromArgb(
        255,
        (int)(a.R + (b.R - a.R) * t),
        (int)(a.G + (b.G - a.G) * t),
        (int)(a.B + (b.B - a.B) * t));

    internal static Font CreateUiFont(float sizePt, FontStyle style = FontStyle.Regular) =>
        new("Segoe UI", sizePt, style, GraphicsUnit.Point);

    internal static Font CreateMonoFont(float sizePt, FontStyle style = FontStyle.Regular) =>
        new("Consolas", sizePt, style, GraphicsUnit.Point);
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE C · MIDNIGHT VINYL (黑胶暗夜工作室)
   ═══════════════════════════════════════════════════════════════════════ */
internal sealed class MidnightVinylRenderer : IPickerRenderer
{
    private const int LogicalWidth = 476;
    private const int HeaderH = 48;
    private const int FooterH = 38;
    private const int ListPadY = 8;
    private const int RowH = 62;
    private const int RowGap = 4;

    private static readonly Color Bg = Color.FromArgb(255, 16, 17, 22);
    private static readonly Color OuterBorder = Color.FromArgb(255, 48, 43, 35);
    private static readonly Color TextPrimary = Color.FromArgb(255, 246, 243, 235);
    private static readonly Color TextMuted = Color.FromArgb(255, 150, 145, 136);
    private static readonly Color Gold = Color.FromArgb(255, 242, 184, 75);
    private static readonly Color GoldSoftFill = Color.FromArgb(40, 242, 184, 75);
    private static readonly Color GoldSoftBorder = Color.FromArgb(92, 242, 184, 75);
    private static readonly Color SelectedBg = Color.FromArgb(255, 29, 30, 37);
    private static readonly Color HoverBg = Color.FromArgb(255, 23, 24, 30);
    private static readonly Color Divider = Color.FromArgb(255, 34, 33, 38);

    public bool UseSmallCornerRadius => false;
    public Color BackdropColor => Bg;
    public int MaxVisibleItems => 5;

    public Size MeasureSize(int itemCount, bool hasMessage, Func<int, int> s)
    {
        var bodyH = hasMessage
            ? 156
            : ListPadY * 2 + Math.Clamp(itemCount, 1, MaxVisibleItems) * RowH + Math.Max(0, Math.Clamp(itemCount, 1, MaxVisibleItems) - 1) * RowGap;
        return new Size(s(LogicalWidth), s(HeaderH + bodyH + FooterH));
    }

    public void Paint(Graphics g, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;

        using (var bgBrush = new SolidBrush(Bg))
            g.FillRectangle(bgBrush, bounds);

        // Dynamic ambient glow from selected album cover
        var glowColor = state.Choices.Count > 0 && state.SelectedIndex >= 0 && state.SelectedIndex < state.Choices.Count
            ? state.Choices[state.SelectedIndex].AccentColor
            : Gold;
        PaintHelpers.DrawAmbientGlow(g, new RectangleF(-s(60), -s(75), s(340), s(230)), glowColor, 68);

        using var titleFont = PaintHelpers.CreateUiFont(10f, FontStyle.Bold);
        using var subFont = PaintHelpers.CreateUiFont(8.5f, FontStyle.Regular);
        using var brandFont = PaintHelpers.CreateUiFont(9.5f, FontStyle.Bold);
        using var badgeFont = PaintHelpers.CreateUiFont(8f, FontStyle.Bold);
        using var footFont = PaintHelpers.CreateUiFont(8f, FontStyle.Regular);
        using var monogramFont = PaintHelpers.CreateUiFont(12f, FontStyle.Bold);

        // Header
        var headerRect = new Rectangle(bounds.X, bounds.Y, bounds.Width, s(HeaderH));
        var padX = s(18);
        var emblemSize = s(20);
        TrayIconFactory.DrawMiniVinylEmblem(g, new RectangleF(padX, (headerRect.Height - emblemSize) / 2f + s(1), emblemSize, emblemSize));

        TextRenderer.DrawText(g, "HoldOn", brandFont,
            new Rectangle(padX + emblemSize + s(9), headerRect.Y, s(140), headerRect.Height),
            TextPrimary, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        var rightCaption = state.Choices.Count > MaxVisibleItems
            ? Strings.SelectMediaProgress(state.SelectedIndex + 1, state.Choices.Count)
            : Strings.SelectMediaHeader;
        TextRenderer.DrawText(g, rightCaption, footFont,
            new Rectangle(bounds.Right - padX - s(190), headerRect.Y, s(190), headerRect.Height),
            TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Right | TextFormatFlags.NoPrefix);

        // Body
        var bodyTop = s(HeaderH);
        var bodyBottom = bounds.Bottom - s(FooterH);
        if (!string.IsNullOrEmpty(state.StatusMessage))
        {
            PaintMessage(g, new Rectangle(bounds.X, bodyTop, bounds.Width, bodyBottom - bodyTop), state, titleFont, s);
        }
        else
        {
            var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
            for (var i = 0; i < visible; i++)
            {
                var idx = state.ScrollOffset + i;
                var choice = state.Choices[idx];
                var rowRect = GetRowRect(bounds, i, s);
                var isSelected = idx == state.SelectedIndex;
                var isHovered = idx == state.HoveredIndex;
                var isLocked = state.LockedSession is not null && choice.Session == state.LockedSession;

                if (isSelected)
                {
                    using var fill = new SolidBrush(SelectedBg);
                    PaintHelpers.FillRoundedRect(g, fill, rowRect, s(11));
                    using var border = new Pen(GoldSoftBorder, 1f);
                    PaintHelpers.DrawRoundedRect(g, border, rowRect, s(11));
                }
                else if (isHovered)
                {
                    using var fill = new SolidBrush(HoverBg);
                    PaintHelpers.FillRoundedRect(g, fill, rowRect, s(11));
                }

                // Album art + peeking vinyl disc
                var artSize = s(42);
                var artX = rowRect.X + s(11);
                var artY = rowRect.Y + (rowRect.Height - artSize) / 2f;
                if (isSelected || choice.Playing)
                {
                    DrawPeekingVinyl(g, artX + artSize * 0.24f, artY + s(2), artSize - s(4));
                }
                PaintHelpers.DrawCoverArt(g, choice, new RectangleF(artX, artY, artSize, artSize), s(7), monogramFont);
                using (var artRim = new Pen(Color.FromArgb(42, 255, 255, 255), 1f))
                    PaintHelpers.DrawRoundedRect(g, artRim, new RectangleF(artX, artY, artSize, artSize), s(7));

                // Right status area
                var rightCursor = rowRect.Right - s(12);
                if (choice.Playing)
                {
                    var eqW = s(14);
                    var eqH = s(12);
                    PaintHelpers.DrawEqualizer(g, rightCursor - eqW, rowRect.Y + (rowRect.Height - eqH) / 2f, eqW, eqH, Gold, state.AnimationTick);
                    rightCursor -= eqW + s(10);
                }
                else
                {
                    var pauseW = s(10);
                    var pauseH = s(10);
                    var px = rightCursor - pauseW;
                    var py = rowRect.Y + (rowRect.Height - pauseH) / 2f;
                    using var pBrush = new SolidBrush(Color.FromArgb(95, 246, 243, 235));
                    g.FillRectangle(pBrush, px, py, s(3), pauseH);
                    g.FillRectangle(pBrush, px + s(6), py, s(3), pauseH);
                    rightCursor -= pauseW + s(10);
                }

                if (isLocked)
                {
                    var lockText = Strings.Locked;
                    var sz = TextRenderer.MeasureText(lockText, badgeFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
                    var bw = sz.Width + s(14);
                    var bh = s(20);
                    var badgeRect = new RectangleF(rightCursor - bw, rowRect.Y + (rowRect.Height - bh) / 2f, bw, bh);
                    using (var bFill = new SolidBrush(GoldSoftFill))
                        PaintHelpers.FillRoundedRect(g, bFill, badgeRect, bh / 2f);
                    using (var bPen = new Pen(GoldSoftBorder))
                        PaintHelpers.DrawRoundedRect(g, bPen, badgeRect, bh / 2f);
                    TextRenderer.DrawText(g, lockText, badgeFont, Rectangle.Round(badgeRect), Gold,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
                    rightCursor -= bw + s(10);
                }

                // Title & Subtitle
                var textLeft = (int)(artX + artSize + s(18));
                var textWidth = Math.Max(s(60), (int)(rightCursor - textLeft));
                const TextFormatFlags flags = TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.VerticalCenter;

                var titleRect = new Rectangle(textLeft, (int)rowRect.Y + s(9), textWidth, s(23));
                var subRect = new Rectangle(textLeft, (int)rowRect.Y + s(32), textWidth, s(20));
                TextRenderer.DrawText(g, choice.Title, titleFont, titleRect, TextPrimary, flags);
                TextRenderer.DrawText(g, choice.Subtitle, subFont, subRect, isSelected ? Color.FromArgb(255, 186, 180, 168) : TextMuted, flags);
            }
        }

        // Footer
        var footerRect = new Rectangle(bounds.X, bodyBottom, bounds.Width, s(FooterH));
        using (var sepPen = new Pen(Divider))
            g.DrawLine(sepPen, bounds.X, footerRect.Y, bounds.Right, footerRect.Y);

        var keyY = footerRect.Y + (footerRect.Height - s(18)) / 2f;
        var keyBg = Color.FromArgb(255, 30, 31, 38);
        var keyBorder = Color.FromArgb(255, 54, 52, 58);

        var cx = (float)padX;
        PaintHelpers.DrawKeyBadge(g, "↑↓", footFont, cx, keyY, s(18), keyBg, keyBorder, TextPrimary, out cx, s);
        cx += s(6);
        var selectW = TextRenderer.MeasureText(Strings.HintSelect, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12);
        TextRenderer.DrawText(g, Strings.HintSelect, footFont, new Rectangle((int)cx, footerRect.Y, selectW, footerRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);
        cx += selectW;
        PaintHelpers.DrawKeyBadge(g, "Enter", footFont, cx, keyY, s(18), keyBg, keyBorder, TextPrimary, out cx, s);
        cx += s(6);
        var toggleW = TextRenderer.MeasureText(Strings.HintToggleAndLock, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(8);
        TextRenderer.DrawText(g, Strings.HintToggleAndLock, footFont, new Rectangle((int)cx, footerRect.Y, toggleW, footerRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        var styleBtn = GetStyleButtonRect(bounds, s);
        PaintHelpers.DrawKeyBadge(
            g,
            Strings.SwitchStyleButton,
            footFont,
            styleBtn.X,
            styleBtn.Y,
            styleBtn.Height,
            state.StyleButtonHovered ? Color.FromArgb(255, 44, 46, 56) : keyBg,
            state.StyleButtonHovered ? Color.FromArgb(255, 96, 98, 112) : keyBorder,
            TextPrimary,
            out _,
            s);

        var closeTextW = TextRenderer.MeasureText(Strings.HintClose, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(4);
        var escBadgeW = TextRenderer.MeasureText("Esc", footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12);
        var escX = bounds.Right - padX - closeTextW - escBadgeW - s(5);
        PaintHelpers.DrawKeyBadge(g, "Esc", footFont, escX, keyY, s(18), keyBg, keyBorder, TextPrimary, out var afterEsc, s);
        TextRenderer.DrawText(g, Strings.HintClose, footFont, new Rectangle((int)afterEsc + s(5), footerRect.Y, closeTextW, footerRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        // Crisp outer hairline
        using var outerPen = new Pen(OuterBorder, 1f);
        g.DrawRectangle(outerPen, 0, 0, bounds.Width - 1, bounds.Height - 1);
    }

    public int HitTest(Point point, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        if (!string.IsNullOrEmpty(state.StatusMessage) || state.Choices.Count == 0) return -1;
        var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
        for (var i = 0; i < visible; i++)
        {
            if (GetRowRect(bounds, i, s).Contains(point))
                return state.ScrollOffset + i;
        }
        return -1;
    }

    public RectangleF GetStyleButtonRect(Rectangle bounds, Func<int, int> s)
    {
        using var footFont = PaintHelpers.CreateUiFont(8f, FontStyle.Regular);
        var padX = s(18);
        var arrowW = Math.Max(s(18), TextRenderer.MeasureText("↑↓", footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12));
        var selectW = TextRenderer.MeasureText(Strings.HintSelect, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12);
        var enterW = Math.Max(s(18), TextRenderer.MeasureText("Enter", footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12));
        var toggleW = TextRenderer.MeasureText(Strings.HintToggleAndLock, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(8);
        var x = bounds.X + padX + arrowW + s(6) + selectW + enterW + s(6) + toggleW + s(6);
        var h = s(18);
        var w = PaintHelpers.MeasureKeyBadgeWidth(Strings.SwitchStyleButton, footFont, h, s);
        var footY = bounds.Bottom - s(FooterH);
        return new RectangleF(x, footY + (s(FooterH) - h) / 2f, w, h);
    }

    private static RectangleF GetRowRect(Rectangle bounds, int visibleIndex, Func<int, int> s)
    {
        var padX = s(10);
        var y = s(HeaderH) + s(ListPadY) + visibleIndex * (s(RowH) + s(RowGap));
        return new RectangleF(bounds.X + padX, y, bounds.Width - padX * 2, s(RowH));
    }

    private static void DrawPeekingVinyl(Graphics g, float x, float y, float d)
    {
        using (var disc = new SolidBrush(Color.FromArgb(255, 19, 20, 26)))
            g.FillEllipse(disc, x, y, d, d);
        using (var groove = new Pen(Color.FromArgb(36, 255, 255, 255), 1f))
            g.DrawEllipse(groove, x + d * 0.16f, y + d * 0.16f, d * 0.68f, d * 0.68f);
        using (var rim = new Pen(Color.FromArgb(75, 242, 184, 75), 1f))
            g.DrawEllipse(rim, x, y, d, d);
        var cd = d * 0.34f;
        using var label = new SolidBrush(Color.FromArgb(225, 242, 184, 75));
        g.FillEllipse(label, x + (d - cd) / 2f, y + (d - cd) / 2f, cd, cd);
    }

    private static void PaintMessage(Graphics g, Rectangle area, PickerRenderState state, Font font, Func<int, int> s)
    {
        if (state.IsLoading)
        {
            PaintHelpers.DrawSpinner(g, area.X + area.Width / 2f, area.Y + area.Height / 2f - s(16), s(11),
                Color.FromArgb(45, 242, 184, 75), Gold, state.AnimationTick);
            TextRenderer.DrawText(g, state.StatusMessage, font,
                new Rectangle(area.X + s(20), area.Y + area.Height / 2 + s(6), area.Width - s(40), s(28)),
                TextMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
        }
        else
        {
            TextRenderer.DrawText(g, state.StatusMessage, font, area, TextMuted,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix);
        }
    }
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE E · COVER FLOW DOCK (横向唱片墙)
   ═══════════════════════════════════════════════════════════════════════ */
internal sealed class CoverFlowRenderer : IPickerRenderer
{
    private const int CardSlotW = 132;
    private const int CardGap = 14;
    private const int SidePad = 24;
    private const int TopPad = 24;
    private const int StripH = 152;
    private const int SpotlightH = 66;
    private const int BottomPad = 18;

    private static readonly Color Bg = Color.FromArgb(255, 17, 19, 26);
    private static readonly Color OuterBorder = Color.FromArgb(255, 48, 52, 66);
    private static readonly Color TextPrimary = Color.FromArgb(255, 244, 245, 248);
    private static readonly Color TextMuted = Color.FromArgb(255, 152, 158, 174);
    private static readonly Color Gold = Color.FromArgb(255, 251, 191, 36);
    private static readonly Color SpotlightBg = Color.FromArgb(255, 26, 29, 39);
    private static readonly Color SpotlightBorder = Color.FromArgb(255, 44, 48, 62);

    public bool UseSmallCornerRadius => false;
    public Color BackdropColor => Bg;
    public int MaxVisibleItems => 4;

    public Size MeasureSize(int itemCount, bool hasMessage, Func<int, int> s)
    {
        if (hasMessage) return new Size(s(460), s(210));
        var cols = Math.Clamp(itemCount, 1, MaxVisibleItems);
        var minW = 520;
        var calcW = SidePad * 2 + cols * CardSlotW + Math.Max(0, cols - 1) * CardGap;
        return new Size(s(Math.Max(minW, calcW)), s(TopPad + StripH + SpotlightH + BottomPad));
    }

    public void Paint(Graphics g, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;

        using (var bg = new SolidBrush(Bg))
            g.FillRectangle(bg, bounds);

        var selectedChoice = state.Choices.Count > 0 && state.SelectedIndex >= 0 && state.SelectedIndex < state.Choices.Count
            ? state.Choices[state.SelectedIndex]
            : null;

        PaintHelpers.DrawAmbientGlow(
            g,
            new RectangleF(bounds.Width * 0.12f, -s(60), bounds.Width * 0.76f, s(190)),
            selectedChoice?.AccentColor ?? Gold,
            66);

        using var titleFont = PaintHelpers.CreateUiFont(10.5f, FontStyle.Bold);
        using var subFont = PaintHelpers.CreateUiFont(8.5f, FontStyle.Regular);
        using var capFont = PaintHelpers.CreateUiFont(8.5f, FontStyle.Regular);
        using var pillFont = PaintHelpers.CreateUiFont(7.5f, FontStyle.Bold);
        using var keyFont = PaintHelpers.CreateUiFont(7.8f, FontStyle.Bold);
        using var monogramFont = PaintHelpers.CreateUiFont(24f, FontStyle.Bold);

        var styleBtn = GetStyleButtonRect(bounds, s);

        if (!string.IsNullOrEmpty(state.StatusMessage) || selectedChoice is null)
        {
            if (state.IsLoading)
            {
                PaintHelpers.DrawSpinner(g, bounds.Width / 2f, bounds.Height / 2f - s(16), s(12),
                    Color.FromArgb(45, 255, 255, 255), Gold, state.AnimationTick);
                TextRenderer.DrawText(g, state.StatusMessage, subFont,
                    new Rectangle(s(20), bounds.Height / 2 + s(6), bounds.Width - s(40), s(28)),
                    TextMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
            }
            else
            {
                TextRenderer.DrawText(g, state.StatusMessage, subFont, bounds, TextMuted,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix);
            }

            var msgKeyBg = Color.FromArgb(255, 42, 46, 60);
            var msgKeyBorder = Color.FromArgb(255, 62, 68, 86);
            PaintHelpers.DrawKeyBadge(
                g,
                Strings.SwitchStyleButton,
                keyFont,
                styleBtn.X,
                styleBtn.Y,
                styleBtn.Height,
                state.StyleButtonHovered ? Color.FromArgb(255, 56, 61, 80) : msgKeyBg,
                state.StyleButtonHovered ? Color.FromArgb(255, 106, 114, 140) : msgKeyBorder,
                TextPrimary,
                out _,
                s);

            using var errBorder = new Pen(OuterBorder, 1f);
            g.DrawRectangle(errBorder, 0, 0, bounds.Width - 1, bounds.Height - 1);
            return;
        }

        var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
        var stripStartX = GetStripStartX(bounds, visible, s);

        // Edge pagination hints if > MaxVisibleItems
        if (state.ScrollOffset > 0)
            TextRenderer.DrawText(g, "‹", titleFont, new Rectangle(s(4), s(TopPad + 42), s(18), s(36)), TextMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        if (state.ScrollOffset + visible < state.Choices.Count)
            TextRenderer.DrawText(g, "›", titleFont, new Rectangle(bounds.Right - s(22), s(TopPad + 42), s(18), s(36)), TextMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);

        for (var i = 0; i < visible; i++)
        {
            var idx = state.ScrollOffset + i;
            var choice = state.Choices[idx];
            var isSelected = idx == state.SelectedIndex;
            var isHovered = idx == state.HoveredIndex;
            var isLocked = state.LockedSession is not null && choice.Session == state.LockedSession;

            var slotRect = GetCardSlotRect(stripStartX, i, s);
            var artSize = isSelected ? s(116) : (isHovered ? s(110) : s(104));
            var artX = slotRect.X + (slotRect.Width - artSize) / 2f;
            var artY = slotRect.Y + (isSelected ? s(2) : s(10));
            var artRect = new RectangleF(artX, artY, artSize, artSize);

            // Outer focus halo for selected cover
            if (isSelected)
            {
                var haloRect = RectangleF.Inflate(artRect, s(4), s(4));
                using var haloBrush = new SolidBrush(Color.FromArgb(32, choice.AccentColor.R, choice.AccentColor.G, choice.AccentColor.B));
                PaintHelpers.FillRoundedRect(g, haloBrush, haloRect, s(15));
            }

            PaintHelpers.DrawCoverArt(g, choice, artRect, s(12), monogramFont);

            // Dim unselected covers slightly so the focused cover pops immediately
            if (!isSelected)
            {
                using var dim = new SolidBrush(Color.FromArgb(isHovered ? 40 : 88, 12, 14, 20));
                PaintHelpers.FillRoundedRect(g, dim, artRect, s(12));
            }

            // Crisp border
            using (var borderPen = new Pen(isSelected ? Color.FromArgb(235, 255, 255, 255) : Color.FromArgb(50, 255, 255, 255), isSelected ? 2f : 1f))
                PaintHelpers.DrawRoundedRect(g, borderPen, artRect, s(12));

            // Playing badge (top-left of cover)
            if (choice.Playing)
            {
                var pRect = new RectangleF(artRect.X + s(7), artRect.Y + s(7), s(26), s(18));
                using (var pBg = new SolidBrush(Color.FromArgb(195, 12, 14, 20)))
                    PaintHelpers.FillRoundedRect(g, pBg, pRect, s(9));
                PaintHelpers.DrawEqualizer(g, pRect.X + s(6), pRect.Y + s(4), s(14), s(10), Color.White, state.AnimationTick);
            }

            // Locked target badge (top-right of cover)
            if (isLocked)
            {
                var pinLabel = Strings.TargetShort;
                var pinW = Math.Max(s(30), TextRenderer.MeasureText(pinLabel, pillFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12));
                var lRect = new RectangleF(artRect.Right - pinW - s(7), artRect.Y + s(7), pinW, s(18));
                using (var lBg = new SolidBrush(Gold))
                    PaintHelpers.FillRoundedRect(g, lBg, lRect, s(9));
                TextRenderer.DrawText(g, pinLabel, pillFont, Rectangle.Round(lRect), Color.FromArgb(255, 22, 22, 26),
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
            }

            // App caption under cover
            var capRect = new Rectangle((int)slotRect.X, (int)slotRect.Y + s(124), (int)slotRect.Width, s(22));
            TextRenderer.DrawText(g, choice.AppName, capFont, capRect, isSelected ? TextPrimary : TextMuted,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
        }

        // Spotlight bottom bar
        var spotRect = new RectangleF(s(18), s(TopPad + StripH), bounds.Width - s(36), s(SpotlightH));
        using (var spotBg = new SolidBrush(SpotlightBg))
            PaintHelpers.FillRoundedRect(g, spotBg, spotRect, s(12));
        using (var spotBorder = new Pen(SpotlightBorder))
            PaintHelpers.DrawRoundedRect(g, spotBorder, spotRect, s(12));

        // Key hints + inline Theme button on right of spotlight bar
        var keyBg = Color.FromArgb(255, 42, 46, 60);
        var keyBorder = Color.FromArgb(255, 62, 68, 86);
        var navLabelW = TextRenderer.MeasureText(Strings.HintCoverNav, keyFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(8);
        var toggleLabelW = TextRenderer.MeasureText(Strings.HintCoverToggle, keyFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(8);
        var navKeyW = Math.Max(s(19), TextRenderer.MeasureText("←→", keyFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12));
        var enterKeyW = Math.Max(s(19), TextRenderer.MeasureText("↵", keyFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12));
        var ky = spotRect.Y + (spotRect.Height - s(19)) / 2f;

        var kx = styleBtn.Left - s(8) - toggleLabelW - s(4) - enterKeyW - navLabelW - s(4) - navKeyW;
        PaintHelpers.DrawKeyBadge(g, "←→", keyFont, kx, ky, s(19), keyBg, keyBorder, TextPrimary, out var k1, s);
        TextRenderer.DrawText(g, Strings.HintCoverNav, keyFont, new Rectangle((int)k1 + s(4), (int)spotRect.Y, navLabelW, (int)spotRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);
        PaintHelpers.DrawKeyBadge(g, "↵", keyFont, k1 + s(4) + navLabelW, ky, s(19), keyBg, keyBorder, TextPrimary, out var k2, s);
        TextRenderer.DrawText(g, Strings.HintCoverToggle, keyFont, new Rectangle((int)k2 + s(4), (int)spotRect.Y, toggleLabelW, (int)spotRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        PaintHelpers.DrawKeyBadge(
            g,
            Strings.SwitchStyleButton,
            keyFont,
            styleBtn.X,
            styleBtn.Y,
            styleBtn.Height,
            state.StyleButtonHovered ? Color.FromArgb(255, 56, 61, 80) : keyBg,
            state.StyleButtonHovered ? Color.FromArgb(255, 106, 114, 140) : keyBorder,
            TextPrimary,
            out _,
            s);

        PaintHelpers.DrawKeyBadge(g, "Esc", keyFont, styleBtn.Right + s(8), ky, s(19), keyBg, keyBorder, TextPrimary, out _, s);

        // Selected title & details on left of spotlight bar
        var metaLeft = (int)spotRect.X + s(14);
        var metaW = Math.Max(s(80), (int)(kx - metaLeft - s(12)));
        const TextFormatFlags tFlags = TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.VerticalCenter;

        TextRenderer.DrawText(g, selectedChoice.Title, titleFont,
            new Rectangle(metaLeft, (int)spotRect.Y + s(10), metaW, s(24)), TextPrimary, tFlags);

        var statusLabel = selectedChoice.Playing ? Strings.Playing : Strings.Paused;
        var lockedSuffix = state.LockedSession is not null && selectedChoice.Session == state.LockedSession ? Strings.LockedSuffix : "";
        var detail = $"{selectedChoice.Subtitle} · {statusLabel}{lockedSuffix}";
        TextRenderer.DrawText(g, detail, subFont,
            new Rectangle(metaLeft, (int)spotRect.Y + s(35), metaW, s(20)), TextMuted, tFlags);

        using var outerPen = new Pen(OuterBorder, 1f);
        g.DrawRectangle(outerPen, 0, 0, bounds.Width - 1, bounds.Height - 1);
    }

    public int HitTest(Point point, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        if (!string.IsNullOrEmpty(state.StatusMessage) || state.Choices.Count == 0) return -1;
        var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
        var stripStartX = GetStripStartX(bounds, visible, s);
        for (var i = 0; i < visible; i++)
        {
            if (GetCardSlotRect(stripStartX, i, s).Contains(point))
                return state.ScrollOffset + i;
        }
        return -1;
    }

    public RectangleF GetStyleButtonRect(Rectangle bounds, Func<int, int> s)
    {
        using var keyFont = PaintHelpers.CreateUiFont(7.8f, FontStyle.Bold);
        var escKeyW = PaintHelpers.MeasureKeyBadgeWidth("Esc", keyFont, s(19), s);
        var h = s(19);
        var w = PaintHelpers.MeasureKeyBadgeWidth(Strings.SwitchStyleButton, keyFont, h, s);
        var spotRight = bounds.Right - s(18);
        var spotY = bounds.Bottom - s(BottomPad) - s(SpotlightH);
        var x = spotRight - s(12) - escKeyW - s(8) - w;
        return new RectangleF(x, spotY + (s(SpotlightH) - h) / 2f, w, h);
    }

    private static float GetStripStartX(Rectangle bounds, int visibleCount, Func<int, int> s)
    {
        var totalW = visibleCount * s(CardSlotW) + Math.Max(0, visibleCount - 1) * s(CardGap);
        return bounds.X + (bounds.Width - totalW) / 2f;
    }

    private static RectangleF GetCardSlotRect(float stripStartX, int visibleIndex, Func<int, int> s) =>
        new(stripStartX + visibleIndex * (s(CardSlotW) + s(CardGap)), s(TopPad), s(CardSlotW), s(StripH - 6));
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE F · HI-FI VFD DECK (80s 日系复古功放荧光屏)
   ═══════════════════════════════════════════════════════════════════════ */
internal sealed class HiFiVfdRenderer : IPickerRenderer
{
    private const int LogicalWidth = 508;
    private const int ChassisPad = 7;
    private const int HeaderH = 38;
    private const int FooterH = 34;
    private const int ListPadY = 8;
    private const int RowH = 54;
    private const int RowGap = 4;

    private static readonly Color ChassisTop = Color.FromArgb(255, 32, 36, 44);
    private static readonly Color ChassisBot = Color.FromArgb(255, 18, 20, 25);
    private static readonly Color ChassisBorder = Color.FromArgb(255, 66, 72, 84);
    private static readonly Color GlassBg = Color.FromArgb(255, 5, 10, 12);
    private static readonly Color GlassBorder = Color.FromArgb(255, 18, 42, 48);
    private static readonly Color CyanBright = Color.FromArgb(255, 120, 252, 234);
    private static readonly Color Cyan = Color.FromArgb(255, 61, 245, 220);
    private static readonly Color CyanDim = Color.FromArgb(255, 34, 140, 130);
    private static readonly Color CyanVeryDim = Color.FromArgb(255, 18, 56, 56);
    private static readonly Color Amber = Color.FromArgb(255, 255, 174, 51);
    private static readonly Color Divider = Color.FromArgb(255, 16, 48, 50);

    public bool UseSmallCornerRadius => true;
    public Color BackdropColor => ChassisBot;
    public int MaxVisibleItems => 5;

    public Size MeasureSize(int itemCount, bool hasMessage, Func<int, int> s)
    {
        var bodyH = hasMessage
            ? 148
            : ListPadY * 2 + Math.Clamp(itemCount, 1, MaxVisibleItems) * RowH + Math.Max(0, Math.Clamp(itemCount, 1, MaxVisibleItems) - 1) * RowGap;
        return new Size(s(LogicalWidth), s(ChassisPad * 2 + HeaderH + bodyH + FooterH));
    }

    public void Paint(Graphics g, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;

        // Brushed dark aluminum outer chassis
        using (var chassisGrad = new LinearGradientBrush(bounds, ChassisTop, ChassisBot, 90f))
            g.FillRectangle(chassisGrad, bounds);

        // Recessed VFD glass display
        var pad = s(ChassisPad);
        var glassRect = new Rectangle(bounds.X + pad, bounds.Y + pad, bounds.Width - pad * 2, bounds.Height - pad * 2);
        using (var glassFill = new SolidBrush(GlassBg))
            PaintHelpers.FillRoundedRect(g, glassFill, glassRect, s(5));

        // Subtle cyan inner phosphor vignette
        PaintHelpers.DrawAmbientGlow(g, new RectangleF(glassRect.X - s(40), glassRect.Y - s(40), glassRect.Width + s(80), s(160)), Cyan, 22);

        using var monoBold = PaintHelpers.CreateMonoFont(8.5f, FontStyle.Bold);
        using var monoSmall = PaintHelpers.CreateMonoFont(7.8f, FontStyle.Regular);
        using var titleFont = PaintHelpers.CreateUiFont(9.8f, FontStyle.Bold);

        // Top VFD status strip
        var topRect = new Rectangle(glassRect.X, glassRect.Y, glassRect.Width, s(HeaderH));
        var innerPad = s(14);
        TextRenderer.DrawText(g, "HOLDON · SMTC-VFD", monoBold,
            new Rectangle(topRect.X + innerPad, topRect.Y, s(190), topRect.Height),
            Cyan, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        var selPlaying = state.Choices.Count > 0 && state.SelectedIndex >= 0 && state.SelectedIndex < state.Choices.Count
            && state.Choices[state.SelectedIndex].Playing;
        var hasLocked = state.LockedSession is not null;

        var rx = topRect.Right - innerPad;
        rx = DrawFlag(g, "SMTC", monoSmall, rx, topRect, CyanDim, s);
        rx = DrawFlag(g, "PLAY", monoBold, rx - s(10), topRect, selPlaying ? Amber : CyanVeryDim, s);
        _ = DrawFlag(g, "LOCK", monoBold, rx - s(10), topRect, hasLocked ? Amber : CyanVeryDim, s);

        using (var sep = new Pen(Divider))
            g.DrawLine(sep, glassRect.X + s(1), topRect.Bottom, glassRect.Right - s(1), topRect.Bottom);

        // Body
        var bodyTop = topRect.Bottom;
        var bodyBottom = glassRect.Bottom - s(FooterH);
        if (!string.IsNullOrEmpty(state.StatusMessage))
        {
            var area = new Rectangle(glassRect.X, bodyTop, glassRect.Width, bodyBottom - bodyTop);
            if (state.IsLoading)
            {
                PaintHelpers.DrawSpinner(g, area.X + area.Width / 2f, area.Y + area.Height / 2f - s(14), s(10),
                    CyanVeryDim, Cyan, state.AnimationTick);
                TextRenderer.DrawText(g, state.StatusMessage, monoSmall,
                    new Rectangle(area.X + s(16), area.Y + area.Height / 2 + s(6), area.Width - s(32), s(26)),
                    Cyan, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
            }
            else
            {
                TextRenderer.DrawText(g, state.StatusMessage, monoSmall, area, CyanDim,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix);
            }
        }
        else
        {
            var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
            for (var i = 0; i < visible; i++)
            {
                var idx = state.ScrollOffset + i;
                var choice = state.Choices[idx];
                var rowRect = GetRowRect(glassRect, i, s);
                var isSelected = idx == state.SelectedIndex;
                var isHovered = idx == state.HoveredIndex;
                var isLocked = state.LockedSession is not null && choice.Session == state.LockedSession;

                if (isSelected)
                {
                    using var fill = new SolidBrush(Color.FromArgb(26, 61, 245, 220));
                    PaintHelpers.FillRoundedRect(g, fill, rowRect, s(4));
                    using var border = new Pen(Color.FromArgb(120, 61, 245, 220), 1f);
                    PaintHelpers.DrawRoundedRect(g, border, rowRect, s(4));
                }
                else if (isHovered)
                {
                    using var fill = new SolidBrush(Color.FromArgb(12, 61, 245, 220));
                    PaintHelpers.FillRoundedRect(g, fill, rowRect, s(4));
                }

                // Amber ▶ cursor
                if (isSelected)
                {
                    TextRenderer.DrawText(g, "▶", monoBold,
                        new Rectangle((int)rowRect.X + s(8), (int)rowRect.Y, s(18), (int)rowRect.Height),
                        Amber, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);
                }

                // Right-side 6-segment VU Meter + [LOCK] badge
                var rightCursor = rowRect.Right - s(12);
                var vuW = s(40);
                var vuH = s(12);
                DrawVuMeter(g, rightCursor - vuW, rowRect.Y + (rowRect.Height - vuH) / 2f, vuW, vuH, choice.Playing, state.AnimationTick + idx * 3, s);
                rightCursor -= vuW + s(12);

                if (isLocked)
                {
                    var bw = s(44);
                    var bh = s(18);
                    var lockRect = new RectangleF(rightCursor - bw, rowRect.Y + (rowRect.Height - bh) / 2f, bw, bh);
                    using (var lFill = new SolidBrush(Color.FromArgb(28, 255, 174, 51)))
                        PaintHelpers.FillRoundedRect(g, lFill, lockRect, s(2));
                    using (var lPen = new Pen(Amber, 1f))
                        PaintHelpers.DrawRoundedRect(g, lPen, lockRect, s(2));
                    TextRenderer.DrawText(g, "LOCK", monoBold, Rectangle.Round(lockRect), Amber,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
                    rightCursor -= bw + s(10);
                }

                // Channel & Track Title
                var textLeft = (int)rowRect.X + s(28);
                var textW = Math.Max(s(60), (int)(rightCursor - textLeft));
                const TextFormatFlags flags = TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.VerticalCenter;

                var titleColor = isSelected ? CyanBright : Color.FromArgb(255, 58, 196, 180);
                var subColor = isSelected ? Cyan : CyanDim;
                TextRenderer.DrawText(g, choice.Title, titleFont,
                    new Rectangle(textLeft, (int)rowRect.Y + s(6), textW, s(23)), titleColor, flags);

                var chLine = $"CH{idx + 1:00} · {choice.AppName.ToUpperInvariant()}" +
                    (string.IsNullOrWhiteSpace(choice.Artist) ? "" : $" · {choice.Artist}");
                TextRenderer.DrawText(g, chLine, monoSmall,
                    new Rectangle(textLeft, (int)rowRect.Y + s(29), textW, s(18)), subColor, flags);
            }
        }

        // Footer
        var footRect = new Rectangle(glassRect.X, bodyBottom, glassRect.Width, s(FooterH));
        using (var sep = new Pen(Divider))
            g.DrawLine(sep, glassRect.X + s(1), footRect.Y, glassRect.Right - s(1), footRect.Y);

        const string vfdHints = "[↑/↓] SELECT   [ENTER] TOGGLE/LOCK";
        TextRenderer.DrawText(g, vfdHints, monoSmall,
            new Rectangle(footRect.X + innerPad, footRect.Y, s(260), footRect.Height),
            CyanDim, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        var styleBtn = GetStyleButtonRect(bounds, s);
        if (state.StyleButtonHovered)
        {
            using var btnFill = new SolidBrush(Color.FromArgb(22, 61, 245, 220));
            PaintHelpers.FillRoundedRect(g, btnFill, styleBtn, s(4));
        }
        TextRenderer.DrawText(g, "[THEME]", monoSmall, Rectangle.Round(styleBtn), state.StyleButtonHovered ? CyanBright : CyanDim,
            TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);

        TextRenderer.DrawText(g, "[ESC] STANDBY", monoSmall,
            new Rectangle(footRect.Right - innerPad - s(110), footRect.Y, s(110), footRect.Height),
            CyanDim, TextFormatFlags.VerticalCenter | TextFormatFlags.Right | TextFormatFlags.NoPrefix);

        // Ultra-fine VFD phosphor scanlines across the glass
        using (var scanPen = new Pen(Color.FromArgb(14, 255, 255, 255), 1f))
        {
            var step = Math.Max(2, s(3));
            for (var y = glassRect.Y + 2; y < glassRect.Bottom - 2; y += step)
                g.DrawLine(scanPen, glassRect.X + 2, y, glassRect.Right - 2, y);
        }

        using (var glassPen = new Pen(GlassBorder, 1f))
            PaintHelpers.DrawRoundedRect(g, glassPen, glassRect, s(5));

        // Metallic chassis bevel border
        using var outerPen = new Pen(ChassisBorder, 1f);
        g.DrawRectangle(outerPen, 0, 0, bounds.Width - 1, bounds.Height - 1);
    }

    public int HitTest(Point point, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        if (!string.IsNullOrEmpty(state.StatusMessage) || state.Choices.Count == 0) return -1;
        var pad = s(ChassisPad);
        var glassRect = new Rectangle(bounds.X + pad, bounds.Y + pad, bounds.Width - pad * 2, bounds.Height - pad * 2);
        var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
        for (var i = 0; i < visible; i++)
        {
            if (GetRowRect(glassRect, i, s).Contains(point))
                return state.ScrollOffset + i;
        }
        return -1;
    }

    public RectangleF GetStyleButtonRect(Rectangle bounds, Func<int, int> s)
    {
        using var monoSmall = PaintHelpers.CreateMonoFont(7.8f, FontStyle.Regular);
        var pad = s(ChassisPad);
        var innerPad = s(14);
        var hintsW = TextRenderer.MeasureText("[↑/↓] SELECT   [ENTER] TOGGLE/LOCK", monoSmall, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width;
        var w = TextRenderer.MeasureText("[THEME]", monoSmall, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(8);
        var h = s(19);
        var footY = bounds.Bottom - pad - s(FooterH);
        return new RectangleF(bounds.X + pad + innerPad + hintsW + s(10), footY + (s(FooterH) - h) / 2f, w, h);
    }

    private static RectangleF GetRowRect(Rectangle glassRect, int visibleIndex, Func<int, int> s)
    {
        var padX = s(10);
        var y = glassRect.Y + s(HeaderH) + s(ListPadY) + visibleIndex * (s(RowH) + s(RowGap));
        return new RectangleF(glassRect.X + padX, y, glassRect.Width - padX * 2, s(RowH));
    }

    private static int DrawFlag(Graphics g, string text, Font font, int rightX, Rectangle topRect, Color color, Func<int, int> s)
    {
        var w = TextRenderer.MeasureText(text, font, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(4);
        TextRenderer.DrawText(g, text, font, new Rectangle(rightX - w, topRect.Y, w, topRect.Height),
            color, TextFormatFlags.VerticalCenter | TextFormatFlags.Right | TextFormatFlags.NoPrefix);
        return rightX - w;
    }

    private static void DrawVuMeter(Graphics g, float x, float y, float width, float height, bool playing, int tick, Func<int, int> s)
    {
        const int segments = 6;
        var gap = Math.Max(2f, s(2));
        var segW = (width - gap * (segments - 1)) / segments;

        var litCount = 0;
        if (playing)
        {
            var level = 0.45 + 0.55 * (0.5 + 0.5 * Math.Sin(tick * 0.55) * Math.Cos(tick * 0.23));
            litCount = Math.Clamp((int)Math.Round(level * segments), 2, segments);
        }

        for (var i = 0; i < segments; i++)
        {
            var isLit = i < litCount;
            var color = !isLit ? CyanVeryDim : (i >= 4 ? Amber : Cyan);
            using var brush = new SolidBrush(color);
            g.FillRectangle(brush, x + i * (segW + gap), y, segW, height);
        }
    }
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE D · SWISS MONO (瑞士极简高对比)
   ═══════════════════════════════════════════════════════════════════════ */
internal sealed class SwissMonoRenderer : IPickerRenderer
{
    private const int LogicalWidth = 452;
    private const int HeaderH = 42;
    private const int FooterH = 35;
    private const int ListPadY = 6;
    private const int RowH = 54;
    private const int RowGap = 2;

    private static readonly Color Bg = Color.FromArgb(255, 11, 11, 13);
    private static readonly Color OuterBorder = Color.FromArgb(255, 42, 42, 48);
    private static readonly Color Divider = Color.FromArgb(255, 29, 29, 34);
    private static readonly Color TextPrimary = Color.FromArgb(255, 250, 250, 250);
    private static readonly Color TextMuted = Color.FromArgb(255, 138, 138, 148);
    private static readonly Color SelectedBg = Color.FromArgb(255, 24, 24, 29);
    private static readonly Color SelectedBorder = Color.FromArgb(255, 56, 56, 64);
    private static readonly Color HoverBg = Color.FromArgb(255, 18, 18, 22);
    private static readonly Color Emerald = Color.FromArgb(255, 16, 185, 129);
    private static readonly Color PausedDot = Color.FromArgb(255, 76, 76, 86);

    public bool UseSmallCornerRadius => true;
    public Color BackdropColor => Bg;
    public int MaxVisibleItems => 6;

    public Size MeasureSize(int itemCount, bool hasMessage, Func<int, int> s)
    {
        var count = Math.Clamp(itemCount, 1, MaxVisibleItems);
        var bodyH = hasMessage ? 148 : ListPadY * 2 + count * RowH + Math.Max(0, count - 1) * RowGap;
        return new Size(s(LogicalWidth), s(HeaderH + bodyH + FooterH));
    }

    public void Paint(Graphics g, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;

        using (var bg = new SolidBrush(Bg))
            g.FillRectangle(bg, bounds);

        using var brandFont = PaintHelpers.CreateUiFont(9.2f, FontStyle.Bold);
        using var titleFont = PaintHelpers.CreateUiFont(9.8f, FontStyle.Bold);
        using var titleNormalFont = PaintHelpers.CreateUiFont(9.8f, FontStyle.Regular);
        using var subFont = PaintHelpers.CreateUiFont(8.3f, FontStyle.Regular);
        using var badgeFont = PaintHelpers.CreateUiFont(7.6f, FontStyle.Bold);
        using var footFont = PaintHelpers.CreateUiFont(7.9f, FontStyle.Regular);
        using var monogramFont = PaintHelpers.CreateUiFont(10.5f, FontStyle.Bold);

        // Header
        var padX = s(16);
        var headerRect = new Rectangle(bounds.X, bounds.Y, bounds.Width, s(HeaderH));
        var glyphSize = s(16);
        DrawSwissMonogram(g, new RectangleF(padX, (headerRect.Height - glyphSize) / 2f, glyphSize, glyphSize));

        TextRenderer.DrawText(g, "HoldOn", brandFont,
            new Rectangle(padX + glyphSize + s(8), headerRect.Y, s(120), headerRect.Height),
            TextPrimary, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        var countText = state.Choices.Count > 0
            ? (state.Choices.Count > MaxVisibleItems ? $"{state.SelectedIndex + 1} / {state.Choices.Count}" : Strings.SessionCount(state.Choices.Count))
            : "—";
        TextRenderer.DrawText(g, countText, footFont,
            new Rectangle(bounds.Right - padX - s(110), headerRect.Y, s(110), headerRect.Height),
            TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Right | TextFormatFlags.NoPrefix);

        using (var sep = new Pen(Divider))
            g.DrawLine(sep, bounds.X, headerRect.Bottom, bounds.Right, headerRect.Bottom);

        // Body
        var bodyTop = headerRect.Bottom;
        var bodyBottom = bounds.Bottom - s(FooterH);
        if (!string.IsNullOrEmpty(state.StatusMessage))
        {
            var area = new Rectangle(bounds.X, bodyTop, bounds.Width, bodyBottom - bodyTop);
            if (state.IsLoading)
            {
                PaintHelpers.DrawSpinner(g, area.X + area.Width / 2f, area.Y + area.Height / 2f - s(14), s(10),
                    Color.FromArgb(40, 255, 255, 255), TextPrimary, state.AnimationTick);
                TextRenderer.DrawText(g, state.StatusMessage, subFont,
                    new Rectangle(area.X + s(16), area.Y + area.Height / 2 + s(6), area.Width - s(32), s(26)),
                    TextMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
            }
            else
            {
                TextRenderer.DrawText(g, state.StatusMessage, subFont, area, TextMuted,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix);
            }
        }
        else
        {
            var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
            for (var i = 0; i < visible; i++)
            {
                var idx = state.ScrollOffset + i;
                var choice = state.Choices[idx];
                var rowRect = GetRowRect(bounds, i, s);
                var isSelected = idx == state.SelectedIndex;
                var isHovered = idx == state.HoveredIndex;
                var isLocked = state.LockedSession is not null && choice.Session == state.LockedSession;

                if (isSelected)
                {
                    using var fill = new SolidBrush(SelectedBg);
                    PaintHelpers.FillRoundedRect(g, fill, rowRect, s(7));
                    using var border = new Pen(SelectedBorder, 1f);
                    PaintHelpers.DrawRoundedRect(g, border, rowRect, s(7));

                    // Sharp pure-white left accent pill
                    var barH = s(22);
                    var barRect = new RectangleF(rowRect.X + s(3), rowRect.Y + (rowRect.Height - barH) / 2f, Math.Max(2.5f, s(3)), barH);
                    using var barBrush = new SolidBrush(TextPrimary);
                    PaintHelpers.FillRoundedRect(g, barBrush, barRect, barRect.Width / 2f);
                }
                else if (isHovered)
                {
                    using var fill = new SolidBrush(HoverBg);
                    PaintHelpers.FillRoundedRect(g, fill, rowRect, s(7));
                }

                // Compact 34px album art
                var artSize = s(34);
                var artX = rowRect.X + s(13);
                var artY = rowRect.Y + (rowRect.Height - artSize) / 2f;
                var artRect = new RectangleF(artX, artY, artSize, artSize);
                PaintHelpers.DrawCoverArt(g, choice, artRect, s(6), monogramFont);
                using (var rim = new Pen(Color.FromArgb(38, 255, 255, 255), 1f))
                    PaintHelpers.DrawRoundedRect(g, rim, artRect, s(6));

                // Right-side status dot + high-contrast inverted "目标" badge
                var rightCursor = rowRect.Right - s(14);
                var dotSize = s(7);
                var dotCx = rightCursor - dotSize / 2f;
                var dotCy = rowRect.Y + rowRect.Height / 2f;
                if (choice.Playing)
                {
                    var pulse = 0.5f + 0.5f * (float)Math.Sin(state.AnimationTick * 0.35);
                    var haloR = dotSize * (0.95f + 0.35f * pulse);
                    using (var halo = new SolidBrush(Color.FromArgb((int)(55 - 25 * pulse), Emerald.R, Emerald.G, Emerald.B)))
                        g.FillEllipse(halo, dotCx - haloR, dotCy - haloR, haloR * 2f, haloR * 2f);
                    using var dot = new SolidBrush(Emerald);
                    g.FillEllipse(dot, dotCx - dotSize / 2f, dotCy - dotSize / 2f, dotSize, dotSize);
                }
                else
                {
                    using var dot = new SolidBrush(PausedDot);
                    g.FillEllipse(dot, dotCx - dotSize / 2f, dotCy - dotSize / 2f, dotSize, dotSize);
                }
                rightCursor -= dotSize + s(12);

                if (isLocked)
                {
                    var tag = Strings.TargetShort;
                    var sz = TextRenderer.MeasureText(tag, badgeFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
                    var bw = sz.Width + s(12);
                    var bh = s(18);
                    var badgeRect = new RectangleF(rightCursor - bw, rowRect.Y + (rowRect.Height - bh) / 2f, bw, bh);
                    using (var bFill = new SolidBrush(TextPrimary))
                        PaintHelpers.FillRoundedRect(g, bFill, badgeRect, s(4));
                    TextRenderer.DrawText(g, tag, badgeFont, Rectangle.Round(badgeRect), Bg,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
                    rightCursor -= bw + s(10);
                }

                // Title & Subtitle
                var textLeft = (int)(artX + artSize + s(12));
                var textW = Math.Max(s(60), (int)(rightCursor - textLeft));
                const TextFormatFlags flags = TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.VerticalCenter;

                TextRenderer.DrawText(g, choice.Title, isSelected ? titleFont : titleNormalFont,
                    new Rectangle(textLeft, (int)rowRect.Y + s(7), textW, s(21)),
                    isSelected ? TextPrimary : Color.FromArgb(255, 224, 224, 230), flags);
                TextRenderer.DrawText(g, choice.Subtitle, subFont,
                    new Rectangle(textLeft, (int)rowRect.Y + s(28), textW, s(18)), TextMuted, flags);
            }
        }

        // Footer
        var footerRect = new Rectangle(bounds.X, bodyBottom, bounds.Width, s(FooterH));
        using (var sep = new Pen(Divider))
            g.DrawLine(sep, bounds.X, footerRect.Y, bounds.Right, footerRect.Y);

        var keyY = footerRect.Y + (footerRect.Height - s(17)) / 2f;
        var keyBg = Color.FromArgb(255, 20, 20, 24);
        var keyBorder = Color.FromArgb(255, 48, 48, 56);
        var cx = (float)padX;
        PaintHelpers.DrawKeyBadge(g, "↑↓", footFont, cx, keyY, s(17), keyBg, keyBorder, TextPrimary, out cx, s);
        cx += s(5);
        var selW = TextRenderer.MeasureText(Strings.HintSelect, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12);
        TextRenderer.DrawText(g, Strings.HintSelect, footFont, new Rectangle((int)cx, footerRect.Y, selW, footerRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);
        cx += selW;
        PaintHelpers.DrawKeyBadge(g, "↵", footFont, cx, keyY, s(17), keyBg, keyBorder, TextPrimary, out cx, s);
        cx += s(5);
        var togW = TextRenderer.MeasureText(Strings.HintToggleShort, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(8);
        TextRenderer.DrawText(g, Strings.HintToggleShort, footFont, new Rectangle((int)cx, footerRect.Y, togW, footerRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        var styleBtn = GetStyleButtonRect(bounds, s);
        PaintHelpers.DrawKeyBadge(
            g,
            Strings.SwitchStyleButton,
            footFont,
            styleBtn.X,
            styleBtn.Y,
            styleBtn.Height,
            state.StyleButtonHovered ? Color.FromArgb(255, 36, 36, 42) : keyBg,
            state.StyleButtonHovered ? Color.FromArgb(255, 102, 102, 114) : keyBorder,
            TextPrimary,
            out _,
            s);

        var escTextW = TextRenderer.MeasureText(Strings.HintCancel, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(4);
        var escBadgeW = TextRenderer.MeasureText("Esc", footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12);
        var escX = bounds.Right - padX - escTextW - escBadgeW - s(4);
        PaintHelpers.DrawKeyBadge(g, "Esc", footFont, escX, keyY, s(17), keyBg, keyBorder, TextPrimary, out var afterEsc, s);
        TextRenderer.DrawText(g, Strings.HintCancel, footFont, new Rectangle((int)afterEsc + s(4), footerRect.Y, escTextW, footerRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        using var outerPen = new Pen(OuterBorder, 1f);
        g.DrawRectangle(outerPen, 0, 0, bounds.Width - 1, bounds.Height - 1);
    }

    public int HitTest(Point point, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        if (!string.IsNullOrEmpty(state.StatusMessage) || state.Choices.Count == 0) return -1;
        var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
        for (var i = 0; i < visible; i++)
        {
            if (GetRowRect(bounds, i, s).Contains(point))
                return state.ScrollOffset + i;
        }
        return -1;
    }

    public RectangleF GetStyleButtonRect(Rectangle bounds, Func<int, int> s)
    {
        using var footFont = PaintHelpers.CreateUiFont(7.9f, FontStyle.Regular);
        var padX = s(16);
        var arrowW = Math.Max(s(17), TextRenderer.MeasureText("↑↓", footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12));
        var selW = TextRenderer.MeasureText(Strings.HintSelect, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12);
        var enterW = Math.Max(s(17), TextRenderer.MeasureText("↵", footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(12));
        var togW = TextRenderer.MeasureText(Strings.HintToggleShort, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(8);
        var x = bounds.X + padX + arrowW + s(5) + selW + enterW + s(5) + togW + s(6);
        var h = s(17);
        var w = PaintHelpers.MeasureKeyBadgeWidth(Strings.SwitchStyleButton, footFont, h, s);
        var footY = bounds.Bottom - s(FooterH);
        return new RectangleF(x, footY + (s(FooterH) - h) / 2f, w, h);
    }

    private static RectangleF GetRowRect(Rectangle bounds, int visibleIndex, Func<int, int> s)
    {
        var padX = s(7);
        var y = s(HeaderH) + s(ListPadY) + visibleIndex * (s(RowH) + s(RowGap));
        return new RectangleF(bounds.X + padX, y, bounds.Width - padX * 2, s(RowH));
    }

    private static void DrawSwissMonogram(Graphics g, RectangleF rect)
    {
        using var bg = new SolidBrush(Color.FromArgb(255, 24, 24, 28));
        PaintHelpers.FillRoundedRect(g, bg, rect, rect.Width * 0.24f);
        using var rim = new Pen(Color.FromArgb(255, 68, 68, 76), 1f);
        PaintHelpers.DrawRoundedRect(g, rim, rect, rect.Width * 0.24f);

        var barW = Math.Max(2f, rect.Width * 0.18f);
        var barH = rect.Height * 0.56f;
        var by = rect.Y + (rect.Height - barH) / 2f;
        var x1 = rect.X + rect.Width * 0.24f;
        var x2 = rect.Right - rect.Width * 0.24f - barW;
        using var white = new SolidBrush(TextPrimary);
        g.FillRectangle(white, x1, by, barW, barH);
        g.FillRectangle(white, x2, by, barW, barH);
        using var bridge = new SolidBrush(Color.FromArgb(95, 250, 250, 250));
        g.FillRectangle(bridge, x1 + barW, rect.Y + rect.Height * 0.44f, x2 - (x1 + barW), Math.Max(1.5f, rect.Height * 0.12f));
    }
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE H · SPLIT STAGE (双栏大封面舞台)
   ═══════════════════════════════════════════════════════════════════════ */
internal sealed class SplitStageRenderer : IPickerRenderer
{
    private const int LogicalWidth = 616;
    private const int LeftPaneW = 236;
    private const int RightTopH = 42;
    private const int RightFootH = 34;
    private const int RailPadY = 6;
    private const int RowH = 48;
    private const int RowGap = 4;

    private static readonly Color Bg = Color.FromArgb(255, 18, 19, 24);
    private static readonly Color LeftBg = Color.FromArgb(255, 14, 15, 20);
    private static readonly Color OuterBorder = Color.FromArgb(255, 48, 50, 62);
    private static readonly Color Divider = Color.FromArgb(255, 34, 36, 46);
    private static readonly Color TextPrimary = Color.FromArgb(255, 245, 245, 248);
    private static readonly Color TextMuted = Color.FromArgb(255, 148, 152, 166);
    private static readonly Color SelectedBg = Color.FromArgb(255, 32, 34, 44);
    private static readonly Color SelectedBorder = Color.FromArgb(255, 64, 68, 86);
    private static readonly Color HoverBg = Color.FromArgb(255, 24, 26, 33);
    private static readonly Color LockFill = Color.FromArgb(48, 168, 85, 247);
    private static readonly Color LockText = Color.FromArgb(255, 216, 180, 254);
    private static readonly Color PlayingGreen = Color.FromArgb(255, 34, 197, 94);
    private static readonly Color PausedDot = Color.FromArgb(255, 86, 88, 102);

    public bool UseSmallCornerRadius => false;
    public Color BackdropColor => Bg;
    public int MaxVisibleItems => 5;

    public Size MeasureSize(int itemCount, bool hasMessage, Func<int, int> s)
    {
        if (hasMessage) return new Size(s(460), s(204));
        var count = Math.Clamp(itemCount, 1, MaxVisibleItems);
        var railH = RightTopH + RailPadY * 2 + count * RowH + Math.Max(0, count - 1) * RowGap + RightFootH;
        return new Size(s(LogicalWidth), s(Math.Max(292, railH)));
    }

    public void Paint(Graphics g, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;

        using (var bg = new SolidBrush(Bg))
            g.FillRectangle(bg, bounds);

        using var heroTitleFont = PaintHelpers.CreateUiFont(10.2f, FontStyle.Bold);
        using var heroSubFont = PaintHelpers.CreateUiFont(8.4f, FontStyle.Regular);
        using var headerFont = PaintHelpers.CreateUiFont(9f, FontStyle.Bold);
        using var rowTitleFont = PaintHelpers.CreateUiFont(9.4f, FontStyle.Bold);
        using var rowSubFont = PaintHelpers.CreateUiFont(8.1f, FontStyle.Regular);
        using var pillFont = PaintHelpers.CreateUiFont(7.8f, FontStyle.Bold);
        using var footFont = PaintHelpers.CreateUiFont(7.8f, FontStyle.Regular);
        using var monogramFont = PaintHelpers.CreateUiFont(28f, FontStyle.Bold);

        var selectedChoice = state.Choices.Count > 0 && state.SelectedIndex >= 0 && state.SelectedIndex < state.Choices.Count
            ? state.Choices[state.SelectedIndex]
            : null;

        var styleBtn = GetStyleButtonRect(bounds, s);

        if (!string.IsNullOrEmpty(state.StatusMessage) || selectedChoice is null)
        {
            var msgKeyBg = Color.FromArgb(255, 32, 34, 44);
            var msgKeyBorder = Color.FromArgb(255, 56, 60, 76);
            PaintHelpers.DrawKeyBadge(
                g,
                Strings.SwitchStyleButton,
                footFont,
                styleBtn.X,
                styleBtn.Y,
                styleBtn.Height,
                state.StyleButtonHovered ? Color.FromArgb(255, 48, 51, 66) : msgKeyBg,
                state.StyleButtonHovered ? Color.FromArgb(255, 98, 104, 128) : msgKeyBorder,
                TextPrimary,
                out _,
                s);
            if (state.IsLoading)
            {
                PaintHelpers.DrawSpinner(g, bounds.Width / 2f, bounds.Height / 2f - s(15), s(11),
                    Color.FromArgb(45, 192, 132, 252), LockText, state.AnimationTick);
                TextRenderer.DrawText(g, state.StatusMessage, heroSubFont,
                    new Rectangle(s(20), bounds.Height / 2 + s(6), bounds.Width - s(40), s(26)),
                    TextMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
            }
            else
            {
                TextRenderer.DrawText(g, state.StatusMessage, heroSubFont, bounds, TextMuted,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix);
            }
            using var msgBorder = new Pen(OuterBorder, 1f);
            g.DrawRectangle(msgBorder, 0, 0, bounds.Width - 1, bounds.Height - 1);
            return;
        }

        var leftW = s(LeftPaneW);
        var leftRect = new Rectangle(bounds.X, bounds.Y, leftW, bounds.Height);
        var rightRect = new Rectangle(bounds.X + leftW, bounds.Y, bounds.Width - leftW, bounds.Height);

        // ── Left Hero Stage ──
        var savedLeft = g.Save();
        g.SetClip(leftRect);
        using (var lBg = new SolidBrush(LeftBg))
            g.FillRectangle(lBg, leftRect);

        PaintHelpers.DrawAmbientGlow(g,
            new RectangleF(leftRect.X - s(30), leftRect.Y - s(24), leftRect.Width + s(60), s(210)),
            selectedChoice.AccentColor, 76);

        var coverSize = s(134);
        var coverX = leftRect.X + (leftRect.Width - coverSize) / 2f;
        var coverY = leftRect.Y + s(24);
        var coverRect = new RectangleF(coverX, coverY, coverSize, coverSize);

        // Subtle soft shadow behind large cover
        using (var shadow = new SolidBrush(Color.FromArgb(95, 0, 0, 0)))
            PaintHelpers.FillRoundedRect(g, shadow, new RectangleF(coverX + s(2), coverY + s(6), coverSize, coverSize), s(16));

        PaintHelpers.DrawCoverArt(g, selectedChoice, coverRect, s(14), monogramFont);
        using (var coverRim = new Pen(Color.FromArgb(55, 255, 255, 255), 1f))
            PaintHelpers.DrawRoundedRect(g, coverRim, coverRect, s(14));

        // Hero title (up to 2 lines) & artist/app
        var textPad = s(16);
        var heroTitleRect = new Rectangle(leftRect.X + textPad, (int)(coverRect.Bottom + s(14)), leftRect.Width - textPad * 2, s(40));
        TextRenderer.DrawText(g, selectedChoice.Title, heroTitleFont, heroTitleRect, TextPrimary,
            TextFormatFlags.HorizontalCenter | TextFormatFlags.Top | TextFormatFlags.WordBreak | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);

        var heroSubRect = new Rectangle(leftRect.X + textPad, heroTitleRect.Bottom + s(2), leftRect.Width - textPad * 2, s(20));
        TextRenderer.DrawText(g, selectedChoice.Subtitle, heroSubFont, heroSubRect, TextMuted,
            TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);

        // Status pill at bottom of left stage
        var isSelLocked = state.LockedSession is not null && selectedChoice.Session == state.LockedSession;
        var statusText = selectedChoice.Playing
            ? (isSelLocked ? Strings.PlayingWithTarget : Strings.Playing)
            : (isSelLocked ? Strings.PausedWithTarget : Strings.Paused);
        var statusMeasured = TextRenderer.MeasureText(statusText, pillFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
        var extraEq = selectedChoice.Playing ? s(18) : 0;
        var pillW = Math.Min(leftRect.Width - s(28), statusMeasured.Width + s(22) + extraEq);
        var pillH = s(24);
        var pillRect = new RectangleF(leftRect.X + (leftRect.Width - pillW) / 2f, heroSubRect.Bottom + s(12), pillW, pillH);
        using (var pBg = new SolidBrush(Color.FromArgb(30, 255, 255, 255)))
            PaintHelpers.FillRoundedRect(g, pBg, pillRect, pillH / 2f);
        using (var pBorder = new Pen(Color.FromArgb(40, 255, 255, 255), 1f))
            PaintHelpers.DrawRoundedRect(g, pBorder, pillRect, pillH / 2f);

        if (selectedChoice.Playing)
        {
            PaintHelpers.DrawEqualizer(g, pillRect.X + s(10), pillRect.Y + (pillH - s(10)) / 2f, s(12), s(10), PlayingGreen, state.AnimationTick);
            TextRenderer.DrawText(g, statusText, pillFont,
                new Rectangle((int)(pillRect.X + s(26)), (int)pillRect.Y, (int)(pillRect.Width - s(32)), (int)pillRect.Height),
                TextPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
        }
        else
        {
            TextRenderer.DrawText(g, statusText, pillFont, Rectangle.Round(pillRect), TextMuted,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
        }
        g.Restore(savedLeft);

        // Vertical divider
        using (var vSep = new Pen(Divider))
            g.DrawLine(vSep, rightRect.X, bounds.Y, rightRect.X, bounds.Bottom);

        // ── Right Session Rail ──
        var rPadX = s(14);
        var rTopRect = new Rectangle(rightRect.X, rightRect.Y, rightRect.Width, s(RightTopH));
        TextRenderer.DrawText(g, Strings.SplitRailHeader, headerFont,
            new Rectangle(rTopRect.X + rPadX, rTopRect.Y, s(200), rTopRect.Height),
            Color.FromArgb(255, 206, 210, 222), TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);
        TextRenderer.DrawText(g, $"{state.SelectedIndex + 1} / {state.Choices.Count}", footFont,
            new Rectangle(rTopRect.Right - rPadX - s(64), rTopRect.Y, s(64), rTopRect.Height),
            TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Right | TextFormatFlags.NoPrefix);

        var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
        for (var i = 0; i < visible; i++)
        {
            var idx = state.ScrollOffset + i;
            var choice = state.Choices[idx];
            var rowRect = GetRowRect(rightRect, i, s);
            var isSelected = idx == state.SelectedIndex;
            var isHovered = idx == state.HoveredIndex;
            var isLocked = state.LockedSession is not null && choice.Session == state.LockedSession;

            if (isSelected)
            {
                using var fill = new SolidBrush(SelectedBg);
                PaintHelpers.FillRoundedRect(g, fill, rowRect, s(10));
                using var border = new Pen(SelectedBorder, 1f);
                PaintHelpers.DrawRoundedRect(g, border, rowRect, s(10));
            }
            else if (isHovered)
            {
                using var fill = new SolidBrush(HoverBg);
                PaintHelpers.FillRoundedRect(g, fill, rowRect, s(10));
            }

            // Status dot on left
            var dotSz = s(8);
            var dotX = rowRect.X + s(12);
            var dotY = rowRect.Y + (rowRect.Height - dotSz) / 2f;
            using (var dotBrush = new SolidBrush(choice.Playing ? PlayingGreen : PausedDot))
                g.FillEllipse(dotBrush, dotX, dotY, dotSz, dotSz);

            // Right lock chip
            var rightCursor = rowRect.Right - s(10);
            if (isLocked)
            {
                var chipLabel = Strings.TargetShort;
                var bw = Math.Max(s(34), TextRenderer.MeasureText(chipLabel, pillFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(14));
                var bh = s(19);
                var chipRect = new RectangleF(rightCursor - bw, rowRect.Y + (rowRect.Height - bh) / 2f, bw, bh);
                using (var cBg = new SolidBrush(LockFill))
                    PaintHelpers.FillRoundedRect(g, cBg, chipRect, bh / 2f);
                TextRenderer.DrawText(g, chipLabel, pillFont, Rectangle.Round(chipRect), LockText,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
                rightCursor -= bw + s(8);
            }

            // Row Title & Subtitle
            var textLeft = (int)(dotX + dotSz + s(11));
            var textW = Math.Max(s(60), (int)(rightCursor - textLeft));
            const TextFormatFlags flags = TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.VerticalCenter;

            TextRenderer.DrawText(g, choice.Title, rowTitleFont,
                new Rectangle(textLeft, (int)rowRect.Y + s(6), textW, s(20)),
                isSelected ? TextPrimary : Color.FromArgb(255, 214, 216, 226), flags);
            TextRenderer.DrawText(g, choice.Subtitle, rowSubFont,
                new Rectangle(textLeft, (int)rowRect.Y + s(25), textW, s(17)), TextMuted, flags);
        }

        // Right footer
        var footRect = new Rectangle(rightRect.X, rightRect.Bottom - s(RightFootH), rightRect.Width, s(RightFootH));
        using (var hSep = new Pen(Divider))
            g.DrawLine(hSep, footRect.X, footRect.Y, footRect.Right, footRect.Y);

        var keyY = footRect.Y + (footRect.Height - s(17)) / 2f;
        var keyBg = Color.FromArgb(255, 32, 34, 44);
        var keyBorder = Color.FromArgb(255, 56, 60, 76);

        var cx = (float)(footRect.X + rPadX);
        PaintHelpers.DrawKeyBadge(g, "↑↓", footFont, cx, keyY, s(17), keyBg, keyBorder, TextPrimary, out cx, s);
        cx += s(4);
        var selW = TextRenderer.MeasureText(Strings.HintSelect, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(10);
        TextRenderer.DrawText(g, Strings.HintSelect, footFont, new Rectangle((int)cx, footRect.Y, selW, footRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);
        cx += selW;
        PaintHelpers.DrawKeyBadge(g, "↵", footFont, cx, keyY, s(17), keyBg, keyBorder, TextPrimary, out cx, s);
        cx += s(4);
        var togW = TextRenderer.MeasureText(Strings.HintCoverToggle, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(10);
        TextRenderer.DrawText(g, Strings.HintCoverToggle, footFont, new Rectangle((int)cx, footRect.Y, togW, footRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        PaintHelpers.DrawKeyBadge(
            g,
            Strings.SwitchStyleButton,
            footFont,
            styleBtn.X,
            styleBtn.Y,
            styleBtn.Height,
            state.StyleButtonHovered ? Color.FromArgb(255, 48, 51, 66) : keyBg,
            state.StyleButtonHovered ? Color.FromArgb(255, 98, 104, 128) : keyBorder,
            TextPrimary,
            out _,
            s);

        var closeW = TextRenderer.MeasureText(Strings.HintClose, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(4);
        var escBadgeW = PaintHelpers.MeasureKeyBadgeWidth("Esc", footFont, s(17), s);
        var escX = footRect.Right - rPadX - closeW - escBadgeW - s(4);
        PaintHelpers.DrawKeyBadge(g, "Esc", footFont, escX, keyY, s(17), keyBg, keyBorder, TextPrimary, out var afterEsc, s);
        TextRenderer.DrawText(g, Strings.HintClose, footFont, new Rectangle((int)afterEsc + s(4), footRect.Y, closeW, footRect.Height), TextMuted, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix);

        using var outerPen = new Pen(OuterBorder, 1f);
        g.DrawRectangle(outerPen, 0, 0, bounds.Width - 1, bounds.Height - 1);
    }

    public int HitTest(Point point, Rectangle bounds, PickerRenderState state, Func<int, int> s)
    {
        if (!string.IsNullOrEmpty(state.StatusMessage) || state.Choices.Count == 0) return -1;
        var leftW = s(LeftPaneW);
        var rightRect = new Rectangle(bounds.X + leftW, bounds.Y, bounds.Width - leftW, bounds.Height);
        var visible = Math.Min(state.Choices.Count - state.ScrollOffset, MaxVisibleItems);
        for (var i = 0; i < visible; i++)
        {
            if (GetRowRect(rightRect, i, s).Contains(point))
                return state.ScrollOffset + i;
        }
        return -1;
    }

    public RectangleF GetStyleButtonRect(Rectangle bounds, Func<int, int> s)
    {
        using var footFont = PaintHelpers.CreateUiFont(7.8f, FontStyle.Regular);
        var h = s(17);
        var closeW = TextRenderer.MeasureText(Strings.HintClose, footFont, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding).Width + s(4);
        var escBadgeW = PaintHelpers.MeasureKeyBadgeWidth("Esc", footFont, h, s);
        var w = PaintHelpers.MeasureKeyBadgeWidth(Strings.SwitchStyleButton, footFont, h, s);
        var footY = bounds.Bottom - s(RightFootH);
        var escX = bounds.Right - s(14) - closeW - escBadgeW - s(4);
        var x = escX - s(10) - w;
        return new RectangleF(x, footY + (s(RightFootH) - h) / 2f, w, h);
    }

    private static RectangleF GetRowRect(Rectangle rightRect, int visibleIndex, Func<int, int> s)
    {
        var padX = s(10);
        var y = rightRect.Y + s(RightTopH) + s(RailPadY) + visibleIndex * (s(RowH) + s(RowGap));
        return new RectangleF(rightRect.X + padX, y, rightRect.Width - padX * 2, s(RowH));
    }
}
