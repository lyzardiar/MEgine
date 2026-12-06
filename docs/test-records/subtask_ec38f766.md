# 2D 表面效应器归档与组件事务

任务 `subtask_ec38f766` · 规格 [§3 与 §4.2 SFE-09](../designs/physics-2d-surface-effector.md) · 基线 `b0da2bf`

## 变更范围

- `crates/me-scene/src/format.rs`、`format/{binary,spawn,upgrade}.rs` 增加可选作者字段、捕获和恢复，当前二进制版本为 `MSCENE66`。生产打包的 `crates/me-cli/src/package_scenes.rs` 复用此处的 `save_scene_bin`。
- `crates/me-scene/src/format/legacy.rs` 和 `format/legacy/` 通过冻结的 MSCENE65 布局和历史记录转换补齐缺省值。
- `crates/me-scene/src/canvas_transaction.rs` 接通组件增删和值交换。`format/prefab_edit.rs` 与 `prefab_diff/fields.rs` 接通 Prefab 作者字段应用和差异登记。
- `crates/me-scene/src/format/surface_effector_archive_tests.rs` 验证历史档、Play 快照与历史重绑定、新 RON 重开、Cook 写入器往返及删树撤销。

## 夹具来源和指纹

| 文件 | 来源 | SHA-256 |
| --- | --- | --- |
| `crates/me-scene/src/format/fixtures/surface_effector_legacy_v65.bin` | 合入前共享 Release Player 的无头 EC-08 写入器，通过 `legacy61.mscene.ron` 打开、捕获、保存为 `legacy-ron-saved.mscene.bin`，文件头实测 MSCENE65 | `b332357610ecb19379d295cf1f05a4fed2b12c4d5784fe7f8840a978e198ce7d` |
| `crates/me-scene/tests/fixtures/edge-collider-round3/legacy61.mscene.bin` | `10a6d11` 提交的 MSCENE61，含五种既有碰撞体形状和 Prefab 链接 | `ccca0cac79761c27355a051cb4239dfa69d36f54c7467c760156c4749f825311` |
| `crates/me-scene/tests/fixtures/edge-collider-round3/legacy61.mscene.ron` | `10a6d11` 提交的同源旧 RON | `2bd1833b19159f286ae21663d0168ee875879ab9eadc748a34eea578cd8a491d` |

```powershell
& $baselinePlayer --nographics --verify-edge-collider-2d tmp/docs-artifacts/edge-collider-2d/subtask_ec38f766 --edge-collider-case EC-08 --edge-collider-fixtures crates/me-scene/tests/fixtures/edge-collider-round3
```

`$baselinePlayer` 指向产出 MSCENE65 的合入前 Player。本次 EC-08 结果为 1 通过、0 失败，退出码 0。原始回执位于 `tmp/docs-artifacts/edge-collider-2d/subtask_ec38f766/player-edge-runtime-receipt.json`，SHA-256 为 `0f4ddd6368af99cd74405b3d79a08127e3ef33e030829f83f54af585e88e65c5`。

## 本次校验

- 对齐 `b0da2bf` 中 `EntityRecord` 的声明顺序和类型，冻结结构逐字段一致。对 61 个改动 Rust 文件执行 `rustfmt --emit stdout --edition 2024 --config skip_children=true <路径>` 语法解析，退出码 0。
- 合入前 Editor 对三份夹具分别执行 `me-editor --nographics --verify-sprite-skinning-2d-swap archive . <夹具路径> <输出目录>`，三次均退出 0。规范化 RON 字节完全一致，SHA-256 为 `75a32091a1d009f249977042f242f244a87259caa51c44270b6412bc73e1eb81`，产物位于 `tmp/docs-artifacts/subtask_ec38f766/baseline-decode/`。
- `cargo check -p me-scene --tests --message-format=short` 通过，退出码 0。共享 target 下核对并使用了物理子单提交 `f952eff` 的 7 个源码文件，日志位于 `tmp/docs-artifacts/subtask_ec38f766/cargo-check.log`，SHA-256 为 `c209145494b6e5df06f3a0d9b31035ed85f53d0c8d8c7b9c1f3b8222718189ee`。
- `cargo test -q -p me-scene --lib surface_effector_archive --message-format=short` 实测 3 通过、0 失败、414 过滤，退出码 0。覆盖 MSCENE65、MSCENE61 与旧 RON 缺省、打开和 Play 快照源字节校验、显式保存保留 `.meta` 全字节及 GUID、新 RON 和生产 Cook 共用写入器往返、组件增删与字段撤销重做，以及删除子树后恢复组件。日志位于 `tmp/docs-artifacts/subtask_ec38f766/cargo-test-f952eff.log`，SHA-256 为 `c05af5c527c223d4c3bc4c1c6850c861385064c0b8711b2a562bea2baed689e1`。
- 前一次运行命中缺少导出类型的旧增量产物，报 `E0432/E0433`，退出码 101。上述通过结果来自 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/subtask_ec38f766/run-with-physics-fingerprint.ps1`，在同一共享 target 的受管队列锁内核对并刷新 `f952eff` 的 7 个物理源码文件后运行定向测试。验证后已清理这些临时源码。
- 提交钩子运行 `python scripts/check-arch.py` 和 `python scripts/check-frost-asset-meta.py`，均退出 0。资产检查 142 项，缺失、未跟踪和错误均为 0。

## 批次验证

- 合入物理组件、Inspector、场景预览与报告入口后，用共享候选对原生 Editor／Player 跑完整 SFE-09。核对旧档行为、生产打包后的 Player、真实 Play／Stop、固定步正向位移以及事件真值。
