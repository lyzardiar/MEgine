# task_2ac3f212 · Canvas RawImage 200 px Inspector 离屏走查

## 结论

RI-UE-01、RI-UE-02 未通过。Texture Picker 在两档各测得 `14 × 24 px`，360 px 原帧中的资产名和 200 px 原帧中的 `Missing Texture` 均未绘出。200 px 的 `Raycast Target` 在原帧显示为 `Raycast Tar...`。RI-UE-03 的事务和两档重开已通过，交互过程中的画面与完整命中仍缺验收证据。

本单只提交走查记录。修复优先处理 Texture Picker 和 Raycast 标签的可读宽度，再用同一无头入口补齐键盘和鼠标边界回放。

## 冻结候选

- 本次使用 Windows x86_64 Release Editor，候选 `d3eace03257aa37a5fb7676635852658fc1b6959`。目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/`。实测 `me-editor.exe` SHA-256 `2f8c0bec0476b2ff35314e344f3ddeead8fc0794a3697bf3621aaab3b04c9ada`，`candidate.json` SHA-256 `bfed30f93968bdb998e1b867a03199c9da5145c9f792ad229c5c6f28b09fc520`，与 RI-05 原候选检查一致。
- RI-02 引用 `docs/test-records/task_629eedce.md`，位于任务工作树 `../task_629eedce/`。来源候选 `dd83e6e75e0274277c3a730a3c8a313e1b3085e7`，Editor SHA-256 `08986c30e53c4f49ce65c4787362134ec159f9525a4314838f4c02c6243e066c`。原回执的源 Editor、源 Player、Cooked Player 在 320 × 180 与 640 × 360 的局部 UV、Tint 和 None 白基底均通过。Tint 与组 Alpha 合成为 `(71,137,99,255)`。三路证据 `tmp/docs-artifacts/task_629eedce/three-route-report.json`，SHA-256 `c4d96245a4380b4258ce7aa47436131a59bf3e4675e728b2e501408ff0f72472`。

## 逐项判定

规格为 [RawImage Inspector UE §3](../designs/canvas-raw-image-round3-ue.md#3-无头走查)。宽度由离屏拖动分栏设置。现有入口断言 `InspectorBody` 实宽在目标值至目标值加 1 px 的区间，另按 Inspector 和祖先裁剪矩形检查各控件完整可见。

| 用例 | 360 px | 200 px | 判定和复测项 |
| --- | --- | --- | --- |
| RI-UE-01 | 已绑场景 10/10 控件在纵向滚动定位后完整可见、中心命中。四字段、X/Y/W/H、Locate、Clear、Reset UV 可读，引用行显示 `assets/raw-image.png`。Picker 内资产名未绘出。RI-07 用创建按钮创建并选中 Raw Image，W → H → W 的正反 Tab 通过。 | 已绑场景 10/10 控件完整可见、中心命中。UV 输入与 Tint 宽 111 px，Picker 宽 14 px，Raycast 标签被截断。 | **未通过**。当前入口只回放 360 px 的 W/H 焦点往返。四值连编、两个宽度的完整正反 Tab、折叠跳过隐藏项、边外 1 px 和 Scene 选框尺寸尚缺实测。Game 可见矩形稳定在 64 × 64 px。 |
| RI-UE-02 | 补充采样中 None 8/8、局部 UV 10/10、长路径缺件 9/9、错误类型 9/9、坏 UV 10/10 中心命中。 | 中心命中数同 360 px。缺件的 142 字符引用可折行读完，Picker 的缺件状态未绘出。长路径缺件及错误类型时 Picker、Clear、后续 UV、Reset、Tint、Raycast 均可滚动到达。坏 UV 的报告标记从 `true` 转为 `false`。 | **未通过**。Game 的 None、局部 UV、缺件与错误类型棋盘、重绑恢复均已采帧。两步回放在第 2 帧重绑并取得恢复纹理。Inspector 状态与 Game 同帧采样、长资产名悬停／聚焦提示、None 与 Unsupported 的明确可读状态仍需复验。 |
| RI-UE-03 | RI-07 的 20 项回执通过。绑定／清除、UV／Tint Undo／Redo、UV 拒绝及 Esc 零历史、拒绝错误类型拖入、Picker 仅列有效纹理、Prefab UV 单键还原和 Play／Stop 作者值与历史恢复均有断言。RON、BIN 重开分别为 10/10 控件中心命中。 | 用同一候选重开两种格式，控制 bounds、路径、UV 和 Tint 记录一致。Raw 为 `assets/raw-image.png`、UV `(0,0,0.5,1)`、Tint `(1,1,1,1)`。RI-07 同时断言两种格式中各 RawImage 的完整字段，包括 Raycast。 | **部分通过**。两档重开的控件完整可见。回放记录逐控件滚动后的 bounds；完整相邻命中边界、Play／Stop 与 Prefab 撤回前后的 Game 画面仍缺证据。两档重开继承 RI-UE-01 的 Picker 布局缺陷。 |

Game 在 320 × 180 的同一 64 × 64 区域 `[40,104) × [32,96)` 内，None 4096 个像素均为 RI-02 的合成色 `(71,137,99)`。局部 UV 的绿、蓝、青、白各 1024 像素。缺件与错误类型均有三种洋红色，重绑后为四种经 Tint 的纹素色，各 1024 像素，保留原 UV 与 Tint 的画面效果。

## 原始证据

下列目录均相对于 `G:/work/github/MEgine/`。

| 来源 | 原件 |
| --- | --- |
| RI-07 原始回放 | `tmp/docs-artifacts/task_8573031e/authoring/{authoring.json,inspector-360.png,inspector-200.png,authoring.mscene.ron,authoring.mscene.bin,run.log}`。原报告与本次复跑的 SHA-256 均为 `fc9a47351797bc546e675659ddd2cc11eed6984dc5f1ca03264c92ec604eca6b`。 |
| RI-05 原始回放 | `tmp/docs-artifacts/task_8573031e/bad-uv/{inspector-before,inspector-after}/` 内的双宽截图与 `authoring.json`。`{before,after}-{editor,player}-{1x,2x}/frame.png` 为八张 Game 原帧。`summary.json` 记录 8/8 退出 0、128 个像素探针零差、两档 Editor／Player 全帧零差，SHA-256 `b172b3b12e5b6a60a1a0df6cb00e3a157d38511cc8ea247d0231fc747fe900e8`。 |
| 本单 Inspector | `tmp/docs-artifacts/task_2ac3f212/{authoring,none,local,missing-long,wrong-type,bad-uv,reopen-ron,reopen-bin}/`，每组含 `inspector-360.png`、`inspector-200.png`、`authoring.json`。`audit.json` 列出控件数、横向范围及各原帧指纹，SHA-256 `5efc792ebf2f7e1c700de80dea2aa5869a2170d382a384af2d7c55971060d044`。 |
| 本单 Game | `tmp/docs-artifacts/task_2ac3f212/game-{none,local,missing-long,wrong-type,rebound}/{frame.png,host.json,template.ron}`。同目录层级的 `game-*.log` 记录原始缺件与错误类型诊断。 |

## 复现

在任务工作树运行。先核对候选与上述 SHA-256。

```powershell
$root = 'G:/work/github/MEgine/tmp'
$ed = "$root/shared-release-candidates/d3eace0/me-editor.exe"
$out = "$root/docs-artifacts/task_2ac3f212"
$project = "$out/project"
$qa = "$root/docs-artifacts/task_629eedce/source-parity"
Get-FileHash $ed, "$root/shared-release-candidates/d3eace0/candidate.json"

& $ed --nographics --verify-canvas-raw-image-authoring $project assets/scenes/full.mscene.ron "$out/authoring"
foreach ($case in 'none','local','missing-long','wrong-type','bad-uv') {
    & $ed --nographics --verify-canvas-raw-image-authoring $project "assets/scenes/$case.mscene.ron" "$out/$case" --layout-only
}
foreach ($ext in 'ron','bin') {
    & $ed --nographics --verify-canvas-raw-image-authoring $project "$out/authoring/authoring.mscene.$ext" "$out/reopen-$ext" --layout-only
}
foreach ($case in 'none','local','missing-long','wrong-type') {
    & $ed --nographics --capture-canvas-raw-image game $project "assets/scenes/$case.mscene.ron" 320 180 "$qa/replay-full-1x.ron" "$out/game-$case"
}
& $ed --nographics --capture-canvas-raw-image game $project assets/scenes/missing-long.mscene.ron 320 180 "$qa/replay-recovered-1x.ron" "$out/game-rebound"
python -B "$out/audit.py"
```

`$project` 是 `tmp/docs-artifacts/task_8573031e/fixture/source` 的副本。`missing-long.mscene.ron` 从同目录的 `missing.mscene.ron` 派生，只将 `assets/a-very-long-folder/missing-texture.png` 替换为 `assets/UI/Production/Canvas/RawImage/Archive/LongReferences/ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_missing_texture.png`。重绑使用原回放的 `RawImageTextureFrom("Raw","TextureSource")`。本次 8 组 Inspector、5 组 Game 和审计脚本退出 0。未执行编译或全量批次测试。
