# subtask_1dc5b1e7 Input Actions Editor 三入口

## 变更

- `crates/me-editor/src/input_actions_editor.rs` 持有唯一的面板状态，供 Project Settings、停靠窗和工程配置 Inspector 共用。Editor 输入路由提供本地键鼠、滚动和剪贴板接线。
- `crates/me-editor/src/{modal_windows,dock_host,menus,project_panel,inspector_panel,asset_db}.rs` 接通入口和工程文件直选。工程根目录兼作资产根目录时，配置文件也从普通资产索引排除。
- `crates/me-editor/src/input_actions_panel/interaction.rs` 为 Project Settings 提供分类栏与面板控件之间的正反向 Tab 切换。
- 上游共享面板候选为 `fd8129c`，已纳入本分支祖先。

## 定向检查

| 命令 | 范围 | 实际结果 |
| --- | --- | --- |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true <改动的 Rust 文件>`、`git diff --cached --check` | 18 个 Rust 文件语法解析与暂存差异检查 | 均退出 0。证据位于 `tmp/docs-artifacts/subtask_1dc5b1e7/static.txt`。 |
| `python scripts/check-arch.py` | 仓库架构门禁 | 退出 0，检查 25 个 crate。首轮发现 `controls.rs` 超出硬上限 1 行，已修正。复跑证据位于 `tmp/docs-artifacts/subtask_1dc5b1e7/architecture.txt`。 |
| `cargo check -p me-editor --message-format=short` | Editor 类型检查 | 首轮退出 1，发现借用生命周期、可变 App、键盘事件所有权和恢复图标引用错误。修复后已发起重跑，受管队列未返回退出码。 |
| `cargo test -q -p me-editor --bin me-editor input_actions_editor::checks::tests -- --nocapture` | 无窗口运行 IAB-01、IAB-12 | 受管队列未返回退出码。用例运行后将写入 `tmp/docs-artifacts/subtask_1dc5b1e7/iab_01.txt` 与 `tmp/docs-artifacts/subtask_1dc5b1e7/iab_12.txt`。 |

## 批次交接

- `task_c000cec9` 的统一 `--verify-input-actions` 可调用 `crate::state::input_actions_editor::checks::{iab_01, iab_12}`。分别传入全新的工程夹具目录，返回 `Result<String, String>`。IAB-01 使用 UI 动作组中新建的 Dash，以覆盖纯 ShiftLeft 和 Mouse Right 双槽绑定。
- 合并候选后按原批次执行 Editor／Player 真值回归，核对运行态快照、命令回传及 Game 宿主快捷键。当前交付范围为 Editor 入口与输入分发。
