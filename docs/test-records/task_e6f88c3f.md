# task_e6f88c3f · Canvas 本地化 UE-LC-06 定向复验

## 变更与基线

- `crates/me-editor/src/viewport_tabs.rs` 与 `crates/me-editor/src/kit.rs` 按实际控件宽度、内边距和间距计算 GameToolbar 的完整布局预算。预算不足时用紧凑布局，语言预览入口与切换按钮沿用规格 §5.1 的宽度分档。
- `crates/me-editor/src/inspector_canvas_controls.rs` 给禁用的实体槽位图标容器使用 `::Disabled` 展示名和透明命中。绑定后，Ping 和 Clear 按钮保留动作 ID，图标作为 `::ic` 子节点冒泡。
- `crates/me-editor/src/headless_localization.rs` 和 `crates/me-editor/src/headless_localization_authoring.rs` 复用 UE-LC-06 门禁，收紧工具条为精确零溢出，核对完整动作集合，并分别检查 Caption Image 未绑定时的展示节点与绑定后两个图标的实际路由。无头入口沿用其他 Editor 探针的 8 MiB 工作线程栈，以支持 Windows Debug 复跑。
- 复用 `task_c9a40580` 的 `260854a` 冻结报告 `tmp/docs-artifacts/task_c9a40580/260854a/editor/editor_localization.json`，路径相对主工作区。SHA-256 `25742558c22d8cafde2b8e910d9c2a502c93bc2c4532069bc5e31ad9353722c4`。原命令退出 1，工具条 581 档中 15 档溢出，首档 660 px，最大 15 px。LocaleDropdown 有 2 个展示节点命名失败。

## 快速检查

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 0 | 26 个 crate、45 条软行数告警，与基线计数相同。 |
| `git diff --check` | 0 | 差异格式检查通过。 |

## 复验命令与证据

从本任务工作树运行，复用受管 Cargo 与主工作区的共享 `target/`。

```powershell
cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-localization tmp/docs-artifacts/task_e6f88c3f/editor
```

首次运行编译完成，Windows Debug 主线程栈溢出，退出 `-1073741571`。诊断用 VS Build Tools 的 `editbin /NOLOGO /STACK:8388608 <Debug Editor 临时副本>`，再对临时副本执行 `--nographics --verify-localization tmp/docs-artifacts/task_e6f88c3f/stack-diagnostic`，两条命令均退出 0。诊断报告保存于主工作区 `tmp/docs-artifacts/task_e6f88c3f/stack-diagnostic/editor_localization.json`，SHA-256 `37a994f37c8e9a2e801c6e9eb9557e9738f9606c9902f5c2c8dfabe39465de6a`。

修复提交 `7fcf6d7` 使用上述标准 Cargo 命令复验，退出 **0**，`failures` 为 `[]`。正式报告位于主工作区 `tmp/docs-artifacts/task_e6f88c3f/editor/editor_localization.json`，SHA-256 `37a994f37c8e9a2e801c6e9eb9557e9738f9606c9902f5c2c8dfabe39465de6a`，与诊断报告一致。验证用临时项目已自动清理。

- GameToolbar 覆盖 220～800 px 全部 581 个整数宽度，失败 0，最大横向溢出 0 px，零重叠、零圆角细条、零命中遗漏。
- 880×640 工作区的 Inspector 实测外宽 200 px、内宽 184 px。StringTable、UiText、LocaleDropdown 的未绑定和绑定状态均通过；全组零溢出、零重叠、零命中遗漏、零未命名展示子节点。UiText 的 1 条细线为 0 圆角。未绑定时发现两个 `::Disabled` 展示名，绑定后两个 `::ic` 实际命中均解析到对应 Ping／Clear 动作。

## 批次验证范围

Release 冻结、独立 Player 双分辨率和 Editor／Player 像素对账由后续 QA 批次覆盖。该改动涉及 Editor 工具条宽度和共用实体槽位的禁用态，批次覆盖 Game 工具条 Canvas 诊断和 Pixel Perfect 状态、Inspector 实体槽位的定位和清除操作。
