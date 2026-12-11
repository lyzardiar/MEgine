# subtask_3f84ccef Canvas 坐标双端回放复核

- 验收提交：`7a0182831766030e4e4ec7401eeee6afc4899eda`；当前 HEAD 为其后代，两个回放文件相对此提交无差异。证据根：`G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/`。本次未修改源码、夹具或重新编译。
- 阶段口径：45 = A 档 22 + B 档 22 + 会话重启 1；通过表示整个回调、脚本断言及提交标记均完成；中止表示回调自身中止。回调之间的夹具初始化失败单独报告。
- QuickJS：已确认通过 0、中止 0、未确认 45；不能将未确认等同于已执行或未执行。`quickjs-retry.log` 只有受管队列等待消息，`quickjs-retry.exit` 不存在，无退出码和完成证据。原 `quickjs.log` 编译失败，os error 3，不能作为重试结果。重试入口 `cargo test -q -p me-ui-bridge --test canvas_script_coordinates`；重试实际退出码未知。
- Web：通过 4、中止 0、未执行 41；A 档阶段按 0、1、20、2 顺序完成，其后在下一回调之前中止。B 档和重启回调均未执行。`web-replay/node.exit` 为 1，`bindgen.exit` 为 0。`node-stack.log` 的 EntityIndex 比较断言和 `replay-tier-call.json` 首次调用位置共同指向 `crates/me-ui-bridge/tests/canvas_script_coordinates.rs:141`，即假设 despawn 后下一次分配立即复用同一索引的夹具断言失败；这不是坐标 API 断言失败。后续阶段不可据此判定。
- 本次复现：`$env:NODE_CSC_MODULE='G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/web-replay/canvas_script_coordinates.js'; node -e 'Error.stackTraceLimit=40; require(process.env.NODE_CSC_MODULE).run_canvas_script_coordinates()'`，退出 1，复现同一 EntityIndex 断言和首档调用栈。原命令见 `replay-web.ps1`，原始栈见 `web-replay/node-stack.log`。绑定版本 0.2.130；Node v26.13.1；绑定 JS SHA-256 `CCB07D949AA32DA0850FBB11FE169F6AC6766DFAA34E2146BE33BFEBA6F28DD5`，绑定 WASM SHA-256 `BB45D53C19C0B236C993EEF102F9DE4761CCEE1B3AA01213B9752D76C4DF3697`，与 `web-replay/artifacts.json` 一致。输入及工具指纹见 `web-replay/inputs.json`。

## CSC 实测判定

下表 Web 的“部分通过”仅表示 A 档已执行的具名样本通过，不能代替完整规格通过；QuickJS 全项因缺少完成证据未确认。

| 编号 | Web 实测 | QuickJS |
| --- | --- | --- |
| CSC-01 | 部分通过：A 档开关 pixel_perfect | 未确认 |
| CSC-02 | 部分通过：A 档 | 未确认 |
| CSC-03 | 部分通过：A 档 | 未确认 |
| CSC-04 | 部分通过：A 档 | 未确认 |
| CSC-05 | 部分通过：A 档 | 未确认 |
| CSC-06 | 部分通过：A 档 | 未确认 |
| CSC-07 | 部分通过：A 档 | 未确认 |
| CSC-08 | 部分通过：A 档 | 未确认 |
| CSC-09 | 部分通过：A 档 | 未确认 |
| CSC-10 | 部分通过：A 档四边 | 未确认 |
| CSC-11 | 未执行；夹具在阶段 3 前失败 | 未确认 |
| CSC-12 | 未执行 | 未确认 |
| CSC-13 | 未执行 | 未确认 |
| CSC-14 | 未执行 | 未确认 |
| CSC-15 | 部分通过：A 档无快照及首次发布；B 档、暂存写入和重启未执行 | 未确认 |

回调脚本中的坐标 API 断言见 `crates/me-ui-bridge/tests/fixtures/canvas_script_coordinates.js:6`，Rust 回调提交标记断言见 `crates/me-ui-bridge/tests/canvas_script_coordinates.rs:41`。阶段 0、1、20、2 的完成是从失败栈、首次 tier 调用和源代码顺序推断，并非日志逐阶段打印。夹具缺陷修复后应在同一候选上重新执行双端 45 阶段；补齐 QuickJS 退出文件及完整日志，再判断两端一致性。
