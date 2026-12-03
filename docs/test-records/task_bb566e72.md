# task_bb566e72 静态网格 LODGroup 作者入口集成验证

## 变更范围

- 集成基线 `7eaf8e78de57e4d3f0bedf4e936270c8e7bae992` 包含 Inspector `078d496c68bc57b397dcab07c398d50b90c5427b`、Scene 预览 `299b6b71742fcf1445b381843812ac4725e9ed3b` 及其回执 `0d42efc3aefef4702a4642ce8ccd39f794e1c0fd`、后台探针 `f6cf2c1` 及其回执 `7b6d2c8f6a5febd29d959c23004638efb9d72f8b`。
- `crates/me-editor/src/inspector_lod_group.rs` 和 `inspector_lod_group/input.rs` 接入菜单、阈值条、稳定成员选择、级数边界、参考球与 Scene 预览控件。`crates/me-scene/src/lod_group_transaction.rs` 集中作者校验、撤销与球界重算，使用网格局部 AABB 八角在组空间的并集。
- `crates/me-editor/src/lod_viewport.rs`、`viewport_scene.rs`、`compositor.rs` 和 `crates/me-render/src/{frame_2d,frame_debugger,overlay}.rs` 将 Scene 实时渲染、参考球、状态和冻结报告接到同帧选级计划。Game 使用自身计划，临时覆盖只影响 Scene。
- `crates/me-editor/src/headless_frame_debugger/static_mesh_lod.rs` 及同名子目录提供 LD-07 实际输入探针。`docs/designs/static-mesh-lod-group-ue.md` §1、LD-UE-01 和 `docs/test-records/task_591e8b6c.md` 已补订增删级操作区、Tab 顺序、1／8 级边界、末级阈值折半及撤销取证。

## 本次定向验证

- 五个子单提交均为集成基线祖先。LOD 作者、预览、探针及视觉规格限定路径的 `git diff --check` 退出 `0`。
- 对跟踪的 `origin/rewrite/v2@ade0175f076cbde6360d04c14b98048a70912401` 执行 `git merge-tree --write-tree --name-only --no-messages origin/rewrite/v2 HEAD` 退出 `0`，生成试合并树 `9a4ff62bf5205d31525e46b67682c066ba20fa11`。
- 父分支首轮 `cargo run` 退出 `101`，`me-scene` 编译时读到缺少 `TileAssetIndex::iter_rule_tile_variants` 和 `RuleTileGroups::from_index` 的共享依赖元数据。核对当前源码中两项接口及枚举分支均存在，刷新 `me-asset`、`me-render` 相关输入的时间戳后重试。首轮日志 `tmp/docs-artifacts/static-mesh-lod/task_bb566e72-integrated.log`，SHA-256 `06015950dbe67d862711d05e910f492d029b3ab2c888d31f83cb9e4e023011a0`。
- 时间戳重试推进到 Editor 编译，仍因共享元数据缺少 `LodReferenceOverlay`、LOD 作者事务及新 Canvas 字段而退出 `101`。对应定义已在集成树核对。日志 `tmp/docs-artifacts/static-mesh-lod/task_bb566e72-integrated-retry.log`，SHA-256 `41e9864ace034ce0c7899474127149f226f3305682ed85dd98bef3bfcf5bcf0e`。
- 子单 `f6cf2c1` 的已归档回执为 5 组通过、0 失败、退出 `0`，记录 301 步，报告 SHA-256 `77f077b56eece4b4ba57909a8dd73bd36a969bbfebbe6c2292eff24c2503cabc`。该回执早于父分支合入后的通用输入路由与归档更新。
- 父分支的包级重试使用以下命令，复用共享 `target/`，只为三个库指定调试信息级别。退出 `0`，AMD Radeon RX 6800 XT／Vulkan 上 5 组通过、0 失败，共 301 步。前两轮编译失败均发生在探针执行前。Cargo 自动生成的锁文件依赖排序已还原，解析版本未变。

```powershell
cargo run --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' --config 'profile.dev.package.me-scene.debug=1' -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-static-mesh-lod tmp/docs-artifacts/static-mesh-lod/task_bb566e72-7eaf8e7 --no-gpu-timestamps
```

- 实测 `880×640` 工作区、`200 px` Inspector，增级行为 `184×24 px`。阈值、成员、重算和增删各按确认产生一笔 Undo，边界禁用和预览零笔，撤销恢复原阈值条。Scene Auto／强制缺失级／Cull／Auto 的 Forward 和主光各为 `12 → 48 → 0 → 12`，Game 均为 `48`。同名重建保持 Missing，Undo 重连。RON／`MSCENE43` 重开和 Play／Pause／Stop 恢复通过。
- 日志 `tmp/docs-artifacts/static-mesh-lod/task_bb566e72-integrated-package-debug.log`，SHA-256 `ed6ec5c063106f54243f7c639743ba8e0b2b6133c38672a44bc85c1a2432848a`。报告 `tmp/docs-artifacts/static-mesh-lod/task_bb566e72-7eaf8e7/ld-07-editor-report.json`，SHA-256 `d8f3a6181eef0f390c9f4ec755c2a86d0d82ff79d7c3e50cf8304c0907e6fd46`。报告、12 份冻结 RON、7 张离屏图及三个运行日志同步至主工作区同名证据目录，逐文件哈希一致。

## 待候选验证

- `task_8737babd` 按功能规格 §4～5 通过 `candidate-validation` 在同一源提交上验证原生 Release Editor／Player 的 LD-01～07，包含实时和冻结帧、逐 Pass Draw 对账、旧档画面等值及基线回归。`task_01d80a6e` 复用冻结 Editor 离屏走查 LD-UE-01～03。
