# task_17bd63db · Input Actions 项目设置与双槽编辑

## 交付范围

- 合入数据层 `e1e6995644a4`、共享面板 `2c7b8e2d3a29` 和三入口 `2728524385db`，与含 Editor／Player 运行态实现的 `rewrite/v2` 基线 `ceffccc2a4f4` 联调。合流保留项目设置 Audio Mixer 分类及窗口失焦时的混音拖拽收尾。
- `crates/me-editor/src/input_actions_ops.rs`、`input_actions_ops/` 管理旧项目默认预览、显式原子 Create、名称校验、双槽冲突事务和独立草稿历史。Project Settings、Window > General > Input Actions 与工程配置 Inspector 共用草稿。
- `crates/me-editor/src/input_actions_panel.rs`、`input_actions_panel/` 提供三档布局、键盘和鼠标五键捕获、纯修饰键、下拉选择、焦点回退、Editor Host Key、覆盖对比和恢复。
- `crates/me-editor/src/input_actions_editor.rs`、`scene_ops.rs` 接入 Play 的共享动作求值器。面板显示实时动作状态，捕键启动取消正在进行的动作，改绑和恢复通过求值器当场应用。默认 Play 使用内存覆盖，Stop 返回原工程草稿。
- `crates/me-editor/src/input_actions_editor_checks.rs`、`headless_input_actions.rs` 将 IAB-01 和 IAB-12 纳入 `me-editor --nographics --verify-input-actions <dir>`。成功回执写入 `<dir>/run-*/editor-authoring.txt`。IAB-12 使用真实 Play 资源验证面板改绑、恢复、Stop 草稿隔离和工程文件字节。

## 定向验证

| 命令 | 结果与证据 |
| --- | --- |
| `git diff --check`、`git diff --cached --check`、`git diff --cached --name-status -- docs` | 退出 0。合流无未解决冲突，文档暂存区仅收录测试记录。 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true <本轮修改的 Rust 文件>` | 7 个文件语法解析通过，退出 0。 |
| `python scripts/check-arch.py` | 25 个 crate，45 条既有行数告警，退出 0。日志 `tmp/docs-artifacts/task_17bd63db/architecture.log`，SHA-256 `7843c76c891594568deb6eb86980218a7ff6526d05d37e1f91e38983af03e4c2`。 |
| `npm run check:asset-meta` | 96 个资产检查通过，缺失 0、未跟踪 0、错误 0，退出 0。 |
| `cargo test --locked -q -p me-editor --bin me-editor input_actions -- --nocapture` | 代码候选 `c7c5493f7356` 复跑 12 通过、0 失败、348 筛出，退出 0。IAB-01 和 IAB-12 均通过，含 Play 沙箱断言。日志 `tmp/docs-artifacts/task_17bd63db/editor-input-actions.log`，SHA-256 `ff9e17f230a1e492fee434cef4138e1501c6bdd78d06213d735ccaf7c89df18f`。 |
| `git merge-tree --write-tree HEAD origin/rewrite/v2` | 对主线 `c85ba264d8d3` 预检无冲突，退出 0。证据 `tmp/docs-artifacts/task_17bd63db/merge-preflight.txt`。 |

首轮定向测试 11 通过、1 失败，退出 101。IAB-01 固定 Tab 次数在合流纳入 Audio Mixer 后少一步，已改为逐项校验实际分类顺序。首轮日志 `tmp/docs-artifacts/task_17bd63db/editor-input-actions-initial.log`，SHA-256 `b412a7b7ca1b954120ef1c05927f27b9e1c9171ad48afebdb877fa7a7443f2cb`。本轮原始日志同步到主工作区同名证据目录。

分片回执记录数据层 4 项、面板 6 项和三入口 IAB-01／IAB-12 2 项通过。各自验证范围和日志指纹见 `docs/test-records/subtask_7ba65484.md`、`docs/test-records/subtask_f8dc8cfd.md`、`docs/test-records/subtask_1dc5b1e7.md`。

## 批次验证

- `task_f22d7740` 使用冻结的 Release 候选运行 `python scripts/run-input-action-truth.py --player <player> --editor <editor> --out <dir>`，覆盖统一 Editor 无头验收及 Player F01–F18、F16 跨进程重开。另验证坏覆盖回退、旧项目兼容和打包回归。保留 Editor 的 `editor-authoring.txt` 和双端回放取证。
- `task_26eba7bc` 走查 200 px 项目设置与运行态键鼠反馈。
