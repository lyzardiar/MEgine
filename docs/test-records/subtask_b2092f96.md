# subtask_b2092f96 · Canvas Image 渐变数据、迁移与 Prefab 覆盖

## 实现范围

- `crates/me-scene/src/canvas.rs` 和 `canvas_image_gradient.rs` 提供 `UiImage.linear_gradient: Option<UiImageLinearGradient>`、`UiImageGradientDirection`、`DEFAULT`、`is_valid()` 和 `normalized_for_authoring()`。归档值保留，合法的作者编辑将负零转为正零。
- `crates/me-scene/src/format.rs`、`format/binary.rs`、`format/legacy/` 将场景归档推进至 MSCENE66，冻结 MSCENE65 实体布局和 MSCENE58–65 中的旧 Image；缺字段 RON 加载为 `None`，保存时省略。
- `crates/me-scene/src/prefab_diff.rs` 和 `prefab_diff/` 注册 `ui_image.linear_gradient`。整个可选值通过现有字段事务修改、回源和传播，Tint 保持独立。归档无效颜色可供渲染和 Inspector 判定，历史非有限值通过字段比较和快照恢复时保留位值。
- `crates/me-scene/src/format/image_linear_gradient_tests.rs` 覆盖 CIG-05 数据链路。夹具 `format/fixtures/image_linear_gradient_v65.bin` 取自祖先提交 `ba47efd` 的实际 Cook 产物 `tmp/docs-artifacts/task_d77c1f64/ba47efd/build/out-valid-windows/assets/camera-render-texture/IsolationAndResize.mscene.bin`，完整复制 55,196 字节。SHA-256 为 `6005b136e6c6f99d00b980b9786b835be4870f1ca00ef5f78bed3910755097b8`。

## 验证

- `git diff ba47efd 232dd23 --exit-code -- crates/me-scene/src/format.rs crates/me-scene/src/canvas.rs crates/me-scene/src/format/binary.rs` 退出码 0。夹具来源与当前合入基线的场景布局、Image 定义和 BIN 写器一致。
- `cargo test -q -p me-scene --lib image_linear_gradient` 退出码 0。4 通过、0 失败、0 忽略、414 过滤，使用共享 `target/`。定向用例覆盖旧 BIN／RON、当前 BIN／RON、Prefab 和稀疏 Variant、Cook 数据物化和读回、单键撤销重做、独立 Tint、回源消键、丢源保留及非法值修复。
- 提交时 `git diff --cached --check`、架构检查和资产引用检查均通过。冻结布局静态核对覆盖 Image 的 13 个字段和 EntityRecord 的 86 个字段。
- 测试运行中的 Variant 项目使用 `tmp/docs-artifacts/subtask_b2092f96/` 下的短期目录，退出后自动清理。

## 待批次验证

共享 Release 的源场景与完整 Cook／Player 包、旧档像素零差及 Inspector 草稿和 Undo／Redo 画面由对应验收任务覆盖。未知 RON 方向标记为 `Unknown`，消费方应使用 `is_valid()` 判定旁路。
