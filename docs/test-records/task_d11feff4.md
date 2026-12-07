# 2D 表面效应器与编辑入口集成记录

任务 `task_d11feff4` · [固定步传送带接触规格 §1～4](../designs/physics-2d-surface-effector.md)

## MSCENE68 主干同步与 SFE-09 复验

- 在 MSCENE65 热修合入后同步 `origin/rewrite/v2` 的 `dd985a2`。沿用主干修复后的 MSCENE65 布局和两种 MSCENE66（仅渐变、仅 EventTrigger）。新增冻结读法恢复主干 MSCENE67 的渐变和 EventTrigger。含表面效应器的新布局统一写 MSCENE68。
- 主干 `8495412` 的 SFE-04 比较器、`b75a61f` 的 IK 测试修复均为当前主干祖先。比较器和 IK 测试与已同步主干版本一致。当前候选 `crates/me-physics` 与 `f952eff` 的文件相同，首轮 11 项定向结果仍适用于该求解器源代码。
- 复验变更路径包括 `crates/me-scene/src/format.rs`、`format/{binary,legacy}.rs`、`format/legacy/{v65,v67}.rs`、`format/{image_linear_gradient_tests,surface_effector_archive_tests}.rs`、`format/fixtures/surface_effector_mainline_v67.bin` 和 `crates/me-scene/tests/canvas_event_trigger_archive.rs`。日志及临时产物位于 `tmp/docs-artifacts/task_d11feff4/`。
- MSCENE67 夹具从主干 `5785a9f` 的生产 `encode_scene_bin` 取得。用 `git archive --format=tar -o <tar> 5785a9f Cargo.toml Cargo.lock crates third_party plugins assets/rigidbody-2d-interpolation` 提取到 `mainline-5785a9f/`，对齐后来合入主干的历史解码器括号热修。在原 EventTrigger 归档测试的绑定实体上添加非默认的垂直反向渐变，并将测试已有的 `cooked` 写入 `$env:ME_SFE_MAINLINE_FIXTURE`。此时主干的 `format.rs` 和 `binary.rs` 与最终同步的 `dd985a2` 相同。写入产物 `mainline-gradient-trigger-v67.bin` 原样复制入测试固定数据，11,428 字节，SHA-256 `f444509f0ead6e2175c09fa297d6e07e1cd6069fd6ee0df2485a733202c57ba8`。
- `$baseline` 指向解包源码的 `mainline-5785a9f/Cargo.toml`，`$env:ME_SFE_MAINLINE_FIXTURE` 指向产物目录的 `mainline-gradient-trigger-v67.bin`。受管队列执行 `cargo --config 'profile.dev.package.me-scene.debug=1' --config 'profile.dev.package.me-script.debug=0' --config 'profile.dev.package.me-physics.debug=0' --config 'profile.dev.package.me-anim.debug=1' test -q --manifest-path $baseline -p me-scene --test canvas_event_trigger_archive canvas_event_trigger_round_trips_through_ron_and_cooked_binary --message-format=short`，退出 0，1 通过、0 失败，日志 `mainline-v67-writer-recheck.log`。首次执行缺少最后一项包配置，复用的旧 `me-anim` 缓存缺少子状态机 API，退出 101，日志 `mainline-v67-writer.log`。
- Player 首次命令 `cargo --config 'profile.dev.package.me-physics.debug=0' --config 'profile.dev.package.me-physics.debug-assertions=false' check -p me-player --bin me-player --message-format=short` 退出 101，日志 `player-v68-check.log`。第 23 行确认从本任务工作树检查 `me-physics`，第 31 行报告 MSCENE02 实体构造缺少新增字段；已补回该版本的 `None` 缺省。
- Player 生产复查 `cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-physics.debug-assertions=false' check -p me-player --bin me-player --message-format=short` 退出 0。日志 `player-v68-recheck.log` 第 101、115、120 行分别记录当前工作树的 `me-physics`、`me-player` 与完成状态，SHA-256 `1b700a8f3b3403738422ca605928c06ccfee43eadb4e11c8580b06f04d094d53`。
- Editor 首次命令 `cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' test -q -p me-editor surface_effector_ --message-format=short` 退出 101，日志 `editor-v68-targeted.log`。初次同步的主干版本中，渐变 Prefab 回放查询闭包缺少 `mut`，同步 MSCENE65 热修后已包含该修复。
- Editor 定向复查 `cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' --config 'profile.dev.package.me-anim.debug=1' test -q -p me-editor surface_effector_ --message-format=short` 退出 0，3 通过、0 失败。覆盖作者事务、Play／Stop 恢复编辑态和撤销历史，以及 Scene 预览方向和可见性。日志 `editor-v68-recheck.log`，SHA-256 `2d1ac91166c1c579323bc4ac070a4cec21c5e92df6936debdee579f528e22d9a`。
- SFE-09 候选归档回归 `cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' --config 'profile.dev.package.me-anim.debug=1' test -q -p me-scene --lib --message-format=short -- surface_effector_archive reads_both_mscene66_branch_layouts image_linear_gradient_old_bin_and_missing_ron_field canvas_event_trigger_reads_frozen_mscene65_layout classic_camera` 退出 0，7 通过、0 失败。覆盖旧 RON、MSCENE61／65、两种 MSCENE66，以及主干 MSCENE67 上同一实体的渐变与跨实体、未绑定、自引用、显式缺失事件目标。升级后保存和重开 RON，再用生产写入器往返 MSCENE68，恢复渐变、运行期绑定与 Surface Effector 作者字段；同时验证 Play 快照、组件事务和旧文件及 `.meta` 字节。日志 `scene-v68-archive.log`，SHA-256 `5cc207d6ca67c8b48cdc20da97c011ff4bbce23b8a30dd2386bb7ab53ff4126b`。
- 静态架构检查首次在主干旧版 `scene_ops.rs` 的 1001 行门槛失败。对齐 `74fdd3e` 后运行 `python scripts/check-arch.py` 退出 0，检查 26 个 crate，49 条软门槛警告，日志 `arch-v68.log`。
- 代码候选 `fa07ddb4cf8ed99a890256d452a6eccb42e7eb73` 已推送 `origin/agentcrew/task_d11feff4`。推送后对主干 `70fbfe14c7843c6b40b164e9ad3d67abab5c8303` 执行 `git merge-tree --write-tree origin/rewrite/v2 fa07ddb`，退出 0，无冲突，合并树 `cc2501dcfe30a7d59b930a876ae68aaddbba91f5`，日志 `merge-v68-preflight.log`。

## 上轮主干同步与 SFE-09 回执（1234852）

- 实现以主干 `f6cff8485d64d896aa5edf73d86227fd9cb13995` 合入。该主干已包含 SFE-04 比较器 `8495412` 和 IK Editor 测试编译修复 `b75a61f`。MSCENE65 保留主干冻结解码；MSCENE66 按 EventTrigger 版的 87 个作者字段解码；合并布局以 MSCENE67 写入，归档同时保留事件绑定和表面效应器字段。
- MSCENE66 夹具取自该主干的 `me-scene` 生产 `encode_scene_bin`。用 `git archive f6cff84 Cargo.toml Cargo.lock crates third_party plugins assets/rigidbody-2d-interpolation` 提取源码及编译时嵌入资产到本单产物目录，在主干已有的 `canvas_event_trigger_round_trips_through_ron_and_cooked_binary` 测试中，仅在 MSCENE66 魔数断言后增加一行，将 `cooked` 写到 `$env:ME_SFE_MAINLINE_FIXTURE` 指定的文件。其余写入器和场景输入沿用该提交，测试仍执行原有绑定回读断言。
- `$baseline` 指向 `tmp/docs-artifacts/task_d11feff4/mainline-f6cff84/Cargo.toml`，`$env:ME_SFE_MAINLINE_FIXTURE` 指向同一任务产物目录的 `mainline-event-trigger-v66.bin`。`cargo --config 'profile.dev.package.me-scene.debug=1' test -q --manifest-path $baseline -p me-scene --test canvas_event_trigger_archive canvas_event_trigger_round_trips_through_ron_and_cooked_binary --message-format=short` 退出 0，1 通过、0 失败，日志 `mainline-v66-writer-assets.log`。早期两次分别在共享缓存写入及缺少嵌入资产时报错，退出均为 101，日志为 `mainline-v66-writer.log`、`mainline-v66-writer-recheck.log`。
- 夹具 `crates/me-scene/src/format/fixtures/surface_effector_mainline_v66.bin` 为 11,348 字节，由上述主干产物原样复制，SHA-256 为 `a9c364aaf858c261c3179f4b5c60df339ec111dced6d9e0d55c3bc00a1204027`。回归断言覆盖跨实体引用、未绑定项、自引用和显式缺失引用，保存并重开 RON 后通过生产 Cook 写入器编码 MSCENE67，再恢复事件绑定和表面效应器。
- 本轮构建和测试产物统一位于 `tmp/docs-artifacts/task_d11feff4/`。Player 快检的 Cargo 命令仅对 `me-physics` 使用本次命令的 debug profile 覆盖，以区分共享缓存中的旧物理依赖，并核查日志中的 `Checking me-physics` 源路径。
- `cargo --config 'profile.dev.package.me-physics.debug=0' check -p me-player --bin me-player --message-format=short` 退出 0。`player-v67-check.log` 第 253、295、300 行分别记录本候选工作树的 `me-physics`、`me-player` 与完成状态。日志 SHA-256 为 `51df2b4cd3cb2ba2415ed73d29af5b7b68bd42a4e0ea513164534ebe612c72be`。
- `cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' test -q -p me-editor surface_effector_ --message-format=short` 退出 0，3 通过、0 失败。覆盖作者事务、Play／Stop 恢复编辑态与历史、Scene 方向和可见性。日志 `editor-targeted-recheck.log`，SHA-256 为 `8c0e12db861507e0564e0f13deccb4f59759449054b5756ea84e544f29d4bcb3`。首次未加 `me-script` 命令级覆盖时，`me-ui-bridge` 因依赖缺少 `CanvasTriggerDispatch` 等导出而退出 101，日志 `editor-targeted.log`。
- SFE-09 候选归档回归 `cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' test -q -p me-scene --lib surface_effector_archive --message-format=short` 退出 0，4 通过、0 失败。覆盖主干 MSCENE66 事件绑定读回、MSCENE65／61 和旧 RON 兼容及源文件与 `.meta` 保持、新 RON 保存重开和 MSCENE67 生产写入器往返、Play 快照，以及组件和子树事务。日志 `scene-v67-archive.log`，SHA-256 为 `f1b6893ccc713e7fc350d9ca0518a3208d79e6351cdcc239f55dab6178d033e2`。
- 代码候选 `356727ac15e02685fd116bcc5e7134041e573688` 已推送 `origin/agentcrew/task_d11feff4`。推送后获取主干 `7871c4a9125c7350a83e584f9eb658444d9d999b`，`git merge-tree --write-tree origin/rewrite/v2 356727a` 无冲突，退出 0，合并树 `4af9735d414449081e6e6fa2ae2b758a94967f2b`，日志 `merge-preflight.log`。

## 首轮集成范围

| 候选 | 主要路径与实现 |
| --- | --- |
| `f952eff` | `crates/me-physics/src/surface_effector2d.rs`、`world2d.rs`、`world2d/{one_way,step,surface_effector}.rs`。同步作者配置，按接触投影速度，合并边界和单向钩子，刷新持久接触并唤醒动态体。 |
| `52b6626` | `crates/me-scene/src/format.rs`、`format/{binary,legacy/v65,spawn,prefab_edit,upgrade}.rs`、`canvas_transaction.rs`。旧 RON 缺省，新写 MSCENE66，旧 BIN 走冻结布局；场景快照、Prefab、字段及组件事务恢复作者配置。 |
| `81fd8d5` | `crates/me-editor/src/physics_2d/`。Inspector 搜索、启用、速度和层掩码，Scene 显示带 offset 的方向预览，Play 字段进入运行事务。 |
| `253e662` | `crates/me-scene/src/surface_effector_2d_probe{.rs,/cases.rs}`、`crates/me-editor/src/headless_surface_effector_2d.rs`、`crates/me-player/src/surface_effector_2d_replay.rs`。Editor 读作者 RON，Player 读 Cook BIN，按同一 schema 记录 SFE-01～07 的 26 个变体。 |

四个候选均已由平台合入当前任务分支，`git merge-base --is-ancestor <候选> HEAD` 对四项均退出 0。`git diff --check b0da2bf..HEAD -- crates/me-physics crates/me-scene crates/me-editor crates/me-player docs/test-records` 退出 0。基线写入 MSCENE65，集成分支保留 `v65` 冻结读法并写入 MSCENE66。

## 首轮定向检查

| 范围 | 命令与实际结果 |
| --- | --- |
| SFE-01～08 物理 | 复用 `subtask_5673cdf7` 的 `cargo test -q -p me-physics sfe_`，11 通过、0 失败，退出 0。当前集成的 `crates/me-physics` 与该候选一致。 |
| SFE-09 归档与事务 | 复用 `subtask_ec38f766` 的 `cargo test -q -p me-scene --lib surface_effector_archive --message-format=short`，3 通过、0 失败，退出 0。覆盖旧 RON、MSCENE65／61、新 RON 与 BIN 往返、Play 快照、`.meta` 字节和组件撤销重做。 |
| Editor 集成快检首次 | `cargo check -p me-editor --tests --message-format=short` 退出 1。共享 target 写入 `wgpu-core/448adb422ba04dc9/fingerprint/invoked.timestamp` 时发生 OS error 3，编译未到达 `me-editor`。 |
| Editor 集成快检重试 | 同命令退出 101。`crates/me-editor/src/inspector_ik2d/tests.rs:51` 报 `E0425`，`press_slider` 定义在同级 `input` 模块且为私有。该调用来自基线提交 `5b1a5d5`，IK2D 源码与 `origin/rewrite/v2` 一致。日志为 `tmp/docs-artifacts/task_d11feff4/editor-check.log`，SHA-256 为 `35c4b76909b1ffd7c22f0c563020e0c7ec8041183e0fa1608e45d9f97a70a14b`。 |
| Editor 生产目标快检 | `cargo check -p me-editor --bin me-editor --message-format=short` 首次退出 101，`me-scene` 报依赖缺少 `me_physics::SurfaceEffector2D`（E0432/E0433）。源码确认已导出，首次日志未重编 `me-physics`。受管队列自动裁剪过期缓存后，同命令重编 `me-physics` 并通过，退出 0。日志为 `tmp/docs-artifacts/task_d11feff4/editor-bin-recheck.log`，SHA-256 为 `434b1909bc98b952dbc530335a397559e727d3f34b26ebf83657853ae6affedf`。 |
| Player 生产目标首次快检 | `cargo check -p me-player --bin me-player --message-format=short` 退出 101，在 `me-scene` 报相同的 E0432/E0433，日志未显示重编 `me-physics`。更新本工作树 `crates/me-physics/src/lib.rs` 的时间戳未解决该问题，Git 内容无变化。日志为 `tmp/docs-artifacts/task_d11feff4/player-bin-check.log`，SHA-256 为 `e93a17622883197e74f03c22313dc07c983244cf23bdbcc88b0311ede9caff38`。 |
| Player 生产目标复查 | 受管队列自动裁剪过期缓存后重跑同命令，仍退出 101，首处为 `crates/me-scene/src/format.rs:24` 的 E0432。日志仍未显示重编 `me-physics`，故依赖产物与已核对的源码导出不一致，需在受管队列确认 Player 使用当前候选的物理依赖后复验。日志为 `tmp/docs-artifacts/task_d11feff4/player-bin-recheck.log`，SHA-256 为 `4a646ad2c7a85b8565357220aa3d29f92c0ab7f2d0531634f46094d79143be33`。 |

## 批次验收交接

- `task_868eab29` 的夹具和独立比较器随其任务集成，使用包含 `8495412` 的版本。SFE-04 的 X 位移从第 120 步求解后采样点计算，第 121 步仍须观察到一次 Exit。
- Editor 定向用例覆盖 Inspector 事务、Play／Stop、Scene 方向与可见性。本次返工的实际结果见上方记录。
- `task_c6433227` 在同一集成提交统一冻结 Release Editor、Player 和生产 Cook CLI，交 `task_a7a77bce` 复用并验收。使用 `assets/physics-2d-surface-effector/` 生产 Cook，Editor 指向作者项目，Player 指向 Cook 输出。两端命令均为 `--nographics --verify-surface-effector-2d <out.json> --surface-effector-project <project-dir>`，再运行 `python scripts/verify-surface-effector-2d.py --editor <editor.json> --player <player.json>`。报告、Cook 日志和二进制指纹由批次存档到 `tmp/docs-artifacts/task_a7a77bce/`。
- 同批补齐 SFE-09 的原生保存、重开和 Play／Stop 运行证据；`task_9612d5af` 在同一候选完成 SFE-10 的离屏检查。重点观察方向、窄栏和单向叠加，以及 Game／Player 捕获隔离。
