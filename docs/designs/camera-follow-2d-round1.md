# 2D 正交相机跟随与边界约束 · 第 1 轮接续大纲

制作人任务 `task_48027eba`。程序集成接续 `task_ed9d1dbd`，编辑接线沿用前置 `task_1f33e149`（接手 `subtask_9fa64153` 的只读核对范围），视觉走查接续 `task_ad0dddee`。共享验收依据为 [系统规格](camera-follow-2d.md)（`6cad489`）与 [编辑器规格](camera-follow-2d-ue.md)（`41d3301`）。

## 交付核验及集成缺口

核验基线为 `rewrite/v2@e18e325abcde829adb12c45b798381398674f3fa`。`git merge-base --is-ancestor <sha> HEAD` 对下列两项均退出 `1`，两份历史工作树状态干净。主工作区路径检查仅找到两份正式规格。

| 成果 | 已核实证据及接续动作 |
| --- | --- |
| 稳定目标引用、事务与归档 | `subtask_275bc922@51f925d`，工作树 `D:/MEngineNativeQA/subtask-275bc922`。复用 `crates/me-render/src/camera_follow_data.rs` 的 `CameraFollow2DData`、`SceneEntityBinding` / `RuntimeEntityBinding`，以及 `crates/me-scene/src/{camera_follow_transaction.rs,format/camera_follow.rs}` 的创建、合法性校验、归档与删目标后撤销重连。历史补丁以 `MSCENE18` 升 `MSCENE19`，当前主工作区已用 `MSCENE22`。在当前格式增量迁移，保留已有读档分支并回归已有相机、Canvas 和蒙皮归档。 |
| Player 和 Editor 验证夹具 | `subtask_0966e8eb@2f63dfd`，工作树 `D:/MEngineNativeQA/subtask-0966e8eb`。复用 `assets/camera-follow-2d/` 的原创场景、脚本、标记纹理和 `.meta`，以及 `scripts/verify-camera-follow-2d.py`、`crates/me-player/src/{main.rs,args.rs,camera_follow_report.rs}` 和 `crates/me-editor/src/headless_camera_follow_2d{.rs,/ui.rs}`。夹具已有对真实入口的探针，需接入 `crates/me-editor/src/main.rs` 并与落地控件对齐。 |
| 共享解算及会话调度 | Player 历史提交引用 `CameraFollow2DPlugin`、`begin_play_camera_follow_2d` 和 `CameraFollowViewport2D`，两份历史提交未包含这些实现。当前分支、可见 Git 引用及原生 QA 工作树的规格目标路径均未检出解算源码。集成单先核对运行时原交付是否有可用提交或补丁，优先复用。仍无可用来源时，补齐 `crates/me-base/src/camera_follow_2d.rs`、`crates/me-render/src/camera_follow.rs` 与 `crates/me-scene/src/camera_follow_2d.rs` 的缺口，并核对 QuickJS 切换和瞬移宿主入口。Editor 和 Player 共用一套固定步解算、同帧瞬移与捕获边界，像素取整只进入渲染映射。 |

## 程序与视觉接力

1. **编辑接线 `task_1f33e149`。** 先按稳定目标事务和既有 `crates/me-editor/src/{scene_ops.rs,main.rs}` 启动路径补齐真实入口。通过现有菜单注册 `CreateCameraFollow2DBtn`、`Add2D_CameraFollow`，通过 `inspector_camera_follow_2d.rs` 接入 `Fold_CameraFollow2D`、`CamFollowTargetPickerPopup` 与层级 `!Follow` 提示。`camera_follow_gizmos.rs` 与 `scene_2d_gizmo_input.rs` 按 UE 接入 `Offset`、`DeadZone`、`Bounds` 手柄、命中优先级、修饰键、Esc／失焦取消与拖动单笔提交。复用原生输入与场景事务，Game 和 Player 均无 Scene 辅助线。与运行时核对并行开展可独立的作者态工作，Play／Pause／Step／Stop 接入共享会话后验证恢复。核对 UE §0.1 行数门禁。
2. **集成 `task_ed9d1dbd`。** 汇合归档、运行时、编辑接线与夹具。以同一候选提交和两端二进制 SHA-256 固定验证输入。运行 `python scripts/check-arch.py`、`npm.cmd run check:asset-meta`、按变更挑选 `cargo test --locked -p <目标包> <相机测试名称过滤器>` 和 `cargo build --locked --release -p me-editor -p me-player`。候选执行 `python assets/camera-follow-2d/generate_fixtures.py --check`，再运行 `python scripts/verify-camera-follow-2d.py --candidate . --editor target/release/me-editor.exe --player target/release/me-player.exe`。定点诊断沿用 Editor `--nographics --verify-camera-follow-2d <输出目录>`、Player `--camera-follow-report <报告路径>` 和 `--headless-capture <图像路径>`。
3. **共享数值验收 CF-01～CF-06。** 两端按规格逐帧核对死区、指数阻尼与尾段收敛、像素取整、大边界钳制、小边界锁中及 CF-02b 分数边界零露底、瞬移、Smooth／Snap 同帧切镜、目标失活／删除冻结与稳定 ID 恢复、正交与透视旧相机。覆盖 1280×720 和 1024×768，双端对账要求 `max_diff == 0`。Editor 额外验证真实删除后单步 Undo 自动重连及 CF-06 的 Play／Pause／Step／Stop 作者快照、dirty 和撤销栈恢复；Player 对照同场景的运行坐标与像素。历史夹具若仅覆盖失活未覆盖销毁的跨端运行路径，补齐该断言。
4. **共享编辑验收 CF-UE-01～CF-UE-10。** 以真实控件核对创建、挂载准入、目标拾取／重绑／自绑与子孙拦截、Scene 手柄命中和缩放、Esc／失焦回滚、单次撤销、200 px 布局零横向溢出、保存重开及 Play／Step／Stop，核对 Scene 有辅助线且 Game／Player 无辅助线。视觉单 `task_ad0dddee` 复用程序固定候选及 CF 证据，负责原生控件与画面判定，按实际覆盖记录真实指针、修饰键、缩放命中与跨窗口失焦。
5. **归档。** 程序将实际候选、命令、退出码、逐项结果和本地产物路径写入 `docs/testing-batches.md`，视觉在同一候选下回填通过／失败／未执行。临时产物放入 `tmp/docs-artifacts/testing-batches/camera-follow-2d/`，交付前按仓库规则清理构建、抓帧与临时项目。

## 本轮验证

- 在历史夹具树执行 `python assets/camera-follow-2d/generate_fixtures.py --check`，退出 `0`。
- 在同一历史夹具树使用 `python -B` 载入 `scripts/verify-camera-follow-2d.py` 并调用 `check_checkpoints()`，坐标真值自检退出 `0`。
- 本轮为接续大纲。架构与资产提交门禁、定向测试、候选编译、双端实跑及原生走查均待执行。

## 原视觉单 task_ad0dddee · 原生走查回填

接续任务 `task_f32fb2bd`。固定 Release `feb9c189184781a14c4491ae06c2b050eabc9c2b`，交付台账 `e8ef297`。本机复算 Editor `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`、Player `e6486dd5f5e0f9814af654b084e18f715c9c4212f5557951e6ae112602f25a47`，以及 [双端回执](../../tmp/docs-artifacts/testing-batches/camera-follow-2d/release-feb9c18/summary.json) `6996ae20c3ee9fe9eb1cb2e36c4c3869ded1f8bf09112e4dab177d40862eadf8`，均与[程序台账](../testing-batches.md#视觉交接)一致。复用 CF-01～CF-06 的 2,968 个坐标样本（最大误差 8.68e-07）及两档分辨率 64 项 RGBA8 零差异结果。Player 无 Scene 辅助线沿用双端像素证据。

### 原生复现

Windows 桌面使用 AMD Radeon RX 6800 XT／Vulkan。双屏有效 DPI 均为 144（150%）。从仓库根运行下列命令。台账的旧式入口（从夹具目录运行 `me-editor.exe --mscene scenes/Case02_BoundsClampAndCenter.mscene.ron`）也可启动。

```powershell
& ./target/camera-follow-feb9c18/bin/me-editor.exe --project assets/camera-follow-2d --scene scenes/Case02_BoundsClampAndCenter.mscene.ron
```

- **原生边界手柄命中通过，键盘撤销复现失败（CF-UE-02／03）。** 旧式入口中将窗口置于桌面 (200,100)，大小 1280×850。Scene 显示白色视野框、青色死区、琥珀边界与 `Center Locked Y`。在默认 Scene 缩放从桌面 (539,332) 拖左侧边界中点到 (567,332)，边界随指针移动，状态栏显示 `Applied 'Adjust Camera Follow 2D' (tx #1)`。相同采样区域内琥珀像素左缘从 x=535 移至 x=567。松手后发送一次 Ctrl+Z，左缘仍为 x=567。切回 Scene 再发 Ctrl+Z／Ctrl+Y，选定区域的琥珀像素数均未变化。此结果限于原生键盘路径，菜单 Undo 和事务栈内部状态待复核。
- **Scene／Game 隔离通过当前画面抽检（CF-UE-07）。** 同一原生窗口切换到 Game，画面未见 Scene 的框、手柄和徽标。点击 Game 的 Gizmos，前后采样矩形 (490,260)–(1110,600) 像素差为 0。此处覆盖同窗口切标签。双视口并排与运行态观察仍待测。
- **原生夹具纹理显示失败（CF-UE-03／07）。** 两种入口均对 `Textures/FollowMarkers.png` 的 slice 1／2 报 `path must be relative to the project assets directory`。旧式入口的 Scene 与 Game 均显示紫黑棋盘占位，Project 面板显示空资产目录。相机辅助线与手柄仍可观察。该问题影响原生标记纹理与 Game 内容的视觉验收，双端离屏证据按原程序回执引用。

| 用例 | 本次原生覆盖与余项 |
| --- | --- |
| CF-UE-01 | 待测。点击 `CreateCameraFollow2DBtn`，核对创建、自动切 2D、撤销与重做，然后在非相机实体检查 `Add2D_CameraFollow`，在透视夹具检查置灰与切正交。 |
| CF-UE-02 | 原生边界拖动已命中，Ctrl+Z 路径复现失败。死区耳柄、同点优先级、其他缩放下命中、Shift 单轴、Esc 与跨窗口失焦回滚、`CamFollow2DAlignNowBtn` 和单步撤销待测。 |
| CF-UE-03 | 原生锁中线及徽标已见，边界默认缩放下可拖。Alt 对称拖动、反向区间 Normalize 和其他缩放待测。边界坐标及零露底沿用 CF-02／02b。 |
| CF-UE-04／05 | 复用 CF-01／03 的阻尼、像素取整、瞬移及切镜帧证据。 |
| CF-UE-06 | Inspector 可见已绑定 `Target_A (#2)`。待在 `CamFollowTargetPickerPopup` 验证四态、重绑、Locate、自绑／子孙禁选，删除目标后检查 `!Follow`、恢复卡与一次撤销自动重连。运行冻结及恢复沿用 CF-04。 |
| CF-UE-07 | 当前原生 Scene／Game 切换抽检通过，纹理显示失败。旧相机与 Player 帧对照沿用 CF-05。双视口并排待测。 |
| CF-UE-08 | 作者值、脏标和撤销栈恢复沿用 CF-06。原生工具栏 Play／Pause／Step／Stop 完整往返待测。 |
| CF-UE-09 | 复用 1280×720、1024×768 双端 RGBA8 零差异结果。150% 桌面已覆盖窗口启动、画面与一次指针拖动，其他 DPI 和跨屏变更待测。 |
| CF-UE-10 | 200 px 下零横溢出、Tab 与保存重开沿用程序探针。待原生收窄至 200 px 并实测点击、Tab／Esc、IME 组字与保存重开。 |

窗体验证为部分完成。原生确认一组指针操作、记录一条撤销异常与一条纹理显示异常。Shift、Alt、跨窗口失焦和 IME 均待测。没有修改夹具字段或重编候选。

### 制作人复核后的原生补测

沿用同一 `feb9c18`。复算 Editor 指纹一致，将 `assets/camera-follow-2d` 整体复制至 `tmp/docs-artifacts/task-f32-native/project`，用 `--project <副本> --scene scenes/Case02_BoundsClampAndCenter.mscene.ron` 启动。窗口为 1280×850，桌面 144 DPI。以下结论补充上表，菜单 Undo 复核更新了对撤销范围的判定。

| 用例 | 实测动作及反馈 | 判定 |
| --- | --- | --- |
| CF-UE-01 | GameObject → Camera → Orthographic Follow Camera 2D，Hierarchy 出现 `Follow Camera 2D`，Inspector 自动显示正交相机和 Camera Follow 2D，Target 为 `None (Entity)`。选中 `Target_A` 后打开 Component → Rendering 2D，条目显示 `Requires a Camera component`。 | 预设创建及非相机挂载限制通过。创建独立撤销重做、透视转换和已有正交相机单独挂载仍待原生复核。 |
| CF-UE-02／03 | 从 (539,332) 拖边界至 (567,332)，琥珀左缘 535→567。Edit 菜单出现 `Undo Adjust Camera Follow 2D`，点一次恢复至 535。菜单 Redo 重放后同一阈值的左缘为 563，第二次菜单 Undo 恢复至 535，原采样区同为 160 个琥珀像素。Undo History 显示 `0 undo · 1 redo`，唯一历史为 `#1 Adjust Camera Follow 2D`。 | 菜单单步 Undo／Redo 和事务栈通过。上一轮 Ctrl+Z 异常仅保留为 WindowMcp 快捷键路径复现。 |
| CF-UE-02／03 修饰键与取消 | 发送 Shift 按下、指针拖拽与 Esc，以及指针按住时 Alt+Tab。后一序列的前台窗口句柄确实切换。采样未取得可靠的拖拽中位置及释放后字段对照。 | 跨窗口切换已触发，拖动失焦回滚、Shift 单轴、Esc 零事务与 Alt 对称拖界均待判定。 |
| CF-UE-06 | 点 Target 下拉，看到 `(Unassigned)`、`Camera (#1)` 禁选说明、`Ruler (#3)`、`Target_A (#2)`。点击自绑行后弹窗仍开，原绑定保留；点 Ruler 后显示新目标及 `Set Camera Follow 2D Target`，菜单 Undo 恢复 `Target_A (#2)`。用其 Hierarchy 右键 Delete 后实体消失，菜单 Undo 恢复实体。 | 拾取、自绑拒绝、重绑和撤销通过，删除与一次撤销恢复实体通过。删除期间的 `Missing(#2)`、`!Follow` 和恢复绑定后的读数仍待原生确认。子孙、Inactive 和 Locate 仍待原生复核。 |
| CF-UE-08 | 原生工具栏连续点 Play、Pause、Step 一次、Stop，界面依次显示 Playing、Paused、Step #1，并在 Stop 后返回 Scene 和恢复提示。隔离工程 Inspector 同时检出 `BoundsSweeper.js` GUID 无法解析，Game 使用占位纹理。 | 工具栏状态转换通过。原生追随位移、逐位作者快照和栈恢复仍沿用程序 CF-06，原生夹具资产解析异常另记。 |
| CF-UE-10 保存与重开 | 创建预设后用 File → Save Scene，状态栏显示保存成功，标题星号消失。用同一二进制重启打开写出的副本，重新选择 `Follow Camera 2D`，确认仍是 Orthographic、Camera Follow 2D 和空目标。场景 `.meta` 与原件 SHA-256 均为 `da5ab84001ee768d66d7afef0b792896bef4acef367d834258087676a61271c9`。 | 预设归档往返和场景 sidecar 保真通过。 |
| CF-UE-10 DPI／IME | 150% DPI 下操作了菜单、拾取器和预览，调整过分隔条并仍见 Inspector 控件。 | 缺少精确 200 px 栏宽测量、零横向溢出判据及 IME 组字记录，仍待原生补测。 |

正式夹具与二进制未修改。原生截图仅供本轮核对，最终依据为上面的控件反馈、采样坐标和事务栈读数。剩余用例保留待测状态。

### 原生余项接续（`task_9cbe46e2`）

按 [UE §6](camera-follow-2d-ue.md) 接续 `task_f32fb2bd`。复用固定 Release `feb9c189184781a14c4491ae06c2b050eabc9c2b`，本机复算 `target/camera-follow-feb9c18/bin/me-editor.exe` SHA-256 为 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`，与 [相机 Release 台账](../testing-batches.md) 一致。双端结果沿用台账中的 35 项通过及 64 项 RGBA8 零差异；原生 Case02 位移引用 [task_dc26b109 复现](camera-follow-2d-native-repro.md)。原始双端 summary 与原生 DAP 样本 JSON 在本机所列路径缺件，现有文档保留结论、指纹及复现步骤。

按复现文档为每组操作生成新平铺副本，以 `--project . --scene scenes/Case02_BoundsClampAndCenter.mscene.ron` 启动并查 Ready、纹理与脚本解析。作者操作使用原字节副本；需要采样位移时另开探针副本。记录窗口和 Inspector 逻辑尺寸、DPI、Scene 缩放、焦点、输入方式及脏标。

| 用例 | 可引用证据与现场差额 |
| --- | --- |
| CF-UE-01 | 引用预设创建与非相机准入限制。补原生预设创建的一步撤销重做、已有正交相机挂载、透视置灰／切正交后撤销。 |
| CF-UE-02 | 引用既有边界命中及菜单事务证据。Scene 明确聚焦，从同一初态分别运行实体键盘 Ctrl+Z／Ctrl+Y、WindowMcp 和 Edit 菜单，记录同一次手柄编辑的前值、提交值、撤销值、重做值及对应栈深、事务标签、脏标。验证死区耳柄、重合优先级、缩放命中、Shift 单轴、Esc／Alt+Tab 零事务回滚和 Align Now。 |
| CF-UE-03 | 引用锁中线及 CF-02／02b。补 Alt 对称拖界、反向区间 Normalize、不同缩放命中。 |
| CF-UE-04 | 引用 CF-01 的死区、阻尼、取整与尾段收敛。 |
| CF-UE-05 | 引用 CF-03 的超阈值瞬移与 Smooth／Snap 切镜。 |
| CF-UE-06 | 引用已有拾取、自绑拦截和重绑。补子孙禁选、Inactive、Locate、删目标后的 Missing(#2) 与 !Follow、一次撤销恢复绑定。运行态用 CF-04。 |
| CF-UE-07 | 引用原生切标签和 CF-05。在资产解析正常的副本补 Scene／Game 并排，两边开 Gizmos，核对 Game 无引导线，Player 隔离引用 Release。 |
| CF-UE-08 | 引用既有工具栏状态与 Case02 原生 Play 位移；以 Case06 补原生 Pause、Step、运行态拒拖、Stop 后作者字段、脏标及栈恢复，逐位断言可引用 CF-06。 |
| CF-UE-09 | 引用 1280×720、1024×768 双端像素结果；原生窗口 DPI 和跨屏覆盖按实际记录。 |
| CF-UE-10 | 引用归档重开与侧车保真；在 880×640 实测 Inspector 逻辑宽 200 px、零横向溢出及中心点击，记录 Tab／Esc、实际 IME 组字、提交／取消与不同 DPI 下的焦点反馈。 |

快捷键异常仅在前轮 WindowMcp 路径有记录，菜单成功。若实体键盘在焦点明确、夹具正常的条件下稳定复现，提交可重跑步骤、复现次数和同初始条件菜单对照，再转程序修复。若只在自动输入下复现，按输入方式记录观察结果。原生结果回填原视觉单，临时证据放 `tmp/docs-artifacts/testing-batches/camera-follow-2d/task_9cbe46e2/`。

大纲轮静态复验通过。原字节与位移探针两种隔离夹具均生成 17 对资产与侧车，均保持平铺挂载，探针只改副本的 `Scripts/BoundsSweeper.js`，临时副本已清理。当前桌面输入待执行。

### 原视觉单复验回执（`task_4af744dd`）

固定 `feb9c18` Editor 的 SHA-256 复算为 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`，Player 也与 Release 台账一致。按复现文档新建原字节作者副本，平铺根下有 `meproject.ron`、17 对资产及侧车，无嵌套 `assets/`。校验 Case02 的 `BoundsSweeper.js` 和 `FollowMarkers.png` 的 GUID／路径，以及纹理切片 1、2。Player 对该新副本无头跑 `1280×720`、F0～F50，退出 `0`。Editor 无头独立探针退出 `0`，24 条场景轨迹与 9 项 UE 检查均通过。Case02 的 51 个逐帧样本按帧号、坐标、像素网格、变换位值和可视矩形对比，双端全部一致。原 Release 的 35 项通过、2,968 个坐标样本和 64 项 RGBA8 零差异沿用台账。 [原生资产与 DAP 复现](camera-follow-2d-native-repro.md) · [Release 台账](../testing-batches.md#视觉交接)

现场条件引用前序 Windows 双屏 `144 DPI（150%）`、`1280×850` 窗口、默认 Scene 缩放（无数值倍率记录）、鼠标点击／拖动、WindowMcp 快捷键和 Edit 菜单。前序记录有切回 Scene 后发送快捷键的操作，缺少三种输入的同初态焦点读数。本轮使用 RX 6800 XT／Vulkan 的无头渲染与内部输入路由，无原生窗口、DPI、焦点或 IME 新样本。原 Release 双端摘要和前序原生 DAP 样本 JSON 在登记路径缺件，前序原生结论引用上述文档。

| 用例 | 实测与引用 | 原生判定 |
| --- | --- | --- |
| CF-UE-01 | 前序原生创建 `Follow Camera 2D` 并见正交和空目标，非相机实体显示 `Requires a Camera component`。本轮离屏验证单事务创建、撤销和重做、挂载准入、相机防误删与透视切正交。 | 创建和非相机准入已有覆盖。实体快捷键撤销／重做、已有相机挂载和透视切换待测。 |
| CF-UE-02 | 前序默认缩放边界手柄命中，事务 `#1 Adjust Camera Follow 2D`。本轮离屏验证 12 px 耳柄、重合优先 Offset、Shift 只改 X 且 Y 保持 `0.5`、Esc／焦点回调还原字段、栈和脏标；死区拖至 `[3.0, 1.5]` 为一笔事务并可撤销／重做，Align Now 一笔到 `[1.0, -0.5, 10.0]`。 | 部分通过。三路同初态对照、实际 Shift、Esc／跨窗失焦、缩放命中及 Align Now 待测。 |
| CF-UE-03 | 前序原生 `Center Locked Y` 与边界命中。新副本 Case02 的 F0、F10、F20、F31、F50 相机中心依次为 `(0,1)`、`(3.61777091,1)`、`(7,1)`、`(6.8464818,1)`、`(-3,1)`。离屏 Alt 保持中心 `(2,1)`，Normalize 单事务交换反向边界；CF-02b 零露底引用 Release。 | 锁中反馈已有覆盖。真实 Alt 对称、Normalize 及不同缩放命中待测。 |
| CF-UE-04 | CF-01 的死区、阻尼与单向像素取整沿用 Release，本轮 Editor 轨迹通过。F11 从静止推进至 `0.01535`，F150 精确收敛至 `5.0`。 | 程序证据通过。 |
| CF-UE-05 | CF-03 的阈值瞬移与 F10 切镜沿用 Release，本轮 Editor 轨迹通过。Smooth 切镜帧 X 保持 `+7`，Snap 同帧吸附 `-3`。 | 程序证据通过。 |
| CF-UE-06 | 前序原生拾取自绑拒绝、Ruler 重绑与菜单撤销，以及删除目标实体后撤销恢复实体。本轮离屏目标选择、子孙拦截、恢复及生命周期检查通过，运行冻结和恢复引用 CF-04。 | 部分通过。子孙、Inactive、Locate、删除后的 `Missing(#2)`／`!Follow` 和一次撤销恢复绑定的原生读数待测。 |
| CF-UE-07 | 前序原生同窗口切标签，Game 切换 Gizmos 前后采样区差 `0`。本轮离屏 Scene 导引隔离通过，旧相机与 Player 无导引沿用 CF-05。旧入口的纹理解析异常已有平铺副本修复证据。 | 原生切标签已覆盖，资产正常时双视口并排且两边开启 Gizmos 待测。 |
| CF-UE-08 | 前序原生 Play／Pause／Step #1／Stop 有状态反馈。`task_dc26b109` 记载平铺副本启动 `Ready`、纹理告警消失、脚本断点命中，Case02 原生 Play 在脚本步 1／11／25 的相机 XYZ 为 `(0,1,10)`／`(3.61777091,1,10)`／`(7,1,10)`。本轮离屏 Case06 通过 Pause、Step、运行态拒拖与 Stop 恢复作者值、脏标和栈。 | 原生工具栏与 Case02 位移已有覆盖。Case06 原生完整往返待测。 |
| CF-UE-09 | 正式 Release 的 `1280×720` 与 `1024×768` 双端像素验证通过。本轮 Editor 两档轨迹通过，新增 Case02 只对比 `1280×720` 的逐帧状态。 | 既有 144 DPI 下窗口、画面与一次指针拖动有记录。跨屏及其他 DPI 待测。 |
| CF-UE-10 | 前序原生预设保存重开和 sidecar 保真通过。本轮离屏 `880×640`／200 px 设定下，五对轴字段分行、中心命中、Tab 转到下一轴、Esc 取消草稿及 RON／二进制归档通过。离屏边界探针容许右边 `0.25 px`，栏宽断言容差 `16 px`。 | 精确 200 px 原生逻辑宽度、零横向溢出、全控件点击、原生 Tab／Esc、DPI 与 IME 组字／提交／取消待测。 |

#### CF-UE-02 撤销／重做输入对照

| 输入方式 | 已有字段或画面读数 | 标签、栈深与脏标 | 判定 |
| --- | --- | --- | --- |
| 实体键盘 | 编辑前、提交、Undo、Redo 四阶段均未测。 | 未测。 | 待测。 |
| WindowMcp 快捷键 | 前序琥珀左缘 `535 → 567 px`；Ctrl+Z 后仍 `567 px`，再发 Ctrl+Z／Ctrl+Y 的选区像素数无变化。字段未取得。 | 提交显示 `Applied 'Adjust Camera Follow 2D' (tx #1)`；快捷键后的栈和脏标未取得。 | 输入路径异常有观察，同初态对照未完成。 |
| Edit 菜单 | 前序琥珀左缘 `535 → 567 → 535 → 563 px`，第二次 Undo 回 `535 px`。字段未取得。 | `#1 Adjust Camera Follow 2D`，第二次 Undo 后 `0 undo / 1 redo`。其他阶段栈深及脏标未取得。 | 单步菜单往返已有证据，精确字段未对账。 |

原生补验应使用同指纹候选、各自独立的干净平铺副本和同一 Scene 缩放，逐次记录 Scene 焦点及初态、提交、Undo、Redo 四阶段的字段、事务标签、栈深和脏标。当前证据未达到实体键盘稳定复现且同条件菜单成功的缺陷转交标准，故未转程序。

证据目录为 `tmp/docs-artifacts/testing-batches/camera-follow-2d/task_9cbe46e2/`。保留 `task_4af744dd-fixture-receipt.json`、`task_4af744dd-editor-summary.json`、`task_4af744dd-player-case02.json` 及各端日志。Editor 摘要 SHA-256 为 `ade5f84d7b37f56fc7506a50aacdbdebabcc835eb60de90541a5798497aa358b`，Player Case02 为 `c87e183b9a4159c833bc542603b70b8ec1866a4e05b391c69924701ccde50296`。隔离项目和离屏抓帧已清理。

### 制作人退回复验准备（`task_4af744dd`）

复算固定 `feb9c18` Editor 和既有双端摘要指纹。按 [原生复现文档](camera-follow-2d-native-repro.md) 用同一生成器创建 `physical-keyboard`、`windowmcp`、`edit-menu`、`modifiers-and-layout` 四个平铺副本。每套 17 对资产及工程清单字节一致，Case02 脚本与纹理的 GUID、路径和两枚切片通过生成器验证。同一 Editor 在每个工程根执行 `--project . --scene scenes/Case02_BoundsClampAndCenter.mscene.ron --hub-result <回执> --nographics`，四次退出 `0` 并返回 Editor Ready。工程仍为平铺，文件指纹保持。 [四个工程、启动及指纹][cf-desk-preflight]

| 复验范围 | 现场要求与当前判定 |
| --- | --- |
| CF-UE-02 三路撤销重做 | 三个输入各从对应干净副本开始，固定窗口、DPI、Scene 缩放与焦点，执行同一编辑。分别用实体键盘、WindowMcp、Edit 菜单 Undo／Redo，记录初态、提交、Undo、Redo 的字段、标签、栈深与脏标。菜单组单列结果。三路本轮均未执行，既有 WindowMcp 与菜单行为差异尚未形成同条件缺陷复现。 |
| CF-UE-02／03 修饰键与取消 | 在 `modifiers-and-layout` 验证真实 Shift 单轴、Alt 对称，分别以 Esc 或外窗失焦取消，并核对字段、旧捕获、Undo／Redo 及脏标。保持左键按下返回后移动并松手，以验证零事务。本轮未执行。 |
| CF-UE-10 窄栏及 IME | 实拖至 `200 px` 逻辑栏宽，记录客户区、DPI、边界和中心命中，核对 Tab／Esc 与中文 IME 预编辑、提交及取消。本轮未执行。 |

当前会话只具备无头验收条件。实际窗口、DPI、Scene 缩放、焦点、输入与原生结果均待独立 Windows 桌面采证，已有逐项回执仍可复用。

[cf-desk-preflight]: ../../tmp/docs-artifacts/testing-batches/camera-follow-2d/task_9cbe46e2/task_4af744dd-recheck/desktop-preflight.json
