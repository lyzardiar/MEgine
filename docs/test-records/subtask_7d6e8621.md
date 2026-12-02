# subtask_7d6e8621｜Canvas Scrollbar 场景、Play 与 Prefab 归档

- 变更路径为 `crates/me-scene/src/format.rs`、`format/{binary,canvas_bindings,legacy,scrollbar_archive_tests}.rs`、`format/legacy/`、`prefab_instance.rs`、`prefab_instance/references.rs`、`prefab_diff.rs`、`prefab_diff/fields.rs` 和 `prefab_variant.rs`。
- 以 `8bd5bfa` 的字段顺序和 rkyv Skip 属性冻结 `MSCENE39`，新版本写入 `MSCENE40`。旧 RON 的 `ui_scrollbar` 默认省略。第二遍解析用于场景、Play 快照、Prefab 实例和字段补丁，显式 `Missing(id)` 保持原身份。
- 旧档见证由 `8bd5bfa` 原写入器通过 `cargo run --locked --offline -q -p me-scene --example scrollbar_v39_witness --message-format=short` 生成，退出 0。最小固定见证在 `crates/me-scene/src/format/fixtures/scrollbar_v39.{bin,ron}`，BIN SHA-256 `d599cc6a29abe4a17ac67d6f5daf546d4f689b6916b495ea8eb7bf76cd88734f`。另生成共用夹具 `Legacy39.mscene.bin`，SHA-256 `03d7c7e60578b8e3d39f02e0d9605491f394c72e1417cd553aeaf725917ab7eb`。主工作区原始证据及编码器源码在 `tmp/docs-artifacts/testing-batches/subtask_7d6e8621/`。
- 静态对照确认历史归档根结构和 64 个实体字段与基线一致，包含仅内存快照字段的 rkyv Skip。未重写更早的归档布局。
- 验证范围为 SB-05／SB-08 的旧档读入、作者字段往返、同号 Missing、Play 快照、Prefab 引用与字段补丁。运行 `cargo test --locked --offline -q -p me-scene --lib --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-scene.debug=0 -- scrollbar_archive --test-threads=1`。原始证据保存在 `tmp/docs-artifacts/subtask_7d6e8621/`。
- 实现提交 `630f9c3` 的定向测试在共享缓存及受管队列通过 **4 项**、失败 **0 项**，退出 **0**。覆盖旧 ScrollRect 字段等值、MSCENE40 往返、Play 稳定 ID 和新句柄、Prefab 导出／实例化／变体补丁、同号 Missing 及跨场景粘贴。主工作区日志 `tmp/docs-artifacts/testing-batches/subtask_7d6e8621/archive.log`，SHA-256 `294abcce8e43f94b8ccebecc92e57a2fbcf542f0c45f527dfc6613a0cd78274e`。首轮测试编译因一条断言访问私有字段退出 101，改用公开归档结果后通过，原始回执为同目录 `archive-first.log`。
- 待集成批次验证双端 SB-05／SB-08 的绘制、事件、Play 宿主入口与原 ScrollRect 回归。运行时组件、剪贴板引用收集和事务由并行组件单交付。
