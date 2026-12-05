# task_b963ed50 · VC-05 Base 后备摘要

依据 [Inspector UE §1–2、§4](../designs/camera-virtual-2d-ue.md) 修复 F78／F11。上游留存的 F78 回执显示 Inspector 为 200 px，摘要单行宽 197 px，超出扣除左右各 8 px 后的 184 px 内容区。

## 变更范围

- `crates/me-editor/src/inspector_virtual_camera_2d.rs` 按内容宽度和 11 px 字体度量显示摘要。空间不足时复用按词换行，预留文本控件自身的 2 px 余量。
- `crates/me-editor/src/headless_frame_debugger/virtual_camera_2d/author.rs` 为回放记录摘要各行的布局矩形和文字度量。
- `scripts/verify-virtual-camera-2d.py` 核对宽栏空槽 F00、窄栏失格／断链 F78、窄栏清空两槽 F80 的全文、逐行边界和各槽诊断，同时保留原有焦点、预览、硬切与 Undo／Redo 检查。

## 定向验证

- `git diff --check` 与 Python AST 解析、Pillow 导入均退出 0。
- `cargo build --locked --offline -p me-editor --bin me-editor --message-format=short` 复用主工作区共享 `target/`，退出 0。
- `python scripts/verify-virtual-camera-2d.py --inspector-only --editor (Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe') --output G:/work/github/MEgine/tmp/docs-artifacts/task_b963ed50` 退出 0，预编译 Editor 的无头执行退出 0，81 步通过。原有焦点遍历、预览与硬切、断链及 Undo／Redo 恢复检查全部通过。首跑宿主退出 0，驱动退出 1，原因是宽度断言以整数比较布局浮点值。修正比较类型后用同一 Debug 二进制复跑通过。
- F00 栏宽 639 px，摘要宽 197 px，单行全文可见，双槽均为 `Unassigned`。F78 和 F80 栏宽均为 200 px，内容区为 x=1408–1592，两行从 x=1408 起，布局宽分别为 159 px、38 px，文字度量为 157 px、36 px。F78 的槽 1 为 `Candidate or ancestor inactive`，槽 2 为 `Missing reference`。F80 两槽均为 `Unassigned`。
- 原始回执位于主工作区 `tmp/docs-artifacts/task_b963ed50/run-c5be94a40c16/`。`receipt.json` SHA-256 为 `e83b6be3ca303ee30f04d39118e0cd2f77e67b90d4b8e1a27951f5cd61aad0a8`，`editor/frames.json` SHA-256 为 `075358e241d225a109af5ce1f466844709058cc10493b632d052ffd1651cca13`。

下游批次待复核正式 Release 候选的 Editor／Player 矩阵与存档往返。本次改动位于 Editor 摘要展示及其回放，运行时候选决策、作者字段和存档格式沿用原路径。
