# task_d542fa1d · AspectRatioFitter 组件模型、归档与事务接口

## 合流范围

- `crates/me-scene/src/{canvas_layout,canvas_transaction,transaction,lib}.rs` 提供 `AspectRatioFitter`、`AspectRatioFitMode`、`validated_ratio()` 与 `CanvasComponentEdit::AspectRatioFitter`。默认 `None`／`1.0`。作者事务拒绝非法比例，同值编辑无历史；Undo 仅移除本笔新增的依赖，且可恢复修复前的原始比例。
- `crates/me-scene/src/format.rs`、`format/{binary,legacy/v40,spawn,prefab_edit}.rs` 与 `prefab_diff/` 接入场景、Prefab 字段、子树复制与 Play 快照。新写入 `MSCENE41`，旧 `MSCENE40` 按基线布局读入并补空字段。历史可解码的非法比例保留供修复；Prefab 比较和回退的位值保留局限于对应字段。
- 历史夹具在 `assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.{ron,bin}`，均带各自 `.meta`。`subtask_4f7942fb.md` 记录 `830ae826ccee999fde44fe06eb264fd485095e6a` 编码器的生成命令及源码。测试入口为 `crates/me-scene/tests/canvas_aspect_ratio_fitter_archive.rs`。

## 父分支验证

- 父分支 `6eff588` 包含 `f4a4f15`、`6ead675` 与 `f07df6b`，`git merge-base --is-ancestor` 均退出 0。从归档子单到父分支的同步只涉及 2D 关节 Editor 探针与文档。`git diff --check 830ae82 HEAD` 退出 0。
- `Get-FileHash -Algorithm SHA256` 核对旧 BIN `721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f`、旧 RON `a308b50caaf894f2aaf6e8a1b13b2262836567675c6aad56797f0a5008c244a2`，均与子单回执一致。BIN 为 44,504 字节，文件头 `MSCENE40`。
- 对照 `git show 830ae82:crates/me-scene/src/format.rs` 中的 `EntityRecord` 和 `format/legacy/v40.rs` 的 `EntityV40`，65 个字段的类型与顺序一致，`snapshot_record_id` 继续使用 rkyv Skip。
- `cargo test --locked --offline -q -p me-scene --message-format=short --config profile.test.package.me-scene.debug=0 --test canvas_aspect_ratio_fitter_archive -- --test-threads=1` 退出 0，7 项通过，0 项失败。覆盖旧档等值及源字节不变、双格式和 Prefab 往返、复制、非法比例保留与修复、事务依赖回滚及 Play 快照作者数据和历史恢复。原始日志 `tmp/docs-artifacts/task_d542fa1d/archive.log`，SHA-256 `25b70540717049b8bbeaf18d1b44e083347fe9a15fb9b970369c3b9fa9b8b0ce`。

- `cargo test --locked --offline -q -p me-scene --message-format=short --config profile.test.package.me-scene.debug=0 --lib -- aspect_ratio --test-threads=1` 退出 0，6 项通过，0 项失败。覆盖组件校验、Undo／Redo、Prefab 字段和历史非法值回退。原始日志 `tmp/docs-artifacts/task_d542fa1d/unit.log`，SHA-256 `a6301ceef3f1354453a90f7fc63adc7e3f6505c822c877891b02efe4b48d946b`。
- `npm run check:asset-meta` 退出 0。两组原始日志和退出码已同步至主工作区 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_d542fa1d/`。

## 候选交接

`task_296d0358` 和 `task_75bf3361` 可使用共享模式、比例检查和事务接口。本单验证的是 AR-07／08 的数据子项。矩形求解、数值结果的可表示性、可视反馈、实际 Inspector 输入以及同提交双端 Play／Stop 留给后续实现与 `task_52e180ed` 的 Release 候选验收。
