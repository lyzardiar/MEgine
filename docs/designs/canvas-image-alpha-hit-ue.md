# Canvas Image 透明像素命中 Inspector UE

适用于 Canvas 对象的 `UI Image` Inspector。采样、命中顺序和归档规则见 [采样与输入契约 §1–4](canvas-image-alpha-hit.md)。

## 布局与控件

在 `Raycast Target` 与 `Clip Children` 之间放置 `Hit Shape`。选择器依次提供 `Rectangle`、`Sprite Alpha`。新建图像及缺字段的旧场景和 Prefab 显示 `Rectangle`。仅当已存模式为 `Sprite Alpha` 时，在选择器下方显示 `Alpha Threshold` 数值框。首次从 `Rectangle` 切到 `Sprite Alpha` 写入 `0.05`，切回 `Rectangle` 清除阈值。再次启用从 `0.05` 开始。显示当前保存值，保留足以往返编辑的精度。

宽度以 Inspector 内容区的逻辑像素计。套用现有 UI Image 属性行、输入边框和焦点样式。

| 项目 | 360 px | 200 px |
| --- | --- | --- |
| 内容区 | 左 18、右 12，净宽 330 px | 左右各 8，净宽 184 px |
| `Hit Shape`、`Alpha Threshold` | 每项一行，高 24 px。左侧标签宽 96 px，间距 8 px，右侧控件填满余宽 | 每项标签在上，间距 2 px，控件下一行填满净宽，高 24 px |
| 选择器菜单 | 两项均完整显示，当前选项及键盘高亮可辨 | 两项各占一行。菜单留在 Inspector 可用区域内，保留完整选项名 |
| 行内反馈 | 在控件下方占满净宽，按需换行 | 在控件下方随净宽换行并撑高内容区，`Clip Children` 随之下移 |

以 260 px 为横排切换点。两个目标宽度均须完整显示标签、当前值、选项和焦点。提示不得与下一行重叠，可以用现有 Inspector 垂直滚动查看。

## 生效状态与反馈

| 条件 | 控件及文案 | 图像指针命中 |
| --- | --- | --- |
| `Raycast Target` 开启，绘制模式为 `Simple`、`Sliced` 或 `Tiled`，已存 `Rectangle` | 可选 `Hit Shape`，收起阈值 | 使用既有矩形规则 |
| 同上，已存 `Sprite Alpha`，源 Alpha 可用 | 选择器和阈值均可编辑 | 仅当源 Alpha `A > 0` 且 `A >= 阈值` 时通过。`0` 仍跳过纯透明，`1` 仅通过完全不透明像素 |
| 同上，已存 `Sprite Alpha`，源 Alpha 不可用 | 控件保持可编辑。阈值下方显示警告 `Sprite alpha unavailable. Image pointer hits pass through.` | 跳过该图像贡献，继续查找下一有效候选 |
| `Raycast Target` 关闭 | 保留并显示已存模式和已设置的阈值。锁定两项，显示 `Raycast Target is off.` | 该图像不贡献命中 |
| `Raycast Target` 开启，绘制模式为 `Filled` | 保留并显示已存模式和已设置的阈值。锁定两项，显示 `Filled uses Rectangle hit testing.` | 采用完整 `RectTransform` 的既有矩形规则，含填充值为 `0` 及未绘制区域 |
| `Raycast Target` 关闭且为 `Filled` | 保持锁定，显示 `Enable Raycast Target and choose a draw mode other than Filled.` | 该图像不贡献命中 |

锁定控件使用只读样式，值仍可读。鼠标无法打开或编辑，Tab 顺序跳过这两项。重新开启 `Raycast Target` 或切回支持的绘制模式后，按当前条件恢复已存设置。Play Mode 沿用只读规则。

空绑定、无效切片及无可读源像素均可触发资源警告。图集页不可用时检查源图回退，源图可读则正常命中并省略警告。仅绑定 RenderTexture 时视为无 Sprite Alpha 来源。可用来源随资源刷新恢复后自动清除警告，保留阈值及撤销深度。矩形和上述两种锁定条件下省略资源警告。警告使用 Inspector 警示色并完整显示文案。图像跳过后，独立控件和下层候选继续按既有顺序参与命中。

## 键盘、提交与存档

- Tab 顺序沿用现有 Inspector，依次经过 `Raycast Target`、`Hit Shape`、可用的 `Alpha Threshold` 与 `Clip Children`。Shift+Tab 反向移动。进入可编辑项时显示焦点描边，必要时滚动到控件。Enter／Space 打开 `Hit Shape`，方向键移动选项，Enter／Space 确认，Esc 关闭并保留原选项。确认 `Sprite Alpha` 后可用 Tab 到达数值框。
- 单击数值框或聚焦后按 Enter 进入文本编辑。Enter 提交，Esc 还原已提交值。未确认的草稿在焦点移走或切换对象时丢弃。运行时命中继续使用最近一次已提交的值。
- 接受有限数且满足 `0 <= 值 <= 1`，含两端。`-0` 规范化为 `0`。空值、非数字、`NaN`、无穷和越界值均拒绝。无效草稿显示错误边框，按 Enter 后保留草稿和焦点，并在数值框下方显示 `Enter a finite number from 0 to 1.`。可以继续编辑或按 Esc 还原。错误与资源警告同时出现时，先显示范围错误，再显示资源警告。
- 每次改变模式或提交不同合法值各新增一条场景撤销记录。重选当前模式、提交同值、取消及拒绝输入均为零条。撤销和重做同时恢复模式、数值框可见性与已存值。`Raycast Target` 和绘制模式继续各自提交，锁定期间保留阈值。
- Prefab 实例将 `ui_image.alpha_hit_threshold` 整体作为一项覆盖。还原覆盖读取模板原有的 `None` 或具体阈值。保存重开场景或 Prefab 后，按已存的可选值和当前绘制状态重建面板。Cook 往返保留该值。只读状态、资源警告和非法草稿均由当前状态生成。

## 验收用例

| 编号 | 操作 | 通过条件 |
| --- | --- | --- |
| AH-UE-01 | 将 Inspector 分别设为 360 px 和 200 px。打开缺字段旧场景，再检查新建 `UI Image`。用覆盖在 `Under` 上方的 `Top` 复核矩形场景 | 均显示 `Rectangle`，阈值收起。展开菜单时两个选项与键盘高亮完整可见。`Top` 在 AH-01 的五个点命中 |
| AH-UE-02 | 在两个宽度用键盘打开选择器，选择 `Sprite Alpha`。Tab 到阈值，Shift+Tab 返回，再进入阈值编辑 | 显示 `0.05`。切换增加 1 条撤销记录。360 px 为横排，200 px 为上下排列。活动项有可见焦点，文本完整 |
| AH-UE-03 | 200 px 输入 `0.5` 后按 Enter，再重交 `0.5`。输入 `0.75` 后按 Esc。分别提交空值、`abc`、`NaN`、`inf`、`-0.1`、`1.00000001`。再提交 `1`、`-0` | `0.5` 增加 1 条记录。重交、取消及每次拒绝均为 0 条。拒绝时保留 `0.5`，提示可读且焦点留在框内。`1` 和 `-0` 均可提交，后者显示 `0`。阈值端点命中符合 AH-01 |
| AH-UE-04 | `Sprite Alpha` 阈值设为 `0.4`。分别关闭 `Raycast Target`、切到 `Filled`、同时触发两条件，再恢复 `Simple` 和 Target。用 AH-10 复核填充值 `0` 和未绘区 | 锁定时模式和值仍可读，点击或 Tab 无法编辑，显示对应说明。关闭 Target 时 `Top` 图像无命中，单独 `Filled` 时 `Top` 按完整矩形命中，恢复后仍为 `0.4` 并重新进行 Alpha 判定 |
| AH-UE-05 | 在两个宽度分别模拟空绑定、坏切片、图集页缺失但源图可用、图集和源图均缺失，再恢复源。对缺失状态完整点击 `Top` 与 `Under` 重叠处 | 确认缺失时提示完整，`Under` 得到一次新点击。源图回退可用时无警告。恢复后警告自动清除，阈值和撤销深度保持。按 AH-02、AH-09 确认恢复后的命中 |
| AH-UE-06 | 从 `Rectangle` 切到 `Sprite Alpha`，将 `0.05` 改为 `0.4`，切回 `Rectangle`。逐步撤销和重做。对 Prefab 实例重复覆盖与还原 | 逐步还原 `None → 0.05 → 0.4 → None` 的各状态，每步恰好对应一次操作。还原覆盖后匹配模板，撤销还原后恢复实例的值 |
| AH-UE-07 | 分别保存 `Rectangle` 场景、阈值 `0.4` 的场景和处于锁定状态的 `Sprite Alpha` Prefab 实例，关闭后重开。按 AH-07 做 Cook 读取与双端回放 | 重开后 `None`、具体值和覆盖均保真。锁定状态依当前条件重新显示，解锁读回原阈值。Cook 后按同一值执行命中 |

作者操作使用 QA 提供的 Windows x64 Release Editor 候选，双端回放使用同一批次的 Editor 和 Player。现有 `--verify-canvas-image-alpha-hit-authoring` 可复用 200 px 作者探针及 `--canvas-image-alpha-hit-capture` 离屏取证。360 px 布局、作者探针尚未覆盖的交互及新增 AH-08～10 按集成候选补验。记录候选提交和指纹，并将报告与抓帧写入 `tmp/docs-artifacts/canvas-image-alpha-hit/`。
