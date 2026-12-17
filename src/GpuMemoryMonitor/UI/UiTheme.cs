using System.Drawing.Drawing2D;

namespace GpuMemoryMonitor.UI;

internal static class UiTheme
{
    public static readonly Color Background = Color.FromArgb(25, 28, 32);
    public static readonly Color Surface = Color.FromArgb(33, 37, 43);
    public static readonly Color SurfaceHover = Color.FromArgb(43, 53, 69);
    public static readonly Color Border = Color.FromArgb(58, 64, 73);
    public static readonly Color BorderHover = Color.FromArgb(91, 125, 170);
    public static readonly Color Text = Color.FromArgb(241, 243, 247);
    public static readonly Color Muted = Color.FromArgb(157, 166, 180);
    public static readonly Color Blue = Color.FromArgb(29, 139, 255);
    public static readonly Color Green = Color.FromArgb(77, 217, 91);
    public static readonly Color Amber = Color.FromArgb(245, 179, 53);
    public static readonly Color Red = Color.FromArgb(193, 52, 56);
    public static readonly Color Track = Color.FromArgb(57, 64, 74);
    public static readonly Color ScrollThumb = Color.FromArgb(91, 101, 116);
    public static readonly Color ScrollThumbHover = Color.FromArgb(137, 148, 164);

    public static readonly Font Body = new("Segoe UI", 9.5f, FontStyle.Regular);
    public static readonly Font Small = new("Segoe UI", 8.5f, FontStyle.Regular);
    public static readonly Font Title = new("Segoe UI Semibold", 13f, FontStyle.Bold);
    public static readonly Font Value = new("Segoe UI Semibold", 23f, FontStyle.Bold);
    public static readonly Font CloseGlyph = new("Segoe UI", 13f, FontStyle.Regular);
    public static readonly Font ProcessGlyphFont = new("Segoe UI Semibold", 9f, FontStyle.Bold);

    public static readonly SolidBrush SurfaceBrush = new(Surface);
    public static readonly SolidBrush SurfaceHoverBrush = new(SurfaceHover);
    public static readonly SolidBrush TextBrush = new(Text);
    public static readonly SolidBrush BlueBrush = new(Blue);
    public static readonly SolidBrush AmberBrush = new(Amber);
    public static readonly SolidBrush RedBrush = new(Red);
    public static readonly SolidBrush TrackBrush = new(Track);
    public static readonly SolidBrush BorderBrush = new(Border);
    public static readonly SolidBrush ScrollThumbBrush = new(ScrollThumb);
    public static readonly SolidBrush ScrollThumbHoverBrush = new(ScrollThumbHover);

    public static readonly Pen BorderPen = new(Border);
    public static readonly Pen BorderHoverPen = new(BorderHover);
    public static readonly Pen MutedArrowPen = new(Muted, 1.6f);
    public static readonly Pen GpuGreenPen = new(Green, 3f);

    public static Button CreateButton(string text, Color background, Color? foreground = null)
    {
        var button = new Button
        {
            Text = text,
            BackColor = background,
            ForeColor = foreground ?? Text,
            Font = Body,
            FlatStyle = FlatStyle.Flat,
            Cursor = Cursors.Hand,
            UseVisualStyleBackColor = false,
            TabStop = true
        };
        button.FlatAppearance.BorderColor = Border;
        button.FlatAppearance.BorderSize = 1;
        button.FlatAppearance.MouseOverBackColor = SurfaceHover;
        button.FlatAppearance.MouseDownBackColor = Color.FromArgb(52, 66, 86);
        return button;
    }

    public static Label CreateLabel(string text, Font? font = null, Color? color = null) => new()
    {
        Text = text,
        Font = font ?? Body,
        ForeColor = color ?? Text,
        // Avoid transparent-child repaint artifacts in the borderless flyout.
        BackColor = Background,
        AutoSize = true,
        UseMnemonic = false
    };

    public static SolidBrush GetUsageBrush(double fraction) => fraction switch
    {
        >= 0.90 => RedBrush,
        >= 0.75 => AmberBrush,
        _ => BlueBrush
    };

    public static Color GetTrayAccentColor(double? fraction) => fraction switch
    {
        >= 0.90 => Red,
        >= 0.75 => Amber,
        _ => Green
    };

    public static double ToGb(ulong bytes) => bytes / 1024d / 1024d / 1024d;

    public static string FormatMemory(ulong bytes)
    {
        if (bytes == 0) return "0 MB";
        if (bytes < 1024UL * 1024) return "< 1 MB";
        if (bytes < 1024UL * 1024 * 1024) return $"{bytes / 1024d / 1024d:0} MB";
        return $"{ToGb(bytes):0.0} GB";
    }

    public static void PaintControlTree(Control control)
    {
        control.Refresh();
        foreach (Control child in control.Controls)
        {
            if (child.Visible)
            {
                PaintControlTree(child);
            }
        }
    }

    public static GraphicsPath CreateRoundedRectPath(Rectangle bounds, int radius)
    {
        var diameter = Math.Min(radius * 2, Math.Min(bounds.Width, bounds.Height));
        var path = new GraphicsPath();
        if (diameter <= 0)
        {
            path.AddRectangle(bounds);
            return path;
        }
        path.AddArc(bounds.X, bounds.Y, diameter, diameter, 180, 90);
        path.AddArc(bounds.Right - diameter, bounds.Y, diameter, diameter, 270, 90);
        path.AddArc(bounds.Right - diameter, bounds.Bottom - diameter, diameter, diameter, 0, 90);
        path.AddArc(bounds.X, bounds.Bottom - diameter, diameter, diameter, 90, 90);
        path.CloseFigure();
        return path;
    }

    public static void FillRoundedRectangle(this Graphics graphics, Brush brush, Rectangle bounds, int radius)
    {
        if (bounds.Width < 1 || bounds.Height < 1) return;
        using var path = CreateRoundedRectPath(bounds, radius);
        graphics.FillPath(brush, path);
    }

    public static void DrawRoundedRectangle(this Graphics graphics, Pen pen, Rectangle bounds, int radius)
    {
        if (bounds.Width < 1 || bounds.Height < 1) return;
        using var path = CreateRoundedRectPath(bounds, radius);
        graphics.DrawPath(pen, path);
    }

    public static void DrawGpuChip(Graphics graphics, int width, int height, Pen pen)
    {
        var inset = Math.Max(4, width / 5);
        var innerInset = inset + Math.Max(3, width / 8);
        graphics.DrawRectangle(pen, inset, inset, width - inset * 2 - 1, height - inset * 2 - 1);
        if (width - innerInset * 2 - 1 > 2)
        {
            graphics.DrawRectangle(pen, innerInset, innerInset, width - innerInset * 2 - 1, height - innerInset * 2 - 1);
        }

        var pinStart = inset + 2;
        var pinStep = Math.Max(4, (width - inset * 2 - 4) / 2);
        for (var index = 0; index < 3; index++)
        {
            var offset = pinStart + index * pinStep;
            graphics.DrawLine(pen, offset, 1, offset, inset);
            graphics.DrawLine(pen, offset, height - inset, offset, height - 1);
            graphics.DrawLine(pen, 1, offset, inset, offset);
            graphics.DrawLine(pen, width - inset, offset, width - 1, offset);
        }
    }
}
