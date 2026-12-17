using System.Drawing.Drawing2D;

namespace GpuMemoryMonitor.UI;

/// <summary>Covers the system scrollbar with a dark, owner-drawn scrollbar while retaining native scrolling.</summary>
internal sealed class DarkScrollBar : Control
{
    private readonly FlowLayoutPanel _owner;
    private bool _dragging;
    private bool _hovered;
    private int _dragOffset;

    public DarkScrollBar(FlowLayoutPanel owner)
    {
        _owner = owner;
        Width = SystemInformation.VerticalScrollBarWidth;
        BackColor = UiTheme.Background;
        Cursor = Cursors.Hand;
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                 ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
        _owner.Scroll += (_, _) => Invalidate();
        _owner.Layout += (_, _) => SyncVisibility();
        _owner.SizeChanged += (_, _) => SyncVisibility();
        MouseEnter += (_, _) => { _hovered = true; Invalidate(); };
        MouseLeave += (_, _) => { _hovered = false; Invalidate(); };
    }

    public void SyncBounds(Control viewport)
    {
        var width = SystemInformation.VerticalScrollBarWidth;
        Bounds = new Rectangle(Math.Max(0, viewport.ClientSize.Width - width), 0,
            Math.Min(width, viewport.ClientSize.Width), viewport.ClientSize.Height);
        BringToFront();
        SyncVisibility();
    }

    public void SyncVisibility()
    {
        var visible = MaxScroll > 0 && Height > 0;
        if (Visible != visible)
        {
            Visible = visible;
        }
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        e.Graphics.Clear(UiTheme.Background);
        var thumb = GetThumbBounds();
        if (thumb.IsEmpty)
        {
            return;
        }

        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        e.Graphics.FillRoundedRectangle(_hovered || _dragging ? UiTheme.ScrollThumbHoverBrush : UiTheme.ScrollThumbBrush, thumb, 5);
    }

    protected override void OnMouseDown(MouseEventArgs args)
    {
        base.OnMouseDown(args);
        if (args.Button != MouseButtons.Left || MaxScroll <= 0)
        {
            return;
        }

        var thumb = GetThumbBounds();
        if (thumb.Contains(args.Location))
        {
            _dragging = true;
            _dragOffset = args.Y - thumb.Top;
            Capture = true;
        }
        else
        {
            SetScrollFromTrack(args.Y);
        }
    }

    protected override void OnMouseMove(MouseEventArgs args)
    {
        base.OnMouseMove(args);
        if (_dragging)
        {
            var travel = Math.Max(1, Height - GetThumbBounds().Height);
            var position = Math.Clamp(args.Y - _dragOffset, 0, travel);
            SetScroll((int)Math.Round(MaxScroll * (double)position / travel));
        }
    }

    protected override void OnMouseUp(MouseEventArgs args)
    {
        base.OnMouseUp(args);
        _dragging = false;
        Capture = false;
        Invalidate();
    }

    protected override void OnMouseWheel(MouseEventArgs args)
    {
        base.OnMouseWheel(args);
        var step = Math.Max(46, _owner.ClientSize.Height / 5);
        SetScroll(Math.Clamp(-_owner.AutoScrollPosition.Y - Math.Sign(args.Delta) * step, 0, MaxScroll));
    }

    private int MaxScroll => Math.Max(0, _owner.DisplayRectangle.Height - _owner.ClientSize.Height);

    private Rectangle GetThumbBounds()
    {
        var maximum = MaxScroll;
        if (maximum <= 0 || Height <= 0)
        {
            return Rectangle.Empty;
        }
        var contentHeight = Math.Max(1, _owner.DisplayRectangle.Height);
        var thumbHeight = Math.Clamp((int)Math.Round(Height * (double)_owner.ClientSize.Height / contentHeight),
            Math.Min(28, Height), Height);
        var travel = Math.Max(0, Height - thumbHeight);
        var position = Math.Clamp(-_owner.AutoScrollPosition.Y, 0, maximum);
        var top = (int)Math.Round(travel * (double)position / maximum);
        return new Rectangle(4, top + 2, Math.Max(5, Width - 8), Math.Max(1, thumbHeight - 4));
    }

    private void SetScrollFromTrack(int y)
    {
        var thumbHeight = GetThumbBounds().Height;
        var travel = Math.Max(1, Height - thumbHeight);
        var position = Math.Clamp(y - thumbHeight / 2, 0, travel);
        SetScroll((int)Math.Round(MaxScroll * (double)position / travel));
    }

    private void SetScroll(int position)
    {
        _owner.AutoScrollPosition = new Point(0, position);
        Invalidate();
    }
}
