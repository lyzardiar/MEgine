# task_00ffd9f4 · Frame Debugger 冻结帧像素采样与面板接线

## 变更与验证范围

- `crates/me-render/src/frame_debugger.rs` 和 `crates/me-render/src/frame_debugger/pixel_history.rs` 接入捕获内的逻辑颜色目标、Pass 结束采样、格式解码和异步回读。帧内读取预算为 128 个纹素、32 KiB、一次映射。采样在实际 Pass 写回后编码，绘制步进和预览滤镜共用同一份历史。
- `crates/me-editor/src/frame_debugger_pixel_history.rs`、`frame_debugger_pixel_panel.rs` 及 Frame Debugger 输入、预览和事件树接线提供 Color0 拾取、历史列表和 Pass 定位。新捕获或退出冻结时清空选择。结果发布校验捕获及请求标识。等待 GPU 批次时保留最新待采样点。
- `crates/me-render/src/frame_debugger/pixel_history_tests.rs`、`crates/me-editor/src/frame_debugger_pixel_history_tests.rs` 和 `crates/me-editor/src/headless_frame_debugger/pixel_history.rs` 覆盖 FPH、FPH-U 及实际 Canvas 捕获接线。按 `docs/designs/frame-debugger-pixel-history.md` 与 `docs/designs/frame-debugger-pixel-history-ue.md` 验证。

## 本次快速检查

| 命令 | 实际结果 |
| --- | --- |
| `git diff 11f4245 --check` | 退出 0。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout @(git diff --name-only 11f4245 -- '*.rs')` | PowerShell 下检查 32 个 Rust 文件，退出 0。输出只用于解析检查。 |
| `cargo check -p me-editor --tests --message-format=short` | 候选 `e88cc4d` 退出 1，发现合成参数变量名和 wgpu 映射返回值的类型错误。两处均已修正。 |
| `cargo test -q -p me-editor frame_debugger_pixel_history` | 候选 `e719267` 编译退出 101，已修正目标 ID 类型和测试构造字段。候选 `d4425f7` 运行 3 项，旧回调丢弃通过，Pass 定位和窄栏断言失败，退出 101。已补上测试树根节点，进入复跑队列。 |
| `cargo run -q -p me-editor --message-format=short -- --nographics --verify-frame-debugger tmp/docs-artifacts/task_00ffd9f4/regression` | `d4425f7` 启动时主线程栈溢出，退出 `-1073741571`。迁到 8 MiB 工作线程后，`bf61ce4` 的既有 Canvas、PBR、RenderGraph 和捕获生命周期断言通过。新增夹具通过 GPU 取样及 Canvas 点选断言，随后因夹具追加旧筛选文本触发 `FPH-U04`，退出 1。已修正夹具的筛选初始化。 |
| `cargo run -q -p me-editor --message-format=short -- --nographics --verify-frame-debugger-pixel-history tmp/docs-artifacts/task_00ffd9f4/no-timestamps --no-gpu-timestamps` | 候选 `d4425f7` 构建退出 101。共享缓存裁剪后依赖输出目录缺失（系统错误 3）。已加入复跑队列。 |

## 证据与待批次验证

- 本地产物目录为 `tmp/docs-artifacts/task_00ffd9f4/`，记录捕获与请求 ID、每行状态和原始颜色、布局矩形及实际读回次数。运行报告和离屏快照留在该目录。
- `regression/pixel-history/gpu_fixtures.ron` 记录 7 组通过的 GPU 夹具。压力用例实测 128 次复制、32768 字节、一次映射。采样报告 SHA-256 为 `4259bf7ab2ed65e8178468c181aefb3c129cf0010ec7138055f557133f812ea9`。
- 现有相机栈和 RenderTexture 跨包场景随 QA 批次验证。没有请求发布构建。
