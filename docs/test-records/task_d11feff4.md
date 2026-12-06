# 2D 表面效应器与编辑入口集成记录

任务 `task_d11feff4` · [固定步传送带接触规格 §1～4](../designs/physics-2d-surface-effector.md)

## 集成范围

| 候选 | 主要路径与实现 |
| --- | --- |
| `f952eff` | `crates/me-physics/src/surface_effector2d.rs`、`world2d.rs`、`world2d/{one_way,step,surface_effector}.rs`。同步作者配置，按接触投影速度，合并边界和单向钩子，刷新持久接触并唤醒动态体。 |
| `52b6626` | `crates/me-scene/src/format.rs`、`format/{binary,legacy/v65,spawn,prefab_edit,upgrade}.rs`、`canvas_transaction.rs`。旧 RON 缺省，新写 MSCENE66，旧 BIN 走冻结布局；场景快照、Prefab、字段及组件事务恢复作者配置。 |
| `81fd8d5` | `crates/me-editor/src/physics_2d/`。Inspector 搜索、启用、速度和层掩码，Scene 显示带 offset 的方向预览，Play 字段进入运行事务。 |
| `253e662` | `crates/me-scene/src/surface_effector_2d_probe{.rs,/cases.rs}`、`crates/me-editor/src/headless_surface_effector_2d.rs`、`crates/me-player/src/surface_effector_2d_replay.rs`。Editor 读作者 RON，Player 读 Cook BIN，按同一 schema 记录 SFE-01～07 的 26 个变体。 |

四个候选均已由平台合入当前任务分支，`git merge-base --is-ancestor <候选> HEAD` 对四项均退出 0。`git diff --check b0da2bf..HEAD -- crates/me-physics crates/me-scene crates/me-editor crates/me-player docs/test-records` 退出 0。基线写入 MSCENE65，集成分支保留 `v65` 冻结读法并写入 MSCENE66。

## 定向检查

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
- 基线 IK2D 测试编译修复后，运行 `cargo test -q -p me-editor surface_effector_ --message-format=short`。该组 3 个用例覆盖 Inspector 事务、Play／Stop、Scene 方向与可见性，本轮未执行。
- `task_a7a77bce` 在同一集成提交冻结 Release Editor、Player 和生产 Cook CLI。使用 `assets/physics-2d-surface-effector/` 生产 Cook，Editor 指向作者项目，Player 指向 Cook 输出。两端命令均为 `--nographics --verify-surface-effector-2d <out.json> --surface-effector-project <project-dir>`，再运行 `python scripts/verify-surface-effector-2d.py --editor <editor.json> --player <player.json>`。报告、Cook 日志和二进制指纹由批次存档到 `tmp/docs-artifacts/task_a7a77bce/`。
- 同批补齐 SFE-09 的原生保存、重开和 Play／Stop 运行证据；`task_9612d5af` 在同一候选完成 SFE-10 的离屏检查。重点观察方向、窄栏和单向叠加，以及 Game／Player 捕获隔离。
