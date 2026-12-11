# subtask_72bd7175｜3D 导航链接作者工具

UE 基线为 `713ac34` 的 `docs/designs/navmesh-link-3d-ue.md` §1–5。组件、端点和查询数据采用 `docs/designs/navmesh-link-3d.md` §1–2。

## 变更范围

- `crates/me-editor/src/inspector_nav/link.rs` 增加挂载入口对应的 Inspector。200 px 下 XYZ 逐行，端点三轴共用草稿，方向支持键盘操作，倍率输入校验闭区间。
- `crates/me-editor/src/nav_actions/link.rs` 和 `crates/me-editor/src/nav_actions/link/` 接入共享诊断与事务。Scene 拾取世界轴，拖拽使用完整世界逆仿射。释放提交一笔，失焦、Esc 或上下文变化取消草稿。Path Preview 读取已提交的 `link_spans`，绘制分段、刻线和行进箭头。
- `crates/me-editor/src/game_input.rs` 在编辑事务和 Undo／Redo 回放后刷新有效边。作者和查询图元接在 `crates/me-editor/src/viewport_tabs.rs` 的 Scene 3D 槽。
- `crates/me-editor/src/headless_nav3d/narrow/link.rs` 增加 NL3-U01～07。覆盖 880×640 布局、正逆焦点顺序、投影边界、拖拽与取消、方向与视图隔离、状态优先级、事务以及 RON／二进制／Prefab 往返。

## 本次快速检查

| 命令或操作 | 结果 | 退出码 |
| --- | --- | --- |
| `git diff --cached --check` | 通过 | `0` |
| 对 25 个改动的 Rust 文件逐个运行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` | 语法解析通过，未写回文件 | `0` |
| `python scripts/check-arch.py` | 首次提交钩子因 `scene_ops.rs` 超出 1000 行硬上限拒绝。合并 Play 状态清理语句后通过，仍有 56 条软上限警告 | `0`（复检） |
| `python scripts/check-frost-asset-meta.py` | 通过，0 错误 | `0` |
| `rg -n -e SceneOp::SetNavMeshLink3D -e 'pub fn resolve_navmesh_link_3d' -e link_spans crates/me-scene/src crates/me-nav/src` | 当前分支未检出共享接口 | `1` |
| `cargo check -p me-editor --message-format=short` | 首次检查报告 23 个错误，含未合入的共享接口及回放夹具的 `LocalTransform` 初始化。夹具已改用 `LocalTransform::from_trs` 并通过语法复检 | `1`（首次） |

## 待联调与批次验证

- 合入归档任务 `subtask_6841b376` 和导航任务 `subtask_93c48f8d` 后执行 `cargo check -p me-editor --message-format=short`。本单依赖 `SetNavMeshLink3D`、冻结 V72 夹具、共享诊断和 `link_spans`。导航候选 `d5ceba6` 与本单对 `nav_actions/viewport.rs` 的运行态 `link_spans` 初始化一致。
- 本分支已排队复检。提交时尚无退出码，输出路径为 `tmp/docs-artifacts/subtask_72bd7175/cargo-check.log`。
- 执行 `cargo run -q -p me-editor -- --verify-static-navmesh-3d tmp/docs-artifacts/subtask_72bd7175 --nographics --nav-link-ui`。本次未执行回放，七项均待记录真实结果。按需加 `--nav-ui-frames` 生成离屏图。文本报告路径为 `tmp/docs-artifacts/subtask_72bd7175/nav-link-3d-authoring.txt`。
- NL3-U04 的回放覆盖 Scene 2D、Game Gizmos 和实际 Preview3D 槽。Player 独立进程的画面隔离列入跨包批次。
