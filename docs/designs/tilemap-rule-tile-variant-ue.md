# RuleTile 外观变体｜200 px Inspector 与预览状态

适用于 `Rule Tile Variant` 资产 Inspector，以及与其联动的 Tile Palette 和 Scene 诊断。规则身份、继承和发布行为沿用 [功能规格](tilemap-rule-tile-variant.md) §1～4。取证对照 RV-02、RV-05～06。

## 1. 字段布局与操作区

沿用 RuleTile 资产 Inspector 的标题、草稿状态、Apply／Revert、实体资产选择器与错误样式。标题下依次显示基础引用、默认槽、基础当前顺序的规则、休眠覆盖和当前预览。默认槽在规则列表前，已禁用但仍存在的规则保留基础顺序及休眠标签；已删除的覆盖在末尾按稳定 ID 排列。

| 区域 | 字段与操作 |
| --- | --- |
| 基础 `Base Rule Tile` | 显示名称、当前路径及稳定 GUID，断链保留原路径提示和 GUID。`Locate Base` 选择已解析的基础资产，`Change Base…` 打开基础 RuleTile 选择器。缺失目标时定位禁用，换基础仍可用。选择同一 GUID 为零编辑；选择不同 GUID 时确认将清除规则级覆盖并保留默认覆盖，一次 Undo 恢复原基础及原规则级覆盖。 |
| 默认槽 `Default` | 显示 `Base Sprite`、`Override`、`Final Sprite`。覆盖未设置时显示 `Inherited`。选择／替换仅接受稳定 Sprite 切片，已设置时可定位或清除；清除该槽恢复基础默认。该槽预览对应 Palette 的最终默认图标。 |
| 规则行 `Rule ID 10` 等 | 首行显示稳定 ID、当前优先级及 Enabled／Disabled 状态。基础可用时显示 `Base Sprite`，若该规则使用其基础默认图，附 `Uses base default`。下方显示 `Override`、`Final Sprite` 和实际原因。规则顺序与条件为只读。`Choose Sprite…`、`Locate Sprite`、`Clear Override` 独立操作，针对本槽；坏引用仍可替换或清除，定位仅在能解析到资产时启用。 |
| 已删除 ID | 以 `Dormant · Rule missing` 标出原 ID 与原覆盖引用，保留可解析资产的定位和显式清除。没有当前基础命中或最终取图，值显示 `—`。 |
| 预览 `Slot Preview`／`Scene Cell` | 默认展示当前槽的条件式取图。以 `Slot Preview` 标识查看哪个槽；Scene 取证使用实际格并显示 `Scene Cell (x,y)`。各自依次展示 `Base`、`Rule`、`Base Sprite`、`Override`、`Final Sprite`，紧跟原因与实际采样来源。格诊断同时记录实际变体 GUID、匹配姿态、输出姿态及碰撞。静态槽图与真实格快照按标题区分。 |

`200 px` 为 Inspector 停靠逻辑宽，验收窗口为 `880×640`。沿用 RuleTile `<260 px` 窄栏规则，正文两侧各 `8 px` 时宽 `184 px`，内层卡片与滚动条按实测再扣。每张图像缩略图及名称放在对应语义行，`Rule ID`、引用、状态和原因逐项换行。路径与长键可在字符边界折行，保留完整 ID 与失败理由。选择或替换、定位、清除各占一行，启用操作最小高度 `24 px`；Apply／Revert 可同排，各 `90 px`，间隔 `4 px`，剩余宽不足则纵向排列。

- 选择器文字、缩略图和箭头共用实际按钮命中，纯装饰节点用 `::`。可用操作中心可点，标签、原因、边外点均无该操作命中。Tab 只访问可用操作，滚动揭示控件；菜单溢出时在客户区纵向滚动，Esc 丢弃未确认选择并返焦。确认后以完整 `(sprite_guid,slice_id)` 及路径记录选中切片。
- 单槽选择／清除与确认换基础各一条资产 Undo，取消、非法和同值为零条。Apply／Revert 沿用 RuleTile 草稿规则，未应用的预览标明 `Draft`，Scene／Palette 取图按当前发布快照标识。外部修改时保留草稿并提示冲突，Apply 禁用，刷新／Revert 沿用已有处置。Play／Pause 显示只读状态，编辑操作禁用且跳过焦点。画笔归场景事务，Palette 格项放置变体自身 GUID，图标使用变体的最终默认外观。

## 2. 预览状态表

预览行内同时显示缩略图与来源文字。路径、稳定规则 ID、SpriteKey 和 `Atlas`／`Source Sprite` 采样位置在报告对应字段分别记录。已保存的坏引用用原值和理由提示，最终图以当次解析结果显示。

| 状态 | Rule／Base Sprite | Override | Final Sprite 与说明 |
| --- | --- | --- | --- |
| 默认继承或规则继承 | `Default` 或真实 `Rule ID`，显示基础实际精灵 | `Inherited` | 基础精灵，标 `From base`。即便变体另有默认覆盖，继承基础默认图的规则仍取基础源图。 |
| 活跃覆盖 | 实际命中 ID 或 `Default`，基础精灵并列可查 | 有效 Sprite／切片 | 显示覆盖图，标 `From override`，保留基础输出姿态、乘色及碰撞。 |
| 休眠覆盖 | 配置行保留旧 ID，显示 `Dormant · Rule disabled`／`Dormant · Rule missing` | 保留作者引用与路径 | 该槽显示 `—`。真实格独立显示当前命中的其他 ID 或 `Default` 及实际取图。规则变更到新 ID 后旧覆盖仍休眠，原 ID 恢复时重新参与。 |
| 活跃覆盖断链 | 基础仍有效，显示实际 ID／槽与基础命中精灵 | `Missing override`、原 SpriteKey、路径与原因 | Editor 用基础命中精灵，标 `Fallback · Base Sprite`，保留姿态和碰撞。发布校验记录非零结果。 |
| 基础规则输出断链 | 基础资产能解析，显示命中 ID 与坏基础 SpriteKey | 显示已存覆盖及路径 | 洋红占位并标 `Invalid base sprite`，碰撞为空。 |
| 基础资产或变体断链 | `Missing base`／`Invalid variant`，显示稳定身份、已知路径和具体原因。未能判定规则时显示 `—` | 可读的作者引用保留 | 洋红占位并标 `Placeholder`，逻辑格保留变体身份，碰撞为空。同路径新 GUID 仍保持原断链结果。 |
| 图集缺页、源切片有效 | 规则与基础精灵保持 | 仍按原覆盖或继承决策 | 最终切片不变，另标 `Source Sprite fallback`。区分采样来源回退与坏覆盖的取图回退。 |

## 3. 冻结 Editor 取证

复用功能规格的 A／V／V2、像素坐标和稳定 ID。`880×640` Editor 整窗记录 `200 px` Inspector，Game 使用 `320×180` 原始像素取证。记录二进制与夹具指纹、资产 GUID、规则序号和 ID、基础 SpriteKey、覆盖 SpriteKey、最终 SpriteKey、姿态、碰撞和采样来源。同一变更点的 Inspector 与 Game 帧使用同一已发布资产代际。

| 用例 | 截帧、命中与判定 |
| --- | --- |
| RV-UE-01 · RV-02 | 采调序、删除 10、新建 31、Undo 恢复旧 10。默认槽与只读规则序号、ID、最终预览同屏可读。两右侧格从规则 10 切为 Default（紫／红），再切为 ID 31（蓝／蓝）；旧 10 仍独立休眠。Undo 恢复旧 ID 后为橙／蓝。 |
| RV-UE-02 · RV-05 | 取正常、移除 ID 10 橙切片、基础断链、同路径新 GUID、基础匹配切片坏、恢复的帧。覆盖坏时 `(160,96)` 为蓝且 SolidCell，基础坏时为洋红且无碰撞。Inspector 保留可读的原引用、实际原因和修复操作；诊断与帧对账。发布非零结果复用同候选 QA 回执。 |
| RV-UE-03 · RV-06 | 记录实际裁剪区，滚动后点基础选择、默认槽和 ID 10 的选择／定位／清除、Apply／Revert 的中心及边外点。ID 10 改青并 Apply 后取 `(160,96)` 青帧，Undo 橙、Redo 青。记录换基础确认、清除、Esc、同值及保存重开；对账草稿与发布代际、sidecar GUID 和格身份。补一帧 Play／Pause 禁用命中证明。 |

`task_dc95af7e` 使用 `task_00181310` 的冻结 Release Editor、共用夹具和回执完成视觉走查。原始帧与命中证据进入 `tmp/docs-artifacts/tilemap-rule-tile-variant/`，附逐项判定与失败复跑入口。

### RV-UE-02 真实删除与恢复补验

使用 `task_8ed23bd5` 交接的冻结 Windows x64 Release Editor，真实删除及恢复两态的同会话视觉复审通过。两张 `880×640` 原帧中 V 保持选中，`200 px` Inspector 可读到原路径及完整 GUID。删除后显示文件或 sidecar 缺失的原因，`Change Base…` 可用，`Locate Base` 灰显。恢复原文件及原 sidecar 后，Inspector 错误消失，定位重新可用，默认槽重新显示白色基础切片和紫色覆盖。

同一 RV-05 回放会话中，Inspector 与 Game 分别配对在删除代次 3／固定步 2 和恢复代次 4／固定步 3，整窗抓帧未推进固定步。Game 的 `(160,96)` 从洋红占位恢复到规则 10 的橙色覆盖，两块 MergedRects 碰撞从移除恢复为已发布。两态 Game 分别与 `fff4dcb` 对应检查点逐像素一致。原帧、对账及复现参数见主工作区 `tmp/docs-artifacts/tilemap-rule-tile-variant/task_07bf0626/run-02/visual-audit.json`；`run-01/audit.json` 保留旧候选的独立 Inspector 对照与同会话 Game／碰撞回执。
