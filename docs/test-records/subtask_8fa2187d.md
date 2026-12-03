# subtask_8fa2187d · P3D-06 双端 2D 粒子实际提交顺序

依据 `docs/designs/particles-3d-cpu-billboard.md` 的 P3D-06 空路径判据。

## 变更

- `crates/me-render/src/particle_2d_frame.rs` 在单纹理和 Flipbook 生成四边形时携带发射器实体身份、出生序号、实际帧槽和原排序键。零 Alpha 或零边长四边形继续按原条件跳过。
- `crates/me-gpu/src/{draw_truncate,ordered_quad,projected_quad,lib}.rs`、`crates/me-gpu/src/ordered_quad/stream.rs` 将来源随实际 draw 的实例区间传给观察器。每个粒子有独立来源，连续纹理页、实例缓冲和混合批次的 draw 顺序保持可追踪。
- `crates/me-render/src/frame_debugger.rs`、`crates/me-render/src/frame_debugger/ordered.rs` 在共用报告中增加 `particle_2d_order`。列表保持编码顺序，空帧写出 `[]`，旧报告缺省该字段时可读取。Player 和 Editor 复用原报告序列化入口。
- `crates/me-render/src/particle_2d_assets/tests.rs` 扩展定向离屏夹具，断言空帧、Flipbook 跨三个纹理绑定 draw、单纹理连续两实例和零 Alpha 跳过。`crates/me-render/src/frame_debugger/graph_tests.rs`、`crates/me-editor/src/frame_debugger_graph_panel_tests.rs` 更新报告构造夹具。

## 报告对账

`particle_2d_order` 的每条记录包括 `event_id`、同一 draw 缓冲内左闭右开的 `instances`、本次场景实例中的 `emitter_entity_bits`、`ordinal`、`sort_key` 和 `frame_index`。通过 `event_id` 关联 `events` 中的 draw、纹理页与实例区间。排序键依次为排序层 rank、层内顺序、世界 Z 量化值和层级先序号。跨宿主按同场景的层级先序识别发射器，并核对完整排序键和出生序列。相机栈内同一粒子若被多个相机编码，会分别记入各自的 draw 事件。

## 轻量验证

| 命令 | 实际结果 |
| --- | --- |
| `cargo check -p me-gpu --message-format=short` | 退出 0。 |
| `cargo check -p me-render --tests --message-format=short` | 退出 0，离屏夹具源码通过类型检查。 |
| `git diff --check` | 退出 0。 |
| `git diff --quiet <候选> HEAD -- <改动 Rust 文件路径>` | 改动前与 `7355b4a`、`9f338fe` 分别比较，均退出 0。另对 Sort、CapacityPhase 和双端取证入口比较，均退出 0。 |

快检继承共享 `target/`。精简编译回执为 `tmp/docs-artifacts/subtask_8fa2187d/checks.txt`，SHA-256 `52c9ea395d8802b1f22995ff5f444505d7ee49ef6d1a20a265952391108e858f`。离屏用例和两个候选的实际运行待批次验证。定向用例可用 `cargo test -q -p me-render --lib particle_flipbook_keeps_binding_runs_and_reports_each_used_slot`。

## 批次复核

由 QA 使用各候选的已冻结程序，取相同适配器、配置及固定步。以仓库根目录为 `$project`，`$player` 和 `$editor` 指向应用本单提交的对应候选程序，`$out` 指向本地产物目录 `tmp/docs-artifacts/subtask_8fa2187d/<候选>`。以下以 Sort F2 为例。

```powershell
New-Item -ItemType Directory -Force $out | Out-Null
$scene = 'assets/particles-2d/scenes/Sort.mscene.ron'
$probe = Join-Path $out 'f2.ron'
Set-Content -LiteralPath $probe -Value '(frames: [(), ()])' -Encoding utf8
& $player --project $project --scene $scene --width 320 --height 180 --frames 2 --frame-debug-capture (Join-Path $out 'player-sort-f2') --no-gpu-timestamps
& $editor --nographics --canvas-stack-probe $project $scene 320 180 $probe (Join-Path $out 'editor-sort-f2') --frame-debug-capture --no-gpu-timestamps
```

- 两份 `report.ron` 的 Sort F2 中，Oldest 应先于 Youngest，前三项排序键相同，层级先序号递增。每个发射器的序号分别为 `[0, 1]`、`[1, 0]`。F0 使用 Player `--frames 0` 与 Editor 探针 `(frames: [])`，顺序列表应为空。
- 将场景替换为 `assets/particles-2d-flipbook/scenes/CapacityPhase.mscene.ron`，F2 两个 Sort 发射器的 Flipbook 帧槽依次为 `[1, 0]`、`[0, 1]`。跨页证据应使用既有单槽绑定和分图集页配置，按事件及实例区间取序。
- 冻结候选的双端实际抓帧、跨候选计数及顺序对账、代表帧 RGBA8 逐像素一致和无新增 3D 粒子绘制事件，留待批次执行。
