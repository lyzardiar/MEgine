# task_fc7d2f76 · SW-05 离屏探针

本单接续 `74baad2` 的探针源码。340／200 px 均按换装 UE §4～5 覆盖组根和 Shared 成员 Edit／Play／Pause、Independent Rig Edit、折叠态、Stop 后的双向焦点流、导航按钮及 Stop 图标子节点的实际点击。F14 和再次 Play F0 保留组根及成员抓帧。F16 对两个 Inspector 的每行拒绝文案同时检查布局边界和离屏像素。

## 文件

- `crates/me-editor/src/headless_skinning_2d/swap.rs` 记录逐步焦点、点击、实体 ID、F16 行矩形和错误色像素。
- `crates/me-editor/src/scene_ops.rs`、`crates/me-editor/src/inspector_skin2d.rs`、`crates/me-editor/src/inspector_skin2d/swap.rs`、`crates/me-editor/src/workspace.rs` 恢复 Stop 后的焦点并将目标滚入可见范围。
- `crates/me-editor/src/inspector_skin2d/swap_view.rs` 在 Play／Pause 和存在绑定诊断的 Shared 成员显示 Inspect Library。
- `crates/me-editor/src/controls.rs`、`crates/me-editor/src/keyboard.rs`、`crates/me-editor/src/game_input.rs`、`crates/me-editor/src/headless_canvas.rs` 接通工具栏焦点与共用的实时／离屏布局。
- `scripts/verify-sprite-skinning-2d-swap.py` 提供只依赖 Editor 的两档入口。

## 本次定向检查

- `git diff --check` 退出 0。
- `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 退出 0，7 对资产、3 组网格、6 个探针帧。夹具 SHA-256 为 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。
- 候选 `bbbd0b7` 运行 `cargo build --locked --offline --message-format=short -p me-editor --bin me-editor` 退出 0。二进制 SHA-256 为 `cd5fc316018cf1cc0f9384a589e7dfd85f5dd798c2ed52e417f5861c2b7484bb`。
- 首轮两档均退出 1，正常 Shared Edit 的 Author Part 后出现了额外的 Inspect Library 焦点。修复后重编。首轮报告及日志位于主工作区 `tmp/docs-artifacts/task_fc7d2f76/check-1/`，报告 SHA-256 为 `c1ebd8c86d2c0faecd571ce204d4553435e63b6bb0dc75de74e75472ed0054c1`。
- 两档命令为 `python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir <冻结 Editor 目录> --commit <Editor 源码提交> --output tmp/docs-artifacts/task_fc7d2f76/check-2`。报告与离屏帧落在指定目录。

待批次验证为冻结 Release 候选上的 Editor／Player 验收及视觉复审。离屏探针逐行检查 F16 裁切和渲染，文案的视觉可读性由视觉复审确认。
