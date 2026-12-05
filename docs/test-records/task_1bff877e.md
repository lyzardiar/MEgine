# Canvas 拖放实现与候选验证

任务 `task_1bff877e`。以 `db1296b` 为六个子单的集成点，最终集成基于 `rewrite/v2` 的 `3c8c9e6`，原始定向检查基线为 `ab5ca59`。正式夹具来自 `task_1a94f7a2` 的 `e4d89d8`，场景入口为 `assets/canvas-drag-drop/scenes/Main.mscene.ron`。

## 变更路径与验证范围

- `crates/me-ui/src/drag_drop.rs`、`crates/me-scene/src/{canvas_drag_drop.rs,canvas_transaction.rs,format/}`。共享清洗与轴向裁决、组件注册、RON/BIN、`MSCENE58` 到 `MSCENE59`、场景及 Prefab 两遍重绑、撤销重做。
- `crates/me-ui-bridge/src/{canvas_drag_drop.rs,canvas_drag_input.rs,canvas_draw/drag.rs}`。共享拖放会话、捕获仲裁、命中与透传、取消和投递配平、提示抑制边界、瞬态幽灵与颜色、回放 Trace。
- `crates/me-base/src/script_hooks.rs`、`crates/me-script/src/{drag_drop.rs,lifecycle/drag_drop.rs,host_api/dispatch/drag_drop.rs,sdk_behavior.d.ts}`。八钩子、根画布路由、冻结事件、脚本宿主读写与否决时的暂存回滚。
- `crates/me-editor/src/{controls.rs,game_input.rs,game_nav_bridge.rs,scene_ops.rs,inspector_drag_drop.rs,inspector_drag_drop_actions.rs,headless_canvas/drag_drop.rs}`、`crates/me-player/src/canvas.rs`。双端输入消费、Stop 静默恢复、作者入口、窄栏布局与无头验收。集成时将工具栏 Stop 判定放在 Game 输入模块，`controls.rs` 对基线零净增。
- `crates/me-ui-bridge/src/canvas_nav_input.rs` 和 `canvas_drag_drop/tests.rs`。保留文本和 IME 对 Esc 的优先级，并覆盖预编辑、文本编辑、拖放依次消费 Esc 的路径。

## MSCENE59 合入

主干先用 MSCENE58 引入渲染纹理。本次合入将拖放升为 MSCENE59，保留 MSCENE57 的原始图片布局和 MSCENE58 的渲染纹理布局。MSCENE58 冻结结构逐项比对主干，实体的 80 项字段及归档属性、场景的 6 个字段一致。旧档迁移时拖放字段为空。

| 命令 | 退出码 | 实际结果 |
| --- | ---: | --- |
| `python scripts/check-arch.py` | 0 | MSCENE59 集成树检查 26 个 crate，45 条文件行数软告警。 |
| `git diff --cached --check` | 0 | 合并暂存区通过空白检查。 |
| `git merge-tree --write-tree --name-only origin/rewrite/v2 50eb97e` | 0 | 与最新主干 `d7ee032` 无冲突，主干归档仍为 MSCENE58，预检树指纹 `2e66d977747f0997373389564d2e221d5c7195db`。 |
| `cargo --config profile.dev.package.me-script.debug=1 test --locked -q -p me-scene --lib drag_drop render_texture` | 1 | Cargo 拒绝第二个位置参数，未运行测试。 |
| `cargo --config profile.dev.package.me-script.debug=1 test --locked -q -p me-scene --lib -- drag_drop render_texture` | 0 | 8 过，0 失败，361 项过滤。覆盖 MSCENE57 真实旧档、MSCENE58 渲染纹理迁移、MSCENE59 往返、Prefab 每实例绑定和事务撤销重做。 |
| MSCENE59 合并提交钩子 | 0 | 资产侧车检查 118 项，缺失、未跟踪和错误均为 0。 |

## MSCENE58 集成点快速检查

| 命令 | 退出码 | 实际结果 |
| --- | ---: | --- |
| `python scripts/check-arch.py` | 0 | 检查 26 个 crate，45 条文件行数软告警。 |
| `git diff --check rewrite/v2` | 0 | 集成差异通过空白检查。 |
| `node --check crates/me-script/src/host_api.js` | 0 | QuickJS 宿主包装层 JS 语法检查通过。 |
| `git commit` 的资产侧车检查 | 0 | 检查 111 项资产，缺失、未跟踪和错误均为 0。 |
| `git merge-tree --write-tree --name-only origin/rewrite/v2 808b877` | 0 | 候选代码与基线预检无冲突，树指纹 `fd7a5753b0326fed340e12fee533e9dba247e106`。 |
| `cargo test --locked -q -p me-script --lib canvas_drag_drop_rolls_back_all_writes_and_fuses_only_the_failing_slot` | 0 | 1 过，0 失败，80 项过滤。覆盖冻结、根路由、回调否决、异常、超时、回滚与单槽熔断。 |
| `cargo test --locked -q -p me-editor drag_drop`，首轮 | 101 | 共享缓存中的 `me-script` 缺 3 个确认已由当前源码导出的拖放类型，导致 `me-scene` 7 个接口错误。保留共享缓存，刷新当前工作树的 `me-script/src/lib.rs` 和 `me-base/src/script_hooks.rs` 时间戳后重试。 |
| `cargo test --locked -q -p me-editor drag_drop`，重试 | 0 | 候选 `808b877` 上 6 过，0 失败，360 项过滤。 |
| `cargo test --locked -q -p me-ui-bridge --lib canvas_drag_drop::tests`，首轮 | 101 | 同一脚本接口错误，未进入测试运行。 |
| `cargo --config profile.dev.package.me-script.debug=1 test --locked -q -p me-ui-bridge --lib canvas_drag_drop::tests` | 0 | 6 过，0 失败，157 项过滤，含新增 IME、文本和拖放 Esc 优先级用例。只改变 `me-script` 的调试信息档位以重新生成依赖产物，共用 `target/`。 |
| `cargo test --locked -q -p me-editor game_canvas_`，首轮 | 101 | 同一脚本接口错误，未进入测试运行。 |
| Editor 拖放重试产出的 `me_editor-fce427024b4622a6.exe game_canvas_ --quiet` | 101 | 7 过，1 失败，358 项过滤。文本 Esc 及工具栏 Stop 用例通过，单步 Tab 连发仍失败。 |

复用子单已经执行的定向结果。归档 `cargo test -q -p me-scene --lib format::drag_drop_tests` 4 项通过，退出 0。共享运行时 `cargo test -q -p me-ui-bridge --lib canvas_drag_drop::tests` 5 项通过，退出 0。Player `cargo test --locked -q -p me-player focus_lost_discards_queued_and_late_text_and_keys_but_applies_geometry` 1 项通过，退出 0。具体构建基线与子单日志路径见同目录的对应 `subtask_*.md`。

## 固定步焦点复审

主干和送审版均从对应提交导出固定源码快照，使用同一受管 Cargo 队列、共享 `G:/work/github/MEgine/target`、Cargo 1.100.1（`3acc79c0c`）和 rustc 1.100.1（`20ddd0171`，`x86_64-pc-windows-msvc`）。两端执行 `cargo test --locked -q -p me-editor game_canvas_focus_step_advances_repeat_once_by_fixed_dt`。本机主干在首条命令排队期间被推进，那次运行从正式对照排除。

| 版本 | 完整提交 | 实际运行 | 退出码 |
| --- | --- | --- | ---: |
| 主干 | `d7ee032093ef11ae28c6836e362b32498f48ca17` | `crates/me-editor/src/game_input/text/tests.rs:296:5`，0 过、1 失败 | 101 |
| 送审版 | `8c77a325782155b1db3cf5dce8f686aa9b9acaa7` | `crates/me-editor/src/game_input/text/tests.rs:321:5`，0 过、1 失败 | 101 |

两端实际失败断言均为 `assert!(after.is_some_and(|entity| Some(entity) != before));`。两个运行均已通过前置断言，确认按下 Tab 后焦点移出确认按钮，推进 `0.390 s` 后焦点保持，单步进入暂停、步数为 1 且模拟时钟推进一个 `fixed_dt`。

| 输入阶段 | 主干与送审版 |
| --- | --- |
| 单步前 | 测试注入一次 Tab 按下，未注入松开。帧末清理按下边沿，平台保持 Tab。 |
| 切入暂停 | `flush_game_pointer_observed` 先同步生命周期，`clear_frozen_input` 清除保持键和本帧边沿。 |
| 固定步导航 | 从清理后的平台输入生成 `nav_frame`，Tab 不在 `keys_down` 或 `keys_just_pressed` 中，无法触发 Tab 连发。 |

输入状态来自源码对照。两端的测试函数、`step_play_frame_with`、`flush_game_step`、`sync_game_lifecycle`、`clear_frozen_input`、`clear_all_holds` 和 `nav_frame` 逐字一致。对照复现主干已有问题，未发现拖放引入或加重此失败的证据，本轮提交复审记录。

主干固定快照首轮遇到 5 处 `me-audio` 接口的 E0599，退出 101，未进入用例。四个被报缺失的接口均存在于固定快照源码。只刷新快照中相关源码的时间戳，使用同一命令和共享缓存重试，得到上表的主干实测结果。原始日志位于 `tmp/docs-artifacts/task_1bff877e/` 下的 `focus-step-d7ee032-pinned.log`、`focus-step-d7ee032-retry.log` 和 `focus-step-8c77a32.log`。

## 待批次验证与风险

- 本单签收后，`task_d4f324bc` 冻结候选并运行 Editor `--nographics --verify-canvas-drag-drop <out>`，再按 `docs/designs/canvas-drag-drop-ue.md` §4.2 跑 Player 回放并对账 DD-08。覆盖 DD-01～DD-07、Esc／右键动作消费、失焦首点恢复、200 px Inspector 与 Stop 前后的场景和视觉结果。`task_56a2173a` 使用同一候选走查视觉。
- 当前代码树包含 `CanvasRuntime::tooltip_input_boundary()` 和其定向断言。提示解析器尚未接入该接口，提示气泡的实际冷计时需要在提示功能合流后验证。
- QA 原始证据写入 `tmp/docs-artifacts/testing-batches/canvas-drag-drop/`，本次架构检查输出为控制台摘要。
