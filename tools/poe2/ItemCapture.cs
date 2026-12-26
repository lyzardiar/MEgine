/********************************************************************
  Copyright © 1998 - 2050 Astra All Rights Reserved.
  Created:    2023 ~ 2028
  Filename:   ItemCapture.cs
  Author:     MiYu
  Descriptions:  按需冻结鼠标所在屏幕，仅将用户框选区域交给本地文字识别
*********************************************************************/

using System.Drawing.Imaging;

namespace ExileDesk;

sealed class ItemCapture : Form
{
    readonly Bitmap frame;
    Point? start;
    Rectangle selection;

    ItemCapture(Bitmap image, Rectangle bounds)
    {
        frame = image;
        Text = "流放手札 · 框选装备";
        FormBorderStyle = FormBorderStyle.None;
        AutoScaleMode = AutoScaleMode.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = bounds;
        TopMost = true;
        ShowInTaskbar = false;
        DoubleBuffered = true;
        Cursor = Cursors.Cross;
    }

    public static Bitmap? SelectItem()
    {
        var bounds = Screen.FromPoint(Cursor.Position).Bounds;
        using var image = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format32bppRgb);
        using (var graphics = Graphics.FromImage(image)) graphics.CopyFromScreen(bounds.Location, Point.Empty, bounds.Size);
        using var picker = new ItemCapture(image, bounds);
        if (picker.ShowDialog() != DialogResult.OK) return null;
        return image.Clone(picker.selection, PixelFormat.Format32bppRgb);
    }

    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        Activate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.DrawImageUnscaled(frame, 0, 0);
        using var shade = new SolidBrush(Color.FromArgb(108, 4, 13, 18));
        g.FillRectangle(shade, ClientRectangle);
        if (!selection.IsEmpty) {
            g.DrawImage(frame, selection, selection, GraphicsUnit.Pixel);
            using var pen = new Pen(Color.FromArgb(119, 215, 194), 2);
            g.DrawRectangle(pen, selection);
        } else {
            const string help = "拖动框选一件装备的名称和属性　·　松开识别　·　右键或 Esc 取消";
            using var font = new Font("Microsoft YaHei UI", 12);
            var size = TextRenderer.MeasureText(help, font);
            var rect = new Rectangle((Width - size.Width) / 2 - 14, 24, size.Width + 28, size.Height + 16);
            using var band = new SolidBrush(Color.FromArgb(22, 37, 43));
            g.FillRectangle(band, rect);
            TextRenderer.DrawText(g, help, font, rect, Color.White, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        }
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        if (e.Button == MouseButtons.Right) DialogResult = DialogResult.Cancel;
        if (e.Button != MouseButtons.Left) return;
        start = e.Location;
        Capture = true;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        if (start is not Point p) return;
        var box = Rectangle.FromLTRB(Math.Min(p.X, e.X), Math.Min(p.Y, e.Y), Math.Max(p.X, e.X), Math.Max(p.Y, e.Y));
        selection = Rectangle.Intersect(box, ClientRectangle);
        Invalidate();
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left || start == null) return;
        OnMouseMove(e);
        start = null;
        Capture = false;
        if (selection.Width >= 40 && selection.Height >= 24) DialogResult = DialogResult.OK;
        else { selection = Rectangle.Empty; Invalidate(); }
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        if (e.KeyCode == Keys.Escape) DialogResult = DialogResult.Cancel;
    }

    protected override void OnDeactivate(EventArgs e)
    {
        base.OnDeactivate(e);
        if (DialogResult == DialogResult.None) DialogResult = DialogResult.Cancel;
    }
}
