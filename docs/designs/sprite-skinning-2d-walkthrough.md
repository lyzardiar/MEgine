# TwoJointArm 固定候选走查回执

任务 `task_b16023d1`，依据 [制作规格 §6](sprite-skinning-2d-ue.md#6-基于-twojointarm-真值的复现流程与逐项走查清单) 和[批次 14 台账](../testing-batches.md#v2-批次-14--2d-sprite-骨骼蒙皮与双端动画task_156a2747)。固定 Release 提交 `d5bdb31d822201447a7e5759411a2b77442a4c27`。归档环境为 Windows、AMD Radeon RX 6800 XT／Vulkan。批次验收脚本退出 0，31 项通过、0 项失败。

| 程序 | 归档 SHA-256 |
| --- | --- |
| Release `me-editor.exe` | `5697ac6ec18adb07a739a71e1eda09e39f083bfce20357aa716c9c0b114f0862` |
| Release `me-player.exe` | `3279286d84eb83d6b18895ebf018463ec5c8a7c031bf1c065ababa4e03438f7d` |

## 复现与证据

在候选仓库根目录执行下列命令。`--binary-dir` 指向已核对归档指纹的 Release 程序目录。Editor 入口会复制夹具，改动作用于输出目录内的副本。完整的 Player 场景、固定帧数及采样参数见 `report.json` 的 `commands`。

```powershell
$release = '<已核对的 Release 程序目录>'
python scripts/verify-sprite-skinning-2d.py --binary-dir $release
& "$release/me-editor.exe" --nographics --verify-sprite-skinning-2d tmp/docs-artifacts/testing-batches/sprite-skinning-2d/editor-recheck
```

证据根目录为 `tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/`。下文的 `ui-01` 至 `ui-05` 指此目录 `editor/` 下的五张离屏图。实际输入方式依据 `d5bdb31` 的 `crates/me-editor/src/headless_skinning_2d.rs` 和 `headless_skinning_2d/authoring.rs` 核对。点击、移动和拖放走 Editor 内部指针路由，按键走 `route_key`，文字由内部 `handle_ime_commit` 注入。场景载入、初始选择、部分焦点和 Dock 由测试直接设置。[构建指纹](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/binaries.json) · [逐命令报告](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/report.json) · [Editor 日志](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/editor.log) · [顶点采样](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/editor/geometry.json)

| 图 | 内容及取证方式 |
| --- | --- |
| `ui-01` | 1600×900。拼接同一 Rig Inspector 的保存拦截和归一后两个离屏状态。注入的是 `v[4]` 第 1 槽 `1.1`，与另外一槽 `0.5` 合计 `1.6`。[图](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/editor/ui-01-rig-inspector-and-block-save-1600x900.png) |
| `ui-02` | 1600×900。单帧离屏合成。目视可见 Timeline 停在 Tick 15，`#2 Forearm` 行高亮，Scene 显示橙色 `#2 Forearm (45.0°)`，右侧 Game 世界画面保留青色前臂和排序色块。Scene、Game 编辑器边框内各有暂停预览横幅。[图](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/editor/ui-02-scene-bones-and-timeline-f15-1600x900.png) |
| `ui-03` | 1024×720。拼接 `InvalidWeights` 的上半区和 `BrokenTrack` 的下方 Timeline，分别对应两个场景。[图](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/editor/ui-03-editor-static-fallback-and-unknown-track-1024x720.png) |
| `ui-04` | 1024×720。单帧离屏合成，采集于 Stop 的状态、顶点和 Game 像素还原断言通过之后。[图](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/editor/ui-04-after-stop-restored-1024x720.png) |
| `ui-05` | 880×640、Inspector 约 200 逻辑 px。单帧离屏合成。目视可见 `Ready · 2 Joints · 6 Vertices · 4 Triangles`、`Locate`／`Edit`、Timeline 双行工具栏及两行键值、Scene `#2 Forearm (90.0°)`。`Show Bon...` 和 `#2 Forea...` 出现文字省略。[图](../../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/editor/ui-05-narrow-880x640-200px-inspector.png) |

## 逐项判定

下表的判定针对已归档的后台或离屏覆盖。全部涉及桌面输入的条目当前原生覆盖为零。新发现的偏差和固定候选尚缺的场景逐项列出。

| 编号 | 复现步骤与实际输入 | 实际反馈、判定与证据 |
| --- | --- | --- |
| SK-01 | 打开 `TwoJointArm.spriterig.ron` 检视器。测试直接选择 Rig，调用 Project 创建命令，随后以离屏点击、键事件和文本注入操作父关节、零缩放、重复关节、负权重及和为 `1.6` 的权重。点击 Save、Normalize Weights、Validate，再保存。 | **后台通过。** 新 Rig 有 `.meta`，父关节选择可见 `#1`、无自身 `#2`。删 3 再增得到 `#4`，`next_joint_id=5`。非法草稿保存后文件字节不变，归一后 `v[4]` 权重和恢复为 `1` 并可保存，侧车不变。证据 `ui-01`、`editor.log` 的 `SK-01`／`RIG-UNDO`、`report.json` 的 11 对夹具侧车检查。桌面 Project 菜单点击待测。 |
| SK-02 | 从 `Bend.mscene.ron` 选 `Animation`，用离屏点击经 Add Component 挂载 `SpriteSkin2D`，点击 Add SpriteRenderer，再撤销。选 `TwoJointArm`，Rig 槽清空、Undo／Redo，随后以内部按下→移动→松开将 `TwoJointArm.spriterig.ron` 拖到 Hierarchy 实体行。把 Draw Mode 切到 `Sliced`，点击切回 `Simple`。场景和选中实体由测试设置。 | **绑定与 Sliced 恢复通过，Tiled 待测。** 缺组件时补齐按钮可达，两次撤销移除新增组件。Rig GUID `35fbf782-3b92-5cb2-944a-3bf6d72352a2` 随撤销和拖放恢复。`Sliced` 触发 `DrawModeConflict`，修复后回到 `Simple`。`ui-05` 提供正常绑定时的 Ready 卡和双骨反馈，实际操作见 `editor.log` 的 `SK-02`。 |
| SK-03 | 默认 `Bend` 夹具。离屏点击 Mesh Wire、标尺 Tick 15 和 Scene 的 `bone_joint_2`，测试直接切换 Gizmos，再取 Game RGBA。Player 以无窗口 `--frames 0/15/30` 输出。 | **后台通过。** Scene 骨连线、朝向杆和网线节点存在且为直线，`#2` 圆环中心可命中。`ui-02` 的橙色角度标签与 Timeline `#2 Forearm` 高亮同步。Gizmos 开关前后 Game RGBA 完全相同，三帧 Editor／Player `320×180` RGBA 也相同。证据 `ui-02`、`editor.log` 的 `SK-03`、两端 `Bend-f*.png` 与 `report.json` 的 `paired-f*`。 |
| SK-04 | 离屏点 Timeline `Slot 1 → TwoJointArm` 的 `#2 Forearm` 轨头及 Tick 30 菱形键，以底栏改 Rot 为 `91`。点标尺到 14／15 并分别按 `K`，点 Bind。再把 Tick 0／30 的 Rot 改为 `179`／`-179` 并采样 Tick 15。 | **选择定位及已测编辑通过，建轨和通道覆盖待补。** Tick 30 对应 `#2 Forearm (90.0°)`，底栏显示 Tick、Rot、Pos、Scale。`[0,14,15,30,60]` 独立共存，Bind 将 Tick 15 复位至 `0°`，最短弧中点绝对值约 `180°`。证据 `ui-02`、`ui-05` 和 `editor.log` 的 `SK-04`。本次固定候选回放从已有骨轨开始，未覆盖逐骨／批量建轨、重命名后保持轨、Pos／Scale 写入与拖键替换。 |
| SK-05 | 选 `Animation`，用离屏指针分别点击标尺 Tick 0、15、30。每次从正式 Game 渲染提取读取 6 个世界顶点，再与 Play／Player 配对。 | **后台通过。** 前臂由 `0° → 45° → 90°`，末端 `v2` 的 XY 依次约为 `(2,0.5)`、`(1.353553,1.060660)`、`(0.5,1)`。Edit 和 Play 六顶点逐值相同，三帧对真值最大分量误差依次为 `0`、`4.67049e-05`、`1.78814e-07`。作者世界无运行姿态组件，场景保持干净且场景 Undo 长度不变。证据 `ui-02`、`ui-05`、`geometry.json`、`SK-05`。连续拖标尺和旋转手柄待原生补验。 |
| SK-06 | Rig Inspector 归一后 Undo／Redo；Timeline 修改键、Undo／Redo、Delete 再 Undo；Hierarchy 删除 `TwoJointArm`，按一次 Ctrl+Z，再点 Tick 30。测试向内部路由注入键事件，Rig／Hierarchy 焦点由测试设置，Timeline 选择经控件点击。 | **后台通过。** Rig 撤销恢复非法草稿并重新拦存，重做恢复合法，场景 Undo 长度与侧车不变。Timeline Delete 只删键。Hierarchy 删除后 Slot 1 变 Missing，一次 Undo 恢复实体、原 Rig GUID 和槽位，F30 恢复提交 6 顶点。证据 `editor.log` 的 `SK-06`／`RIG-UNDO`。真实窗口焦点与快捷键隔离待测。 |
| SK-07 | 重绑夹具 Rig，在 Timeline 对 Tick 60 的前臂旋转键写入 `2°`，点击 Save Clip。离屏路由 Ctrl+4 聚焦 Hierarchy，再 Ctrl+S，随后直接调用场景文档重开。 | **后台通过。** 重开后 Rig GUID、路径、启用状态与 Slot 1 仍正确，磁盘 Clip 与保存草稿完全相同（含关节 ID 和键值），Rig／Clip／Scene 三份 `.meta` 逐字节一致。证据 `editor.log` 的 `SK-07`，`report.json` 的 `editor-SK-07`。桌面经 Project 或菜单重开待测。 |
| SK-08 | 离屏点击制造场景和 Clip 未保存改动，停在 Tick 15。点全局 Play、Pause、Step 至 F15／F30、Stop、再 Play。测试读取固定步计数并在 Pause 追加编辑帧。 | **已测启停与姿态恢复通过。** 第一轮及二次 Play 从 F0 开始，Pause 无帧数或像素漂移，F30 后 Stop 恢复实体及键选中、场景 Undo／Redo 长度、脏标记、Clip 草稿与暂停 Tick 15。恢复后的顶点和 Game RGBA 与 Play 前完全一致，作者世界无残留的运行姿态组件。证据 `ui-04`、`editor.log` 的 `SK-08`。完整作者组件逐字段及 Rig／Clip Undo 栈内容缺少独立比对。 |
| SK-09 | 测试直接载入 `InvalidWeights.mscene.ron`，离屏点 Tick 30，选 `TwoJointArm`。另以无窗口 Player 加载同场景。 | **回退与拒绝通过，就地归一恢复待测。** Editor 检视器出现诊断及修复入口，单次载入的 Editor Console 去重一条；Game 为水平矩形，`(192,95)` 青、`(180,76)` 黑，整帧等于 F0。Player 退出 `1` 且无 PNG。`ui-03` 上半区、`editor/InvalidWeights-fallback.png`、`InvalidWeights.log`、`report.json` 的 `invalid-weights`。`ui-01` 验证了健康 Rig 草稿归一保存，损坏场景从 `Inspect & Normalize Rig` 跳转、保存并即时恢复变形仍待补验。 |
| SK-10 | 直接载入 `BrokenTrack.mscene.ron`；离屏点 Tick 30，检查 Rebind 按钮和诊断，再点击 Remove Track。Player 无窗口固定到 F30。 | **逐轨隔离与删轨通过，显式重绑待测。** `#999` 为琥珀异常行，两端各去重一条 `UnknownJointTrack`，有效轨继续驱动 F30。双端 BrokenTrack F30 像素及 Editor 顶点与正常 F30 一致，离屏点击可删除错误轨。`ui-03` 下半区、两端 `BrokenTrack-f30.png`、`BrokenTrack-f30.log`、`geometry.json`。该夹具的 `#1`／`#2` 已占用，实际迁移需使用有空闲合法目标的副本。 |
| SK-11 | 脚本调用 CLI 把图集 padding 从 `2` 重烘焙至 `8`，删除生成图集页再跑 Player。Editor 与 Player 按指定输出尺寸做无窗口捕获与像素采样。 | **后台通过。** 切片矩形 `[2,2,16,8] → [8,8,16,8] → [0,0,16,8]`；重烘焙和缺页回退的 F30 RGBA 与基准相同，Rig／Clip／Scene 文件 SHA-256 不变。排序为绿→蒙皮→蓝，`1280×720` 为 4 倍整数放大，`1025×769` 为 3 倍、偏移 `(32,114)`。证据 `ui-02`、`Bend-f30-{repacked,source-fallback}.png`、`PixelPerfect-*-f30.png`、`report.json`。此项为 CLI 与像素验证。 |
| SK-12 | 离屏建 1600×900、1024×720 和 880×640 界面，直接设置 Dock；880×640 下测 Inspector 约 200 逻辑 px、轨道头 144 px，点击 Tick 30 键，并检查 Rig 拾取、Locate、Edit 的中心命中与边界。 | **关键布局和抽测命中通过，文字判据有偏差。** `ui-05` 的 Rig 标签在槽上方，Locate／Edit 独立成行，Timeline 顶栏与底栏都有双行。画面中 `#2 Forea...` 短于规格要求显示的 `#2 Forearm`，`Show Bon...` 也有省略。完整骨路径悬停、窄栏权重单槽、错误折行与全控件命中仍需同候选实测。证据 `ui-05`、`editor.log` 的 `SK-12`；旧 Canvas 后台入口退出 0，`me-anim` 回归 22 项通过。 |

## 本轮复核与原生待测

- 本轮核验了五张 PNG 的文件、尺寸和可解码性，目视抽检 `ui-02` 与 `ui-05`。重新比较归档 RGBA，确认 Editor／Player 的 Bend 三帧、BrokenTrack F30，以及重烘焙和缺页回退 F30 均无像素差异。另核对 `InvalidWeights` 静态回退整帧与探针，以及六顶点数据。归档 `report.json` SHA-256 为 `e6c8dedeb33a8c54ad7dd91b8e4a48adc1bcf5aff54b6d999b4a62eea6e9d64e`。
- 本轮 `query session` 仅有共用活动控制台 `Session 1`，另外只有服务和监听会话。固定程序原路径已随上游工作树清理，主工作区 Release Editor／Player 的实测 SHA-256 与归档不同。本轮复用候选证据完成复核，未重跑程序或占用共用桌面焦点。
- 原生补验需可独占输入的 Windows 交互会话及指纹匹配的固定程序。复制 `assets/sprite-skinning-2d/` 夹具后按表操作，登记实际会话、显示缩放、输入方式、反馈与证据。优先完成 Project 拖放及坏 Rig 就地恢复、Scene 圆环与轨道联动、连续 Scrub 和 Shift 吸附、数值输入与面板焦点隔离、三域快捷键撤销、保存重开、Play／Stop 和真实 Dock 拖至 200 px。再切换不同 DPI 核对命中、文字与折行。批次 14 保持 1/3。
