# Canvas 渐变归档往返版本断言

任务 `task_aa0c91fc`。`crates/me-scene/src/format/image_linear_gradient_tests.rs` 使用写入端的 `binary::SCENE_BIN_MAGIC` 检查新档文件头。当前写入版本为 `MSCENE69`。保留冻结 `MSCENE65`、旧 RON 及两种 `MSCENE66` 布局的读取断言。

## 定向验证

- `git diff --check` 退出 0。
- `cargo test -q -p me-scene --lib -- image_linear_gradient reads_both_mscene66 --test-threads=1` 已进入受管构建队列。当前待测试进程返回退出码和通过数。原始日志为 `tmp/docs-artifacts/task_aa0c91fc/me-scene.log`。
- 范围包括当前 BIN/RON 场景、Prefab Variant 物化及 Cook 数据往返，另含旧档与覆盖事务。跨包及 Release 回归按批次执行。
