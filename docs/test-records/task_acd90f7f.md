# task_acd90f7f · 2D 复合碰撞体 Inspector、Scene 预览与归档

## 合入与文件范围

- 四条子线已进入任务分支。归档和场景事务 `0b462a3`、Inspector `ff26202`、Scene 同快照 `b088c15`、真实输入探针 `b8c54d8`。固定步运行时以 `95f223a` 的签收实现为基础。
- `crates/me-scene/src/format/{binary,composite_2d,spawn}.rs`、`format/legacy/` 与 `format.rs` 合入稳定引用。`crates/me-scene/src/composite_2d_transaction.rs`、`transaction/`、`prefab_transaction.rs`、`prefab_instance/references.rs` 与 `scene_copy.rs` 接入事务、恢复、Prefab 和复制。归组及换组保留来源属性，删除组将引用转为 `Missing`，撤销按恢复映射重连原稳定 ID。
- 主线 Canvas 文本溢出已使用 `MSCENE43`。本次归档合流保留该布局和字段，复合碰撞体后的新写入使用 `MSCENE44`。`crates/me-scene/src/format/legacy/v43.rs` 冻结主线 v43 写入布局，v42 及更早读取器为新字段补缺省。`controls.rs` 同时保留文本溢出与复合归组的焦点和菜单路由，`scene_document.rs` 在切换选择时清理 LOD 与复合碰撞体预览状态。
- `crates/me-editor/src/physics_2d/{composite,composite_form,composite_picker}.rs` 实现组和来源 Inspector。`crates/me-editor/src/composite_scene.rs` 与 `composite_scene/paint.rs` 展示同一次物理发布的外环、孔、岛及独立回退。`crates/me-physics/src/world2d/{composite,step}.rs` 服务编辑态无物理步预览和实际运行时发布。
- `crates/me-editor/src/headless_composite_collider_2d.rs` 及同名目录通过生产输入路由检查 CO-07 和 CO-UE-03。旧档夹具为 `crates/me-scene/tests/fixtures/composite-collider-co07-v41.mscene.{ron,bin}`。

## 本轮定向检查

- 对合流父提交 `0509277f2cb8d96b6f8389f028949affb8300c74` 的原 v43 写入定义逐字段核对，`EntityRecord` 68 个字段、`SceneAsset` 5 个字段的类型与顺序一致，`rkyv` 跳过字段一致。`git diff --cached --check` 与 `python scripts/check-arch.py` 均退出 `0`。
- `cargo test --locked --offline -q -p me-scene --lib composite_archive` 退出 `0`，7 通过、0 失败。覆盖批量修改与原子回滚、删除／恢复、同名复建、复制、Prefab、Play 快照与历史、新 RON／二进制回读及冻结 v42／v43 读取。v43 验证 `Ellipsis` 和原文保留，重存为 `MSCENE44` 后再次回读等值。`scene-archive.log` SHA-256 为 `044a012f5cf98560ad82419750d8a34ea74cdef444a3489e4632e9f94c9b4f04`。
- `cargo run --locked --offline -q -p me-editor -- --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/task_acd90f7f/editor-author` 退出 `0`，`CO-UE-03`、`CO-07.legacy` 和 `CO-07.tilemap-slot` 共 3 通过、0 失败。`880×640` 视口实测 Inspector `200 px`，141 条操作及检查点，7 次滚动。批量归组、换组、删除各增加一笔 Undo。重开 RON 和 `MSCENE44` 保留有效及缺失引用，同名复建保持 `Missing`。Play 首帧和单步几何可查，归组操作只读，Stop 恢复作者姿态、并集和撤销／重做深度 `4/1`。旧 RON／MSCENE41 查询与事件对照、Tilemap 共实体独立槽切换均通过。
- `editor-author/editor-author-receipt.json` SHA-256 为 `6107b6ff6cdfab8a1f86fb6b724fe5c90b83194e943e04e32494782b81a8734e`。当前 Editor SHA-256 为 `133b49363c903d2c53e757f73250ee970dc48f0238aca11f63e764599c6acd70`。运行保留既有 Polygon 未读字段和系统字体告警，以及夹具预期的空组与缺组诊断。

## 候选交接

- `task_a8ed49a2` 使用 `candidate-validation` 构建同一最终集成提交的 Release Editor／Player，覆盖 CO-01～07 和 Physics 2D、Polygon、Tilemap 批次回归。Editor 使用 `--nographics --verify-composite-collider-2d <输出目录>`，Player 复用固定步后台探针。验收需核对第 0 帧、候选与夹具哈希、旧档查询／事件和 Tilemap 分块归属。
- `task_1ada253b` 复用同一冻结 Editor 和夹具，按 CO-UE-01～03 对账 Scene 轮廓、回退与恢复、200 px 命中和 Play 只读。需抓帧时附加 `--composite-collider-capture`。本轮日志与报告位于 `tmp/docs-artifacts/composite-collider-2d/task_acd90f7f/`，并同步至主工作区同名目录供工作树回收后复用。
