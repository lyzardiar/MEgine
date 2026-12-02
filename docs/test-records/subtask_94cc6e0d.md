# subtask_94cc6e0d｜Scrollbar Inspector 拾取与作者事务

## 变更范围

- `crates/me-editor/src/inspector_standard_control_actions.rs` 及子模块接入组件头、轴、Handle／ScrollRect 稳定引用、独立 Value／Size，以及按槽位的诊断与失败反馈。
- `crates/me-editor/src/inspector_canvas_control_actions.rs` 及子模块复用 Canvas 候选和输入入口。`controls.rs`、`keyboard.rs`、`inspector_2d_actions.rs`、`workspace.rs`、`physics_2d/focus.rs`、`inspector_prefab.rs`、`scene_document.rs`、`state.rs` 接入菜单、鼠标、键盘与槽位焦点恢复。反馈状态保存在 `inspector_canvas_controls/appearance.rs`。
- 轴切换按创建单的模板矩形更新轨道、手柄和轴，批量提交后一次 Undo 可恢复。轨道自定义尺寸和独立作者数值随绑定往返保留。重绑与清空复用 `BindCanvasControl`。
- 布局单使用 `scrollbar_binding_issue(world, owner, slot)` 读取当前引用的原因和修复文案，使用 `scrollbar_rejected_pick(state, owner, slot)` 读取该槽最近一次拒绝的原因。Locate 根据引用目标是否存活启用。

## 定向验证

单包验证使用共享 `target/`。组合候选包含创建单 `79b914c`、本单 `7ffb10e` 和布局单 `0d31a31183dd490280ce62af92391510359bd2a9`。定向测试源码与布局修复提交 `07316242e5367a54c0435a89e18c1e090891eba3` 一致，合入后的父分支可直接复跑。

| 命令或操作 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 0。 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true` 逐文件解析 | 18/18 本任务 Rust 文件通过，退出 0。 |
| 提交门禁 `scripts/check-arch.py` | 退出 0，25 个 crate，24 条文件长度软警告。首次触发 `controls.rs` 1000 行硬上限，合并到原输入分派行后通过。 |
| `git merge-tree --write-tree 7ffb10e 79b914c` 与 `git merge-tree --write-tree 7ffb10e 0d31a31` | 均退出 0。 |
| `cargo check -p me-editor --tests --message-format=short` @ `0d31a31` | 退出 1。9 条诊断均来自布局文件 `crates/me-editor/src/inspector_standard_controls/scrollbar.rs`。第 56 行调用 `kit::text` 时缺少 `FontKind` 参数，第 163 行测宽闭包缺少 `&str` 标注导致后续可变借用编译失败。 |
| `cargo test -q -p me-editor --bin me-editor standard_inspector_scrollbar` | 退出 0，3 通过、0 失败，270 过滤。 |
| `git merge-tree --write-tree 438498d 0731624` | 退出 0，树对象 `751c73df21df4ea28187ada6977eb4594ac312ee`。 |

相关回归用例覆盖轴切换、矩形 Undo／Redo、重复选择、过期的拾取项、重绑、清空、Missing 稳定 ID、存活失效目标 Locate、Play 写入拦截、实际点击和键盘取消。

定向测试前在工作副本补入 `FontKind::Sans` 并将测宽闭包参数标注为 `&str`。与布局单后续提交 `0731624` 对账，该文件 SHA-256 均为 `67edcd8b007851578eccc9eac293d1227b1a6a1bb9387736bdbdf628339665af`。临时工作副本已清理。

原始定向日志位于 `tmp/docs-artifacts/subtask_94cc6e0d/me-editor-scrollbar-tests.log`，SHA-256 为 `c9902bb58f9beddc25720e8803640686ac311899ed5ae75c8d74da1ad01e7eaf`。

## 待批次验证

父任务集成后按 SB-07 使用冻结候选测量 200 px 实际命中矩形与裁剪边界，并按 SB-08 核对双端 Play／Stop 保存与恢复。原始证据约定在 `tmp/docs-artifacts/canvas-scrollbar/`。本子单提供定向命令回执。
