# CPU 2D 粒子预热 Inspector UE

任务 `task_c4ac4d4c`。适用 `Particle System 2D > Main` 与所选发射器的 Scene 独立预览。固定步、启动资格、持久化和运行真值沿用 [预热契约 §2–5](particles-2d-prewarm.md)。控件样式和场景历史沿用 [2D 粒子 Inspector 基线](particles-2d-ue.md)。

## 1. 作者入口与布局

在 `Loop` 下、`Play On Awake` 上增加 `Prewarm` 复选框，绑定 `ParticleSystem2D.prewarm`。帮助紧接复选框，按下表显示。保持 `Duration (s)` 及其现有帮助、后续属性的顺序。新组件、组件 Reset、缺字段的旧场景和旧 Prefab 均显示未勾选。

| Inspector 逻辑宽度 | 排布与命中 |
| --- | --- |
| 常规（360 px 验收） | 复用 24 px 属性行，标签与复选框按 Main 现有两列对齐。帮助独占下一行，按内容宽度折行。 |
| 窄栏（小于 260 px，200 px 验收） | 标签与复选框保持同一属性行，沿用 `Loop` 的对齐。帮助占内容区全宽，每个折行独立占高，`Play On Awake` 排在末行之后。 |

两档均用 Inspector 实际内容宽度计算布局，扣除内边距和滚动条。复选框命中区至少 20×20 逻辑像素，标签、勾选态和焦点描边完整可见，帮助允许纵向滚动。各行独立命中，文字无截断、重叠或横向溢出。

| 当前配置或模式 | 显示与交互 |
| --- | --- |
| Edit，`Loop` 开，`Trigger Only` 关 | 复选框可编辑。帮助为 `Simulate one emission cycle before playback, up to 600 fixed steps.` |
| Edit，`Loop` 关 | 复选框只读，显示已存勾选态。帮助为 `Enable Loop to use Prewarm.` |
| Edit，`Trigger Only` 开且 `Loop` 开 | 复选框只读，显示已存勾选态。帮助为 `Turn off Trigger Only to use Prewarm.` |
| Edit，`Loop` 关且 `Trigger Only` 开 | 复选框只读。帮助为 `Enable Loop and turn off Trigger Only to use Prewarm.` |
| 顶栏全局 Play／Pause | 显示作者快照的勾选态及对应的配置帮助。复选框只读，沿用组件级 `Author fields locked during Play`。顶栏 Stop 后恢复 Edit 状态。 |

`Play On Awake` 只决定运行时是否自动启动。关闭它时，作者仍可勾选预热，显式 Play 可启动预热。组件 `Enabled` 关闭或层级失活时仍可在 Edit 配置，沿用现有停播规则。只读复选框保留可见勾选标识，鼠标与键盘均无法改值，停用原因始终可读。

## 2. 输入、事务与保存

- 点击复选框或聚焦后按 Space 切换一次。可编辑时 Tab 顺序为 `Loop → Prewarm → Play On Awake`，Shift+Tab 反向。只读时跳过 Prewarm。配置变化使当前焦点失效时，焦点回到 `Loop`。全局 Play 锁定时沿用 Inspector 原有的锁定焦点规则。
- 每次有效切换提交一条 `Toggle Particle Prewarm` 组件事务。停用态输入产生零条事务。切换 Loop 或 Trigger Only 各沿用原字段事务，保留 `prewarm`。再次符合资格时直接复用该值，无额外事务。Undo／Redo 恢复事务中的作者值并重新计算可编辑状态、帮助和勾选态。
- 沿用组件的脏标、保存和 Prefab Override／Apply／Revert。场景 RON、BIN 与 Prefab 往返后，符合资格与停用的勾选态均按存档恢复。只序列化 `prewarm` 布尔值，会话帧、实际 seed、粒子和预热诊断随会话释放。
- 有效作者编辑和影响预览的 Undo／Redo 沿用已有失效规则，清空旧预览，回到 `Ready · F0`。保存并重开后，选中发射器先显示 Ready。UI 读取作者数据，预热在下次符合资格的启动边界执行。

## 3. 预览反馈

- 沿用 Scene 的 `Particle Preview` 播控。Ready 表示尚无会话，画面为空。首次本地 Play 发布启动后的 F0。Ready 下 Step 启动并停在 F1。已有会话的 Restart 使用同一实际 seed 重建 F0 并暂停，Scrub 从该 seed 的 F0 重放，时间轴只计正常固定步。Pause／Resume 保持会话。相同固定输入下，勾选预热后的有效 F0 采用 PPW-01 真值。
- 在已有预览会话的 `Details` 显示 `Prewarm steps: {W}`，与步号、seed、存活数和画面使用同一份已完成快照。Ready 时省略该行。非循环、Trigger Only 或未勾选的会话若存在，报告 0。窄栏沿用可展开详情，文字可折行。裁剪或 GPU 请求回退沿用共享诊断入口，Inspector 帮助保持静态。裁剪报告按会话代际记录一次。
- 顶栏 Play 创建独立的运行时会话，挂起最近完成的 Scene 预览。顶栏 Stop 恢复挂起快照，含原步号、实际 seed 和预热步数。独立预览播控与定位产生零条作者事务。

## 4. 无头验收

采用 [PPW-01～09 固定夹具](particles-2d-prewarm.md#4-ppw-验收真值)，保持指定步长、种子、预算和初始位姿。宽度按 Inspector 逻辑宽度测量。用正常 UiTree 命中及焦点路由操作控件，用固定步探针读取帧号、年龄和统计。以同一集成候选执行，报告记录提交、Editor SHA-256、图形后端、实际宽度、控件矩形、作者值和历史深度。抓帧、输入记录与探针报告写入 `tmp/docs-artifacts/task_c4ac4d4c/`。复用 Editor `--nographics --verify-particles-2d-narrow <输出目录>` 的 200 px 验收路径，由实现补齐本组断言。双端真值由 PPW-08 验证。

| 用例 | 操作 | 通过条件 |
| --- | --- | --- |
| PPW-UE-01 · 常规布局与启用 | 以 360 px 打开 Main。循环开、Trigger Only 关、预热未勾选，点击复选框。以 PPW-01 夹具启动 Scene，采样 F0、F1、F2。 | 三个复选框各自可达，帮助在 Prewarm 下方。点击提交一笔，勾选可见。预热 4 步，F0／F1／F2 存活为 4／5／4，F0 逐粒年龄为 2／1／1／0 步。 |
| PPW-UE-02 · 200 px 与键盘 | 把 Inspector 设为 200 px，检查启用及各停用原因。用 Tab／Shift+Tab 穿过该区域，聚焦可编辑复选框后按 Space，再滚动到下方属性。 | 复选框和焦点完整可见，帮助换行且下方属性可达。控件矩形在内容区内，命中区达标。Space 一次只提交一笔。停用态跳过 Tab，点击后历史及作者值保持。 |
| PPW-UE-03 · 非循环与仅触发 | 已勾选预热时关闭 Loop。用 PPW-03 非循环夹具启动，再开启 Loop。另在循环夹具中启用 Trigger Only，并检查两项限制同时存在的帮助。 | 停用时勾选保留，非循环会话 W=0 且 F0 为空。重新开启 Loop 恢复可编辑并在下次启动取 W=4。仅触发目标按 PPW-09 取 W=0，正常到期事件可在 F1 触发目标出生。 |
| PPW-UE-04 · Undo／Redo | 从循环且预热关闭的已保存状态开始，勾选 Prewarm、关闭 Loop，各形成一笔。撤销两次，再重做两次。 | 撤销依次显示可编辑已勾选、可编辑未勾选。重做依次显示可编辑已勾选、只读已勾选。每步只移动一条历史，作者值、帮助、脏标和预览失效与事务一致。 |
| PPW-UE-05 · 保存与重开 | 分别保存并重开循环已勾选和非循环已勾选的场景，覆盖 RON、BIN 和 Prefab 覆盖的 Apply／Revert。另打开 PPW-02 缺字段旧档，并对已勾选组件执行 Reset。 | 存档保留作者值和对应可编辑状态。用循环已勾选档启动得到 PPW-01 F0，非循环已勾选档 W=0。旧档和 Reset 未勾选。重开先进入 Ready，旧 seed 和会话快照不恢复。 |
| PPW-UE-06 · 显式启动与重放 | 关闭 Play On Awake 后保持预热勾选。按 PPW-03 验证显式 Play，再按 PPW-04／05 暂停于 F1、Restart、Scrub 至 F1。以 PPW-07 检查跨轮相位。 | 关闭 Awake 后仍可编辑，运行时初始无会话。显式 Play 得 PPW-01 F0。Restart 复用实际 seed 并停在 F0，Scrub 恢复 F1。PPW-07 F0／F1 存活为 2／3。 |
| PPW-UE-07 · 锁定与诊断 | 保留暂停的独立 F1，顶栏 Play／Pause 时尝试改值，再 Stop。用 PPW-06 的 D601 和 D600 对照会话检查详情及诊断。 | 全局运行时字段只读且零事务。Stop 恢复独立 F1、seed、W 和画面。两种周期均显示 W=600，只有 D601 每代际报告一次裁剪，尾部 Burst 在正常 F1 执行。 |
