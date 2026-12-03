# subtask_2823503b 等距创建事务与 Grid Inspector

## 变更范围

- `crates/me-editor/src/canvas_menus.rs`、`tile_palette.rs`、`tile_palette_ui.rs` 和 `inspector_tilemap.rs` 接通矩形和等距创建。有效 Grid 或其有效子层追加单位 TRS 子层。新建等距 Grid 使用 `[1.0, 0.5]`。Palette 可调用 `inspector_tilemap::spawn_with_layout`，按钮文案与创建事务共用 Grid 有效性校验。
- `crates/me-editor/src/inspector_tilemap/grid.rs`、`inspector_2d.rs`、`inspector_2d_actions.rs`、`controls.rs`、`keyboard.rs`、`workspace.rs` 和 `scene_document.rs` 接入布局下拉、尺寸输入、预设、非法尺寸恢复、窄栏与 Play 只读状态。`headless_canvas/tilemap/widgets.rs` 更新矩形菜单回放路径。
- `crates/me-scene/src/transaction.rs`、`transaction/dry_run.rs`、`tilemap_transaction.rs`、`canvas_transaction.rs` 和 `prefab_transaction.rs` 接入拓扑修改、预检、撤销重做、实体重绑定及 Prefab 覆盖。拓扑修改保留尺寸和瓦片块。非法尺寸恢复的逆事务保留原始浮点位模式。

## 本次检查

- `git diff --check`、`git diff --cached --check`、`python scripts/check-arch.py` 和 `python scripts/check-frost-asset-meta.py` 均退出 `0`。架构检查报告 37 条文件行数软限制提示。资产检查扫描 77 项，问题为 0。
- 受管检查复用 `G:/work/github/MEgine/target`。首轮 `cargo check -p me-editor --message-format=short` 退出 `1`，发现 Palette 文案仍引用旧 Grid 判定函数，已改用共享校验。
- `cargo test -q -p me-scene prefab_grid_layout_and_invalid_size_repair_track_and_undo --lib` 退出 `0`，1 通过、0 失败。覆盖布局字段覆盖、非法尺寸预检和恢复，以及 NaN 位模式的撤销和重做。
- 首轮 `cargo test -q -p me-editor tilemap_isometric_creation_and_grid_inspector --bin me-editor` 退出 `1`，测试代码的焦点顺序借用延续到了撤销步骤。收窄借用范围后，同命令重跑退出 `0`，1 通过、0 失败。覆盖创建、追加、非法输入不入历史、切换与预设撤销、块引用保留、恢复卡、200 px 控件边界和 Tab 顺序。
- `cargo check -p me-editor --tests --message-format=short` 首次执行退出 `1`，写入共享缓存的 `arrayvec` 依赖文件时报 Windows `os error 3`。随后无头测试完成编译、链接及运行。同一共享缓存下重试类型检查退出 `0`，仅报告 `polygon_vertices.rs` 中既有的未使用字段告警。

## 父分支合入复核

- 在当前工作树执行 `git merge -X ignore-cr-at-eol agentcrew/task_fe522d9c`，合入父分支 `33cb0d8`。保留父分支的 `TilemapLayout` 菜单、Palette 拓扑选择与工具，并由 `spawn_with_layout` 统一解析选中的 Grid 或子层。Palette 的追加按钮与事务使用同一 Grid 校验。
- 同步 `crates/me-editor/src/headless_canvas/tilemap/widgets.rs` 的矩形回放路径，并让 `crates/me-editor/src/tile_palette_tests.rs` 的等距创建用例通过实际点击 GameObject 菜单创建。
- `git ls-files -u` 无输出，`git diff --cached --check`、`python scripts/check-arch.py` 和 `python scripts/check-frost-asset-meta.py` 均退出 `0`。架构检查报告 36 条文件行数软限制提示，资产检查扫描 77 项且无错误。
- `cargo test -q -p me-scene --lib -- tilemap_transaction_tests prefab_grid_layout_and_invalid_size_repair_track_and_undo` 退出 `0`，5 通过、0 失败。
- `cargo test -q -p me-editor --bin me-editor -- tilemap_isometric_creation_and_grid_inspector tile_palette_isometric_creation_target_and_recovery tile_palette_creation_and_repair_use_one_transaction_each` 首轮退出 `1`。修复 Palette 图标和测试枚举的直接导入，并为路径截断闭包显式指定 `&str` 参数，消除 `E0433` 与 `E0597`。同命令复跑退出 `0`，3 通过、0 失败。实际覆盖 GameObject 级联菜单、Palette 等距创建与恢复、旧矩形创建、200 px 布局及撤销。

## 待批次验证

- 集成候选验证 Editor 与 Player 等距投影、碰撞重建、矩形回归及三个窗口档位的视觉复核。当前任务的测试覆盖代码位于 `crates/me-editor/src/tile_palette_tests.rs`、`crates/me-scene/src/prefab_transaction_tests.rs` 和 `crates/me-scene/src/tilemap_transaction_tests.rs`。
- 本次使用无头测试和静态布局断言。编辑器测试临时工程位于 `tmp/docs-artifacts/tile-palette-tests/`，测试退出时清理。未生成抓帧或发布包。
