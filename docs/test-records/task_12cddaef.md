# task_12cddaef · Animator 旧双状态双端取证

范围为 `docs/designs/animator-blend-2d.md` §5.2～5.4。双端探针实现及 Debug 二进制候选为 `9075f4a1733b305f2ab311de4ed449f1606310ff`。前三节记录首次恢复历史夹具时的验证，修正事件表的验收见末节。

- `assets/animator-blend-2d/` 恢复 BlendDual、BlendInterrupt、控制器、动画、图集、源贴图、历史真值及侧车。保留 `b3e8626` 中的资产 GUID、导入设置和事件表。
- `crates/me-editor/src/headless_anim2d_blend.rs` 经 `main.rs`、`headless_canvas.rs` 注册无头入口，复用 `headless_anim2d.rs` 与 `timeline_2d_actions{.rs,/preview.rs}` 的加载、离屏抓帧和固定步逻辑。现有 `--verify-animation-2d-editor` 入口继续注册。
- `crates/me-player/src/{args.rs,main.rs,headless_capture.rs,animator_step_events.rs}` 接入固定步事件和末帧 `AnimatorStep` 日志，同帧输出 `Animation2D` 姿态与图集采样。
- `scripts/verify-animator-blend-2d.py` 使用同一历史真值对账 Play、Preview、Player 共 18 个断点，并校验三场景 Stop 前后的作者姿态、脏标记及 Undo／Redo 有序事务 ID 和标签。

## 快速检查

| 命令 | 退出码与结果 |
| --- | --- |
| `git diff --exit-code b3e8626 HEAD -- assets/animator-blend-2d assets/sprite-canvas-animation` | `0`，两个目录与历史提交一致。另按 `git ls-files -- assets/animator-blend-2d` 核对 26 个文件，13 组资产与 `.meta` 全部配对。 |
| `python scripts/check-arch.py` | `0`，26 个 crate，45 条文件长度软限制提示。 |
| `npm run check:asset-meta` | `0`，门禁扫描 111 个支持资产，缺失、未跟踪及错误均为 0。恢复的 Animator 夹具另由历史目录比较和侧车计数覆盖。 |
| `python -B -c "import ast,pathlib; ast.parse(pathlib.Path('scripts/verify-animator-blend-2d.py').read_bytes())"`、`git diff --check` | 均为 `0`。 |
| `cargo build -p me-editor --message-format=short` | `0`，共享 `target/` 的单包 Debug 构建。 |
| `cargo build -p me-player --message-format=short` | `0`，共享 `target/` 的单包 Debug 构建。 |

## Editor 独立离屏检查

```powershell
$artifactDir = 'tmp/docs-artifacts/testing-batches/animator-blend-2d/9075f4a1733b-editor-smoke'
New-Item -ItemType Directory -Force $artifactDir | Out-Null
& "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --nographics --verify-animator-blend-2d "$artifactDir/editor" *> "$artifactDir/editor.log"
```

退出 `101`。三场景均加载并完成 Play、Preview 和 Stop，产生 36 张 320×180 离屏图。18 组 Play／Preview 的非边缘像素探针均在阈值内。BlendDual 和旧 Animator 的姿态真值断言通过，BlendInterrupt 的 Play 与 Preview 在 F52、F59、F65 同样偏离历史真值。三场景 Stop 均恢复作者姿态、脏标记和各含 1 条记录的 Undo／Redo，事务 ID 与标签逐项一致。

`editor/checks.json` SHA-256 为 `7933a789a4476cac864f8ed2d7b99baa802e18d3209c183e6b715816bdef7146`。`editor/stop.json` SHA-256 为 `1c5e07464f9dd8e88624ace49bc44c519cabefebb83becfaf97fcefc6da86b8a`。

| BlendInterrupt 断点 | Editor Play／Preview 实测 | §5.3 的历史真值 |
| --- | --- | --- |
| F52 | Dash，T1 权重 `0.4`，切片 `3` | Idle，T2 权重 `8/15`，切片 `1` |
| F59 | Dash，T1 权重 `13/15`，切片 `3` | Idle，T2 完成，切片 `1` |
| F65 | Dash，无活跃混合，切片 `3` | Charge，T0 权重 `1/30`，切片 `1` |

F45 已按规格启动 Dash→Idle。历史事件表到 F60 才复位 `GoCharge` 与 `GoDash`，回环期间仍为真的 Bool 先后触发 Charge 和 Dash。F70 硬切到 Cancel 并消费 `DoCancel`。请制作人派程序确认持续 Bool 与回环激励的契约，详见 `docs/test-records/subtask_375c156c.md` 和 `docs/test-records/subtask_0ea2bfda.md` 的对照输入。本单保留历史事件表用于 `task_0b25da5a` 实施前基线。

## 同候选双端离屏验证

```powershell
$candidate = '9075f4a1733b305f2ab311de4ed449f1606310ff'
python -B scripts/verify-animator-blend-2d.py --editor "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --player "$env:CARGO_TARGET_DIR/debug/me-player.exe" --candidate $candidate
```

- 驱动退出 `1`，118 项通过、0 项加载失败、9 项真值断言失败、1 项 Editor 非零退出。Player 18 次启动均退出 `0`。单项命令、退出码和日志路径记录在 `receipt.json` 的 `commands` 中。
- 18 个断点的 Player／Editor Play 姿态一致，最大绝对误差 `9.94e-9`。18 个断点各三组非边缘 sRGB 像素对照，最大通道差为 `0`。九项真值失败来自 BlendInterrupt F52、F59、F65 在 Play、Preview、Player 上的同一偏差，Editor 记录该偏差后退出 `101`。
- BlendDual F44 权重 `0.5`，切片交接到 `3`，Canvas 位置为 `(22, 30)`。BlendInterrupt F15 即时切片 `3`，Canvas X 保持 `60`，F70 切入 Cancel、无活跃混合且触发器已消费。旧 Animator F29／F30 从 Idle／切片 `7` 硬切至 Alert／切片 `19`。三个场景 Stop 校验通过。
- 本地产物根为 `tmp/docs-artifacts/testing-batches/animator-blend-2d/9075f4a1733b/`。`receipt.json` SHA-256 为 `c8c7a80f0bfcdf767767c36a2d3102f50edde8b21707b4c8e53e7270344a471a`，同目录存有双端日志、`editor/stop.json`、`editor/preview.json` 和各断点离屏图。
- 原始 F60 事件表可从 `git show 4c24a0c:assets/animator-blend-2d/truth.json` 读取。上述命令和结果对应当时的夹具输入。

## 回环事件修正验收

`assets/animator-blend-2d/truth.json` 仅将 `GoCharge=false` 与 `GoDash=false` 从 F60 移到 F46 前。F45 已启动 Dash→Idle，F46 撤销两个 Bool 以继续回环，F65 再显式设置 `GoCharge=true`，F70 触发 `DoCancel`。运行时 Bool 语义、规格真值、容差、原始报告及场景依赖均保留。逐字段对比 `b3e8626` 的真值 JSON 确认仅这两个 `frame` 字段变化。`git diff --exit-code b3e8626 -- assets/animator-blend-2d ':(exclude)assets/animator-blend-2d/truth.json' assets/sprite-canvas-animation` 退出 `0`，仍有完整的 13 组资产与侧车。`npm run check:asset-meta` 退出 `0`，门禁扫描 118 个受支持资产，缺失、未跟踪、错误均为 0。

工作树已同步至 `3a2e787` 后调整夹具。复用首轮 Debug 二进制，Editor 和 Player 的 SHA-256 均经首轮 `receipt.json` 核对。两轮运行的输入差异为事件表，用于直接比较 F60 和 F46 激励，最新主干的跨模块构建与回归仍按批次安排。

```powershell
$candidate = '9075f4a1733b305f2ab311de4ed449f1606310ff'
$out = 'tmp/docs-artifacts/testing-batches/animator-blend-2d/9075f4a1733b-f46'
python -B scripts/verify-animator-blend-2d.py --editor "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --player "$env:CARGO_TARGET_DIR/debug/me-player.exe" --candidate $candidate --out $out
```

驱动退出 `0`，127 项通过。Editor 退出 `0`，Player 18 次均退出 `0`。三种采样路径均通过下列断点，表中位置和权重按规格表示。

| BlendInterrupt 断点 | Play／Preview／Player 实测 |
| --- | --- |
| F52 | Idle，T2 权重 `8/15`，切片 `1`，Canvas `(28, 42)`。 |
| F59 | Idle，回环完成，切片 `1`，Canvas `(0, 0)`。 |
| F65 | Charge，T0 权重 `1/30`，切片 `1`，Canvas `(4, 0)`。 |
| F70 | Cancel，活跃混合清空，切片 `4`，Canvas `(-40, 0)`。三处 `queued=false`，Player 原始日志的 `DoCancel` 为 `Trigger(false)`。 |

全部断点的最大真值误差为 `4e-6`，Player／Editor Play 最大差为 `2.79e-8`，非边缘 sRGB 最大通道差为 `0`。三个场景 Stop 全部通过，`editor/stop.json` 的 SHA-256 仍为 `1c5e07464f9dd8e88624ace49bc44c519cabefebb83becfaf97fcefc6da86b8a`。

修正后的 `receipt.json` 位于 `$out`，SHA-256 为 `ce166d3866c147dfb565b6302e8be8dc37b39f579dffdaaab49af32556770094`，其中记录逐项命令、退出码和产物路径。交 `task_0b25da5a` 补实施前基线时附两轮报告，保留原始 F60 激励观测及 F46 修正后的通过证据。待批次执行 §5.4 的 Rust 模块测试和 Release 双端回归。
