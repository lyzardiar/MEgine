# task_eaa3d0d8 · 2D Animator 单层子状态机

## 变更范围

- `crates/me-anim/src/controller/sub_state_machine_2d*.rs` 提供稳定 ID、旧档迁移、诊断、可达性及作者事务。`crates/me-anim/src/anim2d/playback.rs` 在共享固定步中解析 Entry／Exit，有序选择有效边，并复用混合、打断和相位求值。
- `crates/me-scene/src/animation_2d/` 接入 Cook／VFS 资源闭包、运行状态及脚本槽投递记录。`crates/me-scene/src/skinning_3d.rs` 与 `crates/me-anim/src/clip/skin_playback.rs` 拒绝 3D 使用扩展图。
- `crates/me-editor/src/animator_sub_state_machine.rs` 及 Animator 图、输入和历史模块接入子图作者流程。`crates/me-editor/src/headless_animator_blend_tree_1d/` 负责离屏回放。`crates/me-player/src/args.rs` 接入 Player trace 参数。
- `assets/animator-sub-state-machine-2d/` 提供原创 Clip、纹理、脚本和五个场景。`scripts/verify-animator-sub-state-machine-2d.py` 对账两端固定步 trace，并逐项与独立真值比较。

## 单任务检查

| 命令或检查 | 实际结果 |
| --- | --- |
| `cargo check -p me-scene --message-format=short` | 退出 0，类型检查通过。 |
| `cargo check -p me-editor --message-format=short` | 退出 0，类型检查通过。 |
| `cargo check -p me-player --message-format=short` | 退出 0，类型检查通过。 |
| `cargo test -q -p me-anim ssm_` | 退出 0，4 通过、0 失败。覆盖旧档迁移、ID 水位、作用域与有序竞争、非法边与入口、删除及序列化。 |
| `cargo test -q -p me-scene ssm_` | 退出 0，2 通过、0 失败。覆盖 Cook/VFS 可达闭包及组内 1D／2D 相位和事件。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更的 Rust 文件>` | 32/32 文件解析通过，退出 0，无格式修改。 |
| `npm run check:arch` | 退出 0，26 crates 检查完成，最近一次提交钩子报告 48 个软限告警。 |
| `python scripts/verify-animator-sub-state-machine-2d.py --help` | 退出 0，参数入口可解析。 |
| `npm run check:asset-meta` | 暂存后退出 0，Frostbound 检查 143 项，0 缺失、0 错误。另核对本任务 17 对资产与 `.meta`，0 个孤立文件。 |
| `git diff --cached --check` 和 `git diff --cached --name-status -- docs` | 均退出 0，文档暂存区仅含本任务记录。 |

Player Debug 无头回放五场景退出 0，独立真值校验 50/50 固定步通过。证据文件 `tmp/docs-artifacts/task_eaa3d0d8/player-truth.txt`，SHA-256 `c08e2c850fd0967b9c2e1a68a9afa3f13340a5b12d0f8dd1f0d0c433ca3d44e9`。

Editor Debug 无头回放同五场景退出 0。用下方 Python 命令对两端共 100 个固定步执行真值及逐字段对账，退出 0。摘要 `tmp/docs-artifacts/task_eaa3d0d8/dual-truth.txt`，SHA-256 `2ee331ef9a8057d3e6c95cfb26e63c381634d381ab89707dd88896893677e3e6`。

旧 Animator 场景在两端 Debug 均退出 0。F29 为 Idle/slice 7，F30 为 Alert/tick 0/slice 19，两步均无活跃混合。摘要 `tmp/docs-artifacts/task_eaa3d0d8/legacy/truth.txt`，SHA-256 `eea66888d3df30d3e946af7982c0d6681f488a4289d9f4baa270306e246421b3`。

首次 Editor 类型检查和一次无头 trace 构建退出 1，编译报依赖产物缺少 `GraphScope2D` 等新接口。后续 Editor 类型检查发现坐标闭包类型推断错误，补 `f32` 后通过。首次离屏图回放构建因受管共享目录缺失依赖输出路径（OS error 3）退出 1。首次实际离屏回放在 F3 根图活动边断言退出 1，改用固定步发布并在回放中显示 Animator 面板后重跑。前两次 `cargo test -q -p me-anim ssm_` 分别因测试导入和借用退出 1，已修正并重跑。

离屏重跑遇到两次跨工作树共享缓存错误，均退出 101。第一次复用了缺少 `GraphScope2D` 的 `me-anim` 产物，第二次复用了带 `MixerGroupDef.reverb` 的 `me-project` 产物。重跑前刷新本工作树相关源码的时间戳，保留共享 `target/`。

最终 SSM-08 Debug 离屏回放退出 0，覆盖 200 px 侧栏、删组取消和撤销／重做／重开、非法连接、Entry 拖线撤销、F3／F4 根图与子图活动边、冻结源、Pause 与单步、Stop 恢复及重进 F0。报告中的组 ID 为 6、7，边 ID 为 8～13。`graph/ssm-08.json` 的 SHA-256 为 `613291b17fb0825daa4475bc25249f535449cb656c5bb9227ef1af2686a828b2`。日志 `graph-replay-retry.log`、报告及离屏抓帧保存在主工作区的同名临时目录。

## 复跑步骤与证据路径

工作目录为项目根。日常快检使用受管 Cargo。冻结 Release 候选由 QA 提供，以下 `me-editor` 和 `me-player` 指向同一集成 SHA 的候选可执行文件。

```powershell
cargo check -p me-editor --message-format=short
cargo check -p me-player --message-format=short
cargo test -q -p me-anim ssm_
cargo test -q -p me-scene ssm_
cargo run -q -p me-editor --bin me-editor -- --nographics --project . --verify-animator-sub-state-machine-2d-graph tmp/docs-artifacts/task_eaa3d0d8/graph
me-editor --nographics --project . --verify-animator-sub-state-machine-2d tmp/docs-artifacts/task_eaa3d0d8/editor
foreach ($case in 'SubStateMachine', 'Locked', 'HardCut', 'InvalidLinks', 'InvalidEntry') {
    me-player --nographics --project . --scene "assets/animator-sub-state-machine-2d/scenes/$case.mscene.ron" --animator-sub-state-machine-2d-trace tmp/docs-artifacts/task_eaa3d0d8/player
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
python scripts/verify-animator-sub-state-machine-2d.py tmp/docs-artifacts/task_eaa3d0d8/editor tmp/docs-artifacts/task_eaa3d0d8/player
me-editor --nographics --project . --verify-animator-sub-state-machine-2d-graph tmp/docs-artifacts/task_eaa3d0d8/graph
me-editor --nographics --project . --scene assets/sprite-canvas-animation/scenes/Animator.mscene.ron --verify-animator-blend-tree-1d tmp/docs-artifacts/task_eaa3d0d8/legacy/me-editor
me-player --nographics --project . --scene assets/sprite-canvas-animation/scenes/Animator.mscene.ron --animator-blend-tree-1d-trace tmp/docs-artifacts/task_eaa3d0d8/legacy/me-player
```

SSM-05／06 trace 落在 `editor/` 和 `player/`。SSM-08 的 `ssm-08.json` 与离屏抓帧落在 `graph/`。目录均相对于 `tmp/docs-artifacts/task_eaa3d0d8/`。

两端 12 份 trace 及校验摘要也保留在主工作区的同名临时目录。该目录的 `trace-sha256.txt` 清单 SHA-256 为 `2102babee7a09364f7d60b3af8ebd796c2bb93925c22b7c064713f74b03a8980`。

批次验证包括旧场景 F29／F30、既有 1D／2D 混合树与片段事件回归。新增组内 1D／2D 定向用例检查参考相位、退出尾事件、跨界混合和重进入口。Editor 离屏回放检查撤销记录、Entry 拖线单事务、非法拖线零事务、重开后的目标定位、F3／F4 两视图高亮、Pause 与单步及 Stop／重进。截图视觉走查随 QA 候选执行。
