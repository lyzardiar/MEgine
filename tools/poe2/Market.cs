/********************************************************************
  Copyright © 1998 - 2050 Astra All Rights Reserved.
  Created:    2023 ~ 2028
  Filename:   Market.cs
  Author:     MiYu
  Descriptions:  用户主动查询时，在腾讯市集窗口使用网站自己的登录会话
*********************************************************************/

using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;
using System.Text.Json;

namespace ExileDesk;

sealed class Market(CoreWebView2Environment env, Form owner) : IDisposable
{
    const string Site = "https://poe.game.qq.com/trade2";
    readonly WebView2 browser = new() { Dock = DockStyle.Fill };
    readonly Form window = new() { Text = "腾讯官方市集 · 登录后自动继续查价", Width = 1000, Height = 760, StartPosition = FormStartPosition.CenterScreen };
    TaskCompletionSource<JsonElement>? pending;
    DateTime next;
    bool submitted;

    public async Task<JsonElement> Search(string league, JsonElement body)
    {
        if (pending != null) throw new InvalidOperationException("已有查询进行中，请先完成市集登录。");
        if (DateTime.UtcNow < next) throw new InvalidOperationException($"请在 {Math.Ceiling((next - DateTime.UtcNow).TotalSeconds)} 秒后再查价。");
        if (string.IsNullOrWhiteSpace(league) || league.Length > 100 || body.GetRawText().Length > 20000) throw new ArgumentException("请检查赛季与筛选条件。");
        pending = new(TaskCreationOptions.RunContinuationsAsynchronously);
        submitted = false;
        try {
            if (browser.CoreWebView2 == null) {
                window.Controls.Add(browser);
                window.FormClosing += (_, e) => {
                    if (e.CloseReason != CloseReason.UserClosing) return;
                    e.Cancel = true;
                    window.Hide();
                    pending?.TrySetException(new InvalidOperationException("已取消市集登录。"));
                };
                window.Show(owner);
                await browser.EnsureCoreWebView2Async(env);
                browser.CoreWebView2!.NavigationStarting += (_, e) => e.Cancel = !e.Uri.StartsWith("https://", StringComparison.OrdinalIgnoreCase);
            }

            var core = browser.CoreWebView2;
            var key = Guid.NewGuid().ToString("N");
            using var reader = new StreamReader(typeof(Market).Assembly.GetManifestResourceStream("ExileDesk.trade.js")!);
            var code = reader.ReadToEnd();
            var args = JsonSerializer.Serialize(new { league, body, key });
            async void Submit(object? sender, CoreWebView2NavigationCompletedEventArgs e)
            {
                if (pending == null || submitted) return;
                if (!e.IsSuccess) {
                    if (e.WebErrorStatus != CoreWebView2WebErrorStatus.OperationCanceled) pending.TrySetException(new InvalidOperationException("无法连接腾讯市集，请检查网络或使用网页市集。"));
                    return;
                }
                if (!IsTrade(core.Source)) return;
                submitted = true;
                next = DateTime.UtcNow.AddSeconds(5);
                try {
                    await core.ExecuteScriptAsync($$"""
                        (() => {
                          if (location.origin !== 'https://poe.game.qq.com' || !location.pathname.startsWith('/trade2')) return;
                          {{code}}
                          const {league, body, key} = {{args}};
                          findListings(league, body).catch(e => ({error:e.message})).then(result => window.chrome.webview.postMessage({key,result}));
                        })()
                        """);
                } catch (Exception) {
                    pending?.TrySetException(new InvalidOperationException("市集窗口已离开查询页，请重试。"));
                }
            }

            void Receive(object? sender, CoreWebView2WebMessageReceivedEventArgs e)
            {
                if (pending == null || !IsTrade(e.Source) || e.WebMessageAsJson.Length > 10000) return;
                using var doc = JsonDocument.Parse(e.WebMessageAsJson);
                var root = doc.RootElement;
                if (root.ValueKind == JsonValueKind.Object && root.TryGetProperty("key", out var k) && k.ToString() == key && root.TryGetProperty("result", out var result)) pending.TrySetResult(result.Clone());
            }

            core.NavigationCompleted += Submit;
            core.WebMessageReceived += Receive;
            try {
                window.Show();
                window.Activate();
                core.Navigate(Site);
                var result = await pending.Task.WaitAsync(TimeSpan.FromMinutes(3));
                if (result.TryGetProperty("cooldown", out var delay)) next = DateTime.UtcNow.AddSeconds(Math.Clamp(delay.GetDouble(), 5, 86400));
                return result;
            } finally {
                core.NavigationCompleted -= Submit;
                core.WebMessageReceived -= Receive;
            }
        } catch (TimeoutException) {
            throw new InvalidOperationException("登录或查询超时，请重新查价。");
        } finally {
            pending = null;
            if (!window.IsDisposed) window.Hide();
        }
    }

    static bool IsTrade(string url) => Uri.TryCreate(url, UriKind.Absolute, out var uri) && uri.Scheme == "https" && uri.Host == "poe.game.qq.com" && uri.IsDefaultPort && (uri.AbsolutePath == "/trade2" || uri.AbsolutePath.StartsWith("/trade2/"));

    public void Dispose()
    {
        pending?.TrySetCanceled();
        window.Dispose();
        browser.Dispose();
    }
}
