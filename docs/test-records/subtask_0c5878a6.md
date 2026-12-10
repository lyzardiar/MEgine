# subtask_0c5878a6：SFE-09 归档与事务复核

候选 e3eab3896336ebeae10256a1c6da6425d966b8b0；规格 `docs/designs/physics-2d-surface-effector.md` §3、§4.2。当前 HEAD eb80970d；两份目标测试文件的 Git blob 与候选一致。未改代码。父单受管 Cargo 负责执行测试；复核时 `G:/work/github/MEgine/tmp/docs-artifacts/task_a7a77bce/` 仅有 `test-me-physics.log`，`test-me-scene.log` 与 `test-me-editor.log` 均不存在，故以下源码断言不冒充候选实测通过。

| 项目 | 证据及判定 |
| --- | --- |
| 旧 RON | `crates/me-scene/tests/fixtures/edge-collider-round3/legacy61.mscene.ron` 来自 10a6d11，SHA-256 `2bd1833b19159f286ae21663d0168ee875879ab9eadc748a34eea578cd8a491d`。归档测试 25–64 行断言缺省组件、快照、保存重开与 sidecar 字节/GUID；待父单日志。冻结 Editor EC-08 实测旧 RON 加载、查询、保存重开通过，原文件运行前后哈希一致。 |
| 更早 BIN | 同目录 `legacy61.mscene.bin` 为 MSCENE61，SHA-256 `ccca0cac79761c27355a051cb4239dfa69d36f54c7467c760156c4749f825311`；冻结 Editor EC-08 实测加载、查询、保存重开通过，源哈希不变。MSCENE65 `crates/me-scene/src/format/fixtures/surface_effector_legacy_v65.bin` SHA-256 `b332357610ecb19379d295cf1f05a4fed2b12c4d5784fe7f8840a978e198ce7d`，来源及合入前 Player 写入记录见 `docs/test-records/subtask_ec38f766.md`；本次未运行该 BIN。 |
| 紧邻 BIN | MSCENE67 `crates/me-scene/src/format/fixtures/surface_effector_mainline_v67.bin` SHA-256 `f444509f0ead6e2175c09fa297d6e07e1cd6069fd6ee0df2485a733202c57ba8`；`docs/test-records/task_d11feff4.md` 第 10 行记载主干 5785a9f 生产写入器生成。归档测试 67–120 行覆盖读取、渐变及事件绑定、缺省组件、添加字段并 RON 重开及 MSCENE68 编解码；待父单日志。 |
| 新档保存重开 | 归档测试 123–159 行断言作者字段、无穷值规范化、RON 与 BIN 往返和快照恢复；这是 API/共用写入器测试，不能替代生产 Cook 与 Editor 实际保存入口的完整固定步对账。待父单日志。 |
| 撤销／重做 | `crates/me-scene/src/format/surface_effector_archive_tests.rs` 162–193 行覆盖增删、速度、层和删子树撤销重做；`crates/me-editor/src/physics_2d/surface_effector_tests.rs` 47–120 行覆盖编辑提交/取消、层选择、撤销重做、组件删除及删树恢复。待父单日志。 |
| Play／Stop | 编辑器测试 123–170 行断言运行期改字段、固定步接触、Stop 恢复字段/变换/历史和重入步数及接触清零；归档测试 142–159 行验证快照与历史重绑定。待父单日志；尚无该测试的候选实测回执。 |

## 实测

Editor SHA-256 `0df908a420ba2e7a42ac1ea9d4ca5697ef82ee0445f7e3fc55a05166ed766e54`，与候选清单一致。工作目录为本任务 worktree，命令：

```powershell
& 'G:/work/github/MEgine/tmp/shared-release-candidates/e3eab38/me-editor.exe' --nographics --verify-edge-collider-2d tmp/docs-artifacts/edge-collider-2d/subtask_0c5878a6 --edge-collider-case EC-08 --edge-collider-fixtures crates/me-scene/tests/fixtures/edge-collider-round3
```

退出 0，EC-08 1 通过、0 失败；`tmp/docs-artifacts/edge-collider-2d/subtask_0c5878a6/editor-ec08.log` 及同目录 `editor-edge-runtime-receipt.json`（SHA-256 `fe8f913336e0e7bbbec6018db737d9eddb2f040194ad8f154bd35195222058d5`）。首次将输出写到 `tmp/docs-artifacts/subtask_0c5878a6` 被入口路径约束拒绝，退出 1，日志保存在该目录；改为规定目录后通过。日志有 `legacy.prefab.ron` MissingAsset 警告。EC-08 核查旧形状及射线查询，不能证明旧版碰撞事件逐步一致，也不验证表面效应器作者字段。

## 剩余缺口

父单需补取两份 Cargo 日志并核对真实通过/失败数；新档经实际 Editor 保存重开、生产 Cook BIN 的双端 SFE-02 `Δp=(+0.600000,0)` 和旧档与原版事件一致性，不能由上述断言或 EC-08 单独证明。存在 Prefab 缺失警告时，不应将旧档全行为兼容判为通过。相关测试可复现：`cargo test -q -p me-scene --lib surface_effector_archive --message-format=short`；`cargo test -q -p me-editor surface_effector_ --message-format=short`。本次按父单分工未重复运行 Cargo。
