# Canvas 像素对齐 Inspector UE

任务 `task_e032f2f4`。行为、场景兼容与像素真值以 [Canvas 像素对齐](canvas-pixel-snap.md) §2–§4 为准。相机绑定、诊断和模式专属字段沿用 [Canvas 多渲染模式 UE](canvas-render-modes-and-input-ue.md) §3。

## 1. 入口与模式反馈

在 Hierarchy 选中带 `UiCanvas` 的根节点，展开 Inspector → `Canvas`。复用 `Render Mode`（`CanvasRenderModePickBtn`）和 `Pixel Perfect`（`CanvasPixelPerfectToggle`）。`Pixel Perfect` 位于模式专属字段及其诊断之后、`Sort Order` 之前。普通 Image、RawImage 子节点从各自的 Canvas 根获得此设置。

| Render Mode | `Pixel Perfect` 行 | 确认后的反馈 |
| --- | --- | --- |
| `Screen Space - Overlay` | 复选框。勾选表示开启，空框表示关闭。 | 确认后复选框立即反映作者值。下一次 Game 共享布局更新同时刷新绘制、硬裁剪与命中。开启使用实际目标像素边界，关闭使用连续几何。 |
| `Screen Space - Camera` | 保留同一复选框及当前值。渲染相机和投影字段按现有顺序显示。 | 预览沿用相机视口内的现有对齐规则。相机失效时仍显示既有绑定诊断，诊断与复选框状态各自更新。 |
| `World Space` | 原行改为只读弱化文字 `Pixel Perfect is not applied in World Space.`，可换行，跳过 Tab。 | 使用连续投影。切回任一屏幕模式时，复选框恢复显示留存值。 |

切换模式只提交一次模式编辑，保留 `pixel_perfect`。点击复选框的方框或标签、或在该行按 `Space`，每次只提交一次布尔编辑。先展开或折叠组件、浏览菜单选项及取消菜单均不产生编辑记录。开关撤销恢复上一作者值，重做重新应用该值。使用现有场景保存、撤销和 Prefab 覆盖入口。

## 2. 360／200 px 布局与键盘

宽度指 Inspector 停靠栏的编辑器逻辑像素，运行时目标像素单独记录。两档复用组件字体、颜色、复选框及焦点环。

| 位置 | 360 px | 200 px |
| --- | --- | --- |
| `Render Mode` | 标签与下拉框同行，完整显示选中值。 | 标签在上，下拉框在下并占满内容宽。空间不足时按词换行并增加控件高度，菜单选项也完整可读。 |
| 模式字段与诊断 | 沿用 Canvas 模式布局。 | 沿用窄栏堆叠布局。诊断和说明换行，控件与文字留在组件内容边界内。 |
| `Pixel Perfect` | 方框与标签同行，整行可点。World Space 同处显示只读说明。 | 方框与标签仍同行。World Space 说明按词换行并随内容增高，`Sort Order` 下移。 |
| `Sort Order` 及后续控制 | 沿用现有 Inspector 排布。 | 控件留在内容区内，通过现有纵向滚动访问。焦点进入视区外字段时滚动至可见。 |

以下顺序从 `Render Mode` 获得焦点起算。折叠的区段、只读说明与诊断均跳过。

| 模式 | Tab 顺序 |
| --- | --- |
| Overlay | `Render Mode` → `Pixel Perfect` → `Sort Order` → 后续 Canvas 可编辑项 → 展开时的 Canvas Scaler 可编辑项。 |
| Camera | `Render Mode` → `Render Camera` → 已显示的相机相关可操作项（按屏幕从上到下）→ `Pixel Perfect` → `Sort Order` → 后续可编辑项。 |
| World | `Render Mode` → `Event Camera` → 已显示的 World Space 可操作项（按屏幕从上到下）→ `Sort Order` → 后续可编辑项。 |

`Shift+Tab` 反向移动。`Enter` 或 `Space` 打开 `Render Mode`，方向键移动选项，`Enter` 确认，`Esc` 取消。关闭菜单时焦点返回 `Render Mode`，包括模式切换使原行消失的情况。若通过撤销、重做或其他入口重建该组件时，原焦点控件消失，将焦点移到 `Render Mode`。复选框聚焦时按 `Space` 切换一次，焦点留在复选框。Game 点击探针独立送到 Game 视口。

## 3. Game 对照步骤

1. 用同一候选启动无头 Editor。按上游 §3 加载 A、B 和 M 夹具。Canvas Scaler 设为 `Scale With Screen Size`，`Ref Resolution` 为 `320×180`，`Match W ↔ H` 为 `0`。保持 `DPI=1`、Game 槽原点 `(0,0)` 且与渲染目标 1:1。关闭 MSAA、后处理和编辑器覆盖层。
2. 分别将 Game 的实际目标设为 `640×360`（2×）与 `480×270`（1.5×）。验收以无头夹具报告的实际目标及槽映射为准。记录同一候选下的 Inspector 控件状态、Game 原始 RGBA、栅格前边界和 Click 事件。Inspector 两档宽度可单独布置，保持上述 Game 参数固定。
3. 在 Overlay 先开启 `Pixel Perfect`。令 M 关闭，核对 Image 边缘和 Image／RawImage 共边（CPS-01／02）。启用 M 核对硬裁剪（CPS-03）。再关闭 `Pixel Perfect`，使用同一输入比较 CPS-04。每次等待下一次共享布局更新再采样，点击按上游坐标送一次按下和释放。例如 M 关闭时，甲 `(61.5,32.5)` 的开启／关闭接收者为 A／B，乙 `(46,25.5)` 为 B／A。
4. 使用同一候选切换模式。Camera 与 World 的画面和 Click 按 CPS-09 与冻结基线逐项比较，World Space 在候选内对留存值 `true` 与 `false` 再做一次对照。使用相同场景配置、出图相机与输入序列。Game 工具栏沿用现有相机 Pixel Perfect 2D 状态，Canvas 开关的作者反馈由 Inspector 复选框提供。

## 4. 验收用例

| 编号 | 操作 | 通过条件 |
| --- | --- | --- |
| CPS-UE-01 | 360 px，依次选中 Canvas 根与普通 Image／RawImage 子节点。对根分别切换三种模式。 | 根上入口、控件标签、选中值、专属字段及开关位置符合 §1–§2，子节点无此开关。 |
| CPS-UE-02 | 200 px，打开模式菜单，切换三种模式，滚动至 `Sort Order`。 | 下拉框堆叠，完整模式名、复选框标签和 World Space 说明可读。焦点环、文字与控件无裁切或覆盖，无横向滚动，`Sort Order` 可达。 |
| CPS-UE-03 | 两档宽度，在每种模式使用 `Tab`／`Shift+Tab`，键盘打开菜单并分别取消、确认，再对屏幕模式复选框按 `Space`。含相机诊断显示与隐藏的状态。 | 顺序符合 §2，说明和诊断不占焦点，菜单关闭时焦点返回模式选择器。取消前后作者值与撤销栈一致。`Space` 仅切换一次，且焦点仍可见。 |
| CPS-UE-04 | Overlay 分别留存开启、关闭两种值，逐一切到 Camera、World，再切回 Overlay。额外测试 Camera 改值后经 World 返回，以及模式切换的撤销／重做。 | Camera 可编辑且保持现有规则，World 显示只读说明并跳过焦点，世界投影及 Click 对两种留存值一致。返回屏幕模式及撤销／重做后显示正确值。Game 满足 CPS-09。 |
| CPS-UE-05 | 按 §3 在两档 Game 目标执行 Overlay 开关与 M 启闭。开关开启时另交换 A/B 绘制先后复测共边。 | CPS-01～04 的像素、目标边及实际 Click 全部符合上游真值。切换开关后的同一布局帧内，绘制、裁剪与输入结果一致。 |
| CPS-UE-06 | Overlay 开启，切到关闭。使用 `Ctrl+Z` 撤销，`Ctrl+Y` 重做。在 M 开启和关闭的独立运行中复测两档 Game 目标。 | 一个开关操作对应一次撤销。复选框依次为开启、关闭、开启、关闭。Game 开启时复现 CPS-01～03，关闭时复现 CPS-04 的对应结果。 |
| CPS-UE-07 | 使用 `Ctrl+S` 分别保存显式开启与关闭的 Overlay，并关闭场景后重开。另保存一个留存 `false` 的 World Space 场景，重开后切回 Overlay。打开新 Canvas 和上游 CPS-06 的旧档样本。 | 显式值、World Space 的隐藏留存值与旧档默认值正确。重开后两档 Game 的区别点击符合 CPS-06，原无 Canvas 旧档重载后仍为零个 Canvas。 |

运行记录包含候选提交与产物指纹、实际命令和退出码、Inspector 宽度、Game 实际目标、逐用例结果。证据保存在 `tmp/docs-artifacts/<执行任务ID>/`，使用同一候选的 Inspector 和 Game 产物。
