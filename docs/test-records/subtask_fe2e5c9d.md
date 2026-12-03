# RuleTile 变体 Palette、画笔与 Scene 格诊断

任务 `subtask_fe2e5c9d`。对齐 [功能规格](../designs/tilemap-rule-tile-variant.md) §4 与 RV-03，以及 [200 px 视觉规格](../designs/tilemap-rule-tile-variant-ue.md) §2，后者与 `a83ce37` 一致。

- `crates/me-editor/src/tile_palette{,_assets,_ui}.rs` 枚举变体，按发布态验证基础默认槽后选择默认覆盖或基础精灵。坏基础显示洋红占位。Palette 定位、选择与画笔保留变体 GUID 及规范路径。
- `crates/me-editor/src/{tile_brush,tile_brush_rule_preview,canvas_preview,inspector_tilemap}.rs` 和 `tile_brush_rule_preview/scene_cell.rs` 在 TileAssets 刷新后发布格诊断。预览与实际格共用 `TileAssets::resolve_cell`。Pick 点击后保留占用格诊断，目标层切换清除。画笔沿用 `PatchTileCells` 的整笔历史。
- `crates/me-editor/src/{tile_palette_tests,tile_brush_tests}.rs`、`tile_palette_tests/variants.rs` 和 `tile_brush_rule_preview/scene_cell.rs` 添加发布态图标、基础优先、接缝擦写与 Undo、远块修订以及 200 px 回退分行断言。

## 快速校验

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git diff --cached --check` | 暂存差异通过 | 0 |
| `git diff --quiet a83ce37 HEAD -- docs/designs/tilemap-rule-tile-variant-ue.md` | 视觉规格与约定提交一致 | 0 |
| `rustfmt --edition 2024 --emit stdout crates/me-editor/src/tile_palette.rs crates/me-editor/src/tile_brush_rule_preview.rs` | 模块及子模块语法解析通过，输出丢弃 | 0 |
| `python scripts/check-arch.py` | 25 个 crate 通过，31 条文件长度软警告 | 0 |
| `python scripts/check-frost-asset-meta.py` | 提交门禁检查 59 件资产，缺失、未跟踪和错误均为 0 | 0 |
| `cargo check -p me-editor --tests --message-format=short` | 受管队列约等待 10 分钟后取消，未产出编译结果 | 1（取消） |

## 集成接口与待验

- 作者界面可从 `state.tile_brush.scene_cell(app, state)` 读取当前实际格并调用 `tile_brush_rule_preview::build_scene_cell`。探针已持有 `TileAssets` 时，可直接调用 `tile_brush_rule_preview::scene_cell(assets, map, cell)` 读取结构化结果。`status` 和 `reason` 记录取图决策，`sampling` 单独记录图集页及回源原因。
- 批次执行 `cargo check -p me-editor --tests --message-format=short` 和 `cargo test -q -p me-editor rule_tile_variant_`。完整作者草稿、200 px 实际点击、同帧画面与 RV-03 的复跑随冻结 Editor 验证，证据目录为 `tmp/docs-artifacts/tilemap-rule-tile-variant/`。本次快速校验未生成抓帧。
