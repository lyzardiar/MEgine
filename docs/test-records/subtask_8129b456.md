# subtask_8129b456｜LODGroup LD-07 后台输入探针与视觉规格补订

## 变更和范围

- `crates/me-editor/src/headless_frame_debugger.rs` 注册 `--nographics --verify-static-mesh-lod <输出目录>`。
- `crates/me-editor/src/headless_frame_debugger/static_mesh_lod.rs` 和同名目录复用已交付的三个 GLB、sidecar 和相机脚本。实测使用 `880×640` 离屏工作区和 `200 px` Inspector，走 Editor 指针、滚轮、IME、键盘和场景保存入口。报告包含命中、裁剪、焦点、作者值、阈值条、Undo/Redo 深度、双视口及正式 DrawIndexed 范围。
- `docs/designs/static-mesh-lod-group-ue.md` §1、LD-UE-01 和原记录 `docs/test-records/task_591e8b6c.md` 按实际 LOD 控件补订增删级、阈值折半和禁用反馈。

## 快速检查

```powershell
cargo run -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-static-mesh-lod tmp/docs-artifacts/static-mesh-lod/subtask_8129b456-debug --no-gpu-timestamps
```

Editor 运行时将 `ld-07-editor-report.json`、冻结 Frame Debugger RON、离屏画面和隔离场景文件写到指定输出目录。

- 验证基线 `e3a6662` 包含 Scene／Game 预览 `299b6b7`、作者控件 `1f6fb34`、作者事务编译修复 `efd4d45` 和成员菜单焦点修复 `ab36b9c`。
- `git diff --check` 通过。
- `python scripts/generate-static-mesh-lod.py` 退出 `0`，三份 GLB 的 sidecar、索引指纹和 `360/144/36` 索引对照通过。
- `1f6fb34` 上的首次运行退出 `101`。`crates/me-scene/src/transaction.rs:252` 的 `SceneOp::SetLodGroup` 缺少 `LodGroup` 的 Serde 实现。门禁证据为 `tmp/docs-artifacts/static-mesh-lod/subtask_8129b456-debug/build-gate.json`，SHA-256 为 `F6DBB63E3E76FC4A7E1B462587F90C3E8AF47F8E4230BD4F8E819830C98A4CC1`。`efd4d45` 将该编辑器事务排除出通用序列化，复跑使用该正式修复。
- 首轮离屏实跑退出 `1`，四组通过。级数用例在关闭成员菜单后立即发送 Tab 时读到了旧的菜单焦点顺序。`ab36b9c` 修复输入路由，复跑保留连续 `Escape → Tab` 输入。首轮报告在 `tmp/docs-artifacts/static-mesh-lod/subtask_8129b456-local-probe/ld-07-editor-report.json`。
- 采用 `e3a6662` 输入的定向复跑已提交受管 Cargo 队列，结果随同任务记录更新。

## 批次验收

- Editor 与 Player 同提交 Release、旧场景历史等值和逐像素候选留给 `task_8737babd`。`task_01d80a6e` 复用其冻结 Editor 和本探针的输出路径走查画面。
