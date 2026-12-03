# RectMask2D Softness 双端验收证据契约

使用 `crew-build -- python scripts/verify-canvas-rect-mask-softness.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/canvas-rect-mask-softness`。默认读取仓库的 `assets/canvas-rect-mask-softness/manifest.json` 和输出目录的 `softness-baseline/baseline.json`。`--manifest`、`--baseline` 可指定已有产物，`--candidate` 默认取当前 HEAD。需要 Python 3.11+ 与 Pillow。每次运行在 `softness-hosts/run-*/` 保留命令、日志、PNG 和 `report.json`。

## 夹具与宿主

共用夹具使用 `schema_version: 1` 和 `cases`。每例指定场景、目标尺寸、输入回放、裁剪链、投影和逐帧真值。两个宿主共用这份夹具与输入，分别输出 `frames.json`。驱动按 `case_id` 与 `frame` 对账，从 F0 开始核对每帧 PNG、裁剪、投影、实际点击、取消、滚轮和模板二值区域。按住手势的中间帧用 `softness_edit` 记录变更，其他步骤走标准 Canvas 输入。每帧历史基准键为 `<case_id>/F<frame>`。

定向夹具也可使用 `schema_version: 1` 和 `frames` 数组。该格式由驱动的 `matrix()` 规定 36 个帧 ID 和独立真值。每帧包含以下字段。

- `id`、`case`（MS-01～06）、`size`、manifest 相对 `project`、项目相对 `scene`、manifest 相对 `replay` 和 `inputs`。用 `inputs` 列出其他依赖，包括项目配置、材质和素材，路径相对于 manifest。
- `samples` 中每条包含唯一整数坐标 `xy`、`rgba` 和矩形链 `coverage`。模板点另外提供 `template`，包含 `alpha`、`cutoff`、`stencil_pass`、`cpu_hit`。模板夹具的 `(44,64)` 为后序白色兄弟探针，覆盖率为 1。
- `clips` 为有序 Canvas 平面裁剪链，各级 `rect` 为 `[minX,minY,maxX,maxY]`，`softness` 为有效宽度。`projection` 提供 `mode` 和与 `samples` 同序的 `canvas_points`。
- `events` 为有序列表，每条包含 `kind`、实际连续坐标 `xy` 和 `target`。滚轮另外提供 `delta`，按住期间变更另外提供 `previous_softness` 与 `softness`。`counts` 提供该回放累计的 `child_clicks`、`under_clicks`、`cancels`、`wheels`。
- 滚动帧另外包含 `scroll`（`offset_y`、`normalized_y`、`viewport`）。旧档帧另外包含 `archive`（`format` 为 `ron` 或 `binary`，`authored_softness` 为从旧档载入的作者值）。声明 `baseline` 的帧与该键对应的同宿主历史图比较。

Editor 命令 `--nographics --verify-canvas-rect-mask-softness <manifest> <editor-output>` 生成 `<editor-output>/<id>/frame.json` 和同目录的 PNG。Player 每帧运行 `--project <project> --scene <scene> --canvas-event-script <replay> --width <width> --height <height> --headless-capture <frame.png> --canvas-rect-mask-softness-report <frame.json>`。帧 JSON 包含 `id`、`host`（`editor` 或 `player`）、`size`、`png`（相对帧 JSON，Player 为 `frame.png`）、`samples`、`clips`、`projection`、`events`、`counts` 和适用的 `scroll`、`archive`。宿主从实际渲染、输入和诊断路径取值。

模板前后帧提供 `template_planes`，其中 `stencil` 和 `cpu` 指向各自独立的同尺寸二值 PNG。该 PNG 覆盖模板探针对象的模板判定区，黑色表示被拒绝，白色表示通行，Alpha 恒为 255。两张图逐通道相等，柔化变更前后也须相等。

驱动先解码 PNG 再精确核对宿主 RGBA。固定真值的黑白 RGB 及所有 Alpha 精确比较，渐变 RGB 各允许 1 LSB。报告记录提交、宿主与输入 SHA-256、命令、退出码、探针及历史最大通道差。失败项附整轮复跑参数，宿主已运行时附对应命令、日志和退出码。

## 历史基准

`baseline.json` 包含 `schema_version: 1`、`commit`（实现前 Git 完整提交）、`hosts.editor` 和 `hosts.player`。历史提交须同时位于夹具声明的启用前提交和候选的祖先路径。`frames` 格式使用 `37385ac6bb6122096835b169f949cb6ac3a4d18c` 作为启用前分支点。每个宿主包含 `binary_sha256` 和 `frames` 对象。每条记录保存相对 baseline.json 的 `png`、`sha256`、非空 `command` 参数数组、`exit_code: 0`、`inputs_sha256`（键为 manifest 相对路径）。历史端使用同角色的实现前宿主和相同输入。PNG 编码允许不同，解码后的全图 RGBA 最大通道差必须为 0。共用夹具缺少基准时，驱动仍采证并返回非零。

## MS-06 作者回执

报告引用 `task_b65fc31b` 候选 `f2cd35939187a5f3ebdb044aee2a1d31efe738dd` 的 61 条作者观测及原始报告 SHA-256。该轮使用 `--authoring-only`，其 `frame_checks` 为 `false`。正式矩阵用同一候选 Editor 另行运行 `--nographics --verify-canvas-rect-mask-softness-authoring <output>`，采集 Undo／Redo、重开和 Stop 对应的帧证据。 [作者验证记录](../test-records/task_b65fc31b.md)
