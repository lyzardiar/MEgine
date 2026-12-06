# task_ac4fd380 开放边缘碰撞体视觉走查

**视觉验收未通过。** 冻结 Editor 的 EC-07 双栏输入回放和 EC-08 Play／Stop 回放通过。首末手柄造型、回滚后的错误锚点和只读轮廓与获批 UE 图例有差异。程序修复后需用更新的共享候选复验下表失败项，并补齐冻结候选回放缺失的画面和输入。

## 候选和验证范围

对照 [EC-07](../designs/edge-collider-2d-round3.md#5-共用输入与独立真值)、[UE 离屏核对](../designs/edge-collider-2d-ue.md#ec-07-离屏核对)及其 [SVG 图例](../images/edge-collider-2d-ue.svg)。复用 QA 记录提交 `3eb19c970329dfa634ef75355bba51ef8e6436c4` 的 Windows x64 MSVC Release 候选 `994810d859b4bd69dd40889aed4be7f92f2c4264`，核对以下 SHA-256，均与 QA 一致。

| 文件 | SHA-256 |
| --- | --- |
| `G:/work/github/MEgine/tmp/shared-release-candidates/994810d/candidate.json` | `6b1cca5fe3fbae915c809fd424d8e5cfdbc690da0953257778315f06cec7f054` |
| 同目录 `me-editor.exe` | `6aafe727bffc5825690dd7aea98273cd71d417b656638dc523719f459c817c85` |
| QA 总回执 `edge-collider-2d-receipt.json` | `70172197e79109f2c09d3eb4262aee2694b9d631534a187dfc555acc972e0cc1` |
| QA 作者回执 `editor/editor-edge-author-receipt.json` | `17ebdcaa392ddb83dfb86de6ad4aea1882bda5321abded5f34cae9295fe46b4b` |

原帧路径以下均相对于 `G:/work/github/MEgine/tmp/docs-artifacts/task_4e74c75e/run-90a09b48/editor/`。双栏分别是 `EC-07-wide/`（画布 1280 × 720，InspectorBody 实测 **328 px**）与 `EC-07-200px/`（画布 880 × 640，实测 **199 px**）。这两组用于对照 320／200 px 图例。冻结回放固定使用这两档配置，精确 320／200 px 尚待补测。

## 逐项判定

| 核对项 | 两档实测及判定 | QA 原帧 |
| --- | --- | --- |
| 文字裁切和排版 | 双栏 `Editing Vertices`、计数 `3 / 64`、短段错误和回滚文案完整。328 px 按钮与计数同排。199 px 计数下移，退化提示换为两行，`unavailable` 完整可读。两档首错均位于通用字段上方，回放也检查了诊断节点右边界。计数缺少获批文案中的 `Vertices`，退化提示缺少检查缩放的提示。宽栏 Stop 帧可读空闲态 `Edit Vertices`，窄栏空闲态缺帧。 | 双栏 `normal.png`、`invalid-release.png`、`degenerate.png`，及 `EC-08.play-stop-wide/stop-restored.png` |
| 端点辨识、悬停、选中和插入 | 两档均可按 `V0`、`V2` 编号和悬停提示辨识首末，真实指针分别命中顶点 0、2。**造型失败**。两端都是空心三角，中间点是实心方块。插入手柄为空心菱形，内部缺加号。悬停用连续方框，选中用双框。获批图例要求首三角、末方块、中间空心圆、菱形加号和悬停角标。 | 双栏 `endpoint-0-hover.png`、`endpoint-2-hover.png`、`move-last.png`、`insert-last-segment.png` |
| 首错和非法回滚 | 两档返回 `short_segment(segment=0)`，Inspector 读到 `! Segment 0 is too short` 与 `Edit rejected · outline restored`。点序恢复为 `H'`，草稿清除，Undo／Redo／脏状态保持 `1/0/false`。**Scene 定位失败**。红色 `E0` 留在被拒草稿的折叠位置、靠近 `V1`，应定位回滚后可见的 `V0 → V1` 段并以虚线标示。Inspector 缺少分开点 0、1 的修复指引。 | 双栏 `invalid-draft.png`、`invalid-release.png` |
| 退化变换 | 两档 X 尺度为 0，回执记录 `degenerate=true`，无命中或投影手柄；阻断消息可读。 | 双栏 `degenerate.png` |
| Play／暂停只读 | 两档进入 Play 时取消拖动，延迟释放未提交，回执中命中、草稿和插入手柄均为空。宽栏暂停同样无工具命中，Stop 恢复 `H'` 及历史 `1/0/false`。**只读视觉失败**。宽栏帧显示禁用按钮及 `Locked · Play`／`Locked · Paused`，Scene 可见绿色碰撞线，缺少获批图例的中性细线与空心端点组合。199 px 仅有 Play 输入回执，Play／暂停专帧及暂停输入缺失。 | `EC-08.play-stop-wide/play-locked.png`、`paused-locked.png`、`stop-restored.png`；窄栏见作者回执 `play-cancelled`／`play-late-release` |
| 开放轮廓 | 两档 `H` 的 Scene 树断言只有 2 条邻接边，只有顶点 0、1、2 和中点 0、1。插入后 4 点沿作者点序排列，三处相邻段中点可从帧辨识；末首无独立插入手柄。由于 `H` 共线，帧不能单独排除重叠闭合边，边数判定使用 Scene 树断言。QA 的 EC-03 物理查询另确认 U 形开口，但冻结 EC-07 编辑回放使用固定 `H`，U 形编辑帧、跨开口移动与点击缺少实测。 | 双栏 `normal.png`、`insert-last-segment.png`、`two-point-minimum.png` |

两档的作者历史一致，以下以 `Undo/Redo/脏标记` 记账。拖到 `(-0.5,0)`、`(-1,0)` 时为 `0/0/false`，合法释放后为 `1/0/true`，Undo／Redo 分别为 `0/1/true` 和 `1/0/true`。最后一段中点命中后插入 `(3,0)`，历史依次为 `2/0/true → 1/1/true → 2/0/true`。删除末点 `(4,0)` 后为 `3/0/true → 2/1/true → 3/0/true`。两点拒删、64 点无插入热点。Esc、捕获丢失、换选、切场景、外部修改、Undo、Redo 与进入 Play 均清除草稿，迟到释放无额外事务。投影坐标按 EC-07 容差核对。

## 复现和产物

在任务工作树根目录执行，直接运行已冻结的 Editor。未编译，未运行 Player。

```powershell
$env:ME_EDGE_CANDIDATE_COMMIT = '994810d859b4bd69dd40889aed4be7f92f2c4264'
$edgeEditor = 'G:/work/github/MEgine/tmp/shared-release-candidates/994810d/me-editor.exe'
$edgeOutput = 'tmp/docs-artifacts/edge-collider-2d/task_ac4fd380'
foreach ($edgeCase in 'EC-07', 'EC-08') {
    & $edgeEditor --nographics --verify-edge-collider-2d "$edgeOutput/$edgeCase" --edge-collider-case $edgeCase --edge-collider-fixtures crates/me-scene/tests/fixtures/edge-collider-round3 --edge-collider-capture
    Write-Output "$edgeCase exit $LASTEXITCODE"
}
```

- 两次宿主均退出 **0**，作者回执两档各 **44/44**，Play／Stop **7/7**。独立比对 QA 与本地生成的夹具指纹、输入事件、作者状态、命中及首错，全部一致。25 张实拍帧中 24 张 RGB 像素一致，`stop-restored.png` 的 127 个差异像素位于底栏 `(244,704)–(264,712)`，Inspector 与折线路径区域一致。像素比对退出 **0**。回放通过覆盖事务断言，表内视觉失败仍需按 UE 图例复核。
- 最初排队的 Python 驱动因输出路径不在冻结宿主要求的 `tmp/docs-artifacts/edge-collider-2d/` 下，在宿主启动前取消，包装进程退出 **1**。上方命令用正确目录完成两次无头运行。
- 持久本地产物在 `G:/work/github/MEgine/tmp/docs-artifacts/task_ac4fd380/`。`review/{wide,200px}.jpg` 为 QA 原帧裁切对照；`replay/` 保存本次两份作者回执及宿主日志。EC-07 回执 SHA-256 为 `c77aa697a26dd8db54f278f526e32f67dd85f7ab3b58a7ce733b3c66fde60c77`，EC-08 为 `6e2e53bcaa8f32fd5d5aa7e3ea8bc3d815c5cc0721229eece8e4ce7189e6968c`。
- 待候选复验覆盖表中视觉失败、精确 320／200 px、199 px 空闲及 Play／暂停专帧和 U 形的编辑开口命中。冻结入口只暴露固定的栏宽、场景与状态序列，补测需由共享验证单扩展离屏回放，再提供相应帧和输入回执。
