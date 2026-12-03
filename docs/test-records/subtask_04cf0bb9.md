# 换装 Inspector、作者事务与 Play 会话恢复

任务 `subtask_04cf0bb9`，覆盖共享骨架换装规格 §2.4、§3、SW-03、SW-05 的 Editor 入口。按换装 Inspector 状态图例 `7d85226` 实现 340 px 和 200 px 布局。

## 变更范围

- `crates/me-editor/src/inspector_skin2d.rs`、`crates/me-editor/src/inspector_skin2d/` 提供组根、成员、库／骨架检视、选择器、作者草稿与运行状态。
- `crates/me-editor/src/{canvas_menus,controls,inspector_2d_actions,inspector_panel,keyboard,menus,scene_document,scene_ops,workspace}.rs` 与 `crates/me-editor/src/controls/wheel.rs` 接入组件菜单、鼠标、焦点、场景切换和 Play 会话。
- `crates/me-scene/src/{canvas_transaction,sprite_skin_2d_transaction,transaction}.rs` 与 `crates/me-scene/src/transaction/dry_run.rs` 记录组根库的设置、逆操作、实体重绑定与预检。成员沿用 `SetSpriteSkin2D`。
- `crates/me-editor/src/headless_skinning_2d.rs` 与 `crates/me-editor/src/headless_skinning_2d/part_swap.rs` 提供接入原生 Editor 控件的离屏回放。

## 本次检查

| 检查 | 实际结果 |
| --- | --- |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true <23 个变更的 Rust 文件>` | 语法解析通过，退出码 0。 |
| `git diff --cached --check` 及 `git diff --cached --name-status -- docs` | 差异检查通过，退出码 0。文档暂存区仅本任务记录。 |
| `cargo check -p me-editor --message-format=short` | 在候选工作树临时放入上游 schema/runtime 源文件后执行，退出码 1。受管检查使用的 `me-asset`、`me-render` 依赖产物缺少 `SpritePartsAssetIndex`、`SharedSpriteSkeleton2D`、`SharedSpriteDraw2D` 等新接口，`me-scene` 报 E0432/E0609 等错误。尚未进入 `me-editor` 编译。临时文件已还原。 |

## 集成批次验证

在共同候选合入 schema `83f72d1`、运行时任务 `subtask_447e4945` 和夹具 `cfea322` 后，先复跑单包检查，再执行以下离屏命令。

```powershell
cargo check -p me-editor --message-format=short
cargo run -p me-editor -- --nographics --verify-sprite-part-swap-inspector tmp/docs-artifacts/subtask_04cf0bb9
```

回放分别断言 340 px 和 200 px 布局、正反 Tab、方向键、Enter、Esc、占用类别过滤、损坏条目、单事务绑定、201→202 的 Undo/Redo 与网格选择、保存重开侧车 GUID、F14 排队、F15 生效、F16 拒绝、Stop 恢复选择／撤销位置／脏标／tick 7，以及再次 Play 的 F0。视觉走查可追加 `--capture-inspector`，两档产物分别写入输出目录的 `inspector-340/` 和 `inspector-200/`。

本轮无头回放及抓帧未执行，输出目录尚无运行证据。Cook 归档、Player 双端时序与像素判定由冻结候选批次验证。
