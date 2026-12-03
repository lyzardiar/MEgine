# task_08bd1def · 2D 拖尾双端运行证据

## 合流范围

平台已将 TR-01／02 的 `b71da2ac8171c0a05b4b04ecea2dcabe34f1a2d9` 和 TR-08 的 `5b88a2f`、`633ee27abeeeee7c52feaf91a86d33478462e182` 合入。合流源码 `f337e74d333d610be9d079f138262885c77ddd21`。按 `docs/designs/trail-renderer-2d.md` §4 审查共享报告与两端接线。

- `crates/me-scene/src/trail_evidence.rs` 在固定步采样后读取实际子实体 `LocalTransform` 和 `Time.frame_count`。TR-02 三案从实际渲染抽取网格保存原始三角形、入边和出边截面、连接三角形数。
- `crates/me-scene/src/trail_legacy_evidence.rs` 和 `crates/me-scene/src/lib.rs` 校验冻结收据、加载旧档、核对所有归档记录和 ECS 实例缺省值，并以 `SceneRecordId` 对齐实际 Draw 后逐像素比较。失败检查写入报告并返回错误。
- `crates/me-editor/src/headless_frame_debugger.rs`、`crates/me-editor/src/headless_frame_debugger/camera_stack_probe.rs`、`crates/me-editor/src/headless_trail_renderer_2d.rs`、`crates/me-editor/src/headless_trail_renderer_2d/authoring.rs`、`crates/me-player/src/trail_evidence.rs` 接入两端各自的正常加载、无头 Game 捕获与报告写出。`scripts/capture-trail-legacy-baseline.py` 负责旧基线采集和指纹收据。

## 给 task_150863af 的比较器映射

输入报告路径 | 比较器路径或判定
--- | ---
`TR-01.parent.checks.child_local_xy` | 与 `steps` 同序，四个 `LocalTransform` 的局部 XY 均应为 `(0,0)`，世界采样仍按 TR-01 核验。
`TR-01.multi_step` | `TR-01.same_frame`；`checks.render_frame_ids` 应满足 `s0 ≤ s1 < s2 = s3`，后两步世界坐标分别为 `(4,0)` 和 `(8,0)`。
`TR-02.reversal` | `TR-02.reverse`；`TR-02`、`TR-02.acute` 保留原名。
上述 TR-02 三案的 `checks.join` | 从 `triangles[0][2]`、`triangles[1][1]` 重算 `incoming`，从 `triangles[2][0]`、`triangles[2][1]` 重算 `outgoing`。原始世界 XY 顶点应全部有限。直角截面为 `(2,2)/(6,-2)`，锐角共用截面且偏移距 B≤4，近反向两条边各自封口，四个三角形均属于两条边且无连接三角形。
`steps[].strips[].id` | 直接读取非负整数段 ID。存活段沿用原 ID，断段或空后重新播种分配新 ID。
`TR-06.frames.s3`、`TR-06.disabled_group.frames.s3`、`TR-06.same_entity.frames.s3` | `TR-06.frames.group_enabled`、`group_disabled`、`same_key`。
`TR-07.frames.s3`、`last_after_live_change`、`live_after_release` | `TR-07.frames.live`、`last_after_mutation`、`unfrozen`。
TR-01～07 及 Editor 作者回放帧 `draws[].sources[]` | `object → id`（`3 → trail`、`4 → blue`、`5 → yellow`、`6 → green`；同实体同键的两个来源都为 `3`，以来源类型区分），`type → kind`。`sort_path[].key` 前两项转成 `[层名, 层内顺序]`，层名查 `SORTING_LAYERS_2D`，本夹具 `100 → Gameplay`、`200 → Foreground`。`geometry_range` 为半开区间，直接读取；事件及来源按原顺序比较。
`TR-08.frames.{legacy_ron,legacy_binary}_{baseline,loaded}` | 已使用比较器帧名和 `id`／`kind`／`sort_path`／`geometry_range`。分别核对同宿主两帧的像素、探针及实际编码 Draw。旧 RON 顺序为 `21/LegacyGreen`，v40 为 `21/Viewport → 22/Content`。
`TR-08.checks.{legacy_ron,legacy_binary}` | `evidence.baseline_git_sha` 为基线源码，`baseline_sha256` 为对应宿主 EXE 指纹；核验 `scene`、`scene_sha256`、`trail: null`，以及 RON／v40 的 2／12 条 `decoded_entities` 和 `instantiated_ids`。原始 Draw 收据引用和冻结／候选句柄映射随报告输出。

当前比较器仍需按映射适配并独立复算 TR-02 的 `triangles`。原 task_150863af 的失败回执保留在共享根目录的 `tmp/docs-artifacts/trail-renderer-2d/verdict.json`，SHA-256 为 `05f51afdfe61ab06172cb112e9a78c91c68b19ef49a05e4891c0a8f2c1817e0e`。

## 冻结基线与实测

源码 `2b666cd50edcb3415fdb61a2ae74531ac65c7ecf`，源码树 `759a9c4bc202c316f511cc2d5370f452dd3f1eef`。冻结目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/0bdbe0e/`，`candidate.json` SHA-256 `a4b41f604a84348a926410dc012611239448666341057068041ee8797cba24d6`。Editor EXE SHA-256 `2c3c29538f71b7a6adaf21ebf2e8730801b97aaf7624a09a96eb572537095933`，Player EXE SHA-256 `869a746e2403ee686ad5f551afb1595d348267db61515b6d97c3928f61857df3`。

场景 | SHA-256
--- | ---
`assets/sprite-mask-2d/assets/scenes/Legacy.mscene.ron` | `f4509e7b43c533cec6c69acc340bf764951180a5fed55187eb61551fd36f5d54`
`assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin` | `721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f`

```powershell
$root = 'G:/work/github/MEgine'
$baseline = "$root/tmp/docs-artifacts/trail-renderer-2d/subtask_b86111fa/baseline"
python scripts/capture-trail-legacy-baseline.py "$root/tmp/shared-release-candidates/0bdbe0e" $baseline
```

采集脚本及四次无头运行实测退出 `0`。完整命令、退出码、实际 Draw 与色靶保存在 `$baseline/{editor,player}/{legacy_ron,legacy_binary}/` 的 `command.json`、`report.ron`、`game.png`，另有 `preview.png`、`capture.log`。逐文件指纹见 [TR-08 子任务记录](subtask_b86111fa.md)。本轮重算四份收据的 EXE、场景、RON 和 PNG 指纹，并用 Pillow 解码核对每案双端实时图与两份预览。每案四张 `128×96` 色靶的最大 RGBA 通道差均为 `0`，校验退出 `0`。四份原始 RON 各有一个编码 Draw，逐项核对其来源种类、句柄与冻结绑定，源顺序为 RON 的一个 Sprite 及 v40 的两个 Solid。

## 合流快检与候选复验

- `git merge-base --is-ancestor` 分别确认两份子任务交付提交位于合流 `HEAD` 之前，基线源码位于拖尾首次实现的父提交之前，三条均退出 `0`。
- `python scripts/test-verify-trail-renderer-2d.py` 退出 `0`，原比较器 15 项合成测试通过。
- 子任务的 `me-scene` 快检退出 `0`。本轮在受管队列复用共享缓存，`cargo check --locked --offline -q -p me-player --message-format=short` 与 `cargo check --locked --offline -q -p me-editor --message-format=short` 均退出 `0`。输出只有已有未用函数、常量和字段警告。
- `git diff --cached --check` 退出 `0`，暂存文档仅本任务记录。提交钩子的架构及资产 sidecar 检查通过，未添加临时产物。

QA 在同一集成提交上冻结候选双端。从仓库根目录执行下列命令，记录实际源码 SHA、双 EXE 的 SHA-256 和三个命令的退出码。使用新的输出目录保留原失败回执。全量候选构建、候选双端运行与独立比较器复验纳入 task_150863af 验证批次。

```powershell
$root = 'G:/work/github/MEgine'
$baseline = "$root/tmp/docs-artifacts/trail-renderer-2d/subtask_b86111fa/baseline"
$out = "$root/tmp/docs-artifacts/trail-renderer-2d/task_08bd1def"
$candidate = "$root/tmp/shared-release-candidates/<集成提交短SHA>"
& "$candidate/me-editor.exe" --verify-trail-renderer-2d "$out/editor" --trail-legacy-baseline $baseline
& "$candidate/me-player.exe" --verify-trail-renderer-2d "$out/player" --trail-legacy-baseline $baseline
python scripts/verify-trail-renderer-2d.py --editor "$out/editor/report.json" --player "$out/player/report.json" --output "$out/verdict.json"
```
