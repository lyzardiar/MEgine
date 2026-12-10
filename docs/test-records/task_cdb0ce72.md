# task_cdb0ce72 · Editor 粒子脚本探针编译修复

- 历史失败回执为 `1ca071d:docs/test-records/task_753a7bcb.md`。集成提交 `4fa8df3cfea254d6924e24d7f55dd5312762aa80` 的 Editor 检查退出 101，唯一编译错误为粒子脚本探针的 `Resource` 派生宏无法解析 `bevy_ecs`（E0433）。
- 本次验证基线为任务分支 `18a761a0b2315860b49d35366f95e248104f74ca`，叠加本任务的导入修复。
- `crates/me-editor/src/headless_particles_2d_script_emit/shared.rs` 将 `me_ecs::bevy_ecs` 引入模块作用域，供 `Substeps` 的 `Resource` 派生宏解析。探针数据和回放逻辑保持原样。

## 本次验证

- `git diff --check` 退出 0。
- `cargo check -p me-editor --message-format=short` 通过 PATH 中的受管 Cargo，复用共享 `target/`。退出 0，E0433 未复现。`me-ui-bridge` 报告 1 条警告，`me-editor` 报告 4 条警告，均位于本次未修改的文件。
- 日志 `tmp/docs-artifacts/task_cdb0ce72/me-editor-cargo-check.log`。SHA-256 `168a1d1f7e98b2bc3a10755d8b7099e0737d4f75f936c660b674a59e5a311584`。

## 待批次验证

- 合入后在集成候选上复验 Canvas 透明像素命中与平台效应器作者入口。两项涉及运行时行为，单包编译检查只覆盖编译门禁。
