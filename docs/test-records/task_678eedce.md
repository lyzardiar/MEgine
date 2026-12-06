# task_678eedce · Editor 固定步 Canvas Tab 连发

## 变更范围

- `crates/me-editor/src/game_nav_bridge.rs` 与 `crates/me-editor/src/game_input.rs`：普通暂停保留已被 Canvas 消费且仍按住的 Tab。手动单步只把保持态交给 Canvas 的既有导航路径，用一个 `fixed_dt` 推进连发计时。物理松键、失焦和离开 Game 捕获清除保持态。
- `crates/me-editor/src/game_input/text/tests.rs`：扩展固定步用例，验证暂停期间松开并重新按下 Tab 不会触发连发。补充拖放 Esc 取消吞掉残余松键，随后首点立即生效的 Editor 回归。

## 定向验证

基线为 `2fc3cef1f0c7173ab7e5b4e6d06fe23bd944274c`。原故障断言及双基线实测见 `docs/test-records/task_1bff877e.md`。本次使用 Cargo 与 rustc 1.100.1，在后台运行。

| 命令 | 实际结果 | 退出码 | 原始日志（相对产物目录） |
| --- | --- | --- | --- |
| `cargo test --locked -q -p me-editor game_canvas_` | 9 项通过、0 项失败。覆盖 `game_canvas_focus_step_advances_repeat_once_by_fixed_dt`、失焦清理、文本／IME 优先级、Stop 恢复及拖放取消后首点。 | `0` | `me-editor-game_canvas.log` |
| `cargo test --locked -q -p me-ui-bridge --test action_routing` | 4 项通过、0 项失败、1 项默认忽略。通过项覆盖失焦中立门禁、宿主输入归属与重绑。默认忽略项 `parses_authoritative_fixture` 依赖指定的 RON 夹具。 | `0` | `me-ui-bridge-action_routing.log` |

Editor 原始日志 SHA-256 为 `06968e7ebbad9aa664227cfdafcff1bdf36de617db2cb6fdf608196f51188a14`。
动作路由原始日志 SHA-256 为 `09b45cdc106b13636aaeb6277a815223a42b53f4029271681f04c1f8caed2130`。受测实现提交为 `f7efb2fd85672c1c63ad3c75ef80fb12cb603e0f`。

## 待批次验证与风险

按批次复用候选构建与 Editor／Player 无头场景回放。重点覆盖按住 Shift+Tab 时跨多个单步的反向焦点序列，以及冻结、失焦和重绑状态切换。原始日志留在仓库根目录的 `tmp/docs-artifacts/task_678eedce/`。
