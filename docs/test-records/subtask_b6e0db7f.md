# subtask_b6e0db7f · 复合碰撞体 2D 共享回放与 CO-01～03

依据 `docs/designs/composite-collider-2d.md` §5～6。Editor 与 Player 通过同一个 `Host::load/app` 契约运行相同的 RON 输入、F0 同步及逐帧 `tick_fixed_once`。

## 交付边界

- `crates/me-editor/src/headless_composite_collider_2d/runtime.rs` 提供 `Host`、`run` 与 `Replay`，供 Player 以 `#[path]` 引用。注册并行子单 `subtask_6ec30677` 的 `runtime/remaining.rs` 中 `co_04`、`co_05`、`co_06`。普通点使用 `sample`，显式点过滤用 `sample_filtered`。回执支持用例汇总观测和逐步观测。
- `runtime/cases.rs` 校验 CO-01 的 F0、连续 210 步、支撑法线、接缝和 Enter。CO-02 执行双向掩码、分层及排除归属查询，并逐步核对触发事件。CO-03 对照三矩形及 Polygon 顺逆序，含继承镜像的 F0／F1。
- `runtime/sample.rs` 将查询、位姿、接触、事件、组发布与成员状态转成稳定 ID。每端写 `{host}-runtime-receipt.json`，schema 为 1。输入列含生成的 RON 路径，复跑可从 `repro` 取得参数。用例失败保留已采集步和输入，回执写入后返回非零。

## 检查与待测

- `git diff --cached --check` 退出 0。独立子单的编译输入包含并行交付的 `remaining.rs` 和宿主接线，集成验证会明确列出来源。
- 待使用同一提交的 Release Editor／Player 对账 CO-01～06 与 CO-07。风险重点是正式场景加载后 F0 的稳定绑定、关闭掩码后的触发对称性及旧 Rapier 句柄退役。证据目录 `tmp/docs-artifacts/composite-collider-2d/`。
