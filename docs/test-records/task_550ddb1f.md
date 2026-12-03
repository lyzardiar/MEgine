# task_550ddb1f · RectMask2D Softness 冻结 Editor 离屏视觉走查

**冻结 Release Editor `6cff10a` 的 MS-04 透视 Scene、正交对照、Game 像素与命中通过，MS-06 的 200 px Inspector 和作者事务通过。** MS-02、MS-03、MS-05 及双端回归沿用 `73058df` 的实测证据。依据 [上游 §3～5](../designs/canvas-rect-mask-softness.md)、[UE §1～3](../designs/canvas-rect-mask-softness-ue.md)、[原 QA 回执](task_65ec9988.md) 和 [Release 定向回执](task_b969dc6c.md)。

## 正式 Release 复验 · 6cff10a

复用集成提交 `6cff10ae460abb4086e6610f528811e07795083e` 的 Windows x64 MSVC Release Editor，包含投影修复 `bdc481d` 和选中后切回透视的抓帧入口 `d493b78`。主工作区 `tmp/shared-release-candidates/6cff10a/me-editor.exe` SHA-256 为 `acb1b4b0bc99202cd5cf9251f3af4bb36912db0db97ed78f3d57c4d7dc3948bd`。QA 交接清单 SHA-256 为 `56df6bb392a54876e5b467e5bfb9dff5f95237e4b6a83328ee6d1bed5e719cf8`，清单中的 13 项指纹均复算匹配。

`$root` 为主工作区的 `tmp/docs-artifacts/canvas-rect-mask-softness/`，`$qa` 为 `$root/task_b969dc6c/release-6cff10a`，`$out` 为 `$root/ui-walkthrough/task_550ddb1f/release-6cff10a`。本轮原帧、回放和对账均写入 `$out`。

| 用例 | 本轮判定与证据 |
| --- | --- |
| MS-04 透视 Scene | 选中 RectMask 本体时，Hierarchy 与 Inspector 均显示选中状态，Scene 保持透视。两条硬边长虚线在 x=270／511，内偏点线在 x=337／477，点距 4 px、两侧跨度 152／120 px。渐变带随投影收敛，带内色差向内递减，图例标出 X 两侧各 8.0 逻辑像素。选中后代时同一投影的图例保留。本体和后代原帧与 QA 同名 PNG 字节一致。本体原帧 `perspective-RectMask.png` SHA-256 为 `e113f7a8fd92e968f4a3d85fcb25f3244b61ec8a7def8afb71cff76de9e1097f`。 |
| MS-04 正交与 Game | `orthographic-RectMask.png` 与原 Release 正交帧最大 RGBA 通道差 0。Game 23 例、116 帧、324 个取样通过，对比 `73058df` 最大 RGBA 通道差 0。透视三点为 184／0／255，子按钮点击增量 1／0／1。`ms04-game/frames.json` 与 QA 字节一致。 |
| MS-06 窄栏与恢复 | 200 px Inspector 的两个操作区各高 24 px，实际命中与焦点顺序沿用 QA 回放真值。Undo／Redo、Play／Stop、保存重开均通过。86 条观测报告与 QA 字节一致，25 张 Editor／Game 原帧逐像素一致。另在 873×960、DPI 1 补抓 200 px 窄栏，X `1024`、Y `0` 和折行范围可读。补帧 `inspector-1024.png` 与旧候选补帧字节一致。 |
| MS-02、MS-03、MS-05 | 沿用本文原 Release 逐项判定，覆盖零值、双轴、嵌套边缘、模板孔和滚动。 |

本轮沿用 QA 的三张 Scene 与 Game 回放参数，将脚本输出重定向至 `$out`，Game 读取 `$qa/ms04-project/manifest.json`。以原始夹具选中 RectMask 并追加 `--scene-perspective` 复跑本体透视，去掉该参数得到正交对照。改为 `--select PerspectiveSelection` 复跑后代透视。完整参数及四条宿主退出码见 `$out/replay-exits.json`。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/6cff10a/me-editor.exe'
& "$out/replay.ps1" -Editor $editor -Root $root
python -B "$out/scene-audit.py" $root
python -B "$out/game-audit.py" $root
& $editor --nographics --verify-canvas-rect-mask-softness-authoring "$out/authoring"
& $editor --nographics --capture-editor "$out/inspector-1024.png" --width 873 --height 960 --dpi-scale 1 --mscene 'assets/canvas-rect-mask-softness/assets/scenes/half-width.mscene.ron' --select RectMask
```

六次 Editor 调用和两项像素／命中对账均退出 0。作者及窄栏退出码见 `$out/authoring-exits.json`。抽检图为 `visual-perspective-mask.jpg` 与 `visual-inspector-1024.jpg`。本轮 `scene-audit.json` SHA-256 为 `2a9155a21264f4192f4e214a5be31f16e37cb5e0daf8934fbbedd144e8c52fd0`，`game-audit.json` SHA-256 为 `ea0518f9ce19b02013dee5540ae3bb23f0ac5d5fda1ea4301a219d532eb4dec5`。本轮复用候选，无新增构建。Player 和全量回归结论对应原冻结双端 `73058df`。

## 历史复验 · 修复版 Debug

修复提交 `bdc481d24b8c4460185ef7344def4c637b15d430`。复用主工作区 `tmp/shared-debug-candidates/task_31864d3a/me-editor.exe`，配置 Windows x64 Debug，SHA-256 `2b4114bae6774570c5e2749f969649006ec3e0c57aea766a5c7ecdffa050324e`，候选源码树 `a2a6662ba66111b7ea2b05a4ec5c99ba8b42a2dc`。核对修复交接的 13 项指纹。已检查共享 Release 候选清单及提交祖先，正式 Release 的修复复验需要包含该修复的冻结候选。

以主工作区 `tmp/docs-artifacts/canvas-rect-mask-softness/` 为 `$root`，`$old = "$root/ui-walkthrough/task_550ddb1f"`，`$recheck = "$old/task_31864d3a-recheck"`。原失败夹具 `$old/perspective-selection.mscene.ron` 的 SHA-256 为 `d3c1fd6c23afa7601ef6bdf021a3cef027a0d715186a107d478809c987896ee2`。

| 复验 | 判定与证据 |
| --- | --- |
| MS-04 Scene | 透视与正交抓帧各退出 0。透视下左右长虚线位于 x=270／511，间距 15 px，内偏点线位于 x=337／477，点距 4 px、跨度 152／120 px。两侧渐变带随投影收敛，带内色差向内递减，标注为 X 两侧各 8.0 逻辑像素。图例抽样区域的指定浅绿像素从 0 增至 33。正交对照逐像素一致。透视修正原帧 `$recheck/perspective-PerspectiveSelection.png` SHA-256 `b549b57587548d2e1718e98534e905b3074eef8d1b437e8c8c0e87fa50494b5c`。像素对账 `scene-audit.json` SHA-256 `09446d3ff74355c33eb5d803d4621b41e9ea956b1a4e87c111b5e7f613ba136d`。 |
| MS-04 Game | 回放与像素、输入对账均退出 0。23 例、116 帧和 324 个取样通过，对比原 Release 的最大 RGBA 通道差为 0。透视采样为 184／0／255，子按钮点击增量 1／0／1。原帧与命中见 `$recheck/ms04-game/`，本轮 `game-audit.json` SHA-256 `cf17a8e428b845ef878ffbd24994c47895c2531feb4d48a619354107be9d7bc9`。 |
| MS-06 作者事务 | 退出 0，86 条观测、25 张 Editor／Game 原帧。报告与 QA 字节一致，25 帧逐像素一致，覆盖窄栏命中、撤销／重做、Play／Stop 和保存重开。见 `$recheck/authoring/`，报告 SHA-256 `19d85278556a154ced26eaf9ddadc9985389455e34292cb56580066082670254`。 |
| 200 px Inspector 字形补帧 | 原 Release 和修复 Debug 各退出 0，X 的 `1024`、Y 的 `0` 和折行提示 `0–1024` 均完整可读。补抓使用 873×960、DPI 1 的默认停靠布局，扣除 4 px 分隔条后右栏宽 `869 − floor(869 × .77) = 200`。两张 `$recheck/inspector-1024-{release,debug}.png` 字节一致，SHA-256 `277857567ca0e93446ffd6ab768fd26100fd690cbfe041430b031f048ce0e50a`。操作区尺寸与命中仍由 880×640 的作者回放验证。 |

复跑从任务工作树执行，`$debug` 与 `$release` 取本记录中的两个候选。Game 清单由上游 `$root/ui-walkthrough/task_31864d3a/stage-ms04.py` 从 QA 矩阵提取，使用 `$recheck/ms04-project/manifest.json`。

```powershell
foreach ($name in @('PerspectiveSelection', 'RectMask')) {
    & $debug --nographics --capture-editor "$recheck/perspective-$name.png" --width 880 --height 640 --dpi-scale 1 --mscene "$old/perspective-selection.mscene.ron" --select $name --cam-pos '20,0,-42' --cam-target '20,0,-90'
}
& $debug --nographics --verify-canvas-rect-mask-softness "$recheck/ms04-game" --manifest "$recheck/ms04-project/manifest.json"
& $debug --nographics --verify-canvas-rect-mask-softness-authoring "$recheck/authoring"
foreach ($profile in @('release', 'debug')) {
    $candidate = Get-Variable -Name $profile -ValueOnly
    & $candidate --nographics --capture-editor "$recheck/inspector-1024-$profile.png" --width 873 --height 960 --dpi-scale 1 --mscene 'assets/canvas-rect-mask-softness/assets/scenes/half-width.mscene.ron' --select RectMask
}
python -B "$recheck/scene-audit.py" $root
python -B "$recheck/game-audit.py" $root
```

回放退出码见 `$recheck/exits.json`，字形补帧退出码与夹具指纹见 `$recheck/inspector-1024-exits.json`。Debug 阶段抽检 `visual-perspective.jpg` 与 `visual-1024.jpg`，像素与输入结论来自原始 PNG 和回放。正式 Release 复跑见本文首节。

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

## 原 Release 的 MS-04 透视 Scene 缺图例复现

采用矩阵 `assets/canvas-rect-mask-softness/assets/scenes/world-perspective.mscene.ron`，复制到 `$out/perspective-selection.mscene.ron`，在实体数组末尾添加下列无 RectTransform 的遮罩后代，保持摄影机与渲染几何原样。选中此后代可保持 Scene 在透视模式。选中 `RectMask` 启用 2D，提供同一夹具的正交对照。

```ron
(stable_id: 5, name: "PerspectiveSelection", tag: "", parent_id: Some(3), sibling_index: 5, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
```

```powershell
foreach ($name in @('PerspectiveSelection', 'RectMask')) {
    & $editor --nographics --capture-editor "$out/perspective-$name.png" --width 880 --height 640 --dpi-scale 1 --mscene "$out/perspective-selection.mscene.ron" --select $name --cam-pos '20,0,-42' --cam-target '20,0,-90'
}
```

两条命令均退出 0。`perspective-PerspectiveSelection.png` 无硬边、点线、渐变带及图例；`perspective-RectMask.png` 能看到正交图例，同一图例区域 `(185,398)–(485,417)` 的指定浅绿像素分别为 `0` 与 `33`。冻结源码 `crates/me-editor/src/canvas_clip_gizmos.rs` 的 `draw` 和 `selected_masks` 均以 `scene_is_2d` 为条件，`crates/me-editor/src/scene_camera.rs` 在 2D 使用正交相机。修复后的同夹具复跑见本文「修复后复验」。

## 本次命令与证据

从任务工作树根目录执行，`$root = 'G:/work/github/MEgine/tmp/docs-artifacts/canvas-rect-mask-softness'`，`$env:MSROOT = $root`，`$out = "$root/ui-walkthrough/task_550ddb1f"`，`$editor` 取上述冻结候选。

| 命令 | 退出码与证据 |
| --- | --- |
| `python -B "$out/audit.py"` | 0。`visual-audit.json` SHA-256 `90cd04c75fbf5d49466b5a4270d7afecd42b883d75de7b201298c2c222d48883`。 |
| `& $editor --nographics --verify-canvas-rect-mask-softness-authoring "$out/authoring-replay"` | 0。86 条观测、25 张原帧，报告 SHA-256 `19d85278556a154ced26eaf9ddadc9985389455e34292cb56580066082670254`，与 QA 报告字节相同，18 张 Game 帧逐像素一致。 |
| `--nographics --capture-editor` 补抓九组 Scene | 各退出 0。`scene-captures.json` 列出完整参数、夹具和原帧 SHA-256，`framed-*.log` 为对应日志。 |
| `python -B "$out/scene-audit.py"` | 0。扫描 17 处点线与原帧对照，`scene-audit.json` SHA-256 `3d7fe8bbf81ed48ec94bee4d451594b8d9cfa84edb5d5772048be36fc3805843`。 |
| `git diff --cached --check` | 0。暂存文档仅本任务记录。 |

视觉抽检使用 `$out/inspector.jpg` 与 `$out/scene.jpg` 两张降采样对照图，像素结论来自原帧。`1024` 的作者钳制值与半宽 Scene 帧已验证，作者探针在写入 `1024` 后没有抓取 200 px Inspector 的数值帧，该状态的字形已经在本轮 873×960 的窄栏补帧单独签收。本次以冻结 Editor 做定向复核，Player、全量构建与 Canvas 回归沿用 QA 批次。仅提交本走查记录，原始证据保存在上述临时目录。
