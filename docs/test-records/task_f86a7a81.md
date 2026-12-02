# 热重载 HR-02 固定 Release 源码导航复验

**验收通过，冻结 Editor 已登记交接给 `task_7b760de8`。** 候选 `90358bd0259b7f402fb61c5ccd723c4ff59e62d6`，Windows x64 MSVC Release。Editor SHA-256 为 `6c8ae64aff705c275cd71dac99117793fcf71a1de32fc65d8332665e3ae2864e`，构建前后源码树一致且干净。[候选清单](../../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-90358bd/candidate.json) · [交接回执](../../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-90358bd/editor-handoff-task_7b760de8.json)

## 变更与范围

- `crates/me-editor/src/headless_script_hot_reload.rs` 和 `crates/me-editor/src/headless_script_hot_reload/capture.rs` 新增可选 `--capture-hr02`，用真实 F4 拒绝状态绘制 Inspector 和 Console 两个面板。无头检查记录两处操作发给 IDE 的目标参数。
- 按 `docs/designs/script-play-hot-reload.md` §3～4 复验作者定位与拒绝回滚。17 个夹具输入与旧候选及修正交付一致。原 D12、Player 与动画回执保留，现有热重载入口一并执行本身覆盖的其它 HR 分支。

## 实际命令与结果

| 命令 | 结果 |
| --- | --- |
| 受管队列中执行 `cargo build --locked --offline --release -p me-editor --message-format=json-render-diagnostics` | 退出 0 |
| `<冻结 Editor> --engine-info` | 退出 0，Windows x64 Editor |
| `<冻结 Editor> --nographics --verify-script-hot-reload <输出目录> --capture-hr02` | 退出 0，41 条记录，两张 1280×1080 抓帧 |
| `python -B <证据目录>/verify-navigation-release.py` | 退出 0，独立复核候选、旧失败、三组导航、F4 真值和帧尺寸 |

| 场景 | Inspector 与 Console |
| --- | --- |
| HR-02 宿主拒绝 | 均定位 `B.ts:12:63`。旧 Release 将 `eval_script:111:82` 作为主位置，完整堆栈保留。 |
| 初始化直接抛错 | 均定位 `B.ts:12:49`。 |
| TS 语法诊断 | 均定位 `step.ts:2:21`。 |

三种拒绝状态均保持 F4 的 A 位置 X=22、计数 4 及 A／B／U 活动代序号 `[1,1,0]`，动画累计两次派发和两次槽提交，候选零半提交。首轮 720 px 取证中 Inspector 控件落在画面下方，回放退出 1。1080 px 复跑的两个真实面板均通过取证检查。[首轮记录](../../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-90358bd/../release-293c3b1/first-run-receipt.json) · [复跑对照与截图路径](../../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-90358bd/comparison.json)

本单 Release 定向验收已完成。IDE 跳转以正式导航处理入口生成的参数为验证边界。原始证据位于 `tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-90358bd/`。
