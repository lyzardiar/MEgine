# task_3ea1b76f｜2D 折线 Scene 编号与插入提示

依据 [Scene 交互规格 05a、05b](../designs/line-renderer-2d-ue.md)。视觉走查 task_924108f5 的记录见提交 `7f659dc45a6801e414c083742738263ff9eecc19`，对应冻结候选 `02e4d92`。该次走查确认普通点缺少编号，红线与粉色插入提示的对比约为 1.07:1。

## 改动

- `crates/me-editor/src/inspector_line_renderer_2d/scene.rs` 为可见折点布局零基编号。优先给选中点、悬停点分配位置，其余按作者点序摆放。候选位置避让手柄、插入标记及已摆放编号。
- 同一覆盖层以亮色和深色衬线标注命中的目标段，段上为菱形和独立加号留出间隙。几何命中与插入沿用现有输入和作者事务路径。
- `crates/me-editor/src/inspector_line_renderer_2d/replay.rs` 扩展原红线的离屏回放，检查双向点选、重合点选中编号优先、Shift 点优先、提示撤下、插入点序和事务数。

## 复现与证据路径

冻结候选原帧位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_4ec9bd36/retest-02e4d92/editor/authoring/`。原始 `05a-scene_select.png` SHA-256 为 `891858d45f6fe662fb96926a01825e57471f9c6e3511c98c0118a622e75c7e53`，`05b-insert_hint.png` 为 `2857cbab89bc3b878a6803d8bf4798515ce6e9f986b0d91763aa4c1de7ff68be`。上游无头回放退出 0。

从仓库根目录执行，使用主工作区共享 `target/`。任务证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_3ea1b76f/`。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_3ea1b76f'
cargo build --locked --offline -p me-editor --bin me-editor --message-format=short
& (Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe') --nographics --verify-line-renderer-2d "$out/editor"
python -B "$out/probe.py"
```

## 实测结果

| 检查 | 退出码 | 结果 |
| --- | --- | --- |
| 单包 Debug 构建 | 0 | 受管 Cargo 复用共享缓存，编译阶段 3 分 02 秒。Editor SHA-256 为 `d37afaa9abb6c474f3225d03eb528e579677681438a684738613c2e3e463dbd6`。 |
| Editor 无头折线回放 | 0 | Vulkan / AMD Radeon RX 6800 XT，65 项通过。其中 LR-05 为 30 项。 |
| 原帧像素探针 | 0 | 05a 的普通 `#0`、`#2` 在标签区域的亮色前景像素分别由 0 变为 22、21。六点重合时保留四个互不重叠的编号，选中 `#5` 占用优先位置。05b 的目标段两侧、菱形四边、加号四臂均命中探针，菱形内部仍可见红线。 |
| `git diff --cached --check` | 0 | 暂存差异检查通过。 |

- 05a 双向点选各新增 0 条事务，点表保持 `[(-4,0),(0,0),(0,4)]`。05b 的 Shift 点命中、移出范围及松开 Shift 均未改动点表。距目标段 4 逻辑像素执行 Shift 单击时，插入点吸附到 `(-2,0)`，读回为 `(-1.9999998807907104,0)`。点序为 `[A,(-2,0),B,C]`，选中 `#1`，撤销深度由 0 变 1，重做深度为 0。
- 目标段实测浅黄 RGB `(230,217,140)`、深色衬线 `(18,18,17)`、红底 `(255,0,0)`。浅黄与衬线为 13.09:1，红底与衬线为 4.69:1，浅黄与红底为 2.79:1。首次探针以浅黄对红底 3:1 为门槛，退出 1，保存在 `probe-direct-red.log` 与 `probe-direct-red.exit`。最终探针检查画面中的两条衬线边界各达到 3:1，并保留浅黄对红底的实测值。
- 原始 `editor/report.json` SHA-256 为 `47236d6facb196d888555845aabfc835a05ebe9b6be34edfe5a261c2c748e610`。`probe.py` SHA-256 为 `7edd9ed077ebb62ed2925d9225fda63409911dd2190526966c56fc665959fe5c`，`probe.log` 为 `8e3b15ce2e28b02e5e39c25d9c1038e1d78b93921586064ec2a301bdc5ef439d`。三个最终退出码分别保存在 `build.exit`、`editor.exit`、`probe.exit`。

原帧均位于任务证据根目录的 `editor/authoring/` 下，尺寸为 1440×1080。

| 原帧 | SHA-256 |
| --- | --- |
| `05a-scene_select.png` | `c5d3f4623f99fdd9dd2dedea0b75883f058e25e7eb97e67c783f186d6d659d4d` |
| `05a-inspector_select.png` | `011bb5e4fa060678d7a534f6f1d6bda7ece442a1ad5649504f2b0835a8be9129` |
| `05a-crowded_selected_priority.png` | `f58341ad41093f978ed8ec04a22962345c052f085caa41c1cdf5444e84840bcd` |
| `05b-insert_hint.png` | `5f759c1fdc0e5281eb500562839180ca0a8662d58319f0170935e53ae0c7b0a5` |
| `05b-inserted.png` | `4780ebf4055f61f227d7ab184b5f5dc36eeb1ac0363264f59bc412a342d06862` |

待批次使用同一集成候选复核两态原帧，并覆盖受影响的 Scene 显示与 Game 隔离。密集布局可省略部分普通编号，作者点仍可在 Inspector 逐行选中。
