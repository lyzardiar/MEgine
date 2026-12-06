# task_60af40fb 静态 3D Navigation Editor 验证

## 改动范围

- `crates/me-editor/src/nav_panel.rs`、`nav_panel/`、`nav_actions.rs`、`nav_actions/` 与 `inspector_nav.rs` 接入 Navigation 菜单、Bake／Object／Path Preview、Scene 入口及代理 Inspector。参数和绑定编辑通过场景事务提交，重烘保留已有绑定 GUID。
- `crates/me-editor/src/viewport_scene.rs`、`frame_debugger_view.rs` 和 `crates/me-render/src/{nav_gizmo,overlay}.rs` 接入 Scene 3D 深度测试覆盖层及网格缓冲缓存。Game、Preview3D 和辅助 RenderTexture 的描述生成路径均过滤导航覆盖层。
- `crates/me-scene/src/navigation/geometry.rs` 共享烘焙、Geometry 诊断和拾取的静态源筛选。
- `crates/me-editor/src/headless_nav3d.rs` 与 `headless_nav3d/` 提供夹具烘焙和离屏回放。夹具 Surface 绑定沿用 GUID `5db822d24d13448e9b0cc92d58a0071f`，回放工程及产物写入 `tmp/docs-artifacts/task_60af40fb/`。

## 快速检查

| 命令或检查 | 实测结果 |
| --- | --- |
| Debug 离屏夹具烘焙 | 退出 0，390 个多边形、3 个岛，归档 61,412 字节。SHA-256 `3effec313cca150584a6889881878341d22f8b5e97af4226d7e06556ce20782f`。首轮主线程栈溢出已通过独立工作线程修复。 |
| `npm.cmd run check:asset-meta` | 退出 0，142 项资产，缺失、未跟踪及错误均为 0。 |
| `python scripts/check-arch.py` | 退出 0，26 个 crate，46 条软警告。 |
| `git diff --cached --check` | 退出 0。 |
| Debug Editor CPU 回放首轮 | 退出 1。200 px 栏内 `NavField_AgentRadius` 实测 14 px。已改用 `UiTree::set_style` 同步布局节点，修复版待复测。 |

## 回放和批次范围

复现入口在仓库根目录执行。共享 Release 的 Player／Cook 回归及视觉复核由后续验收使用同一候选完成。

```powershell
cargo run -q -p me-editor -- --nographics --bake-static-navmesh-3d-fixture .
cargo run -q -p me-editor -- --nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_60af40fb
```

`--verify-static-navmesh-3d` 支持附加 `--nav-cpu-only`，用于单独复现事务、查询和 Play 回放。
