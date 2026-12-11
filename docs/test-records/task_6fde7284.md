# task_6fde7284 Inspector 通用控件

规格为 `docs/designs/inspector-shared-controls.md` 的 INS-01 至 INS-07。

## 变更

- `crates/me-editor/src/insp_widgets.rs` 提供按字体实测宽度和控件占位换行的属性行、就近换行的提示、20 px 复选点击区和按视觉行排列的焦点顺序。
- `crates/me-editor/src/inspector_panel.rs` 的 Transform 在宽栏对齐 XYZ 并预留锁槽，在窄栏将锁放入标签行。数值输入沿用原 Transform 提交和 Undo 路径。
- `crates/me-editor/src/inspector_2d.rs` 保留 Sprite 的原资源选择和排序绑定，增加排序错误及资源缺失提示。资源选择器支持通过悬停和焦点查看完整名称。
- `crates/me-editor/src/{controls,keyboard,workspace,inspector_actions,inspector_2d_actions,prefab_ops}.rs` 接入命中、键盘路由、折叠焦点及编辑状态。`crates/me-editor/src/inspector_canvas_controls/appearance.rs` 绘制聚焦轮廓和资源提示。
- `crates/me-editor/src/{inspector_particle_2d,inspector_particle_2d_ui}.rs` 保留 Prewarm 已存值并明确依赖禁用状态，沿用 Burst 草稿和作者事务。
- `crates/me-editor/src/inspector_shared_controls_tests.rs` 提供三个样本的定向回放。各样本覆盖 368 和 200 逻辑 px，并核对布局树、指针命中、键盘事件及实际作者数据。`crates/me-editor/src/inspector_particle_2d_tests.rs` 核对窄栏组件标题的文字与边界。
- `crates/me-editor/src/{main,headless}.rs` 将现有抓帧和 M3 参数分发移入离屏模块，保持分发顺序、参数及输出路径，并满足入口文件的行数门禁。

## 本次检查

| 检查 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 差异完整性 | `git diff --check` | 退出 0 |
| Rust 源码语法 | 改动的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout`，丢弃标准输出 | 退出 0，未写入源码 |
| PowerShell 语法 | PowerShell Parser 解析 `scripts/replay-inspector-shared-controls.ps1` | 退出 0，无解析错误 |
| 架构门禁 | `python scripts/check-arch.py` | 退出 0，检查 26 个包，57 条软上限提示 |
| 单包检查 | `cargo check --locked -p me-editor --message-format=short` | 首次受管命令退出 1。共享 `target` 的 `windows-link`、`foldhash` 和 `allocator-api2` 依赖文件写入报 Windows `os error 3`。同命令重试，日志为 `tmp/docs-artifacts/task_6fde7284/cargo-check-retry.log` |
| 三样本定向回放 | `cargo test --locked -q -p me-editor --bin me-editor inspector_shared_controls -- --nocapture` | 受管命令退出 1。编译在基线 `scene_sprite_adaptive.rs:10` 报 `E0433`（`bevy_ecs` 未解析），在 `headless_sprite_normal_2d/capture.rs:132` 报 `E0425`（`trace` 缺失）。实际执行 0 个用例 |

## 待批次验证

修复基线编译错误后先复跑三样本定向用例，再用同一 QA 候选复验焦点对比度、静止数字、禁用状态像素及 Prefab Revert 焦点路线。定向用例检查实际矩形、文字宽度、交互与作者数据。候选抓帧用于核对最终绘制。

从仓库根目录运行下列入口。脚本复用上游场景、视口、DPI、粒子回放和 Prefab 正对照入口，产物位于 `tmp/docs-artifacts/task_6fde7284/`。

```powershell
pwsh -NoProfile -File scripts/replay-inspector-shared-controls.ps1 -Editor <候选Editor.exe> -ParticleReplay -PrefabReplay
```
