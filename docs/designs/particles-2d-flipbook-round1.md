# 2D CPU 粒子序列帧播放 · 第 1 轮接续大纲

制作人任务 `task_3770e3b5`。程序接续 `task_758db8f3`，视觉接续 `task_8bc66b29`。共同验收依据为 [系统规格](particles-2d-flipbook.md)（`485e590`）与 [编辑器规格](particles-2d-flipbook-ue.md)（`4c20185`）。

## 当前基线与复用来源

核验基线 `rewrite/v2@e18e325abcde829adb12c45b798381398674f3fa`。`f3926be` 的 CPU 粒子双端固定步、归档和保序绘制及 `bc77e06` 的粒子受光已合入。原验收回执 `eca87eb` 可从 `docs/testing-batches.md` 的原候选记录定位。当前 `ParticleSimulation2D::step` 和 `ParticleDrawFrame2D` 已接通，`ParticleQuad2D` 尚无 `frame_index`，共享绘制仍为每发射器解析一个外层 Sprite。Player 有 `report_particles`，尚无全帧表预检与逐帧槽报告。

| 历史成果 | 本轮接续 |
| --- | --- |
| `d87ccaf` 固定步采样 | `crates/me-vfx/src/{flipbook.rs,config.rs,simulation.rs,simulation_tests.rs}`。复用 `ParticleFlipbook2D`、`eval_flipbook_raw_step`、PCG 槽 6 和 `ParticleQuad2D.frame_index` 的实现与用例。 |
| `f7dd5cf`／`3ccc8bb` 归档及跨端依赖 | 同一交付的历史变体，择一移植。复用 `crates/me-scene/src/{format/,prefab_particle_fields.rs}` 和 `crates/me-cli/tests/particle_build.rs`。历史补丁写 `MSCENE20`，当前基线写 `MSCENE22`，须从实际布局升级并保留已发布归档兼容。 |
| `fb3dff9` → `a01466d` 编辑和预览 | `crates/me-editor/src/{inspector_particle_2d_flipbook.rs,inspector_particle_2d_flipbook_actions.rs,particle_preview.rs,particle_preview_ui.rs}`。复用帧表与播放控件，接通实际采样、缺帧重绑及预览反馈。 |
| `f16b857` 双端夹具 | `assets/particles-2d-flipbook/{verify.py,contract.json,scenes/}`、`crates/me-editor/src/headless_particles_2d_flipbook{.rs,/ui.rs}` 和 Editor 启动分发。复用夹具 A～C 与全部资产 `.meta`，保留固定切片 ID。 |

上表各提交的 `git merge-base --is-ancestor <sha> HEAD` 均返回 `1`。交接中的 `subtask_95d294bd` 仅提供只读核查。主程序仍需在 `crates/me-render/src/{particle_2d_assets.rs,particle_2d_frame.rs}` 接入逐槽资源状态和 `OrderedQuadSource`，在 `crates/me-player/src/presentation.rs` 接入 F0 前全槽预检和活跃帧表日志。

## 接续交付与共享验收

1. **实现 `task_758db8f3`。** 固定步只输出粒子帧索引，渲染层按索引解析图集与散图。空表回退外层单图并去重告警，空槽按染色绘制 Solid，Editor 缺帧仅替换命中该槽的粒子。Player 在 F0 前预检所有激活非空槽，源图或切片无效时带实体、槽号、引用与原因非零退出且不出图，图集缺页且源图有效时可继续。保持单发射器画家序，按相邻绑定页拆批，Frame Debugger 报实际槽对应的 GUID、切片与排序来源。重烘焙只刷新采样，不重置粒子、相位或改写作者数据。按系统 §2～4 和 UE §1～4 完成作者态、归档、Prefab、载荷闭包及夹具接线。执行相关包轻量检查和直接回归。
2. **固定候选验证。** 由独立 `candidate-validation` 单使用实现提交统一构建 Release Editor、Player 与 Cook CLI，登记候选和 SHA-256。按系统 §4.3、§5 及 UE §5 运行架构、资产配对、跨包回归和三端依赖载荷用例，运行 `python -B assets/particles-2d-flipbook/verify.py --editor <候选Editor> --player <候选Player> --baseline-player <接入前Player>`。核对 A 的固定步帧号、B 的容量相位和跨页混色／绘制来源、C1～C4 的空表和空槽、局部缺帧与重绑、重烘焙与散图回退、保存重开及旧单图混排。C4 使用有记录的接入前二进制做像素和旧诊断对账。记录实际退出码、逐项结果和原生待测项到 `docs/testing-batches.md`，临时证据按系统 §5.5 清理。
3. **视觉 `task_8bc66b29`。** 复用候选验证单的固定 Editor 和帧证据。按 UE-PF-01～06 走查排序、缺帧重绑、单步／拖动定位／重启、一次撤销、Prefab 与 Play／Stop 恢复、200 px 窄栏，核对 Frame Debugger 的实际来源。原生拖放、预览拖动及失焦取消按实际覆盖记录。

## 本轮验证

通过 `git archive` 从 `f16b857` 提取夹具后执行 `python -B assets/particles-2d-flipbook/verify.py --check-assets`，退出 `0`。通过 11 对资产与侧车、25 个帧真值及两张切片源图的静态校验，临时夹具已清理。实现编译、跨包回归与固定双端候选实跑待接续单执行。

## 原视觉单 task_8bc66b29 · 固定候选走查

接续任务 `task_db060a10`。固定 Release `e8ef297`，交付提交 `d1f2c9c`。本机复算 Editor、Player、CLI 和逐帧回执 SHA-256 均与[候选台账](../testing-batches.md#粒子序列帧)一致。[双端回执](../../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c-release-e8ef297/summary.json) SHA-256 为 `6ac8da19b07c6c212e53beb67960d600951c0f37b01faa6b5129fe857c701317`。复用 A～C 的 98 项通过、74 项 RGBA8 零差异、Editor 独立 14 项和固定 CLI 载荷回执，未重新编译。

### 原生 Scene 预览

从仓库根运行：

```powershell
& ./target/particle-flipbook-release-e8ef297/bin/me-editor.exe --mscene assets/particles-2d-flipbook/scenes/LifetimeLoop.mscene.ron
```

在 AMD Radeon RX 6800 XT／Vulkan 的原生窗口中，将窗口置于桌面 (200,100)，大小 1400×1000，选中 `Cycle1_Emitter`。Scene 独立预览初态显示 `Ready · F0`，种子为 7。点击 Step（桌面约 960,700）四次，屏幕采样区域 (515,430)–(825,550) 的纯色像素依次为 F1 红、F2 绿、F3 蓝、F4 黄，每步对应色 1,369 像素，分别命中零基槽 0、1、2、3。初态及 Restart 后四种纯色计数均为 0。暂停状态下的手动单步与重启抽检通过。

- **原生拖动定位通过。** 该窗口内时间轴 y=725，指针端点 x=922、931 分别定位 F1、F4。拖动 F4→F1→F4，红、黄各 1,369 像素，往返重复一致。
- **原生跨窗失焦部分覆盖。** 按住滑轨由 F4 拖至 F1，画面由黄变红。Alt+Tab 后前台窗口句柄变化，释放鼠标并回到 Editor 后保持 F1 红色。源码的 `window_blur` 清除交互状态并保留最后完成帧，Esc 单独恢复拖前快照。此轮已观察跨窗后的预览保持，指针捕获是否在松手之前解除仍待确认。
- **原生资产拖放待测。** 需从 Project 把 `FlipbookStrip.png` 拖入 `Particle2DFlipbookDropZone`，核对四槽、事务数、失焦取消，以及 `Particle2DFlipbookDown_0` 换序后的 F1。原生展开过 Flipbook，未取得这些作者操作的判定。

### UE 与帧证据对照

| 用例 | 同候选程序回执 | 原生窗口余项 |
| --- | --- | --- |
| UE-PF-01 | Drop／Fill 按切片 ID 1～4 填四槽。Down_0 交换槽 0／1，F1 红转绿，单次 Undo 还原。 | 原生拖放、Fill、Down_0 与单次撤销待测。原生 F1 基准红色已核实。 |
| UE-PF-02 | 空表回退外层 Sprite 并去重告警。C1 的 F2 命中显式空槽 1，白／青 Solid，零告警。 | Clear All 与新增 Solid 的现场反馈待测。 |
| UE-PF-03 | 删除槽 3 时 FixedFrame(3) 钳制至 2，单次 Undo 同步恢复槽与起始索引。 | 删除与菜单撤销待测。 |
| UE-PF-04 | 非法草稿修复和 Esc 回退通过。C2 缺源切片 2，F2 命中槽 1 显局部洋红，F1 红、F3 蓝。重绑切片 4 后 F2 黄，一次撤销恢复缺片。Player 在 F0 前拒绝 `MissingSlice_Emitter` 的 `frames[1]`，退出 1、无 PNG。 | 缺片卡、重绑选择器及恢复待测。 |
| UE-PF-05 | Prefab 帧表复合覆盖和 Revert 通过，Play／Stop 恢复 Paused F3、种子和脏标。 | 原生 Prefab 和全局 Play／Stop 待测。 |
| UE-PF-06 | 200 px Inspector 几何与控件命中探针通过。 | 原生实测栏宽、恢复卡和零横向溢出待测。 |

Frame Debugger 沿用夹具 B 固定回执，F2～F4 比较两种排序的相邻跨页 Draw Call，来源字段包括 GUID、切片和排序。F5 容量释放后的出生序号 4 抽中槽 2 蓝色，Static 槽序 [1,2]、Phase 槽序 [0,2]。本轮原生 Scene 的颜色采样来自夹具 A，未在原生窗口打开 Frame Debugger 复验夹具 B。C3 重烘焙及散图回退保留暂停状态，固定回执显示两端零像素差。

本轮原生覆盖部分完成。正式夹具未保存改动。

### 制作人复核后的原生补测

复用同一 `e8ef297` Editor，复算 SHA-256 为 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`。窗口、夹具与采样区域沿用上节。以下原生结果更新上表相应状态。

- **UE-PF-01 换序和单次撤销通过。** 展开 `Cycle1_Emitter` 的 Flipbook，Inspector 显示 `Frames (4 / 64)`，槽 0～3 分别为 Red #1、Green #2、Blue #3、Yellow #4。点击槽 0 的下移按钮（桌面 1501,779），重新定位 F1，采样区从 1,369 个纯红像素变为 1,369 个纯绿像素。Edit 菜单执行一次 Undo，F1 恢复 1,369 个纯红像素。原生资产拖入 DropZone 和按钮填充仍待测。
- **UE-PF-05 原生 Play／Stop 的预览帧恢复通过。** 用滑轨停在 F3，采样得 1,369 个纯蓝像素。点击编辑器全局 Play，再点同位置 Stop，Scene 返回同一 F3 画面，纯蓝像素仍为 1,369。原生 Prefab 覆盖键、Revert、脏标和内部种子恢复仍待测，沿用独立程序回执中的对应断言。
- **原生失焦取消滑轨捕获通过。** 从 F4 黄色开始，按住左键拖至 F1 红色。Alt+Tab 切换后返回 Editor，确认当前前台窗口与起点一致且 `GetAsyncKeyState(VK_LBUTTON)` 仍为按下。保持按住并将指针移动回 F4 的 x=931，画面保持 F1 红色，纯红像素仍为 1,369，纯黄为 0。释放后重新发起拖动到同点，F4 黄色恢复。失焦清除了原拖动捕获，保留最后完成帧。
- **UE-PF-04／06 仍待原生判定。** 本轮调整过 Inspector 分隔条，未取得精确 200 px 宽度和零溢出证据。缺片重绑仍引用固定候选 C2 的槽 1 报错、Yellow #4 恢复、一次撤销及 Player F0 阻断回执。原生缺片卡、选择器、Prefab 覆盖和窄栏未计入通过项。

正式场景未保存改动。抽检图已清理，固定候选与 QA 回执保留。

## 原生作者门禁复验 · task_1d8f56d7

按 [UE §5.2](particles-2d-flipbook-ue.md#52-编辑器交互撤销与窄栏专项门禁表ue-pf-01ue-pf-06) 复查。固定 Windows x64 Release `e8ef2979a5e261fa020bb01d6be367ce7f215c44` 的 `target/particle-flipbook-release-e8ef297/bin/me-editor.exe`，本次复算 SHA-256 为 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`。现存原生证据来自前序活动控制台的隔离工程，宽窗客户区 1150×900 px，DPI 144，GPU 为 RX 6800 XT／Vulkan。现场坐标采用桌面物理像素，尺寸见 `native-client-wide.txt`。本次复核使用已有现场文件与冻结 Editor 的无头输出。

以下证据文件名均相对 `tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_b2cae257/`。A～C 双端的 98 项通过、74 项 RGBA8 零差异与 Editor 独立 14 项通过，引用 [task_ae14e91c 台账](../testing-batches.md#2d-粒子序列帧固定-release-验收task_ae14e91c)。内部事务计数、修复草稿、seed、scene_dirty 及布局树样式使用该台账中的 Editor 程序断言。此前原生换序单次撤销、Play／Stop 恢复 F3、鼠标仍按下时跨窗失焦释放捕获，出处为上方[制作人复核后的原生补测](#制作人复核后的原生补测)。

| 门禁 | 现场操作和实测 | 结论及证据 |
| --- | --- | --- |
| UE-PF-01 | `EmptyTable_Emitter` 的空表基线。把 Project 中的 `FlipbookStrip.png` 从 `(652,813)` 拖到 DropZone `(1110,487)`，槽数变为 4。选中同一资源后实点 Fill，也得到 4 槽。两路各用一次 Edit → Undo 恢复空表。启用状态、完整 ID `[1,2,3,4]`、外层 Sprite 保持及各一笔事务由 Editor 断言确认。换序沿用原生 F1 红 1,369 → 绿 1,369 → 单次菜单撤销红 1,369。 | **部分通过。** 原生拖放、Fill 与菜单单步撤销通过。拖放后首次桌面 Ctrl+Z 仍显示 4 槽，单次快捷键门禁未通过，成因待复核。见 `pf01-drop.input.log`、`pf01-after-drop.png`、`pf01-drop-undo.png`、`pf01-drop-menu-undo.png`、`pf01-fill.input.log`、`pf01-after-fill.png`、`pf01-fill-undo.png`。 |
| UE-PF-02 | 原生点击 Clear All，出现 0 槽回退琥珀卡。连续 Step 至 F2，Console 的 WARN 计数为 1，Scene 纯黄 961 px。实点 `+ Solid Slot` 后读到 `None (Solid Quad)`／`Solid`，推进至 F3 采样纯白 961 px，回退卡消失。空表的 Fill 恢复见 PF-01。 | **通过。** `pf02-empty-card.png`、`pf02-console-f2.png`、`pf02-fallback-f2.png`、`pf02-recovery-solid.png`、`pf02-solid-preview.png`、`pf02-warning.input.log`。 |
| UE-PF-03 | `ClampStart` 中原生点击末槽 Delete `(1226,839)`，四槽减为三槽。Edit → Undo 一次恢复末槽。用 File → Save Scene 将两种状态分别写入隔离副本，导出 RON 验证帧 ID `[1,2,3]`／`[1,2,3,4]`，同时验证 `FixedFrame(2)`／`FixedFrame(3)`，外层切片均为 `#4`。 | **钳制与单次菜单撤销通过。** `pf03-after-delete.ron`、`pf03-after-undo.ron`、同名 PNG、`pf03-and-pf05-setup.input.log`。`validate()` 与单次 Ctrl+Z 通过 Editor 程序断言，原生 Ctrl+Z 未覆盖。 |
| UE-PF-04 | `cycles = 0` 修复草稿提交前不落事务，Apply Repair 一笔事务，数值拖动按 Esc 增量为 0，由 Editor 断言确认。原生 C2 的槽 1 显示 `Missing Slice #2` 红卡并打开 `Reselect Valid Slice…`。输入日志记录点击 `FlipbookStrip.png / Yellow #4` 的候选位置 `(1137,900)`；随后 Inspector 抓图仍显示红卡和打开的选择器。三张 F2 抓图各含 657 个同阈值洋红像素及 0 个纯黄像素，标为重绑后和撤销后的抓图 SHA-256 相同。 | **部分通过。** 原生红卡及选择器通过。现场未证实重绑提交、F2 转黄或对该重绑的一次撤销，待人工重测。见 `pf04-c2-red-card.png`、`pf04-c2-picker.png`、`pf04-c2-rebind.input.log`、`pf04-c2-after-rebind.png`、`pf04-c2-f2-{broken,yellow,undo}.png`、`pf04-c2-red-restored.png`。离屏在 `(80,90)` 验证 F2 重绑为 RGBA `(255,255,0,255)`，一次 Ctrl+Z 恢复断链及 `(237,0,237,255)`（容差 1）。Player 的 F0 阻断沿用固定 Release 台账。 |
| UE-PF-05 | 已链接 Prefab 实例的前两槽由 Red #1／Green #2 换为 Green #2／Red #1。打开 Overrides 只见 `particle_system_2d.flipbook`。点击一次 `Revert Flipbook` `(1061,436)`，覆盖反馈清除，四槽恢复原序，面板无 `particle_system_2d.sprite` 覆盖。前序原生 Play／Stop 回到 F3，前后均有 1,369 个纯蓝像素。 | **通过。** `pf05-linked-before-order.png`、`pf05-linked-reordered.png`、`pf05-override-key.png`、`pf05-revert.input.log`、`pf05-no-overrides.png`、`pf05-final-frames.png`。`Paused · F3`、`seed = 7`、`scene_dirty` 和精确覆盖键集合由 Editor 程序断言对账。 |
| UE-PF-06 | 前序现场只取得 1150×900 px 客户区尺寸。冻结 Editor 在离屏 `880×640` 布局中通过 Inspector `200 px`／DropZone `184 px`（各 ±0.1 px）、双行卡片、124 px 选择器、第二行 `22×20 px` 按钮和横向边界检查（0.1 px 容差）。恢复卡和选定按钮中心命中通过，另验证前后翻页、按钮装饰名含 `::`、受测细条与缩略图圆角为 0。 | **原生未覆盖，离屏通过。** 现场 `overflow_x = 0 px`、全部按钮中心点击、装饰冒泡和圆角等待人工在 880×640 窗口复核。离屏结果见 `task_1d8f56d7-editor-summary.json`。 |

C2 对三张 675×518 的同区域抓图按 RGB 计数，洋红阈值为 `R ≥ 180、G < 40、B ≥ 180`，纯黄为 `(255,255,0)`。`pf04-c2-f2-yellow.png` 和 `pf04-c2-f2-undo.png` 的共同 SHA-256 为 `b8e51a663282fc67cb84cbe564498b63a6dfeb463b9bfa9cd985b9bf6acc0b88`。

滑轨失焦复用上方原生补测。在左键保持按下时跨窗返回，移动到 F4 坐标仍停留 F1，纯红 1,369 px、纯黄 0 px。松开后重新拖动恢复 F4。该记录与 Play／Stop、换序复核使用同一冻结候选。

本次执行冻结 Editor 的 `--nographics --verify-particles-2d-flipbook`，退出 `0`，14 通过、0 失败，包含 UE-PF-01～06。复跑日志 `task_1d8f56d7-editor.log`，摘要 `task_1d8f56d7-editor-summary.json`，SHA-256 `9a4b29c2e88f7b5730e4428c2f965d1f6bb7f57beeaf6034300c31cab331bfa0`。A～C 双端指标引用台账。原始双端 `summary.json` 当前缺件，前序移交保留了 `task_21414115/historical-audit-excerpt.json`。本轮未重新构建或复跑双端批次。

原生门禁尚未收口。人工复核使用同指纹 Editor 和隔离工程，重点复测 Drop 后及删帧后的 Ctrl+Z、C2 在重绑后重新定位 F2 并抓取黄帧和撤销后的洋红帧，以及 `NarrowPages` 的 880×640 原生客户区与 200 px Inspector。

### 制作人退回复验 · task_1d8f56d7

本轮复算 `e8ef297` Windows x64 Release Editor 指纹 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`，并核对既有离屏回执 14/14 通过。用冻结提交的资产新建四个相互独立的工程。C2 和 NarrowPages 副本均移除 `FlipbookStrip.png.meta` 的切片 `#2`，保留其 GUID 和 Yellow `#4`。四个目标场景及 NarrowPages 正常切片对照均用同一 Editor 执行 `--project <工程> --scene <场景> --hub-result <回执> --nographics`，5 次退出 `0` 并返回 Editor Ready，受测文件指纹保持。 [夹具路径、命令、截图对账与 Ready 回执][pf-recheck-index]

| 退回复验项 | 已核实的结果 | 原生补验条件与通过判据 |
| --- | --- | --- |
| UE-PF-01 拖放后 Ctrl+Z | 旧输入日志的顺序为 Drop → Ctrl+S → Ctrl+Z。按键前后抓图 SHA-256 相同，槽数保持 4；Edit 菜单撤销后为空。该单次记录包含中间保存，尚不能定位快捷键分流原因。 | 本轮原生未执行。以 `fixtures/drop` 的 EmptyTable 从零槽开始。实拖后核对 4 槽及外层 Sprite，再保持焦点直接按一次 Ctrl+Z，中间只采图。记录焦点、撤销菜单标签与零槽结果。菜单对照从相同初态另做一轮。 |
| UE-PF-03 删末帧后 Ctrl+Z | 旧原生 RON 证实删除后为 `[1,2,3]`／`FixedFrame(2)`，单次菜单撤销后为 `[1,2,3,4]`／`FixedFrame(3)`。离屏快捷键断言通过。 | 本轮原生未执行。以 `fixtures/delete` 的 ClampStart 从四槽和 `FixedFrame(3)` 开始。点删除末槽后原位按一次 Ctrl+Z，拍到槽 4 与起始帧同时恢复。记录两状态与实际焦点。 |
| UE-PF-04 C2 重绑与 F2 色彩 | 重新计算三张原生 F2 图，均含 657 个同阈值洋红像素、0 个纯黄像素，标为 Yellow 和 Undo 的图指纹相同。旧输入在点击候选后立即截图，后续 Inspector 仍显示红卡和选择器，缺少绑定提交及重采 F2 的证据。 | 本轮原生未执行。以 `fixtures/c2` 的 MissingSliceLoop 先采 F2 洋红。选取 `FlipbookStrip.png / Yellow #4` 后先确认选择器关闭、槽 1 引用变为 `#4`，再回到 F2 采纯黄。按一次 Ctrl+Z 后重定位 F2，采原断链红卡及洋红，同一采样区域记录三个状态。 |
| UE-PF-06 NarrowPages 原生窄栏 | 既有原生窗口为 `1150×900` 物理 px、DPI 144。既有离屏以 `880×640` 逻辑尺寸通过 `200/184 px`、双行槽、前后分页、恢复卡和样式断言。 | 本轮原生未执行。以 `fixtures/narrow` 的 NarrowPages 同时检查第 9 槽和坏槽 #2 的恢复卡。记录客户区物理尺寸、DPI、换算后的逻辑尺寸及 Inspector／净宽。在 100% DPI 下可同时取得 `880×640` 物理与逻辑客户区。逐个点击可见按钮中心并核对双行卡、分页、恢复卡零横向溢出、装饰点击及直角样式。 |

当前会话的运行验收限于后台无头／离屏，尚缺可进行实体键鼠输入及实际窗口度量的交互式 Windows 会话。实际窗口、DPI、栏宽及本轮原生判定留空。前序另已覆盖的换序单次撤销、Play／Stop 恢复 F3，以及保持左键按下跨窗时释放旧捕获，沿用[制作人复核后的原生补测](#制作人复核后的原生补测)。A～C 和 Editor 14 项来源见 [task_ae14e91c 台账](../testing-batches.md#2d-粒子序列帧固定-release-验收task_ae14e91c)。

[pf-recheck-index]: ../../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_b2cae257/task_1d8f56d7-recheck/evidence-index.json
