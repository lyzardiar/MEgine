# 第 3 轮 · Canvas RawImage Inspector UE

任务 `task_7c535830`。行为、像素与共享候选对照 [RawImage 功能规格 §1～5](canvas-raw-image-round3.md)。沿用现有 Editor 组件折叠区、资产字段、颜色控件、校验与 Prefab 覆盖样式。

## 1. 创建与字段布局

- 复用 Canvas 的创建入口 `UI > Raw Image` 和 Inspector 的 `Add Component > UI > Raw Image`。创建沿用 UI 的 Canvas 归属及 RectTransform 默认规则，创建出的对象立即选中。给已有 Image 的对象添加 Raw Image 或反向添加时，入口禁用并提示已有图形组件。已有 Image 的 Sprite、Render Texture 等字段沿用原 Inspector。
- `Raw Image` 折叠区由上至下显示 `Texture`、`UV Rect`、`Tint`、`Raycast Target`。`Texture` 使用现有资产字段，支持拖入 Project 纹理、选择、定位与清除。Picker 仅列项目内 `TextureColor`，拒绝不匹配拖入，保留上次有效绑定。长资产名可省略，悬停和键盘聚焦可读取完整引用。`UV Rect` 有 `X`、`Y`、`W`、`H` 子标签及 `Reset UV`，帮助提示“源纹理左下为原点，0–1”。Tint 使用现有 RGBA 色板，Raycast Target 使用标准复选框。
- 200 px 为 Inspector 内容区实际宽度，滚动条以外。Texture 标签可独占一行，字段和操作可分行；UV 按 `X`、`Y`、`W`、`H` 单列或每行两格，档位变化不改变 Tab 顺序。Tint 和勾选项各独占一行。状态说明可折行，底部字段可通过垂直滚动访问，内容区无需水平滚动。字段、Picker、定位、清除和重置的 hit rect 各自独立，文字不遮操作。标准宽度取 360 px 作为对照。

## 2. 状态、事务与预览

| 状态 | 字段与画布反馈 |
| --- | --- |
| 空值 | Texture 显示 `None`，Game 按功能规格显示 Tint 白基底，无缺件横幅。 |
| 正常 | 显示资产名。Scene 选中时保留 RectTransform 选框，UV 修改后 Game 立即显示取样变化，选框尺寸保持布局结果。贴图预览、Game 与 Inspector 的 UV 原点一致。 |
| 已绑缺件／类型不符 | 显示 `Missing Texture` 或 `Unsupported Texture`，并保留可读的原相对路径或 GUID。Picker、替换与清除仍可用。棋盘在画布内可见，修复后状态和画布同帧更新。坏值与缺件并存时可分别定位。 |
| UV 或 Tint 草稿失败 | 标记失败字段并显示简短原因。保留上次已提交值的画面，草稿可修正或退出。打开手写坏档时显示具体字段与预览回退，支持直接重置或编辑修复。 |
| Prefab / Play | 已覆写字段显示现有覆盖标记和单键还原。Play 期间作者控件只读，Stop 恢复作者字段并保留编辑历史。 |

- 提交 UV 以四值为一组，Enter 确认。焦点在 UV 组内部移动只转移焦点，离开组提交合法且变化的草稿，非法草稿维持字段反馈并保留已提交值。Esc 取消草稿。`Reset UV` 立即提交 `(0,0,1,1)`；无变化时零历史。Tint 色板确认一次提交，Esc 取消。临时 UI 状态不写盘，合法变化在 Scene 和 Game 的下一帧可见。
- 按现有焦点与滚动规则回放。Tab 顺序为 Texture 入口及其可用操作、`X→Y→W→H→Reset UV→Tint→Raycast Target`。折叠后跳过隐藏控件。窄栏需验证中心点触发、相邻边界外一点不误触和滚动后可操作。定位、选择或清除各有可读标签或提示及独立命中区。

## 3. 无头走查

| 编号 | 证据与通过条件 |
| --- | --- |
| RI-UE-01 | 在 360 px 和 200 px 从共享冻结 Editor 离屏采集 Inspector。审阅创建、四字段、资产名、定位／Picker／清除、重置，以及值变化而选框尺寸稳定。核对内容区宽度、可视文本和控件 bounds，回放四个 UV 子字段连贯编辑、正反 Tab、中心点与边外点。 |
| RI-UE-02 | 在 200 px 检查 None、合法局部 UV、长路径缺件、错误类型、非法 UV 及修复。对照 RI-02／05 的 Game 画面与状态回执，核对棋盘与白基底可区分，错误消退和纹理恢复同帧，底部操作均可达。 |
| RI-UE-03 | 走 RI-07 的离屏作者回放，核对取消、拒绝、Undo／Redo、Prefab 单键还原及 Play／Stop 后的字段、画面和历史。保存重开后在两档核对字段值，无横向滚动或重叠命中。 |

直接引用 [功能规格 §5](canvas-raw-image-round3.md#5-交付与共享-release) 的 QA 候选清单。视觉记录标明 Editor 指纹、复现命令、两档宽度与逐项结论；截图和 bounds 原件放在任务临时证据目录。
