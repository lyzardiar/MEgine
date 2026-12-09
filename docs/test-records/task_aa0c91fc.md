# Canvas 渐变归档往返版本断言

任务 `task_aa0c91fc`。`crates/me-scene/src/format/image_linear_gradient_tests.rs` 使用写入端的 `binary::SCENE_BIN_MAGIC` 检查新档文件头。当前写入版本为 `MSCENE69`。保留冻结 `MSCENE65`、旧 RON 及两种 `MSCENE66` 布局的读取断言。

## 定向验证

- `git diff --check` 退出 0。
- 在修复提交 `f1da115550da048c2d722565407243968d4c15c6` 对应代码运行 `cargo test -q -p me-scene --lib -- image_linear_gradient reads_both_mscene66 --test-threads=1`，退出 0，5 通过、0 失败、425 筛除。
- 当前 BIN/RON 场景、Prefab Variant 物化及 Cook 数据往返均通过，旧 `MSCENE65`、缺字段 RON、两种 `MSCENE66` 布局及覆盖事务也通过。跨包及 Release 回归按批次执行。
- 原始日志为 `tmp/docs-artifacts/task_aa0c91fc/me-scene.log`，SHA-256 为 `fe4f099c5c9692a14645a2f9cd9c7466c4e3cf4d23f891e1732102c11806e4db`。
