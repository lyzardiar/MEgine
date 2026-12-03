# subtask_b591ef45 · Tile Palette 等距目标层与工具入口

## 变更范围

- `crates/me-editor/src/tile_palette{,_ui,_topology,_assets}.rs` 负责创建来源、拓扑短签、无效尺寸恢复、切片尺寸与高立面倍率、200 px 折行及键盘流。
- `crates/me-editor/src/{canvas_menus,controls,menu_engine,inspector_tilemap}.rs` 接入菜单动作、选中 Grid 解析与单事务创建。
- `crates/me-editor/src/tile_brush{,_toolbar,_overlay}.rs` 接通 Box Fill、Scene 拓扑标签、底对齐预览及地面格拾取。
- `crates/me-scene/src/{transaction,canvas_transaction,tilemap_transaction}.rs` 与 `transaction/dry_run.rs` 将创建预设写入原有场景生成事务，追加层沿用现有 Grid。
- 定向用例位于 `crates/me-editor/src/tile_palette_tests{.rs,/isometric.rs}`、`crates/me-editor/src/tile_brush_tests.rs`。既有场景事务用例同步显式传入矩形预设。

## 本次检查

- `git diff --check` 退出码 0。
- 对 19 个改动的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>`，全部退出码 0。格式化输出重定向至空设备。
- `cargo check -p me-editor --tests --message-format=short` 已进入受管队列，提交时仍等待前置构建释放锁，尚无退出码。

## 批次验证与风险

- 复现 Palette 创建、键盘与窄栏布局用例可执行 `cargo test -p me-editor -q tile_palette`。
- 复现 Scene 框填预览、单次撤销与覆盖区域地面取样可执行 `cargo test -p me-editor -q isometric_box_fill_and_pick_use_ground_cells`。
- Box Fill 单笔最多 16,384 格。超限清空框填预览并拒绝提交，可缩小框范围继续编辑。
- 双端离屏验收、正常与 200 px 窄栏视觉走查、历史矩形完整回归纳入共享候选批次。未生成截图或导出包。
