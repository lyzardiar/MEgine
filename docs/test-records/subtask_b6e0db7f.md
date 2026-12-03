# subtask_b6e0db7f · 复合碰撞体 2D 共享回放与 CO-01～03

依据 `docs/designs/composite-collider-2d.md` §5～6。Editor 与 Player 通过同一个 `Host::load/app` 契约运行相同的 RON 输入、F0 同步及逐帧 `tick_fixed_once`。

## 交付边界

- `crates/me-editor/src/headless_composite_collider_2d/runtime.rs` 提供 `Host`、`run` 与 `Replay`，供 Player 以 `#[path]` 引用。注册并行子单 `subtask_6ec30677` 的 `runtime/remaining.rs` 中 `co_04`、`co_05`、`co_06`。普通点使用 `sample`，显式点过滤用 `sample_filtered`。回执支持用例汇总观测和逐步观测。
- `runtime/cases.rs` 校验 CO-01 的 F0、连续 210 步、支撑法线、接缝和 Enter。CO-02 执行双向掩码、分层及排除归属查询，并逐步核对触发事件。CO-03 对照三矩形及 Polygon 顺逆序，含继承镜像的 F0／F1。
- `runtime/sample.rs` 将查询、位姿、接触、事件、组发布与成员状态转成稳定 ID。每端写 `{host}-runtime-receipt.json`，schema 为 1。输入列含生成的 RON 路径，复跑可从 `repro` 取得参数。用例失败保留已采集步和输入，回执写入后返回非零。

## 检查与待测

- `git diff --cached --check`、架构检查和资产配对钩子退出 0。后台定向 `cargo check -q -p me-editor --message-format=short` 退出 0，复用共享 `target/`，余一条既有 Polygon 字段未读警告。
- 首次联调使用的早期 `remaining.rs` 有一处点查询签名不匹配（E0308，退出 1）。刷新 CO-04～06 输入后复检通过。临时联调输入由并行子单提供，均已从本工作树撤回。Editor 宿主 SHA-256 为 `8c83bacd57245d8a7c3d2435e0135721756ce7097ba092dcc4654c3e48d4feae`，CO-04～06 源码为 `40fb5a56f738cf5351096cd0e162b53d526e6fedc39b37097d529c50d1aff29b`，物理句柄探针为 `382c4555bbe3e980fcb5ba9968cca2cb1298b15f24bdc57b3615be7a51339960`。
- 编译证据在 `tmp/docs-artifacts/composite-collider-2d/subtask_b6e0db7f/me-editor-check.{log,exit}`，日志 SHA-256 为 `70c8eb2b2dd95e58198f41b827790ada65ccd94daa43ebae742309ca854ca951`。
- 集成时在 Player 的 `crates/me-player/src/composite_collider_replay.rs` 引用 `#[path = "../../me-editor/src/headless_composite_collider_2d/runtime.rs"]` 并把已加载生产会话的 Host 交给 `run(host, "player", output, args)`。本次静态核对时并行 Player 入口已接 CO-07 归档，CO-01～06 调用留在集成接线。复跑使用 `me-player --nographics --verify-composite-collider-2d <证据目录> --composite-collider-saved-ron <Editor RON> --composite-collider-saved-bin <Editor BIN>`，检查同目录的 `player-runtime-receipt.json`。
- 待用同一 Release 候选执行双端 CO-01～06，并对账夹具 SHA-256、F0、逐步数据及 CO-07。风险重点是生产加载后的稳定绑定、掩码单边关闭和旧 Rapier 句柄退役。证据根目录为 `tmp/docs-artifacts/composite-collider-2d/`。
