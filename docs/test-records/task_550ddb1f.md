# task_550ddb1f · RectMask2D Softness 冻结 Editor 离屏视觉走查

**200 px Inspector、MS-02～06 的 Game 画面与输入、正交 Scene 图例通过。MS-04 透视 Scene 图例未通过，交程序修复与补帧。** 依据 [上游 §3～5](../designs/canvas-rect-mask-softness.md)、[UE §1～3](../designs/canvas-rect-mask-softness-ue.md) 和 [QA 冻结回执](task_65ec9988.md)。

## 候选与原帧

- 复用 Windows x64 MSVC Release `73058dff141181aeb5eb09beace7d312808235fb`。`tmp/shared-release-candidates/73058df/me-editor.exe` SHA-256 `5cfa0a2b3fe5bcf01156bad950f363ea64b69147b7193fd84e6b84b87f0672c7`。`candidate.json` SHA-256 `0a9d4401185f602ad17a14e55c9ee77f4f946fa39a82d48d1007aa10234835e6`。候选与交接中五件证据的 SHA-256 均复算匹配。
- 原帧与回放引用以主工作区 `tmp/docs-artifacts/canvas-rect-mask-softness/` 为根。`$qa` 为 `task_65ec9988/release-73058df/`，`$matrix` 为 `$qa/matrix/softness-hosts/run-na47zku7/`，`$out` 为 `ui-walkthrough/task_550ddb1f/`。矩阵夹具清单 SHA-256 `7a8845899412af413643f95b3af9d5ad4990dea1e5c94992a60cad3cf5e1a913`，归档与本地各复算 174 条输入指纹。作者生成夹具 `RectMaskSoftnessFixture.mscene.ron` SHA-256 `0bfdfddee7d4144489481811470f8577a9a29d70083a768ebd7d5a1027937d77`。
- 矩阵 `report.json` SHA-256 `15acbec0aef4abc80f8673b102e74de344c4feb6eb83fc7ec1216df94ae2370e`。走查从 Editor PNG 直接重读 156 帧的 458 个 RGBA 采样并复算帧指纹，另按规格真值核对 48 个取样点。Game 原帧默认 `320×180`，Overlay 2× 为 `640×360`。Inspector 与补抓 Scene 原帧均为 `880×640`、DPI 1.0。Scene 补抓通过独立镜头取景，画面坐标以各命令的取景参数为准。

## 逐项判定

| 用例 | 实测结论与原帧 |
| --- | --- |
| MS-02 轴向、零值、钳制与 Padding | Game 分别观察到硬边黑／白、X 和 Y 半衰减 `188`、角点 `137`；半宽钳制取样 `185`，左 Padding 后取样黑／`188`。见 `$matrix/editor/{zero,x,y,xy,half-width,padding}/frame-001.png`。`$out/framed-{zero,x,y,xy,half-width,padding}.png` 中零轴对应的点线消失，双轴带在角部交叠，半宽态只出现一条中轴点线。Padding 后宿主仍在原边，硬边由画面 x=335 移到 x=355，终点 x=378。 |
| MS-03 嵌套与旋转 | 外框和内 AABB 的左边分别为逻辑 x=56、61，`$out/framed-rotated-soft.png` 上的两级终点分别取到画面 x=363、350 的 4 px 点距。Game 左边取样 `137`，边外黑、内部白，四层取样 `71`。`(61.5,56.5)` 新增一次子点击，`(60.5,56.5)` 由下层接收。见矩阵 `rotated-soft/F0～F2`、`four-layers/F0`。 |
| MS-04 三模式与投影 | Overlay、Camera、WorldSpace 的轴向、两轴、Padding、钳制及边缘输入真值一致。Overlay 2× 仍为 `[9,0]` 逻辑值，Game 渐变带宽 `18` 目标像素，取样 `183`。透视 Game 三点 `184／0／255`，子点击增量 `1／0／1`，见 `world-perspective/F0～F3`。透视 Game 的左右硬边在 x=160、224，终点按夹具投影在 x≈175.24、213.33。`$out/framed-world-perspective.png` 显示同一平面在 Scene 2D 的正交图例，终点 x=346、485。透视 Scene 缺图例，见下方复现。 |
| MS-05 模板孔与滚动 | 模板可见区 `(44,56)` 为 `188` 且点击子按钮一次，孔 `(44,60)` 为黑且只点击下层，后序兄弟 `(44,62)` 保持绿色。变更柔化前后模板 stencil 与 CPU 位面指纹一致。滚轮一次使内容偏移 `24`、归一值 `.5`，视口与裁剪带不移动、点击零次。见 `template-{zero,soft}/F0～F3` 与 `scroll-soft/F0～F1`。 |
| MS-06 窄栏与事务 | Inspector 裁剪 `[680,69,200,547]`，X／Y 分别是 `[688,141,184,24]` 与 `[688,169,184,24]`，净间距 `4`。两个中心和轴标都命中所属字段，行间、框外 1 px、滚动裁剪的中心均零 Softness 命中。Tab／Shift+Tab 实测 X→Y→X，反向时 X 滚回完整可视区。原帧确认轴标、折行单位提示及独立焦点描边。X、Y 确认及一次连续拖动各 `+1` Undo，拖动中零笔且画面即时更新。Esc、失焦、非法、同值均零笔。Play 值 `[3,4]`、点击不开始编辑、Tab 跳过，Stop 恢复 `[9,9]`、历史与画面。见 `$qa/ms06-authoring/ms-06-*-editor.png` 与作者回执。 |
| MS-06 恢复与几何输入 | Undo／Redo 的完整 Game 像素与对应已提交帧一致；RON 与当前 `MSCENE48` 重开恢复 `[15,9]` 并与 Redo drag 逐像素一致。矩阵的真实 `MSCENE44` 零值与非零夹具另有硬边及 X 渐变证据。`(40,56)` 和 `(40.25,56)` 各成功子点击一次。带内按下后仅改 `[0,0]→[9,0]`，释放一次点击、零 Cancel。见 `x/F1、F4`、`held-softness/F1～F3` 与 `$qa/ms06-authoring/ms-06-*-game.png`。 |

## MS-04 透视 Scene 缺图例复现

采用矩阵 `assets/canvas-rect-mask-softness/assets/scenes/world-perspective.mscene.ron`，复制到 `$out/perspective-selection.mscene.ron`，在实体数组末尾添加下列无 RectTransform 的遮罩后代，保持摄影机与渲染几何原样。选中此后代可保持 Scene 在透视模式。选中 `RectMask` 启用 2D，提供同一夹具的正交对照。

```ron
(stable_id: 5, name: "PerspectiveSelection", tag: "", parent_id: Some(3), sibling_index: 5, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
```

```powershell
foreach ($name in @('PerspectiveSelection', 'RectMask')) {
    & $editor --nographics --capture-editor "$out/perspective-$name.png" --width 880 --height 640 --dpi-scale 1 --mscene "$out/perspective-selection.mscene.ron" --select $name --cam-pos '20,0,-42' --cam-target '20,0,-90'
}
```

两条命令均退出 0。`perspective-PerspectiveSelection.png` 无硬边、点线、渐变带及图例；`perspective-RectMask.png` 能看到正交图例，同一图例区域 `(185,398)–(485,417)` 的指定浅绿像素分别为 `0` 与 `33`。冻结源码 `crates/me-editor/src/canvas_clip_gizmos.rs` 的 `draw` 和 `selected_masks` 均以 `scene_is_2d` 为条件，`crates/me-editor/src/scene_camera.rs` 在 2D 使用正交相机。请程序在透视取景下接通选中遮罩与后代的同投影图例，并复跑上述离屏命令检查硬边、内偏线和带随投影收敛。

## 本次命令与证据

从任务工作树根目录执行，`$root = 'G:/work/github/MEgine/tmp/docs-artifacts/canvas-rect-mask-softness'`，`$env:MSROOT = $root`，`$out = "$root/ui-walkthrough/task_550ddb1f"`，`$editor` 取上述冻结候选。

| 命令 | 退出码与证据 |
| --- | --- |
| `python -B "$out/audit.py"` | 0。`visual-audit.json` SHA-256 `90cd04c75fbf5d49466b5a4270d7afecd42b883d75de7b201298c2c222d48883`。 |
| `& $editor --nographics --verify-canvas-rect-mask-softness-authoring "$out/authoring-replay"` | 0。86 条观测、25 张原帧，报告 SHA-256 `19d85278556a154ced26eaf9ddadc9985389455e34292cb56580066082670254`，与 QA 报告字节相同，18 张 Game 帧逐像素一致。 |
| `--nographics --capture-editor` 补抓九组 Scene | 各退出 0。`scene-captures.json` 列出完整参数、夹具和原帧 SHA-256，`framed-*.log` 为对应日志。 |
| `python -B "$out/scene-audit.py"` | 0。扫描 17 处点线与原帧对照，`scene-audit.json` SHA-256 `3d7fe8bbf81ed48ec94bee4d451594b8d9cfa84edb5d5772048be36fc3805843`。 |
| `git diff --cached --check` | 0。暂存文档仅本任务记录。 |

视觉抽检使用 `$out/inspector.jpg` 与 `$out/scene.jpg` 两张降采样对照图，像素结论来自原帧。`1024` 的作者钳制值与半宽 Scene 帧已验证，作者探针在写入 `1024` 后没有抓取 200 px Inspector 的数值帧，该状态的字形可读性未单独签收。本次以冻结 Editor 做定向复核，Player、全量构建与 Canvas 回归沿用 QA 批次。仅提交本走查记录，原始证据保存在上述临时目录。
