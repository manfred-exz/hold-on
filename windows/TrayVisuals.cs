using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Security;
using Microsoft.Win32;

namespace HoldOn;

internal static class DwmHelper
{
    private const int DwmwaUseImmersiveDarkMode = 20;
    private const int DwmwaWindowCornerPreference = 33;
    private const int DwmwcpRound = 2;
    private const int DwmwcpRoundSmall = 3;

    internal static void ApplyWindowFrame(nint hwnd, bool smallRadius = false, bool extendShadow = true)
    {
        if (hwnd == 0) return;
        try
        {
            var dark = 1;
            _ = DwmSetWindowAttribute(hwnd, DwmwaUseImmersiveDarkMode, ref dark, sizeof(int));

            var corner = smallRadius ? DwmwcpRoundSmall : DwmwcpRound;
            _ = DwmSetWindowAttribute(hwnd, DwmwaWindowCornerPreference, ref corner, sizeof(int));

            if (extendShadow)
            {
                var margins = new Margins { Bottom = 1 };
                _ = DwmExtendFrameIntoClientArea(hwnd, ref margins);
            }
        }
        catch (DllNotFoundException) { }
        catch (EntryPointNotFoundException) { }
    }

    internal static bool IsTaskbarLightTheme()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            return key?.GetValue("SystemUsesLightTheme") is 1;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or SecurityException)
        {
            return false;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Margins
    {
        public int Left, Right, Top, Bottom;
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(nint hwnd, int attribute, ref int value, int size);

    [DllImport("dwmapi.dll")]
    private static extern int DwmExtendFrameIntoClientArea(nint hwnd, ref Margins margins);
}

internal static class TrayIconFactory
{
    internal static Icon CreateVinylTrayIcon(bool locked, bool lightTaskbar)
    {
        var size = Math.Clamp(SystemInformation.SmallIconSize.Width, 16, 48);
        using var bmp = new Bitmap(size, size, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp))
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.Clear(Color.Transparent);

            var pad = Math.Max(1.2f, size * 0.08f);
            var d = size - pad * 2f;
            var outer = new RectangleF(pad, pad, d, d);

            var discFill = lightTaskbar
                ? Color.FromArgb(locked ? 240 : 215, 24, 24, 28)
                : Color.FromArgb(locked ? 245 : 225, 18, 19, 24);
            using (var discBrush = new SolidBrush(discFill))
                g.FillEllipse(discBrush, outer);

            var rimColor = locked
                ? (lightTaskbar ? Color.FromArgb(255, 198, 134, 22) : Color.FromArgb(255, 242, 184, 75))
                : (lightTaskbar ? Color.FromArgb(230, 32, 32, 38) : Color.FromArgb(225, 232, 228, 218));
            var rimW = Math.Max(1.35f, size * 0.085f);
            using (var rimPen = new Pen(rimColor, rimW))
                g.DrawEllipse(rimPen, pad + rimW / 2f, pad + rimW / 2f, d - rimW, d - rimW);

            var centerRatio = locked ? 0.48f : 0.36f;
            var cd = d * centerRatio;
            var co = (size - cd) / 2f;
            var centerColor = locked
                ? (lightTaskbar ? Color.FromArgb(255, 214, 146, 28) : Color.FromArgb(255, 244, 190, 84))
                : (lightTaskbar ? Color.FromArgb(235, 242, 239, 232) : Color.FromArgb(235, 236, 232, 224));
            using (var centerBrush = new SolidBrush(centerColor))
                g.FillEllipse(centerBrush, co, co, cd, cd);

            if (locked && size >= 16)
            {
                var barW = Math.Max(1.2f, cd * 0.19f);
                var barH = Math.Max(2.8f, cd * 0.50f);
                var gap = Math.Max(1.1f, cd * 0.16f);
                var x1 = size / 2f - gap / 2f - barW;
                var x2 = size / 2f + gap / 2f;
                var y = (size - barH) / 2f;
                using var barBrush = new SolidBrush(Color.FromArgb(255, 16, 17, 22));
                g.FillRectangle(barBrush, x1, y, barW, barH);
                g.FillRectangle(barBrush, x2, y, barW, barH);
            }
            else
            {
                var hole = Math.Max(1.8f, d * 0.14f);
                var ho = (size - hole) / 2f;
                using var holeBrush = new SolidBrush(discFill);
                g.FillEllipse(holeBrush, ho, ho, hole, hole);
            }
        }

        var hIcon = bmp.GetHicon();
        try
        {
            using var temp = Icon.FromHandle(hIcon);
            return (Icon)temp.Clone();
        }
        finally
        {
            _ = DestroyIcon(hIcon);
        }
    }

    internal static void DrawMiniVinylEmblem(Graphics g, RectangleF bounds)
    {
        using (var bg = new SolidBrush(Color.FromArgb(255, 22, 23, 30)))
            g.FillEllipse(bg, bounds);

        using (var rim = new Pen(Color.FromArgb(170, 242, 184, 75), Math.Max(1f, bounds.Width * 0.06f)))
            g.DrawEllipse(rim, bounds);

        var cd = bounds.Width * 0.44f;
        var center = new RectangleF(bounds.X + (bounds.Width - cd) / 2f, bounds.Y + (bounds.Height - cd) / 2f, cd, cd);
        using (var gold = new SolidBrush(Color.FromArgb(255, 242, 184, 75)))
            g.FillEllipse(gold, center);

        var barW = Math.Max(1.2f, cd * 0.18f);
        var barH = cd * 0.48f;
        var gap = Math.Max(1f, cd * 0.15f);
        var cx = bounds.X + bounds.Width / 2f;
        var cy = bounds.Y + bounds.Height / 2f;
        using var dark = new SolidBrush(Color.FromArgb(255, 16, 17, 22));
        g.FillRectangle(dark, cx - gap / 2f - barW, cy - barH / 2f, barW, barH);
        g.FillRectangle(dark, cx + gap / 2f, cy - barH / 2f, barW, barH);
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool DestroyIcon(nint hIcon);
}

internal sealed class VinylMenuRenderer : ToolStripProfessionalRenderer
{
    private static readonly Color BgColor = Color.FromArgb(255, 20, 21, 27);
    private static readonly Color BorderColor = Color.FromArgb(255, 62, 53, 38);
    private static readonly Color HoverFill = Color.FromArgb(255, 38, 36, 33);
    private static readonly Color HoverBorder = Color.FromArgb(110, 242, 184, 75);
    private static readonly Color TextPrimary = Color.FromArgb(255, 245, 242, 235);
    private static readonly Color TextMuted = Color.FromArgb(255, 146, 140, 128);
    private static readonly Color GoldAccent = Color.FromArgb(255, 242, 184, 75);
    private static readonly Color SeparatorColor = Color.FromArgb(255, 44, 42, 46);

    internal VinylMenuRenderer() : base(new VinylColorTable())
    {
        RoundedEdges = false;
    }

    internal static void StyleDropDown(ToolStripDropDown menu)
    {
        menu.BackColor = BgColor;
        menu.ForeColor = TextPrimary;
        menu.Padding = new Padding(4, 5, 4, 5);
        if (menu is ToolStripDropDownMenu dropDownMenu)
            dropDownMenu.ShowImageMargin = true;
        menu.Renderer = new VinylMenuRenderer();
        menu.HandleCreated += (_, _) => DwmHelper.ApplyWindowFrame(menu.Handle, smallRadius: true, extendShadow: false);
        menu.Opening += (_, _) =>
        {
            if (menu.IsHandleCreated) DwmHelper.ApplyWindowFrame(menu.Handle, smallRadius: true, extendShadow: false);
        };
    }

    protected override void OnRenderToolStripBackground(ToolStripRenderEventArgs e)
    {
        using var brush = new SolidBrush(BgColor);
        e.Graphics.FillRectangle(brush, e.AffectedBounds);
    }

    protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs e)
    {
        var rect = new Rectangle(0, 0, e.AffectedBounds.Width - 1, e.AffectedBounds.Height - 1);
        using var pen = new Pen(BorderColor);
        e.Graphics.DrawRectangle(pen, rect);
    }

    protected override void OnRenderImageMargin(ToolStripRenderEventArgs e)
    {
        using var brush = new SolidBrush(BgColor);
        e.Graphics.FillRectangle(brush, e.AffectedBounds);
    }

    protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e)
    {
        if (!e.Item.Enabled || !e.Item.Selected) return;

        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var rect = new Rectangle(4, 1, e.Item.Width - 9, e.Item.Height - 2);
        using var path = CreateRoundedRect(rect, 6);
        using var fill = new SolidBrush(HoverFill);
        using var border = new Pen(HoverBorder);
        g.FillPath(fill, path);
        g.DrawPath(border, path);
    }

    protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e)
    {
        e.TextColor = e.Item.Enabled ? TextPrimary : TextMuted;
        base.OnRenderItemText(e);
    }

    protected override void OnRenderItemCheck(ToolStripItemImageRenderEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var r = e.ImageRectangle;
        var cx = r.X + r.Width / 2f;
        var cy = r.Y + r.Height / 2f;
        using var pen = new Pen(GoldAccent, 2f) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round };
        g.DrawLines(pen, [
            new PointF(cx - 4.2f, cy + 0.2f),
            new PointF(cx - 1.1f, cy + 3.4f),
            new PointF(cx + 4.6f, cy - 3.2f)
        ]);
    }

    protected override void OnRenderArrow(ToolStripArrowRenderEventArgs e)
    {
        e.ArrowColor = e.Item?.Selected == true ? GoldAccent : TextMuted;
        base.OnRenderArrow(e);
    }

    protected override void OnRenderSeparator(ToolStripSeparatorRenderEventArgs e)
    {
        var y = e.Item.Height / 2;
        using var pen = new Pen(SeparatorColor);
        e.Graphics.DrawLine(pen, 10, y, e.Item.Width - 10, y);
    }

    private static GraphicsPath CreateRoundedRect(Rectangle bounds, int radius)
    {
        var path = new GraphicsPath();
        var d = radius * 2;
        path.AddArc(bounds.X, bounds.Y, d, d, 180, 90);
        path.AddArc(bounds.Right - d, bounds.Y, d, d, 270, 90);
        path.AddArc(bounds.Right - d, bounds.Bottom - d, d, d, 0, 90);
        path.AddArc(bounds.X, bounds.Bottom - d, d, d, 90, 90);
        path.CloseFigure();
        return path;
    }

    private sealed class VinylColorTable : ProfessionalColorTable
    {
        public override Color ToolStripDropDownBackground => BgColor;
        public override Color ImageMarginGradientBegin => BgColor;
        public override Color ImageMarginGradientMiddle => BgColor;
        public override Color ImageMarginGradientEnd => BgColor;
        public override Color MenuBorder => BorderColor;
        public override Color MenuItemBorder => HoverBorder;
        public override Color MenuItemSelected => HoverFill;
        public override Color SeparatorDark => SeparatorColor;
        public override Color SeparatorLight => SeparatorColor;
    }
}
