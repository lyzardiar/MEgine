# CPU 2D 粒子环形缓冲 Inspector UE

任务 `task_4e83f51d`。适用 `Particle System 2D > Main` 和所选发射器的 Scene 独立预览。生命周期、固定步真值、文件兼容及 CPU 回退采用 [环形缓冲契约 §1–5](particle-ring-buffer-2d.md)。控件样式与场景历史沿用 [2D 粒子 UE 基线](particles-2d-ue.md)。

## 1. Main 布局与模式

在 `Max Particles` 及其预算提示之后、`Simulation Space` 之前插入 `Ring Buffer Mode`。复用 Inspector 属性行、下拉、数值框、焦点描边及警告样式。`Loop` 仍控制作者发射窗口。将 `Duration (s)` 的帮助改为 `Automatic emission duration.`，粒子到期行为由当前模式的说明表达。

| 下拉选项（显示顺序） | 作者值 | 模式说明 | 循环区间 |
| --- | --- | --- | --- |
| `Disabled`（禁用） | `Disabled` | `Particles expire at the end of their lifetime.` | 隐藏 |
| `Pause Until Replaced`（保留至替换） | `PauseUntilReplaced` | `Particles freeze at the end of their lifetime. A full buffer replaces the oldest particle.` | 隐藏 |
| `Loop Until Replaced`（循环至替换） | `LoopUntilReplaced` | `Particle age loops in the range. A full buffer replaces the oldest particle.` | 显示 `Loop Range`，包含 `Start`、`End`。 |

新组件、组件 Reset 和缺字段的旧档显示 `Disabled`。从另两态切入循环时初始化为 `Start = 0`、`End = 1`。离开循环态时移除区间的作者值和编辑草稿。Undo 恢复上次保存的循环值。选择当前模式关闭菜单，保留当前值及预览。禁用态和保留态的区间控件从布局、命中区和 Tab 序列移除。

`Loop Range` 使用归一化数值，`0` 为出生、`1` 为寿命终点。辅助文字为 `Lifetime fraction (0–1). Start is included. End is excluded.`。首次从年龄 0 推进，到达量化后的上界即回到下界，运动与碰撞状态继续推进。预览大小、颜色和翻页取回绕后的年龄。量化仅作用于模拟，Inspector 显示作者输入值。因已有后端选择而实际走 CPU 回退时，沿用现有后端诊断显示原因。

| Inspector 逻辑宽度 | 排布与命中 |
| --- | --- |
| 360 px | `Ring Buffer Mode` 使用标准标签／下拉一行。`Loop Range` 标题单行，`Start`、`End` 并排，各自带标签。 |
| 200 px（窄栏 < 260 px） | 模式标签在上、下拉占满内容行。区间标题后纵向排列 `Start`、`End`，每个字段单独一行。说明及校验文字按内容宽度换行。 |

沿用 24 px 属性行，下拉、数值框和菜单选项实际命中区至少 20×20 逻辑像素。菜单按 Inspector 可用宽度向内定位，名称完整可读，可用高度不足时允许滚动。字段、错误和焦点描边完整可见，纵向滚动可达，禁止横向溢出或覆盖后续属性。

## 2. 输入、校验与事务

- 下拉用 Enter／Space 打开，↑／↓ 移动高亮，Enter 确认，Esc 收起且零事务。菜单关闭后焦点回到 `Ring Buffer Mode`。循环态的 Tab 顺序为 `Ring Buffer Mode → Start → End → Simulation Space`，Shift+Tab 反向。焦点进入屏外字段时滚入可见区。另两态从模式直接跳到 `Simulation Space`。
- 两端共享一份数值草稿。Tab／Shift+Tab 在两端之间移动时保留草稿，Enter 或焦点离开整组时校验整对值。接受十进制数及可解析的科学计数法，要求有限且 `0 ≤ Start < End ≤ 1`。空串、非数字、`NaN`、无穷、越界、相等和倒置均拒绝。空串、无法解析及单端越界在对应框标记，顺序错误同时标记两端。组下显示一条错误 `Enter finite values with 0 ≤ Start < End ≤ 1.`，同时使用警告色与可读文本。
- Enter 校验失败时保留当前焦点。失焦校验失败时保留草稿和错误提示，允许继续导航。上下文仍是同一组件时可返回修正。错误草稿保留最后合法值、脏标和历史深度，预览继续按已提交配置播放。Esc 取消整组草稿并清除提示。切模式、折叠 Main、改选、切场景、Undo／Redo 或进入全局 Play 均清理临时草稿与菜单。切模式和进入全局 Play 时先取消草稿，再执行对应命令，避免失焦误提交。
- 每次合法且有变化的模式选择或整组区间提交产生一条组件事务。分别使用 `Change Particle Ring Buffer Mode` 和 `Edit Particle Loop Range`。同值提交、取消及拒绝均为零条。Undo／Redo 恢复整个作者值，并据此重建显隐。操作后原焦点如已隐藏，焦点回到模式控件。沿用 `Repair Parameters` 修复加载到的非法作者值，合法整对值随 `Apply` 一次提交。Prefab Override／Apply／Revert 使用现有组件路径，保存作者模式及循环态区间。
- 全局 Play／Pause 时 Main 保持当前模式和对应显隐，作者字段与 Prefab 操作只读，并沿用 `Author fields locked during Play`。锁定控件可读，跳过 Tab。局部 Scene 播放中的作者编辑仍按 Edit 规则处理。

## 3. Scene 独立预览与全局 Play

沿用 Scene 的 `Particle Preview` 控制条及 `Details`。保留播控的 `Ready`、`Playing`、`Paused`、`Finished`、步号和 seed。在两种环形模式的 Details 显示 `Alive n / Max Particles` 和 `Replaced n`。`Alive` 是本发射器当前池占用，包含裁剪或不可见的粒子。`Replaced` 是当前会话累计替换次数，缩容及自然终止不计入。显示值使用与 Scene 粒子同一份最近完成快照。禁用态沿用基线反馈。窄 Scene 使用既有折叠详情和停靠规则，新增文案可折行，播控仍可命中。

| 操作或状态 | 预览反馈 |
| --- | --- |
| 合法作者编辑、Undo／Redo | 按现有预览失效规则立即回到 `Ready · F0`，呈现空池，统计清零。下一次本地 Play／Step 从空池按当前配置启动。无效或未提交草稿期间继续显示已提交配置的最近完成快照。 |
| 保留至替换 | 寿命到期时呈现终点大小和颜色，并保持最后有效翻页样本。冻结粒子保留占用，满池新出生时画面与 `Replaced` 同步更新。 |
| 循环至替换 | 颜色、大小和翻页随回绕年龄更新，位置连续。回绕期间 `Alive` 保持，`Replaced` 仅在真实替换时增加。 |
| 非循环作者窗口结束且环形池有存量 | 停止自动发射，预览仍可推进或暂停，显示 `Emission ended · Particles retained`。池及既有派生存量耗尽后按基线进入 `Finished`。 |
| 本地 Pause／Step／Restart／Scrub | Pause 保持完整快照，Step 恰好推进一固定步。Restart 回到空池 F0，Scrub 从空池重放，两者复用会话 seed。未完成的 Scrub 保留上次完成画面及其统计。 |
| 顶栏全局 Play／Pause | 挂起独立预览的最近完成快照并取消未完成的 Seek。显示 `Scene Preview suspended · Use main toolbar`，独立控制禁用。Game 和播放态 Scene 使用独立的运行会话。 |
| 顶栏全局 Stop | 清除全局运行会话及快照。恢复挂起的独立预览、播放状态、步号、seed、统计、原环形顺序和画面。重新进入全局 Play 时从干净会话开始。 |

运行时单发射器 Stop／Clear 按 [环形缓冲契约 §4](particle-ring-buffer-2d.md#4-stopclear-与重置) 执行。Inspector 和 2D Scene 播控沿用现有按钮，当前验收中的 Play／Stop 指 Editor 顶栏。

## 4. 无头验收

同一集成候选使用正常 UiTree 输入路径和固定步驱动。记录提交、Editor 产物 SHA-256、图形后端、逻辑宽度、控件矩形、截图和输入结果。历史用事务深度、脏标及序列化作者值判定。纯图像无法区分重叠粒子，粒子顺序用契约规定的逐步探针判定。文件写入 `tmp/docs-artifacts/task_4e83f51d/`。用例采用 [PRB-01～10](particle-ring-buffer-2d.md#5-prb-验收真值) 的固定时钟、种子、容量和可见性条件。Scene 独立预览用等价 Burst 替代脚本请求；F7 的三次请求合为 Burst 3。

| 用例 | 操作 | 通过条件 |
| --- | --- | --- |
| PRB-UE-01 · 360 px | 选循环态，打开模式菜单，再收起。逐个命中模式、Start、End、Simulation Space。 | 两端并排，四个控件各自可命中，三项名称完整可读，无重叠、截字和横向溢出。 |
| PRB-UE-02 · 200 px | 重做 UE-01，滚动到区间，输入等值触发错误后检查布局。 | 模式全宽，两端分行，错误换行，后续控件可滚动到达，所有矩形在内容范围内。 |
| PRB-UE-03 · 三态切换 | 从旧档禁用开始，依次选保留、循环，提交 `.25/.75`，离开并再入循环。再选择当前模式。 | 禁用和保留模式隐藏区间，首次和再次进入循环的默认对均为 `0/1`。每次真实切换一条事务，同值零条。 |
| PRB-UE-04 · 无效区间 | 从 `.25/.75` 逐组试 `空/.75`、`abc/.75`、`NaN/.75`、`0/inf`、`-.1/.75`、`.25/1.1`、`.5/.5`、`.8/.2`。覆盖 Enter 和组外失焦。再输入 `0/1`。 | 每组错误有文字与对应标记，作者仍为 `.25/.75`，零事务、脏标及预览会话不变。修正后提示清除，边界对合法且产生一条事务。 |
| PRB-UE-05 · 键盘 | 在两种宽度用 Enter／Space、↑／↓、Enter、Esc 操作菜单。用 Tab 和 Shift+Tab 穿过两端，试将 `.25/.75` 通过中间草稿 `.8/.75` 改成 `.8/.9`。再输入草稿并 Esc。 | 菜单焦点可回收，隐藏字段被跳过。中间草稿未提交，Enter 后整对一笔，Esc 零笔且恢复已提交值。 |
| PRB-UE-06 · Undo／Redo | 禁用 → 循环默认 → `.25/.75` → 保留。在保留态起连续撤销三次，再重做三次。 | 撤销依次恢复循环 `.25/.75`、循环 `0/1`、禁用；重做逆序恢复。每次真实变化按基线使预览回到 Ready，焦点可达。保存重开及 Prefab 覆盖后作者值匹配。 |
| PRB-UE-07 · 快照反馈 | 独立重放 PRB-01～03 至 F7、PRB-04 至 F6。另以 PRB-08 的等价 F1 Burst 3 重放至 F5。 | F7 禁用为 ID 3/4，两个环形模式为 ID 5/6，`Alive 2 / 2`、`Replaced 5`。冻结夹具的终点 Alpha 0 组为不可见但占用。循环夹具在发射结束后显示保留提示，F5 年龄 0 且占用 1、累计替换 2。 |
| PRB-UE-08 · 全局 Play／Stop | 用 PRB-09 独立预览停在 F5，留一笔已提交编辑并记录历史与脏标。输入无效区间草稿后，点击顶栏 Play，再 Pause、Step、Stop。回到 Scene 本地 Step，之后重新进入全局 Play。 | 草稿取消且零事务，播放期间作者字段只读。Stop 恢复 F5、seed 7、`1:1/V, 2:2/V`、`Replaced 1`、选择、历史和脏标。独立下一步为 `2:1/V, 3:0/V`、`Replaced 2`。第二次全局 Play 重新起步。 |
| PRB-UE-09 · 旧档与加载错误 | 对照 PRB-09 加载缺字段档和显式禁用档。对现有加载诊断能保留的非法循环配置，用 `Repair Parameters` 将区间修复为 `0/1`，Apply 后重开。 | 两种禁用来源显隐和基线预览一致。非法配置沿既有诊断处理，可修复的配置一次 Apply，重开显示合法区间。 |
