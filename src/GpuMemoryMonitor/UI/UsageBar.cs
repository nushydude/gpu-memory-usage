using System.ComponentModel;
using System.Drawing.Drawing2D;

namespace GpuMemoryMonitor.UI;

internal sealed class UsageBar : Control
{
    private double _fraction;

    public UsageBar()
    {
        Height = 10;
        MinimumSize = new Size(80, 10);
        BackColor = UiTheme.Background;
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public double Fraction
    {
        get => _fraction;
        set
        {
            var clamped = Math.Clamp(value, 0, 1);
            if (Math.Abs(clamped - _fraction) < 0.001)
            {
                return;
            }

            _fraction = clamped;
            Invalidate();
        }
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        e.Graphics.Clear(BackColor);
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        var track = new Rectangle(0, 0, Math.Max(0, Width - 1), Height - 1);
        e.Graphics.FillRoundedRectangle(UiTheme.TrackBrush, track, 5);
        var fillWidth = Math.Min(track.Width, (int)Math.Round(track.Width * _fraction));
        if (fillWidth > 0)
        {
            e.Graphics.FillRoundedRectangle(UiTheme.GetUsageBrush(_fraction), new Rectangle(0, 0, fillWidth, track.Height), 5);
        }
    }
}
