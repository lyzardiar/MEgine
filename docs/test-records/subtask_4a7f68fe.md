# subtask_4a7f68fe｜AspectRatioFitter 共享组件与作者事务

- 变更路径为 `crates/me-scene/src/{canvas_layout.rs,lib.rs,canvas_transaction.rs,transaction.rs}`。按规格 §1、§3 提供五种模式、默认 `None`／`1.0`、组件序列化和作者事务接口。组件读取保留原始比例，`validated_ratio()` 给出有限正比值。
- 验证范围为组件默认值、RON／rkyv 组件数据、正比例边界、非法输入与批次回滚、同值无历史、四种编辑操作和 Undo／Redo、已有作者矩形保留、补建矩形回收及非法原值恢复。
- 实测 `cargo test --locked -q -p me-scene --lib aspect_ratio_fitter`，共享主工作区 `target/`，后台执行 4 项通过、0 项失败、270 项过滤，退出码 `0`。`git diff --check` 通过。
- 本地产物 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_4a7f68fe/me-scene-aspect-ratio-fitter.log`，SHA-256 `f740c1d11aa546160ea8c0d84a6cd9ead8844804b099be7eb65f64b510469d6b`。同目录 `exit-code.txt` 保存退出码。
- 待集成验证场景和 Prefab 整体归档、旧档补 `None`、复制及 Play／Stop，并由下游跑 AR-01～08 的布局、作者入口和 Editor／Player 回放。Prefab 通用字段比较拒绝非有限浮点，合流时须覆盖含 `NaN`／无穷原值的 Prefab 修复和撤销。运行时负责检查乘除结果的 `f32` 可表示性。
