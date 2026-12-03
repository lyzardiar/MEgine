# subtask_963f78a7 · 2D 拖尾双端运行观测

## 变更与验证范围

- `crates/me-scene/src/trail_evidence.rs` 是 Editor Game 和 Player 的共享报告入口，两端分别从 `crates/me-editor/src/headless_trail_renderer_2d.rs` 和 `crates/me-player/src/trail_evidence.rs` 调用 `trail_evidence::run`。
- TR-01.parent 的 `checks.child_local_xy` 与 `steps` 逐项对齐，由固定步采样之后的观测系统读取拖尾子实体的 `LocalTransform.translation`。TR-01.multi_step 的 `checks.render_frame_ids` 同样逐步读取 `Time.frame_count`。`crates/me-app/src/lib.rs` 在一帧的固定步循环前递增该值，因此同一帧内的两个子步共享帧号。
- TR-02、TR-02.acute、TR-02.reversal 在 `s2` 从该实体的 `ExtractedTrail2D::world_triangles()` 取证。`checks.join.triangles` 保存抽取顺序下每个三角形的三个世界 XY 顶点。按当前两边四边形的顶点顺序，入边截面取 `triangles[0][2]`、`triangles[1][1]`，出边截面取 `triangles[2][0]`、`triangles[2][1]`，分别写入 `incoming`、`outgoing`。`connector_triangles` 为总数扣除两边各两个三角形后的余量（下限为 0），并保留四个有限三角形的内部断言。QA 可用原始顶点重算共享截面、相对 B=(4,0) 的偏移长度及反向连接情况。

## 报告 → 比较器

以下映射按共享写出端、夹具和 `scripts/verify-trail-renderer-2d.py` 当前源码逐项核对。报告继续使用既有用例和帧名，比较器侧需转换。

| 共享报告 | 比较器 |
| --- | --- |
| `TR-01.multi_step` | `TR-01.same_frame` |
| `TR-02.reversal` | `TR-02.reverse` |
| `TR-06.frames.s3` | `TR-06.frames.group_enabled` |
| `TR-06.disabled_group.frames.s3` | `TR-06.frames.group_disabled` |
| `TR-06.same_entity.frames.s3` | `TR-06.frames.same_key` |
| `TR-07.frames.s3` | `TR-07.frames.live` |
| `TR-07.frames.last_after_live_change` | `TR-07.frames.last_after_mutation` |
| `TR-07.frames.live_after_release` | `TR-07.frames.unfrozen` |

- `steps[].strips[].id` 已由当前 `crates/me-render/src/trail_2d.rs` 的 `TrailStrip.id` 输出为非负整数。`Track::strips` 取样本所属段的 ID，首段从 0 起，断段或队列空后重新播种时分配新段 ID，存活段沿用原 ID；比较器直接读取 `strip["id"]`。这是当前源码核对，旧候选的缺字段记录仍以 task_150863af 的报告为准。
- `frames.*.draws[].event_id` 来自实际捕获事件，`sources[]` 按其 `quad_sources` 顺序输出。回放帧只含截至选中事件的前缀。

| 实际 Draw 来源字段 | 比较器字段及取值 |
| --- | --- |
| `sources[].object`，由来源实体映射到夹具稳定 ID | `id`，夹具 `3 → trail`、`4 → blue`、`5 → yellow`、`6 → green`；同实体同键案的 Sprite 和 Trail 都是 3 |
| `sources[].type`，来自排序路径末步的来源类型，空路径按 Sprite 处理 | `kind`，如 `Sprite`、`Trail` |
| `sources[].sort_path[]`，每步为 `{object, key, kind}`，稳定组 ID 为 2。来自 `world_sort_path`，缺路径时可用 `sprite_sort_key` 生成精灵叶子。四元组 `key` 依次为层级数值、层内顺序、量化世界 Z、层级或实体索引 | `sort_path` 为 `[层名, 层内顺序]` 的序列。按 `SORTING_LAYERS_2D` 反查 `key[0]`（本夹具 100 → Gameplay、200 → Foreground），层内顺序取 `key[1]` |
| `sources[].geometry_range`，取实际来源的 `QuadSourceSpan.instances` | `geometry_range`，直接读取半开区间 `[start, end)` |

## 检查和待测

- 已对照 `docs/designs/trail-renderer-2d.md` §4、task_150863af 失败回执、两端共享调用、渲染抽取及比较器源码。
- `cargo check -p me-scene --message-format=short` 退出 0。PATH 中的受管 Cargo 复用 `G:/work/github/MEgine/target/`，Cargo 报告 Debug 检查用时 52.98 秒。
- `git diff --cached --check` 退出 0，暂存的文档只有本任务记录。
- 双端运行报告、像素和比较器复验纳入候选批次。QA 使用同一集成提交的 Editor／Player 无头执行 `--verify-trail-renderer-2d <out>`，再运行 `python scripts/verify-trail-renderer-2d.py --editor <editor-out>/report.json --player <player-out>/report.json --output <out>/verdict.json`。比较器仍需上述映射和旧档证据的配套修复。本次没有新增抓帧或发布候选，批次产物按规范存放在 `tmp/docs-artifacts/trail-renderer-2d/`。
