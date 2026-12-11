# task_48a64b6e｜2D 相对关节规格验证记录

- 变更路径为 [relative-joint-2d.md](../designs/relative-joint-2d.md) 与本记录。
- 复核输入为现有关节规则、运动学目标同步、场景版本和生产 Cook 路径。查阅 `crates/me-physics/src/joints2d.rs`、`crates/me-physics/src/world2d.rs`、`crates/me-scene/src/format.rs`、`crates/me-scene/src/format/binary.rs`、`crates/me-cli/src/build_cmd.rs` 与 `crates/me-cli/src/package_scenes.rs`。
- 执行 `python tmp/docs-artifacts/task_48a64b6e/verify_spec.py`，退出码 0。独立复算 12 组数值，包含静态、移动目标、自动捕获与最短弧、限力限矩和半步长、禁用、世界连接、双动态与偏心施力、旧档见证体自由运动。用例编号、相对链接、归档版本和 Cook 源码路径检查通过。
- 已安排实现后按功能批次执行 RJ-01～RJ-09。归档解码、失效恢复、双端实际固定步及生产 Cook 尚未执行。规格中的探针参数需由实现候选提供。
- 重点运行风险为运动学目标速度的采样时序、偏心冲量限幅和 Prefab 实例引用重映射。分别由 RJ-02、RJ-04／RJ-07、RJ-09 覆盖。
- 本地复算脚本和日志位于 `tmp/docs-artifacts/task_48a64b6e/`。
