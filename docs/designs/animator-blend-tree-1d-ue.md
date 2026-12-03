# 一维混合树 Animator 侧栏交互图例

任务 `task_aa2d8cd2`。基于 [一维混合树规格](animator-blend-tree-1d.md) `9cafe494` 的 BT1-01、BT1-02 与 BT1-04。入口为 `Ctrl+9` → 选中 2D Animator 状态 → `Motion` 区，沿用现有 [Animator 侧栏](../../crates/me-editor/src/animator_panel.rs) 和 [2D Clip 资产槽](../../crates/me-editor/src/inspector_anim2d.rs)。

## 1. 作者态

图中 `[ ]` 是可操作控件，`⟦ ⟧` 标记当前键盘焦点，`▾` 打开选项，`…` 表示名称截断。示例使用 BT1-04 的 `Move` 状态及其三组阈值与 Clip。实际界面沿用编辑器主题，焦点用高对比外描边持续标示。

| 宽栏 228 px | 窄栏 200 px |
| --- | --- |
| 左右各留 10 px，内容宽 208 px。子行用 56 px 阈值框、弹性 Clip 槽、24 px 删除按钮，两段间距各 4 px。 | 左右各留 10 px，内容宽 180 px。阈值和删除按钮置于首行两端，Clip 槽独占次行。若垂直滚动条占宽，由弹性列让出空间。 |
| 长名称尾部省略。 | 长名称尾部省略，保留完整字段标签、数值、下拉箭头和操作按钮。 |

```text
宽栏 228 px                            窄栏 200 px
STATE: Move                           STATE: Move
Motion [1D Blend Tree ▾]              Motion [1D Blend Tree ▾]
Float  ⟦MoveX ▾⟧                      Float
Threshold  Clip                       ⟦MoveX ▾⟧
[-2]       [A ▾]          [×]         Threshold [-2]      [×]
[ 0]       [B ▾]          [×]         Clip [A ▾]
[ 6]       [C ▾]          [×]         Threshold [ 0]      [×]
[+ Add Child]                         Clip [B ▾]
                                      Threshold [ 6]      [×]
                                      Clip [C ▾]
                                      [+ Add Child]
```

- `Motion` 提供 `Clip` 和 `1D Blend Tree`。从 `Clip` 切入时显示 `New Blend Tree` 草稿，包含 Float 下拉与至少两条待填写的子行，底部放 `Apply` 与 `Cancel`。草稿校验通过后，`Apply` 一次写入参数和所有配对，旧 Clip 保留为回退；`Cancel` 或无子弹层时按 `Esc` 返回原 Clip。已启用树切回 `Clip` 时以一笔事务恢复原 Clip 槽。
- Float 下拉按 Controller 中的原顺序列出名称唯一且默认值有限的 Float 参数。显示完整大小写。无合格项时在参数下显示 `Add a valid Float parameter in Params.`，草稿保持可退出。Clip 槽沿用 2D 资产选择器，每个选择写入该行的 Clip 引用。同一 Clip 可用于多个不同阈值。
- `+ Add Child` 在列表末尾开启待填写子行，焦点放在阈值。填齐合法阈值与 Clip 后才以一笔事务加入。删除按钮的可访问名称包含所属阈值和 Clip，删除后焦点移至下一行阈值，已删末行时移至上一行；若会少于两项，保留当前行并就地显示错误。
- 两种宽度采用同一 Tab 顺序：`Motion → Float → 每行 Threshold、Clip、删除 → Add Child → 草稿 Apply／Cancel（如可用）→ 下一侧栏控件`。`Shift+Tab` 反向。下拉及 Clip 选择器内用方向键选项、`Enter` 确认、`Esc` 关闭，关闭后焦点回到触发控件。阈值用 `Enter` 提交，`Esc` 撤销当前输入。长名称在悬停或键盘聚焦时可查看全名，弹层限制在可见区域内并允许列表纵向滚动。窄栏按 Tab、排序或报错时按需纵向滚入完整控件和错误行。

### 排序后焦点跟随

在已应用的夹具副本中，把 `A` 的阈值从 `-2` 改为 `8`，按 `Enter`。两档宽度只重排子行，保留同一行的阈值和 Clip 配对。用草稿或编辑会话中的行标识跟踪焦点，排序后焦点仍在 `A` 的阈值框，滚动区域随之调整。接着按 Tab 应到 `A` 的 Clip 槽。用一次 Undo 恢复 `(-2,A)、(0,B)、(6,C)`，Redo 恢复排序后的配对，保存重开仍显示该排序结果。

```text
宽栏 228 px                          窄栏 200 px
[ 0]  [B ▾]  [×]                    Threshold [ 0]    [×]
[ 6]  [C ▾]  [×]                    Clip [B ▾]
⟦ 8⟧  [A ▾]  [×]                    Threshold [ 6]    [×]
                                    Clip [C ▾]
                                    Threshold ⟦ 8⟧    [×]
                                    Clip [A ▾]
```

## 2. 错误态

从原始夹具开始，将 `A` 的阈值改为 `0` 并按 `Enter`。保留错误输入与原来的行位置，焦点留在 `A` 的阈值框。在输入框标错误边，与焦点描边同时可见。错误文字在该阈值所在行的正下方，200 px 下在 Clip 槽上方换行。文字指出冲突对象，Clip 槽继续显示 `A`，`B` 仍显示已保存的 `0`。

```text
宽栏 228 px                          窄栏 200 px
⟦ 0⟧  [A ▾]  [×]                    Threshold ⟦ 0⟧    [×]
! Duplicate threshold 0.            ! Duplicate threshold 0.
  Used by B.                          Used by B.
[ 0]  [B ▾]  [×]                    Clip [A ▾]
[ 6]  [C ▾]  [×]                    Threshold [ 0]    [×]
                                    Clip [B ▾]
                                    Threshold [ 6]    [×]
                                    Clip [C ▾]
```

| 触发 | 反馈位置与操作 |
| --- | --- |
| 重复阈值，含 `-0` 与 `0` | 阈值下显示 `Duplicate threshold` 和冲突 Clip。`Esc` 恢复已提交值并清除错误。输入合法值再提交，即按新值排序。 |
| 非有限值或非数字 | 阈值下显示 `Enter a finite number.`，焦点留在该框。 |
| 空 Clip 或引用无法解析 | Clip 槽下显示 `Select a 2D Clip.` 或 `Clip missing. Select a replacement.`。可从该槽重选。 |
| 参数绑定失效 | Float 下拉下显示 `Select a valid Float parameter.`。从 Params 改名、删除、改型或写入无效默认值引发拒绝时，在发起编辑的字段旁显示受影响状态；该树的已提交绑定保留。 |
| 子项不足两条 | 已应用树在试删行下提示 `Keep at least 2 children.`；新树草稿在 `Add Child` 下提示 `Add at least 2 children.`。 |

拒绝提交、`Esc` 和无变化操作均为 0 笔 Undo，Controller 文件及既有脏标保持原值。每次有效提交产生 1 个 `ControllerDoc` checkpoint。错误文字使用主题错误色和 `!`，随错误控件关联读取，保留在滚动区内直至修正或撤销。

## 3. Play 只读态

同一 `Motion` 区以 `Play · Read Only` 标明状态，显示当前运行实例最近一次已发布的固定步、Float 参数有效值和按阈值排序的全部子权重。每个子条目保留为 0 的权重，主导行直接标 `Dominant`，并在列表上方再次显示主导 Clip、阈值和该子 local tick。权重可以显示百分比，主导判定读取运行时结果。Pause 保留最后发布的读数，Stop 返回作者侧栏。编辑控件退出 Tab 顺序，读数为静态文本，侧栏仍可滚动。

| 状态 | 宽栏 228 px | 窄栏 200 px |
| --- | --- | --- |
| F2 | `F2 · MoveX = -1`<br>`Dominant B @ 0 · tick 2`<br>`-2  A   50%`<br>` 0  B   50%  Dominant`<br>` 6  C    0%` | `F2 · MoveX = -1`<br>`Dominant B`<br>`Threshold 0 · tick 2`<br>`-2 · A` / `Weight 50%`<br>`0 · B` / `Weight 50% · Dominant`<br>`6 · C` / `Weight 0%` |
| F4 | `F4 · MoveX = 3`<br>`Dominant C @ 6 · tick 4`<br>`-2  A    0%`<br>` 0  B   50%`<br>` 6  C   50%  Dominant` | `F4 · MoveX = 3`<br>`Dominant C`<br>`Threshold 6 · tick 4`<br>`-2 · A` / `Weight 0%`<br>`0 · B` / `Weight 50%`<br>`6 · C` / `Weight 50% · Dominant` |

窄栏图例用 `/` 表示同一子的上下两行，长名称省略时保留百分比及 `Dominant`，在条目悬停显示全名。F2 的 A/B 等权，B 的阈值更高；F4 的 B/C 等权，C 的阈值更高。运行时比较精确距离，显示舍入后的百分比仅供阅读。

## 4. 候选走查判据

| 规格 | 离屏采集与通过条件 |
| --- | --- |
| BT1-01 作者态 | 在 228 px 与 200 px 实测侧栏宽度采集，选中 `Move`，用 Tab 打开 Float 与 Clip 选择器，核对 Float 类型筛选及各行的配对。修改 `A: -2 → 8`，对比前后焦点对象和后续 Tab 目标；检查 Undo、Redo、保存重开的顺序与配对。 |
| BT1-01 错误态 | 两档依次提交 `A: -2 → 0` 与 `A: -2 → -0`，采集含焦点、错误文字及 Clip 的侧栏帧。核对 `B` 仍为 0、Controller 未写入、Undo 深度不变，`Esc` 恢复 `-2`。使用长名称及短面板高度核对可滚达、无横向溢出。 |
| BT1-02、BT1-04 Play | 使用原夹具、关闭转移条件，分别取 F2 与 F4 的侧栏帧及同一步 trace。核对 F2 `-1 / 50-50-0 / B / tick 2`，F4 `3 / 0-50-50 / C / tick 4`，两个宽度均清楚显示主导文字，Tab 跳过编辑位；核对 Pause 读数冻结、Stop 作者控件恢复。 |
