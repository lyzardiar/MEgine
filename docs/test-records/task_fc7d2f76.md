# task_fc7d2f76 · SW-05 离屏探针

本单接续 `74baad2` 的探针源码。340／200 px 均按换装 UE §4～5 覆盖组根和 Shared 成员 Edit／Play／Pause、Independent Rig Edit、折叠态、Stop 后的双向焦点流、导航按钮及 Stop 图标子节点的实际点击。F14 和再次 Play F0 保留组根及成员抓帧。F16 对两个 Inspector 的每行拒绝文案同时检查布局边界和离屏像素。

## 文件

- `crates/me-editor/src/headless_skinning_2d/swap.rs` 记录逐步焦点、点击、实体 ID、F16 行矩形和错误色像素。
- `crates/me-editor/src/scene_ops.rs`、`crates/me-editor/src/inspector_skin2d.rs`、`crates/me-editor/src/inspector_skin2d/swap.rs`、`crates/me-editor/src/workspace.rs` 恢复 Stop 后的焦点并将目标滚入可见范围。
- `crates/me-editor/src/controls.rs`、`crates/me-editor/src/keyboard.rs`、`crates/me-editor/src/game_input.rs`、`crates/me-editor/src/headless_canvas.rs` 接通工具栏焦点与共用的实时／离屏布局。
- `scripts/verify-sprite-skinning-2d-swap.py` 提供只依赖 Editor 的两档入口。

## 本次定向检查

- `git diff --check` 退出 0。
- `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 退出 0，7 对资产、3 组网格、6 个探针帧。夹具 SHA-256 为 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。
- Editor 定向编译命令为 `cargo build --locked --offline --message-format=short -p me-editor --bin me-editor`。提交时在共享队列中等待执行。
- 两档命令为 `crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir "$env:CARGO_TARGET_DIR/debug" --commit <Editor 源码提交> --output tmp/docs-artifacts/task_fc7d2f76`。Editor 二进制就绪后执行，报告与离屏帧落在指定目录。

待批次验证为冻结 Release 候选上的 Editor／Player 验收及视觉复审。离屏探针逐行检查 F16 裁切和渲染，文案的视觉可读性由视觉复审确认。
