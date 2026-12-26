/********************************************************************
  Copyright © 1998 - 2050 Astra All Rights Reserved.
  Created:    2023 ~ 2028
  Filename:   ItemOcr.cs
  Author:     MiYu
  Descriptions:  使用 Windows 简体中文 OCR 识别装备属性
*********************************************************************/

using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using Windows.Globalization;
using Windows.Graphics.Imaging;
using Windows.Media.Ocr;

namespace ExileDesk;

static class ItemOcr
{
    public static async Task<string> Read(Bitmap crop)
    {
        var engine = OcrEngine.TryCreateFromLanguage(new Language("zh-Hans-CN"));
        if (engine == null) throw new InvalidOperationException("Windows 未安装简体中文 OCR。请安装简体中文语言的光学字符识别组件，或手动输入属性。");
        var scale = Math.Min(2.0, Math.Min(2400, OcrEngine.MaxImageDimension) / (double)Math.Max(crop.Width, crop.Height));
        using var image = new Bitmap(Math.Max(1, (int)(crop.Width * scale)), Math.Max(1, (int)(crop.Height * scale)));
        using (var graphics = Graphics.FromImage(image)) {
            using var attr = new ImageAttributes();
            // 深色游戏悬浮框转为白底深色字。校对图仍使用原始颜色。
            float brightness = 0;
            for (int x = 0; x < 10; x++) for (int y = 0; y < 10; y++) brightness += crop.GetPixel(x * crop.Width / 10, y * crop.Height / 10).GetBrightness();
            if (brightness < 45) attr.SetColorMatrix(new ColorMatrix { Matrix00 = -1.25f, Matrix11 = -1.25f, Matrix22 = -1.25f, Matrix40 = 1.08f, Matrix41 = 1.08f, Matrix42 = 1.08f });
            graphics.InterpolationMode = InterpolationMode.Bicubic;
            graphics.DrawImage(crop, new Rectangle(Point.Empty, image.Size), 0, 0, crop.Width, crop.Height, GraphicsUnit.Pixel, attr);
        }
        using var memory = new MemoryStream();
        image.Save(memory, ImageFormat.Bmp);
        memory.Position = 0;
        using var stream = memory.AsRandomAccessStream();
        var decoder = await BitmapDecoder.CreateAsync(stream);
        using var bitmap = await decoder.GetSoftwareBitmapAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Ignore);
        var result = await engine.RecognizeAsync(bitmap);
        // 标签和数值有时被 OCR 拆成两列，按文字的垂直中心合回一行。
        var rows = new List<List<OcrWord>>();
        static double Center(OcrWord w) => w.BoundingRect.Y + w.BoundingRect.Height / 2;
        foreach (var word in result.Lines.SelectMany(l => l.Words).OrderBy(Center)) {
            if (rows.Count == 0 || Center(word) - Center(rows[^1][0]) > Math.Max(word.BoundingRect.Height, rows[^1][0].BoundingRect.Height) * .6) rows.Add([]);
            rows[^1].Add(word);
        }
        return string.Join('\n', rows.Select(row => string.Join(' ', row.OrderBy(w => w.BoundingRect.X).Select(w => w.Text))));
    }
}
