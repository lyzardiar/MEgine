# 2D CPU 粒子速度限制 Inspector UE

任务 `task_559d82cc`。适用 `Particle System 2D` Inspector 和所选发射器的 Scene 独立预览。作者值、固定步、兼容迁移与运动真值采用获批的 [速度限制规格 §2–4](particles-2d-limit-velocity.md)，控件、历史和播控沿用 [2D 粒子 UE §2–3](particles-2d-ue.md)。

## 1. 模块位置和状态

在 `Shape & Motion` 后、`Appearance & Lifetime` 前增加独立折叠组 `Limit Velocity`。沿用 `Noise` 的折叠箭头和标题复选框。点击箭头或标题只展开／折叠，点击复选框或聚焦后按 Space 只切换模块。首次显示默认折叠，折叠属于 Inspector 界面状态。展开后依次显示 `Speed Limit`、`Dampen`，帮助及错误跟随各自行。通过 Main 的 `Simulation Space` 读取单位语境。

| 状态 | 显示与操作 |
| --- | --- |
| 新组件、Reset、缺模块旧档 | 复选框未勾选。展开后显示 `1`、`1`。 |
| 模块关闭 | 展开后显示存储值，两字段不可编辑且跳过 Tab。显示 `Enable Limit Velocity to edit these values.`。再次勾选复用存储值。 |
| 模块开启 | 两字段可独立编辑。`Dampen = 0` 仍显示勾选，两字段仍可编辑。 |
| 组件关闭 | 组件开关沿用现有语义。Edit 中仍可配置和保存模块，Scene 不启动该发射器。 |
| 全局 Play／Pause | 保留作者勾选态、值和折叠操作。模块开关、数值、Prefab Apply／Revert 只读并跳过 Tab，沿用 `Author fields locked during Play`。局部 Scene Play 时仍可编辑。 |

| Inspector 逻辑宽度 | 布局与焦点 |
| --- | --- |
| 标准栏 `≥ 260 px`，以 `360 px` 验收 | 标准 24 px 属性行，左标签、右数值。单位和帮助在字段下方。 |
| 窄栏 `< 260 px`，以 `200 px` 验收 | 标题与复选框同排。每个字段先标签、后全宽输入，帮助和错误按有效内容宽度换行，行高随文本增加。 |

保留组件的纵向滚动。控件以扣除内边距及滚动条后的内容区定位，箭头、复选框及数值框各有独立且至少 `20 × 20` 逻辑像素命中区。标题、值、错误及焦点描边完整可见。模块内 Tab 顺序为折叠控件、开关、`Speed Limit`、`Dampen`，Shift+Tab 反向。折叠时跳过字段，关闭或锁定时跳过不可编辑项。焦点进入屏外控件时将其滚入视野。当前字段因关闭或折叠隐藏时回到模块开关或折叠控件，以执行该操作的控件为优先。全局 Play 锁定时回到可用的折叠控件。

## 2. 数值输入、事务和归档

| 控件 | 单位和作者范围 | 字段帮助 |
| --- | --- | --- |
| `Speed Limit` | 模拟空间单位每秒，有限 `0 ≤ x ≤ 1000`，默认 `1`。 | World 显示 `World units/s.`。Local 显示 `Local units/s. World speed can exceed this limit when scaled.`。切换模拟空间时刷新帮助，保持作者数字。零上限有效。 |
| `Dampen` | 每固定步移除的超限比例，无量纲，有限 `0 ≤ x ≤ 1`，默认 `1`。 | `Excess removed per fixed step. 0 = no limit applied. 1 = clamp to Speed Limit.`。软阻尼下步末仍可超限。上限为零且阻尼为 `1` 时，超限粒子的 XY 速度在限速阶段归零。 |

- 复用粒子数值文本框。接受去除首尾空白后的十进制及科学计数法。按有限 `f32` 和闭区间校验，显示可往返恢复作者精度的数值。空串、非数字、`NaN`、无穷及越界全部拒绝，提交时保留最后合法作者值。输入范围不截断，也不把非法值替换为默认值。关闭期间的其他作者写入口执行同样校验。
- Enter 或正常失焦提交当前字段。Enter 失败保留原输入、焦点与可读错误。失焦失败恢复已提交值，保留字段错误并附 `Restored committed value.`，允许继续导航。错误贴在字段下方并标记对应输入框。速度错误为 `Enter a finite speed from 0 to 1000.`，阻尼错误为 `Enter a finite value from 0 to 1.`。分别映射到 `limit_velocity.speed_limit` 和 `limit_velocity.dampen`。Esc 恢复当前字段的已提交值并清除此字段的临时错误，下一次成功或同值提交也清除该字段的错误。
- 关闭模块、折叠本组或组件、换选、切场景、Undo／Redo、进入全局 Play、Prefab Apply／Revert 及组件 Reset，先取消当前限速草稿和临时错误，再执行目标动作。指针触发这些动作时先取消草稿，避免焦点转移额外提交。正常 Tab 到另一个字段按失焦规则提交。加载到非法作者值时沿用组件的 `Repair Parameters`，按字段显示错误，`Apply Repair` 校验整个组件并按既有修复事务提交。
- `Toggle Particle Limit Velocity` 和 `Edit Particle Limit Velocity` 各随一次实际变更创建一条组件事务，原子提交 `enabled / speed_limit / dampen`。切换只改开关，单字段编辑只改该字段。Undo／Redo 一次恢复事务对应的三个值、可编辑性和场景历史保存点。草稿、无效提交、同值提交及折叠操作产生零条事务，保持已有脏标、Redo 栈与预览会话。
- 场景、Prefab、Variant 及 Cook 保留三个作者值，含关闭的非默认值。组件 `Overrides` 菜单增加 `Limit Velocity` 模块项，以 `particle_system_2d.limit_velocity` 作为单一覆盖键。Apply／Revert 原子复制三值，沿用现有 Prefab 操作及保存语义，保留其余覆盖。Revert 实际变更可撤销。保存读取已提交作者值，预览步号、会话 seed、运行速度、草稿和错误提示均为临时状态。

## 3. Scene 独立预览

| 操作或条件 | 可见反馈 |
| --- | --- |
| 有效切换、数值更改、影响模块值的撤销／重做或改变所选配置的 Prefab 操作 | 清除旧会话、旧画面和挂起的 Scrub，回到 `Ready · F0`，会话统计清零。下一次独立 Play／Step／Scrub 用当前作者配置建立会话。未提交、失败或同值输入继续使用已提交配置。 |
| Scene Play／Step／Restart／Scrub | 首次 Play 建立 F0。Ready 时 Step 启动并停在 F1。Restart 从同一会话实际 seed 重建 F0 并暂停，Scrub 从相同 F0 重放；寻址期间保持最近完成画面和真实步号，继续显示 `Seeking F<n>`。完成后步号与画面一起更新。 |
| 正常出生、固定步与预热 | 普通启动的 F0 为空，出生步保留 `Start Speed`，下一可推进固定步先施加加速度及 Noise，再限速，最后位移或碰撞。合格预热启动发布已限速的 F0，显示既有 `Prewarm steps`。局部暂停、零步更新和显示插值保持完成快照。 |
| 限速状态 | 已启动会话在 `Details` 显示 `Limit Velocity: Off`、`Limit Velocity: No damping` 或 `Limit Velocity: {L} local units/s · Dampen {D}`（World 使用 `world units/s`）。从当前完成快照对应的配置取值，Ready 省略该行，窄 Scene 沿用折叠详情并允许换行。此项显示作者参数。实际运动通过画面及无头逐步探针观察。 |
| 后端回退 | 只有请求 Compute 且选择结果因限速模块开启及 `Dampen > 0` 回退 CPU 时，沿用现有后端诊断，报告 `actual_backend=Cpu` 与原因 `limit_velocity`。关闭及零阻尼沿用原后端选择。 |
| 顶栏全局 Play／Pause／Stop | Play 挂起最近完成的独立快照，取消未完成定位。独立条显示 `Scene Preview suspended · Use main toolbar`。Stop 恢复独立快照、步号和实际 seed，沿用原播控状态。 |

## 4. 无头验收

使用实现后的同一集成候选，通过正常 UiTree 命中和键盘焦点路由操作。扩展现有 Editor 无头窄栏入口，运行 `me-editor --nographics --verify-particles-2d-narrow tmp/docs-artifacts/task_559d82cc/`。该入口当前已有粒子窄栏验收，新增 PLV-U 断言随实现集成。报告记录候选提交、Editor SHA-256、逻辑宽度、控件矩形、焦点路径、作者值、Undo／Redo 深度、脏标及会话代际。运动按上游 §4 的步号、粒子 ordinal 和容差判定，图像及原始报告存入命令所示目录。

| 用例 | 操作 | 通过条件 |
| --- | --- | --- |
| PLV-U01 · 标准与窄栏 | 在 360、200 px 下展开模块。键盘正反向遍历，滚到字段与下一折叠组。窄栏输入越界触发错误，并用指针分别命中标题和复选框。 | 布局、命中区及 Tab 符合 §1，帮助和错误完整可读。折叠操作零事务，Space 切换一次只产生一条事务。 |
| PLV-U02 · 禁用与锁定（PLV-05、09） | 读取旧档并展开。开启，提交 `L=4, D=.25`，关闭后键鼠尝试编辑，再开启。再测试启用且 `D=0`、组件关闭及顶栏 Play／Pause。 | 旧档为 `false/1/1`。关闭时两值可读、不可写、跳过 Tab；开启恢复 `4/.25`。`D=0` 的字段保持可编辑。组件关闭时预览不启动。全局锁定输入产生零事务。 |
| PLV-U03 · 非法输入（PLV-11） | 两个字段分别用 Enter 和失焦提交空串、字母、`NaN`、`inf`、`-0.01`，以及各自的越界值 `1001`、`1.01`。在已有独立预览时测试 Esc、带草稿点击关闭／折叠、换选、Undo／Redo、进入全局 Play，并验证失焦到另一字段。 | Enter 保留焦点和错误。失焦恢复值、保留对应错误、允许继续导航。草稿清理动作无额外事务。拒绝输入不改变作者配置、脏标、Redo 栈或会话代际。正常失焦可提交合法改动。 |
| PLV-U04 · 端点和空间（PLV-04、05、10） | 逐个提交 `L=0`、`1e3` 以及 `D=0`、`1` 和小数 `.5`。以缩放 `(2,1)` 切换 Local／World，检查单位帮助并单步。 | 边界均接受，同值零事务。切换空间保留数值，单位正确；PLV-10 的 F2 世界速率分别为 `10`、`5`。零上限与零阻尼按对应真值，无异常提示。 |
| PLV-U05 · 固定步与预览（PLV-01～08、10） | 现有预览启动 Scrub，再提交限速编辑。用固定种子执行 Play、Pause、Step、Restart、Scrub 与零步刷新。使用 PLV-03 软阻尼及 PLV-06 预热夹具，使用共享探针对账其他运动用例。 | 提交回到 Ready，旧 Scrub 结果无法覆盖新画面。PLV-03 的 F1～F4 速率为 `10 / 7.5 / 6.25 / 5.625`。PLV-06 的 F0 速率为 `5.625`，预热步数为 `4`。连续单步、批步进和定位到同一步的状态按上游规则相等，Details 与完成快照同步。 |
| PLV-U06 · Undo／Redo（PLV-11） | 从已保存的 `false/1/1` 开启，提交 `L=4`、`D=.25`，再关闭。撤销四次并重做四次。每一步先运行局部预览以观察失效。 | 历史每次只移动一笔。撤销依次为 `true/4/.25`、`true/4/1`、`true/1/1`、`false/1/1`，重做逆向复现。作者值、只读态、脏标及 Ready 一致。 |
| PLV-U07 · 保存重开与覆盖（PLV-09、11） | 保存关闭的 `false/4/.25`，重开场景和 Prefab。验证旧 RON／BIN、Variant／Cook 往返，用 `Overrides` 操作 Apply／Revert 并检查一次 Undo Revert。 | 重开保留三个作者值，重新选择后从 Ready 开始，无旧草稿或快照。旧档显示默认关闭。覆盖按单键原子复制三值，其他覆盖不变；Undo Revert 恢复整组。 |
| PLV-U08 · 播控与后端（PLV-05、06） | 从已完成的局部快照进入全局 Play、Pause、Stop，读取恢复状态。若候选接入 Compute 后端选择，分别测试开启且有阻尼、关闭、零阻尼三态。 | 全局期间独立条挂起，Stop 恢复原完成快照及步号，播控零事务。后端诊断按 §3，关闭与零阻尼使用原选择。 |
