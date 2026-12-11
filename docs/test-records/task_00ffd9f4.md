# task_00ffd9f4 · Frame Debugger 冻结帧像素采样与面板接线

## 变更与验证范围

- `crates/me-render/src/frame_debugger.rs` 和 `crates/me-render/src/frame_debugger/pixel_history.rs` 接入捕获内的逻辑颜色目标、Pass 结束采样、格式解码和异步回读。帧内读取预算为 128 个纹素、32 KiB、一次映射。采样在实际 Pass 写回后编码，绘制步进和预览滤镜共用同一份历史。
- `crates/me-editor/src/frame_debugger_pixel_history.rs`、`frame_debugger_pixel_panel.rs` 及 Frame Debugger 输入、预览和事件树接线提供 Color0 拾取、历史列表和 Pass 定位。新捕获或退出冻结时清空选择。结果发布校验捕获及请求标识。等待 GPU 批次时保留最新待采样点。
- `crates/me-render/src/frame_debugger/pixel_history_tests.rs`、`crates/me-editor/src/frame_debugger_pixel_history_tests.rs` 和 `crates/me-editor/src/headless_frame_debugger/pixel_history.rs` 覆盖 FPH、FPH-U 及实际 Canvas 捕获接线。按 `docs/designs/frame-debugger-pixel-history.md` 与 `docs/designs/frame-debugger-pixel-history-ue.md` 验证。

## 实测结果

验证代码版本为 `b5af0a774edc3d34097d5b25c510c220e362d967`。运行命令在仓库根目录执行。

| 命令 | 实际结果 |
| --- | --- |
| `git diff 11f4245 --check` | 退出 0。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout @(git diff --name-only 11f4245 -- '*.rs')` | PowerShell 下检查 32 个 Rust 文件，退出 0。输出只用于解析检查。 |
| `python scripts/check-arch.py` | 提交钩子退出 0。检查 26 个 crate，56 条软上限警告。 |
| `cargo test -q -p me-editor frame_debugger_pixel_history` | 退出 0。3 项通过，0 项失败。覆盖旧回调与最新排队点、同名 Pass 精确定位与无事件行、300 px 窄栏的 132 行滚动与状态文案。 |
| `cargo run -q -p me-editor --message-format=short -- --nographics --verify-frame-debugger-pixel-history tmp/docs-artifacts/task_00ffd9f4/no-timestamps --no-gpu-timestamps` | 退出 0。7 组 GPU 夹具、6 档布局、Canvas 回读和重捕获通过。 |
| `& (Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe') --nographics --verify-frame-debugger tmp/docs-artifacts/task_00ffd9f4/regression-verified` | 复用上一命令生成的二进制，退出 0。RX 6800 XT、Vulkan、启用时间戳。既有 Canvas、PBR、RenderGraph、捕获生命周期和新增像素历史断言通过。Canvas 和 PBR 末步最大通道差均为 0，混合 GameView 与实时画面逐像素一致。 |

早期候选的类型检查和定向测试曾退出 1 或 101。已修正变量名、wgpu 映射返回值、目标 ID 类型、测试构造字段和布局树根节点。Windows Debug 主线程栈溢出时退出 `-1073741571`，验收入口现使用 8 MiB 工作线程。共享缓存裁剪后的一次构建以系统错误 3、退出 101 结束。首次启动成功的回归因夹具追加旧筛选文本触发 `FPH-U04`，退出 1。修正筛选初始化后，通过表中的完整回归。

## 证据与待批次验证

- 本地产物位于 `tmp/docs-artifacts/task_00ffd9f4/`。`regression-verified/pixel-history/` 和 `no-timestamps/` 均记录捕获及请求 ID、每行状态和原始颜色、布局矩形及回读次数。`gpu_fixtures.ron` 两档 SHA-256 均为 `4259bf7ab2ed65e8178468c181aefb3c129cf0010ec7138055f557133f812ea9`。压力用例实测一次回放、128 次复制、32768 字节、一次异步映射。
- `regression-verified/event_order.ron` 的 SHA-256 为 `e19e09ffad22088338616fcfd0a91f343f75b0da99a86c5d3acbb56e70cf4aad`。两档 `pixel_history_layouts.ron` 的 SHA-256 均为 `c6986a819e0462b5c7f560d0e82a9f8cc87a59d5fb2983ca5a6dc1211c80e351`。完整回归前后验收二进制的 SHA-256 均为 `848231cfc0abb02a6ee6442ebe48668dc6102a3379ea330c3188e9a64f775b2e`。
- 自动执行策略拒绝递归删除本地生成的 `regression/project/` 和 `regression-verified/project/`。两个夹具副本留在临时目录。
- 现有相机栈和 RenderTexture 跨包场景随 QA 批次验证。
