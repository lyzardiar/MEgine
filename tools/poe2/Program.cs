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
    bool registered;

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
            core.Navigate(Origin + "index.html");
        } catch (Exception ex) {
            MessageBox.Show("启动失败，请确认已安装 Microsoft Edge WebView2。\n" + ex.Message, Text);
            Close();
        }
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == Hotkey && m.WParam == 1) {
            if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
            Activate();
            Import(true);
            return;
        }
        base.WndProc(ref m);
    }

    void Import(bool hotkey = false)
    {
        try {
            var text = Clipboard.GetText();
            if (text.Length <= 24000 && text.Contains("---")) {
                Send(new { cmd = "item", text, hotkey });
                return;
            }
        } catch (ExternalException) { }
        Send(new { cmd = "error", error = "未读到装备，请在游戏里对准一件物品按 Ctrl+C，再试一次。" });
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
                    Send(new { cmd, registered, pinned = TopMost });
                    break;
                case "paste": Import(); break;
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
