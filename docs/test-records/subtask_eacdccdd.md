# subtask_eacdccdd · A1–A5 共用夹具与报告

- 变更范围为 `crates/me-scene/src/scene_switch.rs`、`crates/me-scene/src/scene_switch/verify_additive.rs` 及其子目录。由 Editor、Player 各自的无头适配器提供帧边界、纹理驻留和 Stop 取证。
- `python scripts/check-arch.py` 退出 0，25 个 crate 检查通过，44 条既有文件长度告警。对新增 Rust 文件执行 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 语法解析，退出 0。对 `requests.js` 执行 `node --check`、对 `behavior.js` 执行 `Get-Content -Raw <文件> | node --input-type=module --check`，均退出 0。
- `cargo check -p me-scene --message-format=short` 退出 0，检查后移除了唯一的未使用导入。提交前 `git diff --cached --check` 和 `npm run check:asset-meta` 退出 0，92 项资产无错误。暂存文档只有本任务记录。
- `cargo test -q -p me-scene --lib scene_switch::verify_additive::tests` 首轮退出 1，测试误用了场景目录的私有字段。已改用公开的 `enabled()`，复跑已加入受管构建队列。测试覆盖两个角色的启动路径、内部引用与相同作者 ID、故障资产、夹具重跑，以及失败报告落盘。单测产物位于 `tmp/docs-artifacts/task_480c1742/fixture-*`。
- 待批次在同一集成候选上执行 `me-editor --nographics --verify-additive-scene tmp/docs-artifacts/task_480c1742/editor` 和 `me-player --nographics --verify-additive-scene tmp/docs-artifacts/task_480c1742/player --project tmp/docs-artifacts/task_480c1742/editor/sandbox`。分别对账输出下的 `verification.json`，确认 A1–A5、Editor Stop 与 Player 不适用标记。双端 GPU 驻留、宿主实测帧边界与 Stop 恢复以集成结果为准。
