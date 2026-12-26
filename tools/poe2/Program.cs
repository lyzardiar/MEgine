/********************************************************************
  Copyright © 1998 - 2050 Astra All Rights Reserved.
  Created:    2023 ~ 2028
  Filename:   Program.cs
  Author:     MiYu
  Descriptions:  国服装备小窗与本地界面通信
*********************************************************************/

using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace ExileDesk;

sealed class Program : Form
{
    const string Origin = "https://exiledesk.test/";
    const int Hotkey = 0x0312;
    static readonly HttpClient Http = new(new HttpClientHandler { AutomaticDecompression = System.Net.DecompressionMethods.All }) { Timeout = TimeSpan.FromSeconds(15), MaxResponseContentBufferSize = 6_000_000 };
    readonly WebView2 panel = new() { Dock = DockStyle.Fill, DefaultBackgroundColor = Color.FromArgb(18, 25, 31) };
    Market? market;
    bool registered, captureKey, capturing;

    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr window, int id, uint flags, Keys key);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr window, int id);

    [STAThread]
    static void Main()
    {
        ApplicationConfiguration.Initialize();
        Application.Run(new Program());
    }

    Program()
    {
        Text = "流放手札 · 正在启动";
        BackColor = panel.DefaultBackgroundColor;
        StartPosition = FormStartPosition.CenterScreen;
        AutoScaleMode = AutoScaleMode.Dpi;
        AutoScaleDimensions = new SizeF(96, 96);
        ClientSize = new Size(812, 648);
        MinimumSize = new Size(410, 490);
        Controls.Add(panel);
        Shown += StartPanel;
        FormClosed += (_, _) => {
            if (registered) UnregisterHotKey(Handle, 1);
            if (captureKey) UnregisterHotKey(Handle, 2);
            market?.Dispose();
        };
    }

    async void StartPanel(object? sender, EventArgs args)
    {
        try {
            var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ExileDesk", "WebView2");
            var env = await CoreWebView2Environment.CreateAsync(null, dir);
            await panel.EnsureCoreWebView2Async(env);
            var core = panel.CoreWebView2;
            core.AddWebResourceRequestedFilter(Origin + "*", CoreWebView2WebResourceContext.All);
            core.WebResourceRequested += (_, e) => {
                string file = new Uri(e.Request.Uri).AbsolutePath.TrimStart('/');
                string mime = Path.GetExtension(file) switch { ".html" => "text/html", ".css" => "text/css", _ => "text/javascript" };
                var stream = typeof(Program).Assembly.GetManifestResourceStream("ExileDesk.ui." + file);
                e.Response = stream == null ? env.CreateWebResourceResponse(null, 404, "Not Found", "") : env.CreateWebResourceResponse(stream, 200, "OK", $"Content-Type: {mime}; charset=utf-8\r\nCache-Control: no-store");
            };
            core.NavigationStarting += (_, e) => e.Cancel = e.Uri != Origin + "index.html";
            core.NewWindowRequested += (_, e) => { e.Handled = true; OpenLink(e.Uri); };
            core.WebMessageReceived += OnMessage;
            market = new Market(env, this);
            registered = RegisterHotKey(Handle, 1, 0x4003, Keys.D); // Ctrl + Alt + D，忽略按键重复
            captureKey = RegisterHotKey(Handle, 2, 0x4003, Keys.X);
            core.Navigate(Origin + "index.html");
        } catch (Exception ex) {
            MessageBox.Show("启动失败，请确认已安装 Microsoft Edge WebView2。\n" + ex.Message, Text);
            Close();
        }
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == Hotkey) {
            if (capturing) return;
            if (m.WParam == 2) BeginInvoke(() => Scan());
            if (m.WParam == 1) { ShowPanel(); Import(true); }
            return;
        }
        base.WndProc(ref m);
    }

    void ShowPanel()
    {
        if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
        Activate();
    }

    async void Scan(bool delayed = false, bool clipboard = false)
    {
        if (capturing) return;
        capturing = true;
        try {
            if (delayed) {
                WindowState = FormWindowState.Minimized;
                await Task.Delay(3000);
                if (IsDisposed) return;
            }
            using var crop = clipboard ? Clipboard.GetImage() as Bitmap : ItemCapture.SelectItem();
            if (crop == null) {
                if (delayed) ShowPanel();
                if (clipboard) Send(new { cmd = "error", error = "没有读到截图，请重新框选装备。" });
                return;
            }
            ShowPanel();
            if ((long)crop.Width * crop.Height > 4_000_000) throw new InvalidOperationException("选区太大，请只框选一件装备的属性框。");
            Send(new { cmd = "scanning" });
            using var preview = new MemoryStream();
            crop.Save(preview, System.Drawing.Imaging.ImageFormat.Png);
            string text = "", note = "";
            try { text = await ItemOcr.Read(crop); }
            catch (InvalidOperationException e) { note = e.Message; }
            catch (Exception) { note = "Windows 识别失败，请对照原图手动输入，或重新框选。"; }
            if (!IsDisposed) Send(new { cmd = "review", text, note, image = Convert.ToBase64String(preview.ToArray()) });
        } catch (Exception ex) {
            if (IsDisposed) return;
            ShowPanel();
            Send(new { cmd = "error", error = ex is InvalidOperationException ? ex.Message : "未能截取装备。请切到无边框窗口模式，或用 Win+Shift+S 截图后点「粘贴装备」。" });
        } finally {
            capturing = false;
        }
    }

    void Import(bool hotkey = false)
    {
        if (capturing) return;
        try {
            var text = Clipboard.GetText();
            if (text.Length <= 24000 && text.Contains("---")) {
                Send(new { cmd = "item", text, hotkey });
                return;
            }
            if (Clipboard.ContainsImage()) { Scan(clipboard:true); return; }
        } catch (ExternalException) { }
        Send(new { cmd = "error", error = "没有读到装备文字或截图。请在游戏电脑运行本工具，悬停装备后按 Ctrl+Alt+X 框选属性。" });
    }

    void Send(object value)
    {
        if (!IsDisposed && !Disposing && panel.CoreWebView2 != null) panel.CoreWebView2.PostWebMessageAsJson(JsonSerializer.Serialize(value));
    }

    static void OpenLink(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri) || uri.Scheme != "https" || !uri.IsDefaultPort || uri.UserInfo != "") return;
        if (uri.Host is not ("poe.game.qq.com" or "www.caimogu.cc" or "poe2.caimogu.cc" or "poe2cn.caimogu.cc" or "search.bilibili.com" or "poe2.qq.com")) return;
        try { Process.Start(new ProcessStartInfo(uri.AbsoluteUri) { UseShellExecute = true }); }
        catch (System.ComponentModel.Win32Exception) { MessageBox.Show("请设置 Windows 默认浏览器。"); }
    }

    async void OnMessage(object? sender, CoreWebView2WebMessageReceivedEventArgs e)
    {
        if (e.Source != Origin + "index.html") return;
        using var doc = JsonDocument.Parse(e.WebMessageAsJson);
        var msg = doc.RootElement;
        string cmd = msg.GetProperty("cmd").GetString()!;
        try {
            switch (cmd) {
                case "ready":
                    Text = "流放手札 · 流放之路 2 国服";
                    Send(new { cmd, registered, captureKey, pinned = TopMost });
                    break;
                case "paste": Import(); break;
                case "capture": BeginInvoke(() => Scan(delayed:true)); break;
                case "hide": WindowState = FormWindowState.Minimized; break;
                case "pin": TopMost = !TopMost; Send(new { cmd, pinned = TopMost }); break;
                case "open": OpenLink(msg.GetProperty("url").GetString()!); break;
                case "leagues": case "items": case "stats": case "guides":
                    var url = cmd == "guides" ? "https://poe2cn.caimogu.cc/" : "https://poe.game.qq.com/api/trade2/data/" + cmd;
                    var data = await Http.GetStringAsync(url);
                    Send(new { cmd, data });
                    break;
                case "search":
                    var result = await market!.Search(msg.GetProperty("league").GetString()!, msg.GetProperty("body"));
                    Send(new { cmd, result, ticket = msg.GetProperty("ticket").GetInt32() });
                    break;
            }
        } catch (Exception ex) {
            Send(new { cmd, error = cmd == "search" ? ex.Message : "公开数据暂时无法更新。", ticket = msg.TryGetProperty("ticket", out var id) ? id.GetInt32() : 0 });
        }
    }
}
