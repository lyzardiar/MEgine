# subtask_dce5d014 · Canvas Image Alpha 场景、Prefab 与 Cook 迁移

## 变更与验证范围

- `crates/me-scene/src/canvas.rs` 增加 `UiImage.alpha_hit_threshold: Option<f32>`。缺字段读为 `None`，归档保留显式阈值，有限越界和非有限数据留给运行时求值。
- `crates/me-scene/src/format.rs`、`format/binary.rs` 和 `format/legacy/` 将实际基线 `MSCENE44` 冻结后升至 `MSCENE45`。使用已经冻结的 Image 布局读取所有相关旧档及嵌入的 Prefab 记录。`crates/me-editor/src/headless_canvas/rect_mask_softness_authoring.rs` 按当前写入版本检查该探针现场生成的二进制。
- `crates/me-scene/src/prefab_diff.rs`、`prefab_diff/fields.rs` 和 `prefab_diff/image_alpha.rs` 将 `ui_image.alpha_hit_threshold` 注册为独立覆盖键。显式 `None` 与继承及 `Some(0.0)` 分开处理。历史非有限值能随 Prefab 字段快照还原，其他字段继续走既有校验。
- `crates/me-scene/src/format/image_alpha_tests.rs` 覆盖旧档、新 RON／BIN、Prefab Variant 的 Cook 物化和归档，以及阈值覆盖恢复、撤销、重做。

## 冻结夹具

`crates/me-scene/src/format/fixtures/image_alpha_hit_v44.{ron,bin}` 取自 `task_b65fc31b` 的 RectMask2D 无头作者回放。二进制逐字节保留，配套 RON 统一为 LF，以实测回读核对同一场景。

| 文件 | SHA-256 |
| --- | --- |
| `image_alpha_hit_v44.bin` | `78a2819b360e7615af419744ab5d7c99ec389ddbee62f622701dda60fd8338fd` |
| `image_alpha_hit_v44.ron` | `89b481f76d75a08e2025b8913575ce46918b1baa78b9bb2106c06986d0bc875b` |

## 快检与待批次验证

- `git diff --cached --check`、架构检查和资产完整性检查退出 `0`。字段顺序审查确认冻结场景布局与基线一致。
- `cargo test --locked --offline -q -p me-scene --lib --message-format=short format::` 退出 `0`，202 通过、0 失败、96 按筛选条件跳过。包含 v4 Prefab、带实例引用的 `MSCENE27`、冻结 `MSCENE44` 与缺字段 RON、新 RON／BIN、Prefab 覆盖恢复和 Undo／Redo。
- Cook 用例调用 `me-cli` 场景打包使用的 `materialize_scene_variants` 和 `save_scene_bin`，实际产物中的两个 Prefab 实例分别读回 `Some(0.125)` 与 `None`。工作区证据目录为 `tmp/docs-artifacts/canvas-image-alpha-hit/subtask_dce5d014/`。其中 `scene-format.log` SHA-256 为 `037e80a7551ef83a28c9bc411cab097f080ab0c7f3734e30b3d299d5f5da2d6c`，`prefab-cook-33648/cooked.mscene.bin` SHA-256 为 `e6f7e134dfa59084278f936ef2d8f99b50d3b6135d16be81ea3be2ac098a6c33`。
- 集成批次执行 AH-01～07 的 Editor／Player 输入、Inspector 与实际打包工程回放。
