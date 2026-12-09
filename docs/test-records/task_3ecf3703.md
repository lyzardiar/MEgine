# task_3ecf3703 · Animator SSM-08 定向复验

依据 `docs/designs/animator-sub-state-machine-2d-ue.md` §1～3 和缺陷回执 `9e041da`。实现接续 `task_eaa3d0d8`。

## 变更路径

- `crates/me-editor/src/animator_sub_state_machine.rs` 将删除预览拆成可换行的成员数、根入口、清边数量和逐边端点。确认和取消使用同一侧栏焦点环。
- `crates/me-editor/src/inspector_anim2d_blend.rs`、`crates/me-editor/src/inspector_anim2d_blend/ui.rs` 和 `crates/me-editor/src/controls/animator_graph.rs` 接入焦点、滚动和画布切换。预览中 Tab 在确认与取消间循环。播放时可使用只读的边定位动作。`crates/me-editor/src/keyboard.rs` 接入预览的 Escape 取消。
- `crates/me-editor/src/animator_panel.rs` 为子图边按实际徽标宽高分配位置。徽标显示稳定 ID，预留播放百分比宽度。
- `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar.rs` 扩展原 SSM-08 回放和帧回执。

## 可复跑检查

```powershell
git diff HEAD^ HEAD --check
npm run check:arch
cargo check -p me-editor --message-format=short
cargo run -q -p me-editor --bin me-editor -- --nographics --project . --verify-animator-sub-state-machine-2d-graph tmp/docs-artifacts/task_3ecf3703/graph
```

静态检查中，`git diff --check` 退出 0，七个变更 Rust 文件通过 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 解析。架构检查退出 0，检查 26 个 crate，报告 49 个软限告警。Editor 类型检查退出 0，报告 5 个现有告警。

首轮 Debug 回放退出 1，失败于 Escape 未关闭删除预览。退出码和日志在 `tmp/docs-artifacts/task_3ecf3703/graph-first.exit` 与 `graph-first.log`。修复将取消动作接入全局 Escape 路由。

修复后 Debug Editor 构建和完整离屏回放退出 0，共输出 16 帧。主回执 `graph/ssm-08.json` 的 SHA-256 为 `054d66002693ac963af668adcd037a6c0630190062d5b297bdca0c9b097a509b`。F4 根图实测 #11「Done 27%」与 #12「B」间隔 8 px。帧回执 `graph/ssm-08c-f4-root.json` 的 SHA-256 为 `203df585df5bee8aadce81d1c9f85876e43d9ea2282ba5a178e44e6dabfd5182`。F4 日志仅派发 Done。最终退出码与日志见同目录的 `graph-replay.exit` 和 `graph-replay.log`。

## 共享 Release 验收

由共享 Release 候选的同提交 Editor 重跑。记录候选提交及二进制 SHA-256，确认进程退出 0。

```powershell
$out = 'tmp/docs-artifacts/task_3ecf3703/release-graph'
& $editor --nographics --project . --verify-animator-sub-state-machine-2d-graph $out
$LASTEXITCODE
Get-FileHash "$out/ssm-08.json" -Algorithm SHA256
```

| 用例 | 回放断言与复审帧 |
| --- | --- |
| SSM-08A | 200 px 内检查 Tab 和 Shift+Tab 定位、焦点描边及控件矩形。Enter 执行查看源到 A2、查看目标到 B1。通过指针双击 A、点面包屑及 Alt+↑ 返回。编辑态各点击 #11／#12 并核对选中 ID。见 `ssm-08a-focus-*.png` 和 `ssm-08a-edit-edge-*.png`。 |
| SSM-08B | 预览七行均位于 200 px 视口内，包含 1 个叶、根入口 Idle、4 条边及 #10～#13 的源和目标。键盘确认产生一次事务，键盘取消、Escape 和非法拖线保持零事务。一次 Undo／Redo 与保存重开核对稳定 ID、边端点和布局。见 `ssm-08b-delete-preview.png`、`ssm-08b-focus-*.png`。 |
| SSM-08C | F3 根图和 A 仅 #10 活跃。点击定位当前状态后显示 B 子图的活跃 B1。F4 根图和 B 仅 #11 活跃，显示冻结源。根图 #11 和 #12 的徽标边界至少间隔 3 px。保留 Pause、单步、Stop 和重进断言。见 `ssm-08c-f3-target.png`、`ssm-08c-f4-root.png`。 |

共享 Release 待集成验证。视觉设计复审 200 px 删除预览及 F4 双徽标原帧。多边图的删除预览可用侧栏滚动读全。原始产物统一保存在 `tmp/docs-artifacts/task_3ecf3703/`。
