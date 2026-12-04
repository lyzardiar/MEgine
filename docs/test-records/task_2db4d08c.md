# task_2db4d08c · Canvas SpriteSwap Inspector

## 变更范围

- `crates/me-editor/src/inspector_canvas_sprite_swap.rs` 与 `inspector_canvas_sprite_swap/panel.rs` 接入模式、槽位及临时预览。沿用 Canvas Inspector 的属性行、Sprite 选择器、键盘焦点和组件事务。
- `crates/me-editor/src/canvas_preview.rs` 与 `compositor.rs` 在布局前解析作者场景的样本，并用当前切片的 UV 绘制按原比例缩放的缩略图。
- `crates/me-ui-bridge/src/canvas_sprite_swap.rs` 和 `crates/me-render/src/sprite_assets.rs` 提供共享状态解析及结构化资源诊断。原有场景归档布局沿用上游版本。
- `crates/me-editor/src/headless_canvas.rs` 与 `headless_canvas/sprite_swap.rs` 提供 SS-04 无头回放，并复用同一入口执行单个定向测试。

## 验证

- `git diff --cached --check` 退出 0。暂存区仅包含本单 Rust 变更与分片记录。
- `cargo check -p me-editor --tests --message-format=short` 复用主工作区共享缓存，最终退出 0。修复了首次快检发现的事务类型导入错误和槽位可变引用移动错误。仍有两条既有的未使用项警告，分别位于 `polygon_vertices.rs` 和 `inspector_skin2d/actions.rs`。
- `cargo test -q -p me-editor --bin me-editor headless_canvas::canvas_sprite_swap_inspector_offscreen -- --exact --ignored --nocapture` 在候选 `4af93e4f997fdda72328600f9c0d7e98ffb7df51` 复跑退出 0，1 项通过、0 项失败。覆盖 Button 五态、Toggle 十种组合、200 px 窄栏和 Tab 焦点、目标诊断、同态回退和切片恢复、单步 Undo/Redo、零预览事务和回调，以及 RON/BIN 往返。首轮退出 1，已验证到作者图回退的实际切片 `#11`，随后断言因 `Author Sprite` 跨行失败。复跑核对折行后的完整回退链。
- 首轮产物位于 `tmp/docs-artifacts/task_2db4d08c/631e9ff78121255b23173b8e73802a4f/`。窄栏同态 Off 回退抓帧 `inspector-narrow-fallback.png` 的 SHA-256 为 `1f2eef8aaa739bfb15934d4f31060c26caefdc622ec6ddda7d126d2cf6458054`，回放已断言缩略图采到了蓝色切片。
- 通过报告为 `tmp/docs-artifacts/task_2db4d08c/8b62a48dc3303f24f92b664762b3bf0e/ss-04.json`，SHA-256 为 `03b72db655176763f59702b09819a4d5a371d3ae3bb07d3aa71c5162064896e9`。窄栏回退图和 RON/BIN 场景样本位于同一目录。

## 批次验证

- 共享 Release 候选运行 `me-editor.exe --nographics --verify-canvas-sprite-swap-inspector tmp/docs-artifacts/task_6f6a3e21/ss-04`。
- 由 task_6f6a3e21 完成正式候选回放和双端验收，task_82d5fee5 使用同一候选检查视觉细节。
