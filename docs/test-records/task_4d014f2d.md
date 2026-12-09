# task_4d014f2d · CPU 2D 粒子环形缓冲

## 变更

- `crates/me-vfx/src/config.rs` 保存三种作者模式和循环区间。 `crates/me-vfx/src/simulation.rs`、`emission.rs` 和 `simulation/` 共用固定步寿命、按出生序号替换、缩容、显式出生和 Clear／Stop／Restart。探针按需记录固定步事件，普通帧保留累计计数。
- `crates/me-scene/src/format/` 将新 BIN 写为 MSCENE70，保留 MSCENE48–69 的旧粒子布局和更早迁移入口。 `prefab_diff/fields.rs` 将模式和区间注册为一个覆盖值。Cook 展开 Prefab 后沿同一归档入口写入作者配置。
- `crates/me-editor/src/inspector_particle_2d*` 按 360／200 px 安排 Main 和循环区间。区间编辑、校验、Undo／Redo 共用组件事务。 `particle_preview_ui/layout.rs` 读取最近完成快照的池占用、替换计数和发射结束状态。

## 快速检查

- `git diff 7a01828 --check` 退出 0。对涉及的 Rust 源文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>`，语法解析退出 0。
- 对照基线 `7a01828` 核对 MSCENE69 的 31 个粒子字段及 89 个实体字段，顺序一致。
- 固定旧 BIN 位于 `crates/me-scene/tests/fixtures/particle-ring-buffer-v69.bin`，共 97,148 字节，SHA-256 `2aae1a44d5ea98541e90a1b39d446bb9080291238fc185cff77b4a1b7cda5fcf`。升级前 Editor 执行 `--nographics --verify-particles-2d-noise tmp/docs-artifacts/task_4d014f2d/baseline-v69`。工具完成 MSCENE69 写入和自读后，因其噪声验收缺少 `witness/Legacy44.mscene.bin` 退出 1。生成日志为 `tmp/docs-artifacts/task_4d014f2d/baseline-v69.log`。

## 待批次验证

- `task_cb831a8c` 在同一共享候选上执行 PRB-UE 正常输入与离屏抓帧，留存产物 SHA-256、图形后端、控件矩形和场景截图。跨包 Player/Cook 回归随共享候选执行。
- 环形模式下超大请求可合并连续有效的替换。对能使部分随机初态溢出的极端有限变换，仍按请求判断可入池性，以保留精确计数和原粒子。
