# subtask_79b4a490 · Canvas 拖放共享运行时

## 变更范围

- `crates/me-ui/src/drag_drop.rs` 提供归一化、物理像素阈值、滚动轴仲裁及视觉令牌。
- `crates/me-ui-bridge/src/canvas_drag_drop*`、`canvas_drag_input*`、`canvas_pointer.rs` 和相关入口实现共享会话、唯一顶层候选、声明式动作、取消配平、脚本否决和回放 Trace。
- `crates/me-ui-bridge/src/canvas_draw/drag.rs` 与绘制流输出瞬态预览及接收区乘色，场景宿主 `crates/me-scene/src/script_host/drag_drop.rs` 接入脚本读写及运行时计数。

## 定向检查

定向 Cargo 检查使用归档 `19ff9e5`、脚本 `c936eb7` 和本单源码。归档提交中的拖放枚举和归一化代码与本单逐字节对齐。已审阅宿主提交 `db57273` 的失焦、取消与 Stop 接线。

| 命令 | 结果 |
| --- | --- |
| `python scripts/check-arch.py` | 退出码 `0`，覆盖 26 crates。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更文件>` | 19 个 Rust 文件全部通过语法解析，退出码 `0`。 |
| `git diff --cached --check` | 退出码 `0`。 |
| `cargo check -p me-ui-bridge --message-format=short` | 通过，退出码 `0`，Dev 检查耗时 1 分 14 秒。 |
| `cargo test -q -p me-ui-bridge --lib canvas_drag_drop::tests` | 重试退出码 `0`，5 个通过，0 个失败，157 个过滤。首轮退出码 `1`，编译时引用的 `me-script` 缺少组合源码已定义的拖放类型及宿主方法。刷新参与构建的源码时间戳后重试通过。 |

本地检查摘要为 `tmp/docs-artifacts/subtask_79b4a490/result.txt`。

## 待批次验证

- 在同一冻结候选中运行 `DD-01` 至 `DD-08`，核对 Editor 和 Player 的双分辨率回放、脚本否决、鼠标与宿主失焦。无头复现命令见 `docs/designs/canvas-drag-drop-ue.md` §4.2。
- Tooltip 共享边界已接到指针、滚动、键盘和焦点输入。当前候选源码尚无 `UiTooltipTrigger` 消费端，待 Tooltip 合入后验证冷态恢复和压制。
