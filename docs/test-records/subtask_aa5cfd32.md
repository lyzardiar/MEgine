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
| `cargo check --locked -p me-ui-bridge --message-format=short` | 受管命令退出 1。首轮本地跨分支快照在 `me-scene` 报 64 个错误，包含旧档 `EntityRecord.ui_virtual_list` 初始化缺失、脚本适配接口缺失和过期的 `TextEditState`。未编译到桥接包。 |
| `cargo test --locked -q -p me-ui-bridge --test canvas_virtual_list_runtime` | 首轮退出 1，`me-scene` 编译在 `src/format/legacy.rs:196` 报 E0063，旧档转换缺少 `ui_virtual_list`。`src/script_host/virtual_list.rs:74` 报 E0502，作者配置的不可变借用跨越了运行态可变借用。0 个用例执行。 |
| 同一测试命令，追加本地兼容性覆盖 | 复跑退出 101。共享增量中的 `me-script` 产物不含当前工作树已有的 `virtual_list_api`，`me-scene` 报 E0407、E0432、E0433，0 个用例执行。 |
| `cargo test --locked -q --config profile.dev.package.me-script.opt-level=1 --config profile.dev.package.me-ui.opt-level=1 -p me-ui-bridge --test canvas_virtual_list_runtime` | 正式候选 Release 构建取得共享队列后，本单停止仍在排队的定向重编命令。0 个用例执行。 |

清理临时依赖后的架构检查输出在 `tmp/docs-artifacts/subtask_aa5cfd32/check-arch-delivery.txt`，SHA-256 `33c8af7fb7786ab64058b85fac68a10167951d05ae741344552f0ff2b01f8fba`。本地验证集使用 `vl-math` 候选 `1c0bdbb`、`vl-script` 候选 `454ba3d` 和同轮 `vl-scene` 工作树契约。追加复跑在临时覆盖中初始化旧档 `ui_virtual_list`，提前取得 `static_count`，并使用现有 `TextEdit`。临时覆盖已清理，未纳入版本。复跑输出在 `tmp/docs-artifacts/subtask_aa5cfd32/cargo-virtual-list-test.txt`，SHA-256 `298dd9a08e8f6118b1c2bcddf507ccc676ac92c46fdadb7b8977a8a1f65efaF0`。

## 待批次验证

将本单与 `vl-math`、`vl-scene`、`vl-script` 合入同一候选后复跑上述 Cargo 命令。由下游执行 §4.4 的 Editor Game／Player `F00..F27` 双端对账、全行程池容量、Stop 与 RON/BIN 零残留，以及旧 Mask/Scroll 与 Content Fit 回归。作者工具和冻结 Release 验收依赖同轮集成版本。

上游合入检查需覆盖 `vl-scene` 候选 `147d712` 的 `format/legacy.rs` 旧档转换，以及 `vl-script` 候选 `0b8ebfa` 的 `script_host/virtual_list.rs` 借用冲突。两处源码可用 `cargo check --locked -p me-ui-bridge --message-format=short` 在集成候选复现。
