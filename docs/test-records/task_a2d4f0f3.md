# task_a2d4f0f3｜多边形碰撞体候选离屏视觉走查

## 返工复核 · 2026-12-03

原 `a644789` 回执的 **PC-06、PC-07 和 PC-03 作者事务通过**结论继续有效。已重新核对 `fd2f1e9` 清单、Editor／Player 指纹；`git merge-base --is-ancestor c9a7732 fd2f1e9` 返回 `1`。原 Release 的 E3 遮挡仍为历史实测失败。PC-03 修复的两档 Debug 图像与输入回执通过本次定向复核；正式 Release 视觉复验缺候选和同候选原帧。

| 复核项 | 1280×720 | 880×640 |
| --- | --- | --- |
| E3 从 V3 到 V0，逐列扫描两端手柄之间的线段 | 原 Release 中性轮廓 15/106 列、红轴 88 列；修复后 Debug 为 106/106 列、红轴 0 列。 | 原 Release 中性轮廓 10/88 列、红轴 75 列；修复后 Debug 为 88/88 列、红轴 0 列。 |
| 首错与恢复 | Debug 首图 E0/E2 有虚线、边号及四臂交点，Inspector 显示 `Edges 0 and 2 intersect`，只记一次诊断。修复原帧移除错误标记，射线和点查询恢复。 | 同左。两条错误边在 75 个采样位置各命中 42、52 个，能区分虚线与连续边。 |
| 作者输入与拾取 | Debug 中 V1 优先捕获，E3 中点按边号 3 命中并追加 V4，退出工具后 X 轴恢复拖动。修复 Undo 深度 `0→1→0→1`。 | 同左。 |

三种重叠拾取的原 Release 两档事件仍为：较近的中点命中 `E0`，顶点／中点等距时命中 `V0`，同类等距时命中较小索引 `V0`。新 Debug 证据覆盖 V1、E3 和 Gizmo 路由，三种重叠仍需由含修复的同一 Release Editor 各档复核。

本次用 Python 对四张 Debug 原帧、两张旧 Release 修复帧和相应事件核对，退出 `0`；另抽查两张长边为 1024 px 的前后对照图。Debug 原图 `pc03-loaded.png`、`pc03-repaired.png` 与 `pc03-receipt.json` 在共享仓 `tmp/docs-artifacts/polygon-collider-2d/task_b6c5f280/run-20261203-113024/{main,narrow}/`，两档共用测试二进制 BLAKE3 `fccb1e88166e6ea36f7aa3351cbb931f948ac34c18a14c167fd46c85ed5cd7eb`。原图、夹具、事件指纹及对照图归档索引为 `tmp/docs-artifacts/polygon-collider-2d/task_a2d4f0f3/pc03-recheck-20261203/`，其中 `pc03-debug-recheck.json` SHA-256 `c10d2272eeae1e4bf0f3bd5bc82c2f35dddc18712d9533427382b15cf88d915a`。

本轮核对 `task_8b9d154c` 的 QA 记录、共享候选及 `target/candidate-validation/`。其 `b8a0652` 受管重试日志 `tmp/polygon-b8a0652-build-retry.log` 已有 Editor／Player 编译输出，末尾仍为警告，缺成功退出记录、冻结清单及原帧；Prefab 重试日志仍为空。制作人需由共享 QA 交付含 `c9a7732` 的同源 Windows x64 MSVC Release 双端、`candidate.json` 及两档抓帧。收到后按下方两条 `--nographics --verify-polygon-collider-2d` 命令，将 `$pc` 切到新冻结候选目录，先对账二进制指纹。逐档核对 `pc03-loaded.png`、`pc03-repaired.png` 和 `editor-scene-receipt.json` 中的 V1、E3 及三条 `pc06-overlap-*` 事件。下方历史像素脚本断言旧版红轴遮挡，仅用于复现旧问题。未重新编译或执行双端回归。

## 首轮冻结候选走查

按 [系统规格](../designs/polygon-collider-2d.md) §3、§6 和 [UE 规格](../designs/polygon-collider-2d-ue.md) §2～4，复用 `task_5c14ac13` 的原生 Windows x64 MSVC Release 候选 `fd2f1e961717d34db4eafb069554f3e2d8581181`。主档 `1280×720`、补档 `880×640`，两档均为逻辑尺寸与输出尺寸一致。结论为 **PC-03 视觉失败，PC-06 与 PC-07 本次检查项通过**。PC-03 修复事务和物理查询通过。整套 Release 仍采用 QA 原回执的失败状态。

## 候选与证据指纹

以下路径以主工作区 `G:/work/github/MEgine/` 为根。候选和原始证据位于 `tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/`。两档作者回执及 PNG 分别在其 `evidence/main/`、`evidence/narrow/`，各回执记录 6 项通过、0 项失败及夹具指纹。逐帧 SHA-256 在本单像素回执内。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `18a97230526d66a787118cc79ec5104a2ffa85d9968065791c4bbe1a04a85a1f` |
| `me-editor.exe` | `9dace22c470526404ce6847980aa6dff929512c087e44a99459e8ccc7fa1cb33` |
| `me-player.exe` | `a38f9f0e37fccd999f71584c046fc075fc51f70b73b6efdac83d935bd8954fa8` |
| `evidence/main/editor-scene-receipt.json` | `d9768ff09eb94d46ebc2b6454741f3182e68cac8f919b2515060c054f5123b4e` |
| `evidence/narrow/editor-scene-receipt.json` | `feb7145fc91b195c45ce8e6aa8864fd7423826d87375a4bdb38fe3e613f0de6e` |
| `evidence/final-qa.json` | `7ce531e0d3ca9fd73ba8abdc2d117f36f3b5aff7b56dbee46dce78ce71210ccc` |
| `tmp/docs-artifacts/polygon-collider-2d/task_a2d4f0f3/visual-probes.json` | `6ca1e8fecdbdb3b9037bb97b318ab8287ea55f884b7ff3001b1adaf1c153886e` |

## 走查判定

| 用例 | Inspector、Scene 与作者事件 |
| --- | --- |
| **PC-03 首错与修复** | **错误定位和作者事务通过，修复后的外轮廓显示失败。** `pc03-loaded.png` 的 E0/E2 自交位置出现红色虚线和四臂交点标记，作者回执给出 `Invalid polygon · collider inactive`、`Edges 0 and 2 intersect`，只报 1 次，射线和点查询均无命中。点击 `Edit Vertices` 后拖 V1 至 `(-1,1)`、释放，Undo 从 0 到 1，首错消失，两种查询恢复命中。两档 `pc03-repaired.png` 的闭合边 E3 中段仍被变换 Gizmo 的红轴覆盖，闭合边连续可辨要求失败，见复跑步骤。 |
| **PC-06 外轮廓、编号及选中** | **通过。** `pc06-normal.png` 的 U 形八条外边均采到中性轮廓像素；8 个编号与方块手柄在补档非法释放后的恢复轮廓中可辨。对照 `pc06-v5-hover.png` 和 `pc06-v5-press.png`，V5 邻域由悬停亮环转为选中双框，主档亮像素 23→46，补档 2→4。真实作者事件记录顶点 5 赢得拾取并捕获。两次移动期间作者点序、脏标和历史保持手势前状态，合法释放 +1 Undo，Undo／Redo 恢复对应轮廓。 |
| **PC-06 非法释放与取消** | **通过。** V5 拖至 `(5,2)`，`pc06-invalid-draft.png` 与 `pc06-invalid-release.png` 均在 E1/E4 真正交点采到四臂红色标记。补档释放帧同时可见 E1/E4、V5、`Edit rejected · outline restored` 及恢复后的 U 形。非法释放与 Redo 后的作者快照和轮廓一致，Undo／Redo 为 1／0、脏标仍为真。Esc、失焦、换选、切景、切换视图及外部修改后均解除捕获，迟到释放零写入。中点插入、删除、3／64 点边界、退化恢复及三种重叠拾取沿用两档作者回执的分项结果。 |
| **PC-07 Play／Pause／Stop** | **通过。** `pc07-play.png` 的 Inspector 可见 `Locked · Play` 与禁用的 `Edit Vertices`，Scene 仅显示碰撞调试轮廓和通用 Gizmo。`pc07-pause.png` 对应 `Locked · Paused`。两档 Play 和 Pause 在八个作者手柄坐标均未测到手柄填色，作者回执的可操作手柄为空，点击和 Delete 不改变作者快照。进入 Play 取消 V5 草稿；运行时改回 `(1,1)` 后 Stop 复原至约 `(1,1.5)`，闭合轮廓与入场前一致，Undo／Redo 恢复为 0／1。重开及两次 Play 第 0 帧射线 TOI 为 3.75，运行时改点后为 4。证据为 `pc07-stop.png` 及 `pc07-before-play`、`pc07-runtime-mutation`、`pc07-stop` 事件。 |

## 缺陷复跑与 QA 边界

**PC-03 · 变换 Gizmo 遮盖修复后的 E3。** 在冻结 Editor 的默认移动工具下进入自交场景的 `Edit Vertices`，按下 V1，拖至 `(-1,1)` 后释放。打开两档 `pc03-repaired.png`，比较 E3 从 V3 向 V0 内插 12% 与 50% 处。主档 `(557,552)` 为中性轮廓 RGB `(56,58,61)`，中点 `(513,552)` 为红轴 `(229,78,68)`。补档 `(399,494)` 为 `(96,97,98)`，中点 `(362,494)` 为 `(221,109,103)`。两个中点和靠 V0 的采样均落在红色箭头轴上，作者查询已恢复。修复后复验 E3 整段可辨并确认原顶点拾取优先级。

从仓库根目录对冻结 Editor 离屏复跑，两个输出目录均使用新的后缀：

```powershell
$root = 'G:/work/github/MEgine/tmp/docs-artifacts/polygon-collider-2d'
$pc = "$root/task_5c14ac13/fd2f1e9"
$out = 'tmp/docs-artifacts/polygon-collider-2d/task_a2d4f0f3/replay-' + (Get-Date -Format yyyyMMddHHmmss)
& "$pc/me-editor.exe" --nographics --verify-polygon-collider-2d "$out/main" --polygon-collider-capture
& "$pc/me-editor.exe" --nographics --verify-polygon-collider-2d "$out/narrow" --polygon-collider-capture --polygon-collider-narrow
python -B "$root/task_a2d4f0f3/visual-probes.py"
```

本轮执行最后一条像素与事件核对命令，退出 `0`。共检查 42 张原始 PNG 的可解码性、尺寸和指纹，抽检两张经尺寸检查的画面，并对原帧做上述探针。宿主复用 QA 已生成的截图和作者回执。提交前 `git diff --cached --check` 与 `git diff --cached --name-status -- docs` 退出 `0`，仅纳入此 Markdown。

同一 QA 回执仍记载跨包 Prefab 回归退出 `101`（`cargo test --locked --offline --release -p me-physics -p me-scene --lib -q`）及 JU-12 场景名往返退出 `1`（`& "$pc/me-editor.exe" --nographics --verify-physics-2d-joints <新输出目录>`）。原驱动 Player 先于 PC-07 保存也曾退出 `1`，见 `evidence/driver-order-repro.log`。同步后驱动已定向验证，当前集成树的原生全门禁仍待共享 QA，详见 [task_5c14ac13 回执](task_5c14ac13.md)。修复视觉遮盖后以当前集成提交的同次构建 Windows x64 MSVC Release Editor／Player，通过 `scripts/verify-polygon-collider-2d.py` 复跑并接续归档两档证据。
