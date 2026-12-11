# task_fbb14431 · Frame Debugger 像素历史操作走查

## 版本与证据

- 集成源码为 `dfa4efdec4dbd127c5bcf06db10eafd1e1945307`。从平台分配的任务工作树核对 `docs/designs/frame-debugger-pixel-history-ue.md` 第 5 节的 FPH-U01 至 FPH-U06。
- 上游 QA 的运行记录对应 `b5af0a774edc3d34097d5b25c510c220e362d967`，Editor SHA-256 为 `848231cfc0abb02a6ee6442ebe48668dc6102a3379ea330c3188e9a64f775b2e`。归档列出 `tmp/docs-artifacts/task_00ffd9f4/regression-verified/pixel-history/` 和 `tmp/docs-artifacts/task_00ffd9f4/no-timestamps/`，当前环境未找到这两份原始产物。共享 Debug Editor 的 SHA-256 为 `7fe302d9b35d7b0630f0d796251877f98fd1d36a94799060fbf4be5229d09018`，其依赖清单指向另一任务的工作树。现有冻结候选中未找到与集成提交匹配的 QA 清单。 [上游验证记录](task_00ffd9f4.md)
- 源码检查范围为 `crates/me-editor/src/headless_frame_debugger/pixel_history.rs`、`frame_debugger_pixel_history_tests.rs`、`frame_debugger_pixel_history.rs`、`frame_debugger_pixel_panel.rs`、`frame_debugger_panel.rs`、`frame_debugger_view.rs`、`frame_debugger_input.rs`、`frame_debugger_actions.rs`、`frame_debugger_tree.rs` 和 `crates/me-render/src/frame_debugger/pixel_history_tests.rs`。本单仅提交走查记录。

## 逐例核对

下表列出当前集成源码中的断言及缺口。颜色与计数是夹具断言值。集成 Editor 离屏验收仍需匹配候选。

| 用例 | 可核对的断言 | 仍需补齐的集成动作 |
| --- | --- | --- |
| FPH-U01 · 拾取坐标 | 几何夹具断言 `(155,65) → (5,1)`，覆盖右下边界、留白、裁外、1.5 倍 DPI 和 1:1 平移。Canvas 输入覆盖主键拖拽与中键平移不选点，以及键盘确认同点复用。GPU 夹具断言 `3×2 → (2,0)`、`5×3 → (3,0)`。 | 通过真实预览输入路由切换 DPI、Fit 和 1:1。对右下边界、留白和裁外发送点击并核对请求计数。 |
| FPH-U02 · 新旧捕获 | Canvas 断言新冻结帧空提示、重捕获立即清空、旧回调在新结果之前和之后均被拒绝。清屏对照断言为 `(20,26,38,255)` 和 `(0,255,0,255)`，各通道容差 1。单测覆盖等待、回读中、退出冻结和换点回调。 | 补 Depth、Color0 缺图、目标身份缺失、零行提示的 UI 断言。补切视口即时清空、已有结果换点即时消失，以及曝光、缩放和步进前后的选点、历史与复制计数。 |
| FPH-U03 · 颜色和不可读行 | GPU 夹具包含透明黑 `(0,0,0,0)`、BGRA 重排、sRGB `(188,137,0,64)`、浮点 `(-2,0.25,4,0.5)` 和 binary16 位 `C000/3400/4400/3800`。失败注入核对仅原本可读行转为 `ReadbackFailed`。300 px 单测注入八种原因及浮点非有限文本。 | 在离屏历史页核对全不可读提示、各行占位及元数据。展开 sRGB 与浮点详情，核对线性数值、原始位和状态码。 |
| FPH-U04 · Pass 跳转 | Canvas 注入隐藏目标的搜索，定位到目标 Pass 末事件并验证搜索与请求 ID 保留。单测覆盖折叠 Submit/Pass、跨 Submit 同名无事件 Pass、阶段筛选与焦点保留。GPU 夹具排除另一目标的 `S0/P3`。 | 将夹具 A 的后续步、不同 Submit、独立目标和事件树跳转串在同一次离屏会话。记录最后 Draw、焦点、选点、颜色与跳转前后复制计数。 |
| FPH-U05 · 窄栏 | 离屏入口枚举面板宽 `860/620/619/560/559/300 px`，其中 `620/619` 对应历史栏 `400/399 px`。断言树与历史无重叠、末行矩形不超宽、300 px 切换 Preview/Graph/State 后请求 ID 保留。300 px 单测创建超长 Pass 名并滚动到第 132 行。 | 在窄栏走完整的 Tab、方向键、Enter 拾取与跳转。断言长名称全文、长原因换行和控件命中。 |
| FPH-U06 · 读回预算 | GPU 夹具断言全 132 行，保留两行 `Discarded`，仅最后两个可读候选标记 `BudgetExceeded`。预算断言为一次回放、128 次复制、32768 字节、一次映射。离屏入口检查预算提示和重复选点请求 ID。单测模拟在途状态与连续换点。 | 在实际 GPU 批次在途时注入两次换点，记录第二批只处理最后一点，并核对重复点新增复制为零。 |

## 执行与复验

| 命令 | 结果 |
| --- | --- |
| `git diff --cached --check` | 退出 0。暂存区仅包含本任务记录。 |
| `cargo test -q -p me-editor frame_debugger_pixel_history` | 已进入受管队列。日志位于 `tmp/docs-artifacts/task_fbb14431/editor-tests.log`。 |

共享验证单需提供从 `dfa4efdec4dbd127c5bcf06db10eafd1e1945307` 构建的 `me-editor` QA 候选和 SHA-256。使用 Windows Debug Editor、离屏 Vulkan，按下列命令执行定向入口，保留实际适配器、退出码和生成的 RON。定向入口调用完整 Frame Debugger 回归中相同的像素历史验证函数。

```powershell
& $qaEditor --nographics --verify-frame-debugger-pixel-history tmp/docs-artifacts/task_fbb14431/integrated-vulkan
```

预期产物为 `pixel_history_coordinates.ron`、`gpu_fixtures.ron`、`canvas_pixel_pick.ron`、`canvas_pixel_history.ron`、`recaptured_pixel_history.ron`、`pixel_history_layouts.ron` 和 `pixel_history_budget_layout.ron`。用例表中超出现有断言的操作需补到离屏验证入口。单一入口退出 0 时，仍需按表核对每个用例的完整覆盖。
