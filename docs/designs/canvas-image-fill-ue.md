# Canvas 图像条形与径向填充（UiImage.fill）Inspector 字段与预览 UE 规范

- **任务编号**：`task_452674b5`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[canvas-image-fill.md](canvas-image-fill.md)（`task_f49e15e3`，提交基线 `dc9a434`）
- **关联界面与管线基线**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [animation-clip-events-ue.md](animation-clip-events-ue.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md)
- **源码衔接锚点**：[inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [inspector_2d_actions.rs](../../crates/me-editor/src/inspector_2d_actions.rs) · [inspector_canvas_group.rs](../../crates/me-editor/src/inspector_canvas_group.rs) · [inspector_canvas_group_actions.rs](../../crates/me-editor/src/inspector_canvas_group_actions.rs) · [canvas_binding_ui.rs](../../crates/me-editor/src/canvas_binding_ui.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)

---

## 0. 视觉令牌、架构门禁切分与自绘／视口隔离铁律

### 0.1 模块拆分与高水位文件零净增门禁

当前 `crates/me-editor/src/inspector_2d.rs`（`529` 行）与 `inspector_2d_actions.rs`（`568` 行）已接近 `600` 行软上限，且仓库高水位文件 `controls.rs`（`999` 行）、`scene_ops.rs`（`803` 行）、`transaction.rs`（`803` 行）、`textures.rs`（`870` 行）与 `ordered_quad.wgsl`（`135` 行）**严禁净增代码行**。编辑器侧按表 0-1 独立拆分子模块：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_image_fill.rs`（新增） | `<= 180` 行 | 在既有 `Fold_UiImage` 内渲染 `Fill Method`、`Fill Origin`、`Fill Amount`（`[0.0, 1.0]` 滑条＋等宽数值框）、`Clockwise` 动态行、`< 260 px` 双行折叠布局与 `Scene · 2D` 选中态轻量切边参考线。 |
| `crates/me-editor/src/inspector_image_fill_actions.rs`（新增） | `<= 220` 行 | 独立将 `UiImgDrawModePickBtn` 扩展为 4 项（保持世界 `SpriteDrawModePickBtn` 3 项不变），处理方法／起点联动钳制、滑条连续拖拽零入栈预览、取消回滚、松手单事务 `CanvasComponentEdit::Image` 提交与数值框校验。 |
| `crates/me-editor/src/headless_canvas/image_fill.rs`（新增） | `<= 380` 行 | 承载 `--nographics --verify-canvas-image-fill <out>` 下的字段显隐、滑条单事务合并、`Play -> Stop` 回滚、`200 px` 窄栏盒模型、缺图棋盘格裁剪及双端像素／点击对账。 |

### 0.2 控件与预览视觉色彩令牌

| 控件／预览图元 | 色彩令牌／样式规格 | 适用场景 |
| :--- | :--- | :--- |
| `Fill Amount` 滑条轨道／填充／手柄 | 轨道 `pk::INPUT_BORDER`（高 `4 px`, `corner_radius: 0.0`）；填充 `pk::PINK`（高 `4 px`, `corner_radius: 0.0`）；手柄 `pk::HI`（`12 × 12 px`） | 与 `CanvasGroup` 的 `Alpha` 滑条保持完全一致的视觉语法与热区尺寸（总高 `18 px`）。 |
| `Fill Amount` 数值框 | `FontKind::Mono` `12.0 px`，固定两位小数格式化（如 `0.00`, `0.25`, `1.00`）；聚焦框 `pk::PINK`，非法输入框 `pk::ERR` `#F04D58` | 支持精确输入八分位／百分位进度（如 `0.375` 输入态完整显示原始有效数字，非编辑态紧凑显示）。 |
| Prefab 子字段覆盖指示 | 左侧 `2 px` 宽 `pk::IC_CANVAS` `#38BDF8` 竖条 + 标签加亮 `pk::HI` | 独立标识 `"ui_image.fill.{method, origin, amount, clockwise}"` 单项覆盖。 |
| `Scene · 2D` 选中态参考线 | `scene_view::fill_guide`：`1.0 px` `#38BDF8BF` 起始射线 + `#FFFFFFBF` 扫掠前锋虚线（`corner_radius: 0.0`） | 仅在 `Scene · 2D` 选中 `Filled` 节点且 `0.0 < amount < 1.0`、非 `Play` 态时叠加，直观标示扇心、起点与转向。 |
| 源图／子切片缺失图案（`MissingSprite`） | 基于整幅 `base_rect` 锚定的 `8 × 8` 洋红 `#FF00FF`／暗紫棋盘格 + `UiImgSpritePickBtn` 红框 `pk::ERR` | 随当前填充进度与角度原位裁剪（不挤压棋盘格纹素），同步暴露资产断链与填充几何。 |

### 0.3 自绘 UI 与双视口隔离三条强制铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：滑条内部 `Track`、`Fill`、`Handle` 及拾取按钮／复选框子文本节点 ID 必须带 `"::"`（如 `"UiImgFillAmountSlider::Handle"`），确保点击和拖拽准确命中父级滑条或按钮。
2. **细轨道与辅助切线显式 `corner_radius: 0.0`**：滑条 `4 px` 轨道段、填充段、Prefab `2 px` 覆盖竖条及 `Scene · 2D` `1 px` 辅助切线必须显式设置 `corner_radius: 0.0`。
3. **`Game` 视口与 `me-player` 绝对纯净铁律**：`Scene · 2D` 选框手柄与 `scene_view::fill_guide` 切线参考线仅在 `view_id == 0` 绘制，**严禁进入 `Game`（`view_id == 2`）、离屏 `RenderTexture` 或 `me-player`**，确保双端输出像素差 `<= 1 / 255`。

---

## 1. `Fold_UiImage` 字段显隐切换与正常／`200 px` 窄栏布局

### 1.1 四种 `Draw Mode` 动态字段显隐矩阵

复用现有 `Fold_UiImage` 面板。2D 世界 `SpriteRenderer` 的 `SpriteDrawModePickBtn` 严格维持 `Simple / Sliced / Tiled` 三项不暴露 `Filled`；Canvas `UiImage` 的 `UiImgDrawModePickBtn` 扩展为 **`Simple`（0）、`Sliced`（1）、`Tiled`（2）、`Filled`（3）** 四项，各行显隐与数据保留规则见表 1-1：

| 面板行顺序与标签 | 固定控件 ID | `Simple` | `Sliced` / `Tiled` | `Filled`（条形：`Horizontal` / `Vertical`） | `Filled`（径向：`Radial 90 / 180 / 360`） |
| :--- | :--- | :---: | :---: | :---: | :---: |
| 1. `Source Image` + `[Locate]` | `UiImgSpritePickBtn`<br/>`UiImgPingAssetBtn` | 显示 | 显示 | 显示 | 显示 |
| 2. `Draw Mode` | `UiImgDrawModePickBtn` | 显示 | 显示 | 显示 | 显示 |
| 3. `Fill Method` | `UiImgFillMethodPickBtn` | 隐藏（保留 `fill`） | 隐藏（保留 `fill`） | **显示** | **显示** |
| 4. `Fill Origin` | `UiImgFillOriginPickBtn` | 隐藏 | 隐藏 | **显示**（2 项起点） | **显示**（4 项起点） |
| 5. `Fill Amount` | `UiImgFillAmountSlider` +<br/>`CanvasEdit_UiImgFillAmount` | 隐藏 | 隐藏 | **显示**（`[0.0, 1.0]`） | **显示**（`[0.0, 1.0]`） |
| 6. `Clockwise` | `UiImgFillClockwiseToggle` | 隐藏 | 隐藏 | **隐藏**（原布尔值无损保留） | **显示** |
| 7. `Color` | `OpenColor_UiImage` | 显示 | 显示 | 显示 | 显示 |
| 8. `Corner Radius` | `CanvasEdit_UiImageRadius` | **显示** | 隐藏（保留原值） | **隐藏**（保留原值，GPU 强制传 `0.0`） | **隐藏**（保留原值，GPU 强制传 `0.0`） |
| 9. `Preserve Aspect` | `UiImgPreserveAspectToggle` | 有源图时**显示** | 隐藏 | 有源图时**显示** | 有源图时**显示** |
| 10. `Raycast Target` | `UiImgRaycastToggle` | 显示 | 显示 | 显示 | 显示 |
| 11. `Clip Children` | `UiImgClipToggle` | 显示 | 显示 | 显示（按整框 `RectTransform` 裁剪） | 显示（按整框 `RectTransform` 裁剪） |

### 1.2 `Fill Method` 与 `Fill Origin` 编码切换及上界钳制规则

`UiImgFillOriginPickBtn` 的下拉项严格随当前 `ImageFillMethod` 动态生成（注意 `Radial 180` 与 `Radial 360` 中下标 `1` 与 `3` 顺序不同，100% 对齐 Unity uGUI）：

| `UiImgFillMethodPickBtn` 选项 | 枚举值 | `UiImgFillOriginPickBtn` 展开项（`CanvasPick_UiImgFillOriginPickBtn_{0..k}`） | `Clockwise` 行状态 |
| :--- | :---: | :--- | :--- |
| `Horizontal` | `0` | `0: Left` · `1: Right` | 隐藏（内存保留 `fill.clockwise`） |
| `Vertical` | `1` | `0: Bottom` · `1: Top` | 隐藏（内存保留 `fill.clockwise`） |
| `Radial 90` | `2` | `0: Bottom Left` · `1: Top Left` · `2: Top Right` · `3: Bottom Right` | 显示（默认 `true` 屏幕顺时针） |
| `Radial 180` | `3` | `0: Bottom` · `1: Left` · `2: Top` · `3: Right` | 显示 |
| `Radial 360`（默认） | `4` | `0: Bottom` · `1: Right` · `2: Top` · `3: Left` | 显示 |

- **跨方法切换 `origin` 单事务钳制契律**：当用户从 4 起点径向方法切换至 2 起点条形方法（例如 `Radial 360` 下 `origin = 3 [Left]` 切为 `Horizontal`）时，动作处理器在同一笔 `TransactionBatch` 内立即调用 `origin = origin.min(method.origin_count() - 1)` 将 `origin` 钳制为 `1 [Right]`（**严禁使用 `% 2` 取模**）；此时按一次 `Ctrl+Z` 同时无损还原 `Radial 360` 与原 `origin = 3 [Left]`。
- **旧档零增量与跨模式无损切换**：将 `Filled` 节点临时切回 `Simple / Sliced / Tiled` 时不清空 `image.fill`（再切回 `Filled` 即刻恢复原进度与起点）；所有未改过默认 `fill` 的普通 `UiImage` 在保存 `.mscene.ron` 时保持 **`0` 新增行**。

### 1.3 正常宽栏与 `200 px` 极窄栏双态布局图例

复用 `canvas_binding_ui::property_row` 与 `inspector_canvas_group::alpha_row` 的 `width < 260.0 px` 响应式折行规则，覆盖 `1600 × 900`、`1024 × 720` 及 `880 × 640`（`200 px` 逻辑宽 Inspector）：

```text
【正常宽栏（iw >= 260 px）】
▾ 🖼 UI Image (Fold_UiImage)
  Source Image            [ quad_gauge.png / Gauge #1        ▾ ] [Locate]
  Draw Mode               [ Filled                           ▾ ]
  Fill Method             [ Radial 360                       ▾ ]
  Fill Origin             [ Top                              ▾ ]
  Fill Amount             [━━━━━━━●━━━━━━━━━━━━━━] [ 0.38 ]
  Clockwise               [✓]
  Color                   [ ■ rgba(255, 255, 255, 255)         ]
  Preserve Aspect         [✓]
  Raycast Target          [✓]
  Clip Children           [ ]

【极限窄栏（200 <= iw < 260 px，如 880×640 下 200 px Inspector）】
▾ 🖼 UI Image (Fold_UiImage)
  Source Image
  [ quad_gauge… / Gauge #1 ▾ ]
  [ Locate ]
  Draw Mode
  [ Filled                 ▾ ]
  Fill Method
  [ Radial 360             ▾ ]
  Fill Origin
  [ Top                    ▾ ]
  Fill Amount         [ 0.38 ]    <-- 上行：左标题 + 右侧 64 px 等宽数值框
  [━━━━━━━●━━━━━━━━━━━━━━━━━━]    <-- 下行：独立全宽 18 px 高滑条，零重叠!
  [✓] Clockwise
  Color           [ ■        ]
  [✓] Preserve Aspect
  [✓] Raycast Target
  [ ] Clip Children
```

- **极窄栏硬几何约束**：在 `iw = 200 px` 下，所有下拉拾取框、`[Locate]`、`CanvasEdit_UiImgFillAmount`（宽 `64 px`）、全宽 `UiImgFillAmountSlider`（宽 `>= 168 px`）及复选框均满足可交互热区 `width >= 20 px, height >= 20 px`，零横向越界裁切、零控件交叠。

---

## 2. 数值输入、滑条连续预览、键盘操作与撤销／Prefab 契约

### 2.1 `Fill Amount` 滑条拖拽单事务合并与取消回滚

| 交互阶段 | 状态与预览行为 | `TransactionLog` 与脏标契约 |
| :--- | :--- | :--- |
| **`PointerDown` 按下滑条** | 命中 `UiImgFillAmountSlider` 时捕获拖拽会话，锁存当前实体完整 `UiImage` 快照 `before`，并立即按点击位置更新首帧预览。 | `0` 入栈，`scene_dirty` 不变。 |
| **`PointerMove` 连续拖动** | 计算归一化进度 `raw = ((cursor_x - track_x - 6.0) / (track_w - 12.0)).clamp(0.0, 1.0)`（按住 **`Shift`** 时按 `0.05` 即 `5%` 步进量化吸附，便于精准定位 `0.25 / 0.50 / 0.75`）；直接写回 `World` 驱动 `Scene` 与 `Game` 视口 **`0` 帧延迟**同步裁剪。 | **`0` 入栈**（严禁每移动帧生成历史记录），不提前改写 `scene_dirty`。 |
| **中途取消（`Esc` / 失焦 / 切选 / 进 `Play`）** | 拖拽中途按下 **`Escape`**、触发 **`Ctrl+Z`**、窗口失焦 `handle_window_focus_lost`、切换选中实体或点击 `Play` 时，立即将 `before` 快照写回 `World` 并释放捕获。 | **`0` 条新增事务**，`scene_dirty` 100% 保持拖拽前原值。 |
| **`PointerUp` 松开左键提交** | 若末态 `amount.to_bits() != before.fill.amount.to_bits()`，先将 `World` 还原为 `before`，再调用 `edit_components` 提交 **唯一 `1` 条 `TransactionBatch`**（标签 `"Edit UI Image Fill"`，Play 模式下仅保留运行期预览不入编辑撤销栈）。 | 精确新增 `1` 条事务；单次 `Ctrl+Z` 一步退回拖拽前初值，单次 `Ctrl+Y` 一步重做至松手末值。 |

### 2.2 数值输入框校验与时间轴驱动提示

1. **草稿输入与边界钳制**：点击 `CanvasEdit_UiImgFillAmount` 进入 `FocusedInput::InspectorCanvas`（默认全选原值，显示完整有效精度如 `0.9375`）：
   - 输入任意有限浮点数（含 `< 0` 或 `> 1`）：按 `Enter` 或点击外部失焦时经 `normalize_fill_amount` 归一化至 `[+0.0, 1.0]`（`-0.0` 规范为 `+0.0`），值变化时提交 `1` 条事务；
   - 输入非有限或非数字文本（空串、字母、`NaN`、`Inf`）：输入框实时描红框 `pk::ERR`（`#F04D58`）；按 `Enter` 保持焦点并在紧下方展示红字 `UiImgFillAmountError`：`"Enter a finite number between 0 and 1"`；按 `Esc` 或失焦则回退为原合法值且 **`0` 事务**。
2. **`AnimationClip2D` 轨道预览反馈**：当选中实体在 2D 时间轴预览中被 `TrackKind2D::ImageFillAmount` 轨道驱动时，面板顶部显示既有青色 `● Driven by Timeline Preview` 横幅，滑条随播放头实时滑动，退出预览时由 `AnimationChannel2D` 精确还原作者态初始 `fill.amount`。

### 2.3 键盘无障碍操作流与全局单键屏蔽

| 按键 | 焦点位于 `Fold_UiImage` 控件环 | 焦点位于 `UiImgFillAmountSlider` | 焦点位于 `CanvasEdit_UiImgFillAmount` |
| :--- | :--- | :--- | :--- |
| `Tab` / `Shift+Tab` | 按视觉顺序遍历显隐激活控件（隐藏的 `Corner Radius` 或 `Clockwise` 自动跳过） | 移向数值输入框 / 移回 `Fill Origin` | 提交合法草稿并移向下一控件 |
| `ArrowLeft` / `ArrowRight` | — | 步进调整 `-0.01` / `+0.01`（配 **`Shift`** 为 `-0.10` / `+0.10`），每次提交合并或单步事务 | 移动文本插入光标 |
| `Home` / `End` | — | 直接置为 `0.00` / `1.00`（`1` 条事务） | 光标移至首／尾 |
| `Enter` / `Space` | 打开下拉弹层或切换复选框（`Clockwise`、`Preserve Aspect` 等） | — | 校验并提交 `1` 条事务 |
| `Escape` | 关闭已打开的下拉弹层 | 若在拖拽中则取消回滚至 `before` | 放弃草稿还原原值（`0` 事务） |
| `Q / W / E / R / T / F / Delete` | 正常视口快捷键 | 屏蔽 `Delete` 误删实体 | **完全作为文本输入／退格处理**，严禁触发工具切换或删除实体 |

### 2.4 Prefab 四子键正交覆盖与 `Play / Stop` 恢复

- **四子键细粒度覆盖**：Prefab 系统独立对比 `"ui_image.fill.method"`、`"ui_image.fill.origin"`、`"ui_image.fill.amount"` 与 `"ui_image.fill.clockwise"`。实例仅修改 `Fill Amount`（如设为 `0.35`）时，仅 `Fill Amount` 行显示左侧蓝色覆盖竖条，此时修改源 `.prefab.ron` 的 `Fill Method` 会自动同步至该实例；右键覆盖行或点组件菜单支持单字段 `Revert Fill Amount to Prefab` 与整组件还原（各记 `1` 条事务）。
- **`Play / Stop` 确定性回滚**：`Play` 期间由 QuickJS `setImageFillAmount` / `setImageFill`、动画片段或临时滑条拨动产生的全部改动，在点击 `Stop` 后从 `EditWorldBackup` 100% 逐位还原（含 `scene_dirty` 与撤销重做栈）。

---

## 3. `Scene` 与 `Game` 预览、点击热区解耦及图像失效反馈

### 3.1 双视口几何预览一致性与 `0%` 全空可编辑保证

1. **三模式画布与非正方形精确映射**：无论节点位于 `ScreenSpaceOverlay`、`ScreenSpaceCamera`、`WorldSpace` 还是 `UiDropdown` 弹出项，`Scene` 与 `Game` 视口均严格按 **`raw_rect -> contain_aspect(preserve_aspect) -> snap_rect(pixel_perfect) -> [0, 1]^2 凸分解`** 顺序渲染：
   - 条形模式原位裁剪 UV（纹理绝不随进度压缩变形，运动前锋边不二次像素取整防抖动）；
   - 非正方形矩形（如 `240 × 80`）在 `Radial 90 (50%)` 下严格沿物理对角线二等分，在 `Radial 360 (25% / 50% / 75%)` 下严格穿过四边物理中点；
   - 未填充区域 100% 透明，`amount <= 1e-6` 时发射 `0` 个 GPU 图元。
2. **`Scene · 2D` 全空节点框选与切边辅助**：当 `amount == 0.0` 视觉全透明时，`Scene · 2D` 在选中或悬停该节点时照常绘制完整 `RectTransform` 橙／青色边界框与锚点手柄，保证全空技能冷却层随时可点选与调整尺寸。
3. **点击命中与祖先／自身裁剪提示**：
   - **热区解耦**：指针点击命中仅取决于完整 `RectTransform`、`raycast_target`、`CanvasGroup` 与祖先遮罩链，**与 `fill.amount` 及未扫透明扇区完全无关**（当 `raycast_target == true && amount < 1.0` 时，未扫透明区同样拦截点击；若需纯视觉冷却进度条不挡点击，关闭 `Raycast Target` 即可）。
   - **自身 `Clip Children` 提示**：当 `Filled` 节点同时开启 `Clip Children` 时，在 `Clip Children` 行下展示次级灰字 `UiImgFilledClipHint`：`"Clips descendants to full RectTransform bounds (independent of Fill Amount)"`。

### 3.2 源图／子切片失效反馈与图集四态零渗色预览

| 纹理绑定状态 | Inspector `Source Image` 行反馈 | `Scene` 与 `Game` 视口填充预览表现 |
| :--- | :--- | :--- |
| **1. `None (Solid Quad)`（纯色无贴图）** | 正常显示 `None (Solid Quad)`（隐藏 `Preserve Aspect`） | 按纯色 `Color` 正常执行全部五种条形与径向裁剪（GPU 强制 `corner_radius = 0.0`，切边平直锐利）。 |
| **2. 有效整图或带九宫 `border` 子切片** | 正常显示 `<name>` 或 `<name> / <slice> #<id>` | 在 `Filled` 下**自动忽略子切片九宫 `border`**（不报 `InvalidBorder`），按子切片像素框线性映射 UV；散图、图集 `pad=2`、重排 `pad=8` 与删页 `SourceFallback` 四态切换零邻图洋红渗色（通道差 `<= 1/255`）。 |
| **3. 源图文件缺失或损坏** | 描红框 `pk::ERR` `✖ Missing (<filename>)` | **原位裁剪缺图棋盘格**：在已填充的条形子框或径向凸扇片内渲染 `8 × 8` 洋红／暗紫棋盘格（未填充区保持透明，棋盘格纹素锚定整幅 `base_rect` 绝不随进度挤压）；**严禁抹除原作者引用或 `fill` 字段**，`Ctrl+Z` 或补回文件当帧恢复。 |
| **4. 源图存活但 `sprite_slice_id` 缺失** | 描红框 `pk::ERR` `✖ Missing Slice #<id> (<filename>)` | **严禁静默回退至整图 `#0`**！视口同样按当前 `fill` 几何原位裁剪洋红缺图棋盘格；恢复 `.meta` 切片或重选合法切片后当帧恢复正常贴图。 |

---

## 4. 可复现条形、径向与缺图走查步骤及 `CIFU-01 ~ CIFU-12` 清单

### 4.1 映射验收矩阵与像素／点击真值的 7 步可复现走查

以下走查直接复用上游规格 [canvas-image-fill.md](canvas-image-fill.md) §4.1–§4.4 的原创夹具 `assets/canvas-image-fill/scenes/canvas_image_fill_matrix.mscene.ron`（`1280 × 720`，清屏背景 `#111827 [17, 24, 39, 255]`）：

1. **步骤 1 — 字段动态显隐、跨方法 `origin` 钳制与单步撤销**：
   - 选中 `P04_Rad360_100_CW`，将 `Draw Mode` 依次切为 `Simple -> Sliced -> Filled`：核验 `Corner Radius` 仅在 `Simple` 出现，`Fill Method / Origin / Amount` 仅在 `Filled` 出现；
   - 在 `Radial 360` 下选 `Fill Origin = Left (3)` 并取消勾选 `Clockwise`（设为 `false`），随后将 `Fill Method` 切为 `Horizontal`：核验 `Clockwise` 隐藏且 `Fill Origin` 同事务自动钳制显示为 **`Right (1)`**；按 **`Ctrl+Z`** 一步同时恢复 `Radial 360`、`Origin = Left (3)` 与勾选框 `Clockwise = false`；再次切 `Horizontal` 后切回 `Radial 180`，核验隐藏期间保留的 `Clockwise = false` 原样恢复。
2. **步骤 2 — `Fill Amount` 滑条连续预览、`Esc` 取消、数值校验与单事务合并**：
   - 按住 `UiImgFillAmountSlider` 连续拖动 `1.00 -> 0.50 -> 0.25`（配合 `Shift` 验证 `5%` 吸附），确认 `Scene` 与 `Game` 画面实时同步裁剪，松手前按 **`Esc`** 验证立即弹回 `1.00` 且 `scene_dirty` 未变、撤销栈新增 `0` 条；
   - 再次拖至 `0.25` 松开左键：验证撤销栈**精确仅增 `1` 条**，按 `Ctrl+Z` 回到 `1.00`、按 `Ctrl+Y` 回到 `0.25`；点击 `CanvasEdit_UiImgFillAmount` 输入 `abc` 验证红框报错，输入 `-2` 按 `Enter` 验证归一化为 `0.00`。
3. **步骤 3 — 条形四向填充与子切片九宫 `border` 忽略走查**：
   - 对照检视水平与垂直条形面板：`P06_Horiz_Right_050`（右半绿／蓝可见，左半 `(816, 56)` 为背景 `[17, 24, 39, 255]`）、`P11_Horiz_Left_050`（左半红／黄可见）、`P07_Vert_Top_050`（上半红／绿可见）、`P12_Vert_Bottom_050`（下半黄／蓝可见，证伪 Top-Down `v` 轴颠倒）；
   - 选中 `P14_SliceBorder_Filled`（绑定 `quad_gauge.png` `slice_id = 2`，含非对称九宫 `border = (20, 4, 4, 20)`，`Horizontal Left 0.9375`）：核验无任何九宫告警，且采样点 **`(1096, 200)` 精确为红 `[239, 68, 68, 255] ± 2`**、`(1116, 200)` 为绿、`(1132, 200)` 为背景。
4. **步骤 4 — 径向 `90 / 180 / 360`、非正方形 `3:1` 对角线与多级遮罩走查**：
   - 核查 `P01`（`0%` 全空背景）、`P02`（`25% CW` 仅右上绿）、`P03`（`50% CW` 右半绿＋蓝无缝拼接）、`P05`（`25% CCW` 仅左上红）与 `P13`（`Radial 180 Bottom 50% CW` 左半红＋黄）；
   - 重点核查 `240 × 80`（`3:1`）非正方形面板：`P09_NonSq_Rad360_025` 精确停在右中线 `y = 224`（`(256, 220)` 绿、`(256, 228)` 背景）；`P10_NonSq_Rad90_050` 严格沿物理对角线切分——**`(420, 222)` 为绿 `[34, 197, 94, 255] ± 2` 且 `(396, 226)` 为背景 `[17, 24, 39, 255] ± 2`**；
   - 核查 `M01_RectMask_TopHalf` 与 `M02_ClipChildren_LeftHalf` 掩膜外区域全部硬裁为背景色。
5. **步骤 5 — 图集 `S0..S3` 四态零溢色与 10 步点击热区回放走查**：
   - 在散图 `S0`、图集 `padding=2`（`S1`）、重排 `padding=8`（`S2`）及删 `.mcook` 页 `SourceFallback`（`S3`）四态下核查 `P08_AtlasDiag_Bleed`（`Radial 360 Top 0.375` `135°` 斜切）：紧邻 `neighbor_magenta.png` 的边缘像素零洋红渗色，四态全屏 `max_diff <= 1`；
   - 执行 `fill_click_events.ron` 10 步点击：验证 `0%` 全空按钮 `Btn_ZeroFill_Cooldown` 中心与四角 5 次点击全部生效、`Overlay_Mask_NoRaycast` 2 次穿透命中底层按钮、`Overlay_Mask_Blocker` 未扫空扇区点击被确定性拦截（底层计数 `0`）。
6. **步骤 6 — 源图与子切片失效（缺图棋盘格裁剪）及自愈走查**：
   - 在沙箱副本中移除 `quad_gauge.png.meta` 的 `slice_id = 2`（或临时移走 `quad_gauge.png`）：
     - 选中 `P14`（或 `P03`），验证 `UiImgSpritePickBtn` 变红框 `✖ Missing Slice #2 (quad_gauge.png)`（绝不静默跳回 `#0`）；
     - 验证视口内 `P03` 右半 `50%` 扇区精准渲染原位未挤压的 `8 × 8` 洋红／暗紫缺图棋盘格，左半 `50%` 仍为透明背景 `#111827`；
     - 还原 `.meta`／源文件（或撤销改绑）后，同帧恢复四象限正常色彩且 `fill` 参数零丢失。
7. **步骤 7 — `880 × 640`（`200 px` 极窄栏）与键盘焦点屏蔽走查**：
   - 在 `1600×900`、`1024×720` 与 `880×640`（将右侧 Inspector 收窄至 `200 px`）三档窗口下检查 `Fold_UiImage`：`< 260 px` 时 `Fill Amount` 自动折为双行，全部可交互节点 `width >= 20 px, height >= 20 px`、零横向裁切、零重叠；聚焦 `CanvasEdit_UiImgFillAmount` 输入或按 `Backspace / Delete / W / E / R` 时严禁触发场景工具切换或删除实体。

### 4.2 标准无窗口复现命令与临时产物零残留契约

所有验证输出统一置于临时沙盒并在 `finally` 中递归销毁（**严禁向 `docs/` 写入任何截图、日志或 JSON；调用读图工具抽检 PNG 前必须先缩放压缩至长边 `<= 1024 px` 且体积 `<= 250 KB`，单轮最多读取 2 张**）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$base = Join-Path $PWD 'tmp/docs-artifacts/testing-batches/canvas-image-fill'
$stage = Join-Path $base ("run-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-base -p me-gpu -p me-anim -p me-scene -p me-script -p me-ui-bridge -p me-editor -- fill
    if ($LASTEXITCODE -ne 0) { throw "image_fill unit tests failed" }

    cargo build --locked --release -p me-cli -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) 执行 Editor 无窗口全链路走查：覆盖 CIFU-01..CIFU-12（含字段切换、origin 钳制、
    #    滑条 Esc 取消与单事务合并、Play->Stop 回滚、缺图棋盘格裁剪、200px 窄栏盒模型与双端 <=1/255 对账）
    & .\target\release\me-editor.exe --nographics --verify-canvas-image-fill "$stage/editor" `
        2>&1 | Tee-Object -FilePath "$base/latest-editor-verify.log"
    if ($LASTEXITCODE -ne 0) { throw "verify-canvas-image-fill failed ($LASTEXITCODE)" }

    # 2) 执行独立 me-player S0..S3 四态图集对账与 10 步指针点击脚本验证
    $proj = "$stage/editor/project"
    $scene = 'assets/canvas-image-fill/scenes/canvas_image_fill_matrix.mscene.ron'
    $events = Join-Path $proj 'assets/canvas-image-fill/repros/fill_click_events.ron'
    & .\target\release\me-player.exe --project $proj --scene $scene --width 1280 --height 720 `
        --canvas-event-script $events --headless-capture "$stage/s1-player.png" `
        2>&1 | Tee-Object -FilePath "$base/latest-player-click.log"
    if ($LASTEXITCODE -ne 0) { throw "me-player click replay failed ($LASTEXITCODE)" }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

- **离屏与独立桌面会话边界（`DESK-*`）**：`--nographics` 完整覆盖字段动态显隐、滑条取消／单事务撤销、`200 px` 窄栏几何、缺图棋盘格裁剪、`S0..S3` 四态 60 点 RGBA 真值及 10 步点击命中回放；真实鼠标按住 `Shift` `5%` 吸附连续拖动滑条的阻尼手感与跨窗口 `Alt+Tab` 失焦取消拖拽归入 `docs/testing-batches.md` 独立非前台 Windows 桌面会话统一补验。

### 4.3 实现后界面走查逐项验收清单（`CIFU-01 ~ CIFU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`CIFU-01`** | **架构门禁与高水位零净增** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`（`controls.rs`、`scene_ops.rs`、`transaction.rs`、`textures.rs`、`ordered_quad.wgsl` 零净增行，新增模块单文件 `<= 220` 行）。 |
| **`CIFU-02`** | **模式隔离与动态显隐矩阵** | `SpriteRenderer` 保持 3 项不暴露 `Filled`；`UiImage` 在 `Filled` 下准确显示 `Fill Method / Origin / Amount`，`Clockwise` 仅在三类径向方法显示（隐藏期保留原值），`Corner Radius` 仅在 `Simple` 显示，`Preserve Aspect` 在有源图的 `Simple / Filled` 显示。 |
| **`CIFU-03`** | **`Origin` 序列与跨方法钳制撤销** | 五种方法的 `Fill Origin` 文案与编码严格对齐 Unity uGUI（含 `Radial 180` vs `Radial 360` 顺序差异）；从径向 `origin = 2/3` 切至条形同事务钳制为 `1`，单次 `Ctrl+Z` 同步还原原方法与原 `origin`。 |
| **`CIFU-04`** | **滑条零入栈预览、取消与单事务** | 拖动 `UiImgFillAmountSlider`（含 `Shift` `5%` 吸附）实时零延迟刷新 `Scene / Game` 且历史入栈为 `0`；中途 `Esc`／失焦还原 `before` 且 `scene_dirty` 不变；松手精确合并为 `1` 条事务，`Ctrl+Z / Ctrl+Y` 一步往返。 |
| **`CIFU-05`** | **数值校验、键盘流与单键屏蔽** | `CanvasEdit_UiImgFillAmount` 有限值归一化至 `[+0.0, 1.0]`，非数字／`NaN` 描红框拦截；滑条支持方向键／`Home`／`End` 步进；输入框聚焦期间严格屏蔽 `Q/W/E/R/T/F/Delete`。 |
| **`CIFU-06`** | **条形填充与九宫 `border` 忽略** | `Horizontal (Left/Right)` 与 `Vertical (Bottom/Top)` 原位裁剪 UV 零挤压；带九宫 `border` 的子切片（`P14`）在 `Filled` 下忽略 `border` 零告警，`(1096, 200)` 采样精确命中红色。 |
| **`CIFU-07`** | **径向凸分解与 `3:1` 非方形对角线** | `Radial 90 / 180 / 360` 顺逆时针扫掠零裂缝、`0%` 发射 `0` 图元、`100%` 走单 Quad 快路径；`240×80` `P10` 严格沿归一化对角线二等分（`(420,222)` 绿、`(396,226)` 背景）。 |
| **`CIFU-08`** | **图集 `S0..S3` 四态零溢色** | 散图、`pad=2`、`pad=8` 重排与删页 `SourceFallback` 四态下，`135°` 斜切扇片 `P08` 对紧邻纯洋红图零渗色，四态全屏逐通道差 `<= 1/255`。 |
| **`CIFU-09`** | **多级裁剪与点击热区解耦** | `RectMask2D`、`ScrollRect` 与 `clip_children` 硬裁除已扫扇片；`0%` 全空按钮 `F1..F5` 5 次点击全中、`NoRaycast` 遮罩穿透、`Blocker` 遮罩空扇区拦截（`0` 误触），`Scene · 2D` 全空节点仍可框选。 |
| **`CIFU-10`** | **缺图／缺切片原位棋盘格反馈** | 源图缺失或 `sprite_slice_id` 失效时 `UiImgSpritePickBtn` 描红报错（严禁钳回 `#0`），视口按当前填充几何原位裁剪 `8×8` 洋红／暗紫棋盘格且保存不抹除原引用，修复后当帧自愈。 |
| **`CIFU-11`** | **Prefab 四子键覆盖、`Play/Stop` 与旧档兼容** | Prefab `"ui_image.fill.{method, origin, amount, clockwise}"` 支持独立覆盖与单项还原；`Play` 期脚本／动画改动在 `Stop` 后 100% 恢复；未改默认值的旧 `.mscene.ron` 保存 `0` 新增行。 |
| **`CIFU-12`** | **`200 px` 极窄栏几何与双端纯净** | 在 `1600×900`、`1024×720` 与 `880×640`（`200 px` Inspector）下，`< 260 px` `Fill Amount` 自动折为双行，全部可交互节点 `width >= 20 px`、零裁切、零重叠；`Game` 与 `me-player` 零 `fill_guide` 辅助线泄漏且临时目录零残留。 |
