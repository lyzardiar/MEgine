# task_b6c5f280｜PC-03 闭合边显示遮挡

依据 [多边形碰撞体 UE](../designs/polygon-collider-2d-ue.md) §2、§4，复用 `task_a2d4f0f3` 在 `fd2f1e9` 上使用的自交夹具、相机、1280×720 和 880×640 布局及 E3 上由 V3 向 V0 的 12%、50%、80% 采样点。当前夹具按场景版本 44 写出，旧候选为版本 40，其余字节一致。

## 变更路径

- `crates/me-editor/src/polygon_vertices.rs`、`crates/me-editor/src/viewport_scene.rs`、`crates/me-editor/src/gizmo_drag.rs`。顶点模式为当前实体接管位置手柄。渲染、悬停和拖动入口共用顶点模式的激活判据，退出后恢复原变换工具。
- `crates/me-editor/src/headless_polygon_collider_2d/replay.rs`、`crates/me-editor/src/headless_polygon_collider_2d/replay/scenarios.rs`、`crates/me-editor/src/polygon_vertices/tests.rs`。原 PC-03 回放增加闭合边中点插入、实际 Undo／Redo、Undo 恢复自交和查询未命中、隐藏 Gizmo 的输入检查，以及退出后通过 Scene 指针沿 X 轴拖动的断言。

## 取证口径

三点采样与 `task_a2d4f0f3` 一致。像素探针另扫描两个端点手柄之间的每个横向像素列，并单独核对两端手柄。

| 离屏尺寸 | E3 轮廓列数，修复前 → 后 | 红轴覆盖列数，修复前 → 后 | 原采样点及修复后 RGB |
| --- | --- | --- | --- |
| 1280×720 | 15/106 → 106/106 | 88 → 0 | `(557,552)`、`(513,552)`、`(478,552)` 均为 `(56,58,61)` |
| 880×640 | 10/88 → 88/88 | 75 → 0 | `(399,494)`、`(362,494)`、`(332,494)` 均为 `(96,97,98)` |

两档的 V0、V3 手柄中心均采到 `(205,205,205)`。真实 Scene 输入拾取 V1 和 E3 中点，后者插入 V4。PC-03 修复使 Undo 深度从 0 到 1，并恢复射线和点查询。一次 Undo 恢复自交和查询未命中，Redo 恢复修复后的点序。退出顶点模式后，X 轴恢复悬停及按下捕获，拖动将实体沿 X 平移约 0.3，新增一笔变换记录。

## 复跑

在任务工作树执行，`$root` 指向主工作区保留的临时证据目录。

```powershell
cargo check --locked -p me-editor --message-format=short
$root = 'G:/work/github/MEgine/tmp/docs-artifacts/polygon-collider-2d/task_b6c5f280'
$env:ME_EDITOR_PC03_CAPTURE_DIR = Join-Path $root ('run-' + (Get-Date -Format yyyyMMdd-HHmmss))
cargo test --locked -q -p me-editor --bin me-editor polygon_pc03_closing_edge_and_transform_restore -- --nocapture
python -B "$root/check-pc03.py" $env:ME_EDITOR_PC03_CAPTURE_DIR
```

## 执行结果与证据

- `cargo check` 退出 `0`，报告一条既有的 `InspectorStatus` 未读取字段警告。
- 定向 Debug 离屏回放退出 `0`，1 通过、0 失败，覆盖两档。像素探针首次按完整夹具指纹判等时退出 `1`。核对夹具源文件后，调整为只将版本字段归一再逐字节比较，复跑退出 `0`。
- 主工作区本地产物位于 `tmp/docs-artifacts/polygon-collider-2d/task_b6c5f280/run-20261203-113024/`。`pc03-pixel-probe.json` 的 SHA-256 为 `cc1d1ae646896431337495ef3f5fd96864c2d3fb6564465b150353d5877dc195`。两档的 `pc03-receipt.json` 和原始 PNG 分别在 `main/`、`narrow/`。
- 两档共用的 Debug 测试二进制 BLAKE3 为 `fccb1e88166e6ea36f7aa3351cbb931f948ac34c18a14c167fd46c85ed5cd7eb`。
- `git diff --cached --check`、`git diff --cached --name-status -- docs` 均退出 `0`，`docs/` 仅暂存本回执。

## 待批次验证

由 QA 在同一 Release Editor／Player 候选接续原 PC-01～08 双端回归，视觉节点复用该候选两档离屏帧复核。此单的定向覆盖集中在 Scene 2D 变换 Gizmo 与顶点模式交接。
