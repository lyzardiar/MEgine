# task_4dce55cd CPU 2D 粒子环形缓冲

## 变更与检查

- `docs/designs/particle-ring-buffer-2d.md` 定义三种模式、FIFO 替换、年龄区间、容量热调整、显式发射和重置。PRB-01 至 PRB-10 提供实现与验收输入。
- 核对 `crates/me-vfx/src/simulation.rs`、`crates/me-vfx/src/config.rs`、`crates/me-vfx/src/flipbook.rs` 及既有 CPU 粒子、碰撞、子发射和脚本发射规格。
- `python tmp/docs-artifacts/task_4dce55cd/verify-spec.py` 退出码 0。独立复算 PRB-01 至 PRB-03 的 21 个步／模式状态及对应替换、拒绝、到期和终值统计。14 个 PCG 整数样本、10 条相对路径以及 10 个 PRB 编号检查通过。结果保存在 `tmp/docs-artifacts/task_4dce55cd/verify-spec.txt`。
- `git diff --cached --check` 退出码 0。`git diff --cached --name-status -- docs` 退出码 0，暂存内容只有规格与本记录。
- Git 暂存规格 SHA-256 为 `ae28aa4cab1df1c039becdcb2eb6eda1eb873314c94a531675e0e9838f248cc6`。

## 待实现后批次验证

- 在共享模拟内核运行 PRB-01 至 PRB-10，随后核对 Editor、Native／Web Player 的无头提取与旧格式迁移。本次为纯规格交付，未运行时测试。
- 集成关注点包括碰撞寿命损失与循环年龄的交界、全局满池的等量替换、Clear 前后队列，以及旧 BIN 的版本分流。
