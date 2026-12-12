# task_5c067ce6｜CPC-U07 保存状态断言

依据 `docs/designs/camera-2d-polygon-confiner-ue.md` §3、§5 CPC-U07，以及 `7b62130:docs/test-records/task_a1575f9c.md` 的 Release 失败记录。

- `crates/me-editor/src/keyboard.rs`、`crates/me-editor/src/scene_2d_gizmo_input.rs` 让 Ctrl+S 保留多边形拖动草稿及捕获。`crates/me-editor/src/controls/window.rs`、`crates/me-editor/src/scene_ops.rs` 显式沿用取消路径。
- `crates/me-editor/src/headless_camera_follow_2d/ui.rs` 分别断言和记录保存确认及草稿状态。确认包括场景脏标记、状态栏和本次保存日志。草稿快照包括顶点、选点、Scene 编辑模式和捕获。

## 命令与结果

在托管工作树根目录执行。`$runId` 首次为 `task_5c067ce6-diagnosis`，修复后为 `task_5c067ce6-editor`。

```powershell
python -B scripts/verify-camera-polygon-2d.py --fixtures-only --run-id $runId
cargo build --locked -p me-editor --bin me-editor --message-format=short
$proof = "tmp/docs-artifacts/task_c3a0222b/$runId"
& "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --nographics --verify-camera-polygon-2d "$proof/editor" *> "$proof/editor.log"
$LASTEXITCODE
```

夹具生成两次均退出 `0`。首次 Editor 构建退出 `0`，诊断回放退出 `1`。保存提示为 `Saved applied bounds only`，脏标记已清除。Ctrl+S 调用手柄取消逻辑，把拖动中的第 0 点从约 `(0,-7)` 恢复为 `(0,-6)`，清除了选点和捕获。

修复后 Editor 构建和定向回放均退出 `0`，13 个场景和 6 项 Editor 检查通过。CPC-U07 的 RON 保留启用状态，BIN 保留停用状态。两种档案均保留 `ConvexPolygon`、顶点顺序 `(0,-6),(-6,0),(0,6),(6,0)` 及矩形端点 `[-8,-1]` 和 `[12,3]`。保存确认与草稿保留均通过。重开清除草稿、选点、Scene 编辑模式和捕获，迟到释放两次均未改动重开的场景。旧矩形取景中心 `(10,1)` 和旧正交相机的 F0–F60 回归通过。

## 回执与批次范围

保留目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_5c067ce6/` 包含 `build.log`、`editor.log`、`editor/summary.json` 和 `editor/project/scenes/CPC-U07.mscene.{ron,bin}`。修复后 Editor 回执 SHA-256 为 `9a7a6c4b20a0d73ce0cc2dd4553369edadf6ed83009dda96c4cfab63da61d7f5`。修复前回执位于 `diagnosis/editor/summary.json`，日志位于 `diagnosis/editor.log`。

本次验证覆盖 Debug Editor 的保存、草稿捕获及归档重开链路。共享 Release Editor／Player 对账及 Cook 复验由 `task_a1575f9c` 批次执行。
