# subtask_aa5cfd32 · Canvas 虚拟列表运行态

按 `docs/designs/canvas-virtual-list.md` §1.4、§2.2～2.5、§3.2～3.3、§4.4 实现。

## 变更范围

- `crates/me-ui-bridge/src/canvas_virtual_list.rs` 管理同帧布局、稳定键对账、瞬态模板行、滚动请求及公开状态。
- `crates/me-ui-bridge/src/canvas_virtual_list_input.rs` 管理行按压身份、SubmitLatch、滚出清理和方向键／手柄跟焦。
- `crates/me-ui-bridge/src/canvas_virtual_list_script.rs` 接通脚本滚动队列及 Bind、Recycle、Click、ValueChanged 回调。
- `crates/me-ui-bridge/src/canvas*.rs`、`crates/me-ui-bridge/src/lib.rs` 接入现有 Canvas 布局、遮罩、滚动与交互入口。
- `crates/me-ui-bridge/tests/canvas_virtual_list_runtime.rs` 增加 7 个定向无头用例，覆盖万行骤缩、同窗重排释放、热池过期取消、模板闭合引用与 IME、跨行跟焦与 SubmitLatch、Dropdown、编辑预览。

## 快速检查

| 命令 | 本次结果 |
| --- | --- |
| `python scripts/check-arch.py` | 退出 0，检查 26 个 crate，45 条文件长度软警告。 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true <本单 Rust 文件>` | 16 个文件语法解析，均退出 0。 |
| `git diff --cached --check` | 暂存差异检查通过。 |
| `cargo check --locked -p me-ui-bridge --message-format=short` | 已提交受管队列，等待退出码。 |
| `cargo test --locked -q -p me-ui-bridge --test canvas_virtual_list_runtime` | 已提交受管队列，等待用例结果。 |

架构检查原始输出在 `tmp/docs-artifacts/subtask_aa5cfd32/check-arch.txt`。本地验证集使用 `vl-math` 候选 `1c0bdbb`、`vl-script` 候选 `454ba3d` 和同轮 `vl-scene` 工作树契约。依赖源码覆盖未纳入本单提交。

## 待批次验证

将本单与 `vl-math`、`vl-scene`、`vl-script` 合入同一候选后复跑上述 Cargo 命令。由下游执行 §4.4 的 Editor Game／Player `F00..F27` 双端对账、全行程池容量、Stop 与 RON/BIN 零残留，以及旧 Mask/Scroll 与 Content Fit 回归。作者工具和冻结 Release 验收依赖同轮集成版本。
