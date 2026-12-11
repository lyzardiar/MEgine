# task_fbb14431 · Frame Debugger 像素历史操作走查

指定 Windows Debug Editor 的 Vulkan 离屏回放退出 0，回放断言失败 0。FPH-U01～U06 均有实测证据，完整验收仍有下表所列覆盖缺口。本单仅更新走查记录。

## 候选与范围

- 源码 `dfa4efdec4dbd127c5bcf06db10eafd1e1945307`，源码树 `4e6a956011ddee5b4c28fa78fb7e85773a16b195`，配置 `dev`，目标 `x86_64-pc-windows-msvc`。
- Editor `G:/work/github/MEgine/tmp/shared-debug-candidates/dfa4efd/me-editor.exe`，SHA-256 `9a92e152e4406fec9f16d81b2b4bf02badc1c911abaa53b4da46ac8075893208`。同目录 `candidate.json` SHA-256 `bae3fb2d9804150d16735fb0f8997b5660a364b3c451ad0fde32a2c42d7e17b5`。两项均与 QA 记录一致。 [QA 共享回放记录](task_00f6f183.md)
- 按 UE 规格第 5 节逐例核对。检查 `crates/me-editor/src/headless_frame_debugger/pixel_history.rs`、`crates/me-editor/src/frame_debugger_pixel_history_tests.rs`、`crates/me-editor/src/frame_debugger_pixel_history.rs`、`crates/me-editor/src/frame_debugger_pixel_panel.rs`、`crates/me-editor/src/frame_debugger_panel.rs` 及 `crates/me-render/src/frame_debugger/pixel_history_tests.rs` 的断言和实现。上述源码与候选对应路径无差异。 [UE 规格](../designs/frame-debugger-pixel-history-ue.md#5-实现后无头验收)

## 逐例结果

表内 RON 位于证据目录的 `pixel-history/`。补充单测复用 QA 最终日志。

| 用例 | 本轮离屏实测 | 补充单测与剩余操作 | 证据 |
| --- | --- | --- | --- |
| FPH-U01 拾取坐标 | 几何夹具通过 `(155,65) → (5,1)`、右边界、下边界、留白、裁外、1.5 倍 DPI 和 1:1 平移。Canvas 实际点击得到 `(649,212)`。主键拖拽和中键平移均未提交选点。键盘确认同一点复用请求 1。GPU 的 `3×2`、`5×3` 行分别采样 `(2,0)`、`(3,0)`。 | 未执行完整预览输入路由下的 DPI、Fit、1:1 实际切换，以及各边界、留白和裁外点击计数。 | `pixel_history_coordinates.ron`、`canvas_pixel_pick.ron`、`gpu_fixtures.ron` |
| FPH-U02 新旧捕获 | 新帧显示空历史提示。重捕获当帧清空并回到 Image。捕获／请求从 `1/1` 更新为 `2/2`，清屏 RGBA 从 `(20,26,38,255)` 变为 `(0,255,0,255)`。在新结果到达前后均注入旧回调，旧结果均未发布。 | 单测覆盖等待、回读中、在途换点和退出冻结。未执行 Depth、Color0 缺图、目标身份缺失、零行文案，切视口与已有结果换点后的即时清理，以及曝光、缩放、步进前后的完整状态和复制计数。 | `canvas_pixel_history.ron`、`recaptured_pixel_history.ron`、`../stdout.log` |
| FPH-U03 颜色与不可读行 | GPU 通过透明黑 `(0,0,0,0)`、BGRA 重排、sRGB `(188,137,0,64)`、浮点 `(-2,0.25,4,0.5)` 和 binary16 `C000/3400/4400/3800`。故障注入保留预先不可读原因，原可读行转为 `ReadbackFailed`。历史页检查了无效附件和丢弃文案。 | 300 px 单测逐行核对八种原因及跳转，覆盖透明黑和 `NaN/+Inf/-Inf` 文本。未在离屏会话检查全不可读摘要、逐行占位和元数据，以及展开后的 sRGB 线性值、binary16 位和状态码。 | `gpu_fixtures.ron`、`../stdout.log` |
| FPH-U04 Pass 跳转 | Canvas 第一步查询仍返回三个 Pass。点击历史行定位 `S0/P1` 的末 Draw（事件 1），揭示被搜索隐藏的目标，搜索与请求 1 保留。夹具 A 保留跨 Submit 顺序，从列表排除独立目标 `S0/P3`。 | 单测覆盖折叠 Submit/Pass 展开、同名无事件 Pass 精确定位且保留步进、搜索和阶段筛选、列表焦点及选点。未在同一离屏会话串联夹具 A 跨 Submit 跳转和前后颜色、复制计数对照。 | `canvas_pixel_history.ron`、`gpu_fixtures.ron`、`../stdout.log` |
| FPH-U05 窄栏 | 面板 `860/620/619/560/559/300 px` 的事件树与历史未重叠。`620/619 px` 对应历史栏 `400/399 px`。300 px 切换 Preview/Graph/State 保留请求，End 滚到第 132 行且末行位于栏内。宽栏通过 Tab、方向键和 Enter 拾取。 | 单测覆盖 300 px 列表焦点和末行边界，夹具含超长 Pass 名。未在 300 px 串联全键盘拾取和跳转，未核对长名称全文、原因换行和控件命中。 | `pixel_history_layouts.ron`、`pixel_history_budget_layout.ron`、`../stdout.log` |
| FPH-U06 回读预算 | 132 行保留两条 `Discarded`，最后两条原可读行标记 `BudgetExceeded`。实测一次回放、128 次单纹素复制、32768 字节、一次映射。同点复用请求 1。普通 Canvas 查询为 3 次复制、768 字节。 | 单测覆盖在途连续换点只提交最后一点。未对真实 GPU 在途批次注入两次换点，也未独立采集同点复选前后的复制差值。 | `gpu_fixtures.ron`、`canvas_pixel_history.ron`、`pixel_history_budget_layout.ron`、`../stdout.log` |

## 执行与证据

在任务工作树根目录执行，复跑时使用新输出目录。

```powershell
$env:VK_LOADER_DEBUG = 'all'
& 'G:/work/github/MEgine/tmp/shared-debug-candidates/dfa4efd/me-editor.exe' --nographics --verify-frame-debugger-pixel-history 'tmp/docs-artifacts/task_fbb14431/replay/pixel-history'
```

| 检查 | 实际结果 |
| --- | --- |
| 指定候选后台离屏回放 | 退出 0。Vulkan 选用 AMD Radeon RX 6800 XT 和 `amdvlk64.dll`。七份 RON 的 SHA-256 与 QA 原始证据逐份一致。 |
| QA 定向单测 `cargo test -q -p me-editor frame_debugger_pixel_history` | 复核 QA 最终日志，退出 0，3 项通过、0 项失败、415 项由筛选排除。日志 SHA-256 `2d7041d24e487cc6687c56b24967f69cc7854a2e75630c1351e23927fe9a36ba`。 |
| `git diff --cached --check` 与 `git diff --cached --name-status -- docs` | 退出 0。暂存区只包含本任务 Markdown 记录。 |

- 本轮证据 `G:/work/github/MEgine/tmp/docs-artifacts/task_fbb14431/integrated-vulkan-20261212-022713-680/`。 `run.json` SHA-256 `aff8ed228b83ed3a1c823c4d423c4a013494062807c29c2ec3f5a611f956a550`。清单所列文件已逐项校验。
- QA 原始回放 `G:/work/github/MEgine/tmp/docs-artifacts/task_00f6f183/integrated-vulkan-20261212-015500-562/`。 `run.json` SHA-256 `495268b4c075f2ae0d245a923de1f017148278b856eb3272122057cd8ecb069c`。定向单测日志在上一级 `editor-tests-final.log`。
- 剩余操作可在 `crates/me-editor/src/headless_frame_debugger/pixel_history.rs` 补齐离屏输入、详情、状态和 GPU 在途断言。主要待确认风险为 DPI 切换后的命中、300 px 全键盘操作和真实回读重叠时的最新点发布。
