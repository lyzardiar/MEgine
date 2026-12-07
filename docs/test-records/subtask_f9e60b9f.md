# subtask_f9e60b9f｜CapsuleCast2D 原生查询

- 变更路径：`crates/me-physics/src/capsule_cast2d.rs`、`crates/me-physics/src/capsule_cast2d/tests.rs`、`crates/me-physics/src/lib.rs`、`crates/me-physics/src/world2d/edge.rs`。
- 验证范围：规格 §1–3 的 CC-01～07 原生查询，包含快照过滤、圆形扫掠对照、闭集切触、固定身份反序注册、全局等距窗口、同实体复合子块和开放边。
- 定向命令：`cargo test -q -p me-physics capsule_cast2d::tests`，使用受管 Cargo 和主工作区共享 `target/`。
- 首次执行退出 1，两个等距夹具漏传 Layer 参数，已修正。暂存差异检查 `git diff --cached --check` 退出 0。
- 修正后复测退出 0，11 项通过、0 项失败、107 项按过滤条件未运行，测试执行耗时 0.02 秒。
- 待批次验证：QuickJS 两个入口的参数解析和排除冲突、CC-08 源／Cook 固定步对账、CC-R 射线／圆形／旋转盒扫掠回归。
- 合流风险：脚本桥接和 Player 的 Cook 快照行为需由上述集成批次确认。
- 验证产物：本次测试以 CLI 汇总为证据，无独立抓帧或导出产物。
