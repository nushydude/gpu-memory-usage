using System.ComponentModel;
using System.Drawing.Drawing2D;

namespace GpuMemoryMonitor.UI;

/// <summary>A small owner-drawn dropdown that matches the dark tray and settings surfaces.</summary>
internal sealed class DarkDropdown : Control
{
    private readonly (int Value, string Label)[] _options;
    private readonly ToolStripDropDown _menu;
    private int _selectedIndex;
    private bool _hovered;

    public event Action<int>? SelectionChanged;

    public DarkDropdown(IEnumerable<string> options)
        : this(options.Select(label => (ParseLeadingInt(label), label)))
    {
    }

    public DarkDropdown(IEnumerable<(int Value, string Label)> options)
    {
        _options = options.ToArray();
        if (_options.Length == 0)
        {
            throw new ArgumentException("At least one dropdown option is required.", nameof(options));
        }

        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                 ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
        BackColor = UiTheme.Surface;
        ForeColor = UiTheme.Text;
        Font = UiTheme.Small;
        Size = new Size(106, 32);
        Cursor = Cursors.Hand;
        TabStop = true;
        AccessibleRole = AccessibleRole.ComboBox;

        _menu = new ToolStripDropDown
        {
            AutoClose = true,
            BackColor = UiTheme.Surface,
            ForeColor = UiTheme.Text,
            Padding = new Padding(3),
            DropShadowEnabled = true,
            Renderer = new DarkMenuRenderer()
        };

        for (var i = 0; i < _options.Length; i++)
        {
            var optionIndex = i;
            var item = new ToolStripMenuItem(_options[i].Label)
            {
                AutoSize = false,
                Size = new Size(Width - 8, 29),
                BackColor = UiTheme.Surface,
                ForeColor = UiTheme.Text,
                Padding = new Padding(9, 2, 8, 2),
                Font = Font
            };
            item.Click += (_, _) => SelectIndex(optionIndex);
            _menu.Items.Add(item);
        }
        _menu.Opening += (_, _) => UpdateMenuState();

        MouseEnter += (_, _) => { _hovered = true; Invalidate(); };
        MouseLeave += (_, _) => { _hovered = false; Invalidate(); };
        Click += (_, _) => OpenMenu();
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public int SelectedValue
    {
        get => _options[_selectedIndex].Value;
        set
        {
            var index = Array.FindIndex(_options, option => option.Value == value);
            var next = index >= 0 ? index : 0;
            if (next != _selectedIndex)
            {
                _selectedIndex = next;
                Invalidate();
            }
        }
    }

    private static int ParseLeadingInt(string label)
    {
        var space = label.IndexOf(' ');
        var token = space > 0 ? label.AsSpan(0, space) : label.AsSpan();
        return int.TryParse(token, out var value) ? value : 0;
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        var bounds = new Rectangle(0, 0, Width - 1, Height - 1);
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        e.Graphics.FillRoundedRectangle(_hovered ? UiTheme.SurfaceHoverBrush : UiTheme.SurfaceBrush, bounds, 6);
        e.Graphics.DrawRoundedRectangle(_hovered ? UiTheme.BorderHoverPen : UiTheme.BorderPen, bounds, 6);

        TextRenderer.DrawText(e.Graphics, _options[_selectedIndex].Label, Font,
            new Rectangle(10, 0, Math.Max(0, Width - 34), Height), UiTheme.Text,
            TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);

        var x = Width - 16;
        var y = Height / 2;
        e.Graphics.DrawLines(UiTheme.MutedArrowPen, [new Point(x - 3, y - 1), new Point(x, y + 2), new Point(x + 3, y - 1)]);
        if (Focused)
        {
            ControlPaint.DrawFocusRectangle(e.Graphics, Rectangle.Inflate(bounds, -4, -4), UiTheme.Text, UiTheme.Surface);
        }
    }

    protected override void OnKeyDown(KeyEventArgs args)
    {
        base.OnKeyDown(args);
        if (args.KeyCode is Keys.Space or Keys.Enter or Keys.Down)
        {
            OpenMenu();
            args.Handled = true;
        }
    }

    private void OpenMenu()
    {
        Focus();
        UpdateMenuState();
        _menu.Show(this, new Point(0, Height));
    }

    private void SelectIndex(int index)
    {
        if (index < 0 || index >= _options.Length || index == _selectedIndex)
        {
            return;
        }

        _selectedIndex = index;
        Invalidate();
        SelectionChanged?.Invoke(_options[_selectedIndex].Value);
    }

    private void UpdateMenuState()
    {
        var maxItemWidth = Width;
        for (var i = 0; i < _menu.Items.Count; i++)
        {
            var item = (ToolStripMenuItem)_menu.Items[i];
            item.Checked = i == _selectedIndex;
            item.Size = new Size(Math.Max(Width - 8, 100), 29);
            if (item.Width + 8 > maxItemWidth)
            {
                maxItemWidth = item.Width + 8;
            }
        }
        _menu.Width = maxItemWidth;
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _menu.Dispose();
        }
        base.Dispose(disposing);
    }

    internal sealed class DarkMenuRenderer : ToolStripProfessionalRenderer
    {
        public DarkMenuRenderer() : base(new DarkMenuColorTable()) { }

        protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs args)
        {
            args.Graphics.FillRectangle(args.Item.Selected ? UiTheme.SurfaceHoverBrush : UiTheme.SurfaceBrush,
                new Rectangle(Point.Empty, args.Item.Size));
        }

        protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs args)
        {
            args.Graphics.DrawRectangle(UiTheme.BorderPen, 0, 0, args.ToolStrip.Width - 1, args.ToolStrip.Height - 1);
        }
    }

    private sealed class DarkMenuColorTable : ProfessionalColorTable
    {
        public override Color ToolStripDropDownBackground => UiTheme.Surface;
        public override Color ImageMarginGradientBegin => UiTheme.Surface;
        public override Color ImageMarginGradientMiddle => UiTheme.Surface;
        public override Color ImageMarginGradientEnd => UiTheme.Surface;
        public override Color MenuBorder => UiTheme.Border;
        public override Color MenuItemBorder => UiTheme.SurfaceHover;
        public override Color MenuItemSelected => UiTheme.SurfaceHover;
        public override Color MenuItemSelectedGradientBegin => UiTheme.SurfaceHover;
        public override Color MenuItemSelectedGradientEnd => UiTheme.SurfaceHover;
    }
}
