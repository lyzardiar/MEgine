# Canvas 图像遮罩（`UiMask`）配置、异常自愈与孔径穿透预览 UE 规格书

- **文档路径**：`docs/designs/canvas-image-mask-ue.md`
- **关联任务**：`task_5b0b16ab`
- **上游权威规格**：[canvas-image-mask.md](canvas-image-mask.md)（`task_37ee3b8f`，提交 `ac3d1cd`）
- **同系界面基线**：[canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [canvas-group-ue.md](canvas-group-ue.md) · [frame-debugger-ue.md](frame-debugger-ue.md)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 1. 架构模块切分与三条渲染防坑铁律

### 1.1 `600` 行架构门禁拆分表

当前工作区中 `inspector_2d.rs`、`inspector_2d_actions.rs`、`rect_tool.rs` 与 `viewport_tabs.rs` 均已逼近 [check-arch.py](../../scripts/check-arch.py) 的单文件 `<= 600` 行软上限。`UiMask` 全部界面、诊断、视口预览与离屏校验逻辑拆入独立高内聚子模块：

| 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_ui_mask.rs`（新增） | `<= 340` 行 | 渲染 `Fold_UiMask` 可勾选折叠头、三项作者字段（`Enabled`、`Show Mask Graphic`、`Alpha Cutoff` 滑轨与精确数值框）、同实体 `UiImage` 只读遮罩源摘要卡 `UiMaskSourceCard` 及 `200 px`（`iw < 260 px`）双行堆叠布局。 |
| `crates/me-editor/src/inspector_ui_mask_diag.rs`（新增） | `<= 340` 行 | 计算五态 Hierarchy 行微章（含 `< 220 px` 缩写与根因 Tooltip），在 `UiMaskDiagSlot` 渲染缺 `UiImage`、未绑 Sprite、断链切片、图集源图回退、第 9 层模板超限（`d == 8`）祖先链及几何退化诊断与恢复卡。 |
| `crates/me-editor/src/inspector_ui_mask_actions.rs`（新增） | `<= 360` 行 | 处理 4 处 `Menu_CreateUiMask`、`Add2D_UiMask`、`CompMenu_UiMask`（`Reset2D_UiMask` / `Remove2D_UiMask`）、`UiMaskCutoffDragSession` 单笔合并提交与 `Escape` 零事务回滚、断链重绑、转换 `RectMask2D` 及同级降深动作。 |
| `crates/me-editor/src/canvas_image_mask_gizmos.rs`（新增） | `<= 280` 行 | 在 `Scene 2D`（`view_id = 0`）绘制有向局部框 $R_{\text{local}}$、`preserve_aspect` 内接框 $R_{\text{fit}}$、角标 `scene_view::im_tag`、孔径放行／穿透双区斜纹预览及实时悬停射线探针 `scene_view::im_ray_probe`（导出纯函数 `probe_mask_ray`）。 |
| `crates/me-editor/src/headless_canvas_image_mask.rs`（新增） | `<= 460` 行 | 实现 `me-editor --nographics --verify-canvas-image-mask <dir>`，执行 `IM-01 ~ IM-14` 全套断言、探针读数核验、`IM-RuntimeInvalidationCancel`、Frame Debugger `Stencil8` 截断回放与窄栏几何检查。 |
| `crates/me-editor/src/{canvas_clip_ghost.rs, frame_debugger_panel.rs, inspector_2d.rs, rect_tool.rs, viewport_tabs.rs}`（薄接入） | 各净增 `<= 15` 行（均 `< 596` 行） | 对接 `25%` 溢出虚影、Frame Debugger `Tab_FdAttachStencil`（热键 `S`）与 `0..=8` 离散图例、`Fold_UiImage` 紧后挂载、作者编辑拾取特权及面包屑 `Btn_SceneToggleMaskAperture`（热键 `Alt+M`）。 |

### 1.2 跨面板强制遵守的三条渲染与状态铁律

1. **装饰子节点 `"::"` 命中穿透铁律**：凡按钮、复选框、滑轨、微章、祖先链跳转行与浮动探针内部的纯展示文本、图标、滑轨底槽／填充条／圆柄节点，其 `UiNode.name` **必须包含 `"::"`**（如 `"UiMaskCutoffSlider::Track"`、`"Btn_UiMaskRelinkSlice::lbl"`、`"Btn_SceneToggleMaskAperture::lbl"`），保证点击事件 `100%` 冒泡至父交互控件。
2. **`<= 4.0 px` 细几何体零圆角铁律**：所有宽度或高度 `<= 4.0 px` 的 `UiTree` 节点——包含 `1.0 px` 水平分隔线、`4.0 px` 滑轨 `Track / Fill`、诊断卡左侧 `2.0 px` `::AccentBar`、祖先链 `2.0 px` `::Rail`、Scene 视口虚线框段与 `45°` 斜纹线段、`12×12 px` 准星 `1.0 px` 臂线及模板图例色块——**必须显式指定 `corner_radius: 0.0`**，严防 `SDF_UI_WGSL` 裁丢细片元。
3. **作者值零静默篡改与双端视口零污染铁律**：遇到断链 `sprite_slice_id`（如 `9999`）或非有限 `alpha_cutoff`（`NaN / ±Inf`）时，仅改变当帧派生裁剪态（Fail-Closed 或有效 $\tau = 0.05$），**严禁静默改写 `World` 作者值**；全部编辑器线框、虚影、斜纹与射线探针 `100%` 限定在 `Scene 2D`（`view_id = 0`），**严禁混入 `Game`（`view_id = 2`）或 `me-player`（`view_id = 1`）渲染目标**。

---

## 2. 创建挂载入口、Hierarchy 微章与 `Fold_UiMask` 检视器规范

### 2.1 四处 `UI > Mask` 创建入口与 `Add2D_UiMask` 组件挂载契约

1. **四处对象创建入口（`canvas_menus::ui_menu` -> `Menu_CreateUiMask`）**：
   - 在 `Image` 紧下方注册 `Mask`（图标 `ic::SCAN`），一次覆盖 **`GameObject > UI > Mask`**、**`Hierarchy [+] > UI > Mask`**、**`Hierarchy 右键 > UI > Mask`** 与 **`Scene 右键 > UI > Mask`**（`is_playing` 时置灰禁用）。
   - 单笔 `"Create Mask"` 事务自动保障激活 `UiCanvas` 祖先（无画布时同批补建默认 `ScreenSpaceOverlay` `Canvas` 与 `EventSystem`），生成 `SceneName("Mask")` + `SceneLayer(5)` + `RectTransform(160×160)` + **未绑图 `UiImage::default()`** + **`UiMask::default()`**（`enabled: true, show_mask_graphic: true, alpha_cutoff: 0.05`），自动选中并切换 `Rect Tool`。初始未绑图状态严格遵循 **Fail-Closed**（绝不伪造白图放行），引导选择遮罩纹理；按 `1` 次 `Ctrl+Z` 原子撤回本次新建节点。
2. **组件挂载、重置与非破坏移除（`Add2D_UiMask` / `CompMenu_UiMask`）**：
   - 顶栏 `Component > UI > Mask` 与底部 `Add Component > UI > Mask` 共用 `Add2D_UiMask`：已挂 `UiMask` 时置灰显示 `"Already added"`（重复调用 `0` 事务）；若目标实体尚无 `RectTransform`，在同一笔 `"Add Mask"` 事务中同步补齐 `RectTransform::default() + UiMask::default()`，单次 `Ctrl+Z` 同时撤回两者；单独挂载组件时不静默强塞 `UiImage`，若缺 `UiImage` 则由诊断卡提供一键补挂入口。
   - `[⋮] CompMenu_UiMask` 提供 `Reset2D_UiMask`（单笔 `"Reset Mask"` 恢复 `(true, true, 0.05)`，不动 `UiImage`）与 `Remove2D_UiMask`（单笔 `"Remove Mask"` 仅移除 `UiMask`，**`100%` 保留同实体 `UiImage`、`RectTransform`、`RectMask2D` 及整棵子实体层级**，单次 `Ctrl+Z` 无损恢复）。

### 2.2 Hierarchy 行内五态微章、`< 220 px` 缩写与双遮罩并列规则

为与既有 `RectMask2D` 的翠绿 `"Mask"` 微章明确消歧，`EntityRow_{bits}` 按固定顺序 **`CanvasGroup` → `RectMask2D` → `UiMask` → 交互控件** 并列插入胶囊微章（高 `15.0 px`，`corner_radius: 5.0`，`gap: 4.0 px`）：

| 状态优先级与名称 | 触发判定条件 | 宽列（`>= 220 px`） | 窄列（`< 220 px`） | 语义色 `[fill, border, text]` | 识别语义 |
| :--- | :--- | :---: | :---: | :--- | :--- |
| **态 1：启用·显示底图** | `active && in_canvas && enabled && valid && d < 8 && show_mask_graphic`（含 `SourceFallback`） | `ImgMask` (`50 px`) | `IM` (`20 px`) | 青蓝 `[0x162C3DFF, 0x38BDF8FF, 0x79C0FFFF]` | 模板裁剪生效 + 底图可见 |
| **态 2：启用·隐藏底图** | 同上且 `!show_mask_graphic` | `ImgMask·Hide` (`80 px`) | `IM∅` (`26 px`) | 靛青 `[0x1B2738FF, 0x5AA9FFFF, 0xA5D6FFFF]` | `ColorWrites::empty()` 仅裁形状 |
| **态 3：禁用／失活旁路** | `!enabled` 或 `!active` 或脱离激活 `UiCanvas` | `ImgMask` (`50 px`) | `IM` (`20 px`) | 暗灰 `[0x23272EFF, 0x4B5263FF, 0x7F8796FF]` | 完全旁路，`0` 模板消耗 |
| **态 4：资源／几何闭锁** | 启用态触发缺 `UiImage`、未绑图、断链切片、零宽高或奇异矩阵 | `!ImgMask` (`56 px`) | `!IM` (`26 px`) | 琥珀 `[0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF]` | **Fail-Closed**（`0` 绘制、`0` 命中） |
| **态 5：第 9 层深度超限** | 启用且资源几何有效，但进入前有效 `UiMask` 祖先数 `d == 8` | `!ImgMask` (`56 px`) | `!IM` (`26 px`) | 绯红 `[0x3B1D22FF, 0xF04D58FF, 0xFF8E96FF]` | 触达 `MAX_UI_MASK_DEPTH = 8` 闭锁 |

- 悬停 `!ImgMask` / `!IM` 弹出单行 `CanvasControls::Tooltip` 直报具体闭锁根因；顶栏搜索框支持 `t:mask` / `t:uimask` 过滤；图集缺页走 `SourceFallback` 时遮罩正常生效，微章保持态 1/2 **严禁误报 `!ImgMask`**。

### 2.3 `Fold_UiMask` 三字段、同实体图源摘要与 `200 px` 窄栏布局

`Fold_UiMask` 紧随同实体 `Fold_UiImage` 下方渲染；**防重复按钮 ID 统一规则**：仅当同实体 `UiImage` 已绑定可解析 Sprite 时，`UiMaskSourceCard` 才渲染底部快捷栏（`Btn_UiMaskOpenSpritePicker`、`Btn_UiMaskRevealUiImage`、`Btn_UiMaskLocateSprite`）；当处于缺 `UiImage`、未绑图或断链态时，`UiMaskSourceCard` 仅展示只读状态头，所有恢复按钮统一归口至下方 `UiMaskDiagSlot`，确保全树按钮 ID `100%` 唯一零重复：

```text
宽栏 (iw >= 260px)                                              极窄栏 (iw = 200px, pad=[8,8], 净宽 inner = 184px)
-------------------------------------------------------------   ----------------------------------------
v [x] [⬚] Mask                                            [⋮]   v [x] [⬚] Mask · Hide                [⋮]
  [x] Show Mask Graphic                                           [ ] Show Mask Graphic
      ColorWrites::ALL — renders UI Image & writes Stencil8.          ColorWrites::empty() — hides host
  Alpha Cutoff        [==●================] [  0.05]                  graphic; writes Stencil8 & clips.
      Pass: A_sprite >= 0.05 (u8 13..=255 · rejects 0..=12)       Alpha Cutoff                  [  0.00]
      Uses raw Sprite Alpha only (ignores UiImage.color.a).       [●===================================] <- 184px 滑轨
  -----------------------------------------------------------         τ = 0.00: Pass u8 1..=255;
  +---------------------------------------------------------+         A_sprite = 0 (u8 = 0) REJECTED!
  | Mask Source · Same-Entity UI Image       [Active · d=1] |     --------------------------------------
  | Sprite : mask_sheet.png / RingFrame #1 (128×128, Linear)|     +------------------------------------+
  | Mapping: Simple · Preserve Aspect (letterbox -> A = 0)  |     | Source · UI Image         [Active] |
  | ℹ Intersects with same-entity RectMask2D (+0 stencil)   |     | mask_sh…/RingFrame #1 (128×128)    |
  | [Select Sprite…]      [Jump to UI Image]      [Locate]  |     | [         Select Sprite…         ] | <- 172×24px 单列
  +---------------------------------------------------------+     | [        Jump to UI Image        ] |
                                                                  | [             Locate             ] |
                                                                  +------------------------------------+
```

1. **`Show Mask Graphic`（`Chk_UiMaskShowGraphic`）**：`true` 提示 `ColorWrites::ALL`；`false` 折叠头追加 `· Hide Graphic`（窄栏 `· Hide`），提示 `ColorWrites::empty()` 隐藏底图颜色并保留模板裁剪（若 `UiImage.raycast_target == true` 附注可见孔内仍接收兜底射线／滚轮）。
2. **`Alpha Cutoff`（`UiMaskCutoffSlider` + `CanvasEdit_UiMaskAlphaCutoff`）**：
   - 默认 `0.05`，闭区间 `[0.00, 1.00]`。严格表达谓词 $(A_{\text{sprite}} > 0.0) \land (A_{\text{sprite}} \ge \tau)$：当 $\tau = 0.00$ 时，高亮提示 **`"τ = 0.00: Pass u8 1..=255 · A_sprite = 0 (u8 = 0 & out-of-bounds) is STILL rejected"`**；常驻提示仅取 Sprite **原始纹理 Alpha**（绝不乘算 `UiImage.color.a` 或 `CanvasGroup` Alpha）。
   - **`200 px` 窄栏（`iw < 260 px`）几何预算**：`Fold_UiMaskBody` 内边距收紧为 `[8, 2, 8, 8]`（净宽 **`184.0 px`**）；`Alpha Cutoff` 自动拆为上下两行（上行左标签 `114 px` + 右 `64 px` 等宽数值框；下行全宽 **`184.0 px`** 滑轨，每 `0.01` 步进 `1.84 px`）；卡片按钮在 `iw < 310 px` 时自动切为单列全宽按钮（`172×24 px` / 诊断卡内 `170×24 px`），零截断零重叠。
3. **连续拖拽单笔合并与 `Escape` 零事务回滚（`UiMaskCutoffDragSession`）**：
   - 按住滑轨连续移动每帧直写预览（`0` 入栈）；松手若 `to_bits()` 变化则合并提交**恰好 `1` 笔** `"Edit UI Mask Cutoff"`（未变则 `0` 笔）；拖拽中途按 `Escape`、切选实体、失焦或进退 `Play` 立即还原按下前值且 **`0` 笔事务**。输入框输入 `"abc"` / `"NaN"` 实时描红框，回车闪红 `200 ms` 回退原文本且 `0` 事务；`Play -> Stop` 逐位恢复作者值且 `scene_dirty == pre_play_dirty`。

---

## 3. 缺图断链、第 9 层模板超限（`d == 8`）与几何退化诊断恢复规范

当 `UiMask.enabled == true` 命中异常或回退分支时，按 **Gate F1（缺 `UiImage`）→ F2（未绑图）→ F3（坏源图／坏切片）→ F4（零尺寸／奇异矩阵）→ F5（第 9 层 `d == 8`）→ `SourceFallback`** 优先级在 `UiMaskDiagSlot` 展开结构化卡片（左嵌 `2.0 px` 直角 `::AccentBar`，`corner_radius: 0.0`；若 F1–F4 与 `d == 8` 并存，主卡底部附加绯红副提示 `Lbl_UiMaskCoexistingDepth9`）：

### 3.1 资源异常与几何退化一键恢复矩阵

| 诊断卡片 ID 与触发条件 | 运行态行为与核心说明文案 | 一键自愈动作按钮（固定 ID）与单笔 `Ctrl+Z` 契约 |
| :--- | :--- | :--- |
| **`UiMaskMissingImageCard`**<br/>同实体缺失或失活 `UiImage` | **Fail-Closed**（`0` 绘制、`0` 命中，射线直穿底层） | • `Btn_UiMaskAddUiImage ("+ Add UI Image")`：单笔插入 `UiImage::default()`；<br/>• `Btn_UiMaskAddAndPickSprite ("+ Add & Pick Sprite…")`：插入后同帧弹出选图器。 |
| **`UiMaskUnboundSpriteCard`**<br/>同实体 `UiImage` 未绑定 Sprite | **Fail-Closed**：明确解释空槽绝不退化为全白实心放行（防漏绑时溢出内容外泄误触）；同步将 `Fold_UiImage` 选图钮文案改为 `"None (Unassigned — Mask Fail-Closed)"` | • `Btn_UiMaskPickSprite ("Pick Mask Sprite…")`：弹出不含 `"None"` 诱导项的 Sprite／Slice 选择器，单笔绑定当帧生效；<br/>• `Btn_UiMaskConvertToRectMask ("Convert to RectMask2D")`：单笔无损转为矩形遮罩（`0` 模板消耗）。 |
| **`UiMaskBrokenSpriteCard`**<br/>源纹理丢失或 `sprite_slice_id` 不存在（如夹具 D1 `slice_id = 9999`） | **Fail-Closed**（双端零崩溃、D1 纯红子按钮 `0` 泄漏）；**原地保留断链 `slice_id = 9999`**（检视不置脏，外部恢复 `.meta` 切片当帧自愈） | • `Btn_UiMaskRelinkSlice ("Relink Valid Slice…")`：列出同源图有效切片（`#1 RingFrame`, `#2 BleedNeighbor`, `#3 DiamondMask`），单笔重绑且按 **`1` 次 `Ctrl+Z` 精确退回 `9999`**；<br/>• `Btn_UiMaskUseFullRect0 ("Use Full Rect #0")`：单笔置 `slice_id = 0`；<br/>• `Btn_UiMaskRelinkSprite`（缺源图时全局重选）/ `Btn_UiMaskLocateBrokenSource`（`0` 事务定位）。 |
| **`UiMaskAtlasFallbackNotice`**<br/>图集缺页／过期走 `SourceFallback` | **遮罩正常生效**（蓝色 `pk::INFO` 柔和提示，直接采源图原始 Alpha） | • `Btn_UiMaskRebuildAtlas ("Rebuild Atlas")`：重烘焙图集（`0` 场景事务），完成后热切回图集页并自动收起；<br/>• `Btn_UiMaskLocateAtlas ("Locate Atlas")`。 |
| **`UiMaskZeroSizeCard`** / **`UiMaskSingularMatrixCard`** / **`UiMaskInvalidCutoffBanner`** | 零宽高或零缩放导致逆矩阵奇异触发 **Fail-Closed**；外部引入 `NaN/±Inf` 触发 `InvalidMaskCutoff` 自动回退 $\tau=0.05$（遮罩仍生效，不篡改作者值） | • `Btn_UiMaskFixZeroSize`（恢复 `100×100`）/ `Btn_UiMaskResetStretchOffsets` / `Btn_UiMaskFixSingularScale` / `Btn_UiMaskSelectSingularAncestor`；<br/>• `Btn_UiMaskNormalizeCutoff ("Normalize to 0.05")`：单笔将 `0.05` 正式写回组件。 |

### 3.2 第 9 层嵌套模板超限（`d == 8` / `MaskDepthExceeded`）专项诊断与三路恢复

```text
+--------------------------------------------------------------------------+ <-- UiMaskDepth9Card (pk::ERR)
|▌ ✕ Fail-Closed · Stencil Depth Limit Exceeded (Layer 9 / Max 8)          | <-- 2px AccentBar (corner_radius: 0.0)
|▌ Entry stencil depth is d = 8. Subtree produces 0 draw & 0 hit so outer  |
|▌ 8 stencil layers stay intact. (RectMask2D & sibling Masks use 0 depth.) |
|▌ ----------------------------------------------------------------------  | <-- 1px Divider (corner_radius: 0.0)
|▌ ┃ [d=1] 'HudFrame_Mask' (#901) · RingFrame #1      [Select Ancestor #1] | <-- Btn_UiMaskSelectAncestor_1..8
|▌ ┃ [d=2] 'PanelA_Mask' (#902) · Whole #0 (Opaque★)  [Select Ancestor #2] | <-- Opaque★ 提示可无损改 RectMask2D
|▌ ┃ ... (d=3 .. d=7) ...                                                  |
|▌ ┃ [d=8] 'OverlayBadge_Mask' (#908) · RingFrame #1  [Select Ancestor #8] |
|▌ ┗ [!d9] 'Mask_Level9' (#909 · THIS NODE) — BLOCKED (Fail-Closed)        |
|▌ [Convert to RectMask2D (0 Stencil)]          [Lift Above Mask #8 (#908)]|
+--------------------------------------------------------------------------+
```

1. **配额透明化与祖先链导航**：明确提示仅根到叶同时打开的 `UiMask` 计入 `1..=8`（穿插的 `RectMask2D`、禁用 `UiMask` 与并列兄弟 `UiMask` 消耗 `0` 深度）；列出 `d=1..8` 全部祖先并提供 `Btn_UiMaskSelectAncestor_1..8`（窄栏 `[Sel #1]..[Sel #8]`，`170 px` 内净宽单行对齐，`0` 事务展开并高亮跳转），对四角无透明像素的纯矩形祖先标注 `Opaque★`。
2. **两键单笔结构自愈**：
   - **`Btn_UiMaskConvertToRectMask ("Convert to RectMask2D (0 Stencil)")`**：单笔事务移除 `UiMask`、启用／挂载 `RectMask2D` 并 `100%` 保留 `UiImage`（若原 `show_mask_graphic == false` 则同批将 `UiImage.color.a` 置 `0.0` 保持视觉一致），模板消耗归 `0`，子树当帧恢复绘制与命中，`1` 次 `Ctrl+Z` 完整还原。
   - **`Btn_UiMaskLiftAboveParentMask ("Lift Above Mask #8")`**：当 `#8` 非画布根时启用，单笔事务将当前节点重挂为 `Mask #8` 的后序同级兄弟（换算保留画布位姿），使进入深度由 `d = 8` 降至 `d = 7`，当帧恢复异形遮罩裁剪。
3. **运行期动态闭锁的即时捕获与 IME 清理**：Play 期间祖先 `UiMask` 动态进入任何 Fail-Closed 分支时，同帧派发 `Cancel(CanvasCancelReason::ReceiverInvalid)`、收起子树内展开的 `UiDropdown`（`0` 回调）、对聚焦 `UiInputField` 执行 `blur()` 清空未提交 `ime_preedit` 并下发 `set_ime_allowed(false)` 关闭系统输入法候选窗，同时保留已上屏文本。

---

## 4. Scene／Game 视口边界预览、透明孔穿透可复验预览与 Frame Debugger 检视

### 4.1 Scene 2D 边界线框、溢出虚影与作者拾取特权

1. **四层 `Scene 2D` 辅助线框（`canvas_image_mask_gizmos.rs`）**：
   - **有向局部框 $R_{\text{local}}$（`scene_view::im_local_quad`）**：正常态青蓝虚线 `#38BDF8BF`（与 `RectMask2D` 翠绿 `#3FB950FF` 正交区分）、禁用态暗灰、缺图／零尺寸琥珀 `pk::WARN`、断链／第 9 层亮红 `pk::ERR`。
   - **`preserve_aspect` 内接框 $R_{\text{fit}}$（`scene_view::im_fit_quad`）**：当 `Simple + preserve_aspect` 产生留白带时，以亮青细线描出 $R_{\text{fit}}$ 并在留白带铺极淡青底，标示留白带强制 $A_{\text{sprite}} = 0.0$。
   - **左上状态角标 `scene_view::im_tag`**：显示 `"IM d={d}/8 · τ={tau:.2} · Show|Hide|SrcFallback"` 或 `"IM Fail-Closed · <Reason>"`（与 `CanvasGroup` `cg_tag` 同体时自动上移 `18 px` 防叠字）。
   - **`[Mask Clip]` 关闭态 `25%` 溢出虚影（`canvas_clip_ghost.rs`）**：点击关闭 `Btn_SceneToggleMaskClip` 时，被 `UiMask` 裁掉的后代溢出部分及 Fail-Closed 抑制子树以 `alpha *= 0.25` 半透虚影显示，可见孔径内部保持零二次重绘偏色。
2. **Scene 2D 作者编辑拾取特权（`rect_tool.rs`）**：忽略 `!show_mask_graphic`、`!raycast_target` 与 **Fail-Closed** 抑制态，允许美术在 Scene 2D 中直接点击选中并平稳拖拽隐藏底图的遮罩宿主（如 `Mask_HideGraphic`、`Mask_Rot45`）或断链／超限子树。

### 4.2 透明孔穿透的【可复验预览机制】（双区斜纹 + 实时悬停射线探针）

在 `Scene 2D` 面包屑工具栏紧邻 `Btn_SceneToggleMaskClip` 右侧新增开关 **`Btn_SceneToggleMaskAperture`**（宽栏 `"◐ Mask Aperture"`、中栏 `"◐ Aperture"`、`< 420 px` 窄栏 `"◐ Hole"`，热键 `Alt+M`，绑定瞬态 `state.scene_mask_aperture_preview`）：

1. **同源 `CpuMaskSampler` 双区着色叠层**：
   - **翠绿放行区（Pass Zone：$(A_{\text{sprite}} > 0) \land (A_{\text{sprite}} \ge \tau)$）**：铺设 `#2EA04338` 半透绿并以 `1.0 px` 直角实线勾勒阈值等值边界（拖动 `Alpha Cutoff` 时实时缩放）。
   - **洋红 `45°` 斜纹穿透区（Pass-Through Zone：$A_{\text{sprite}} == 0 \lor A_{\text{sprite}} < \tau$ 或留白带）**：铺设 `#F851492E` 底色与 `8 px` 间距 `1.0 px` 宽 `45°` 斜纹 `scene_view::im_hole_hatch`（`corner_radius: 0.0`），直观标示“子控件与宿主自身 `UiImage` 在此均禁挡射线，点击 `100%` 直穿底层”；左下角常驻微型图例 `scene_view::im_aperture_legend`。
2. **实时悬停射线探针 `scene_view::im_ray_probe` 与底层赢家高亮**：
   - 指针悬停 `Scene 2D` 时每帧调用与无头测试共用的纯函数 `probe_mask_ray(frame, world, sampler, cursor_px)`：
     - 绘制 `12×12 px` 直角准星 `scene_view::im_probe_cross`；若发生透明孔／阈值／Fail-Closed 穿透并命中底层控件 $U$，以 `1.5 px` 亮翠绿虚线框 `scene_view::im_probe_hit_box` 实时圈出底层赢家 $U$；
     - 光标旁浮动双行等宽读数卡（近边缘自动翻折）：首行 `::Verdict` 输出裁决结论（如 Zone A1 中心孔 `(176,176)` 显示 **`"Pass-through Hole (α=0.00 < 0.05) -> Hits Btn_UnderHole"`**，Zone A2 过渡环 `(400,176)` 显示 **`"Pass-through Cutoff (α=0.40 < 0.50) -> Hits Btn_UnderBandA2"`**，Zone D1 `(800,528)` 显示 **`"Fail-Closed Pass-through (Missing Slice #9999) -> Hits Btn_SafeUnderMissing"`**），次行 `::Detail` 输出精确采样纹素坐标、`u8` Alpha 值及四层嵌套逐层通过／拦截明细。

### 4.3 Frame Debugger（`Ctrl+8`）`canvas_mask_stencil` 附件与逐步截断回放

- 当帧含有效 `MaskPush / MaskPop` 时按需暴露 `"canvas_mask_stencil"`（`Stencil8`；无遮罩帧保持 `None` 且置灰页签）；预览栏新增 **`Tab_FdAttachStencil ("Stencil")`（快捷键 `S`）** 与 `0..=8` 离散伪彩图例 `FdStencilLegend`（`0` 深石板黑 `#10141C`、`1` 青蓝 `#38BDF8`、`2` 翠绿 `#3FB950` … `8` 纯白 `#FFFFFF`）。
- 左栏事件树将 `MaskPush`、`MaskedDraw`、`MaskPop` 作为独立批次屏障逐行展示（严禁折叠 `ColorWrites::empty()` 步）；逐步截断回放停在 `MaskPush(show=false)` 时 `Color0` 零变化而 `Stencil` 升至 `d + 1`，停在 `MaskPop` 时 `Color0` 保全而 `Stencil` 精确复原回 `d`（帧末全幅归 `0`）。

---

## 5. 全链路可复现操作走查清单（`IM-01 ~ IM-14`）

所有无头测试回执与抓图统一输出至 `tmp/docs-artifacts/testing-batches/canvas-image-mask/`（严禁写入 `docs/`）：

| 走查编号 | 覆盖维度与目标场景 | 可复现操作／脚本注入步骤 | 精确通过判据（UI／像素／事件／撤销真值） |
| :--- | :--- | :--- | :--- |
| **`IM-01`** | 4 处创建入口、`Add2D_UiMask` 防重与移除保留 | 测试 4 处 `Menu_CreateUiMask`、无 `RectTransform` 空实体 `Add2D_UiMask`、重复打开菜单、`Remove2D_UiMask` 及 `Ctrl+Z/Y`、`Play/Stop`。 | 新建 `Mask` 呈未绑图 Fail-Closed 引导；空实体单笔补齐 `RectTransform + UiMask` 且 `1` 次 `Ctrl+Z` 同撤；已挂载显示 `"Already added"`；移除保留 `UiImage` 与子树；`Stop` 无脏标恢复。 |
| **`IM-02`** | `Alpha Cutoff`、$\tau=0.0$ 边界、原始 Alpha 隔离与滑轨 `Esc` | 比对 `Main.mscene.ron` Zone A1 (`τ=0.05`) 与 A2 (`τ=0.50`) 过渡环；设 `τ=0.00`；改小 `UiImage.color.a`；多步拖滑轨松手及中途按 `Esc`。 | `(112,176)` 放行翠绿命中 `Btn_MaskedA1`，`(400,176)` 露亮橙命中 `Btn_UnderBandA2`；`τ=0.00` 下 `u8=0` 仍被拒绝穿透；`color.a` 不影响孔径；拖动松手仅 `1` 笔事务、`Esc` `0` 事务回滚。 |
| **`IM-03`** | `show_mask_graphic` 显隐与 Scene 2D 点选特权 | 比对 Zone A1 `(280,176)` 与 A2 `(568,176)` 像素；在 Scene 2D 直接点击 `(568,176)` 拖拽 `Mask_HideGraphic` 后 `Ctrl+Z`。 | `(280,176)` 琥珀金 `[255,200,0,255]`，`(568,176)` 纯背景 `[24,28,36,255]` 且左环仍正常裁剪；Scene 2D 可直接点选拖拽隐藏底图宿主并单步撤销归位。 |
| **`IM-04`** | `padding = 0` 图集双线性半纹素防渗色 | 采样 `MaskUiAtlas` 中紧贴纯品红邻图的 `RingFrame` 右缘 `(303,176)` 与 `DiamondMask` 透明左缘。 | `(303,176)` 为纯净琥珀金 `[255,200,0,255]`（容差 `<= 1`），`DiamondMask` 外缘 `0` 品红与 `0` Alpha 渗漏。 |
| **`IM-05`** | Zone B `+45°` 旋转遮罩裁剪与中心孔穿透 | 检测 `(800,184)`、`(856,184)`、`(876,100)`、`(960,184)`、`(960,96)` 像素与 Step 06–08 点击。 | 翼外背景、尖内纯青；左上裁角 `(876,100)` 与旋转孔 `(960,184)` 穿透命中 `Btn_UnderCornerB(1,2)`；`(960,96)` 命中 `Btn_RotClippedSquare(1)`。 |
| **`IM-06`** | Zone C 四层 `Rect×Img` 混合嵌套与 `UiDropdown` 逃逸 | 检测 Zone C 五点（Step 09–13）；在四层遮罩内展开 `UiDropdown` 点击框外项，再将遮罩裁空。 | 四单层裁切点穿透命中 `Btn_UnderNestC(1..4)`，交集点 `(256,536)` 呈明黄命中 `Btn_DeepTarget(1)`；展开 `Dropdown` 在 `d=0` 逃逸可点，宿主裁空当帧自动收起（`0` 回调）。 |
| **`IM-07`** | `WorldTilt.mscene.ron` `+30°` 3D 透视共享逆投影 | 在 `1280×720` 对赤道五点 `(640,360)`、`(520,360)`、`(500,360)`、`(736,360)`、`(780,360)` 执行双端比对。 | 中心 `(640,360)` 穿透命中 `Btn_TiltUnderHole`，`(520/500/736, 360)` 命中 `Btn_TiltMasked`，远端对称点 `(780,360)` 透视缩窄精确脱靶为背景 `None`。 |
| **`IM-08`** | Hierarchy 五态微章、缺图断链重绑与 `SourceFallback` | 渲染 `280 px` / `196 px` Hierarchy 核查五态微章；对缺图实体补图，对 Zone D1 `slice_id=9999` 执行 `Relink Valid Slice` / `Use Full Rect #0` 并 `Ctrl+Z`；验证图集缺页回退。 | 五态微章及 `< 220 px` 缩写（`IM / IM∅ / !IM`）与 `[Mask]` 并列准确；`SourceFallback` 不报 `!ImgMask`；D1 初态海蓝零红泄漏、断链 `9999` 原地保留，一键重绑当帧恢复且 `1` 次 `Ctrl+Z` 精确退回 `9999`。 |
| **`IM-09`** | 第 9 层模板超限（`d == 8`）诊断与三路无损恢复 | 构造 9 层嵌套 `UiMask`（穿插 `2` 层 `RectMask2D` 与兄弟 `UiMask`），选中第 9 层测试 `Select Ancestor`、`Convert to RectMask2D` 与 `Lift Above Mask #8` 及 `Ctrl+Z`。 | `RectMask2D` 与兄弟遮罩不占深度，第 `1..8` 层正常、第 `9` 层报 `MaskDepthExceeded` 并完整列出 `#1..#8` 祖先；转 `RectMask2D` 与同级降深均单笔当帧恢复子树可见可点，单次 `Ctrl+Z` 还原。 |
| **`IM-10`** | 零尺寸、奇异矩阵、`NaN` 阈值零篡改与三类捕获取消 | 注入零尺寸、零缩放与 `NaN` 阈值测试修复钮；执行 Step 05（移入孔内释放）、Step 15（滚轮入孔）、Step 16（失焦）、`>=6px` 拖拽及 `IM-RuntimeInvalidationCancel`（含 `preedit="遮罩"`）。 | `NaN` 显示 `"NaN → 0.05"` 不篡改作者值；Step 05 产出 **`0` Click、`0` Cancel** 防底层串击；滚轮／失焦／拖拽／运行期闭锁各自精确产出对应 `Cancel`，清空 `preedit` 并保留已提交文本，松手 `0` 点击。 |
| **`IM-11`** | **Scene 2D 透明孔穿透可复验预览**与双端零污染 | 开启 `Btn_SceneToggleMaskAperture (Alt+M)`，依次悬停 `(176,176)`、`(112,176)`、`(400,176)`、`(256,456)`、`(800,528)`；切换 `Btn_SceneToggleMaskClip` 查 `25%` 虚影；抓拍 `Game` 与 `Player`。 | 翠绿放行区与洋红 `45°` 穿透斜纹准确，悬停探针读数与底层赢家绿框 `100%` 匹配真实点击目标；虚影仅出现在拒绝域且可见区零偏色；`Game` 与 `Player` 抓图 **零编辑器叠层污染**。 |
| **`IM-12`** | Frame Debugger `canvas_mask_stencil` 与逐步回放 | 按 `Ctrl+8` 捕获 `Main.mscene.ron`，按 `S` 切 `Tab_FdAttachStencil`，单步走完 `MaskPush -> MaskedDraw -> MaskPop`；再捕获无遮罩场景。 | `MaskPush(show=false)` 步 `Color0` 零变化而 `Stencil` 升 `d=1`，Zone C 交集升 `d=2`，`MaskPop` 步 `Color0` 保全而 `Stencil` 归 `0`；无遮罩帧 `Stencil` 页签置灰。 |
| **`IM-13`** | `200 px` 极窄栏、细线 `corner_radius: 0.0` 与全树 `"::"` 门禁 | 设窗口 `880×640`、Inspector 宽 `iw = 200 px`，遍历 `Fold_UiMask`、第 9 层诊断卡与 `SceneBreadcrumb`。 | `200 px` 下 `184 px` 滑轨与 `170..172 px` 单列按钮零截断零重叠、全按钮中心可命中；全树 `<= 4 px` 节点 `corner_radius == 0.0`，装饰子节点均含 `"::"`。 |
| **`IM-14`** | `repros/mask_flow.ron` 21 步双分辨率对账与旧档兼容 | 加载 `v2..vN` 历史归档；在 `1280×720` 与 `960×540` 双端运行 `mask_flow.ron` 21 步与 `WorldTilt`。 | 旧档 `ui_mask == None` 零回归；Editor 与 Player 21 步终态均精确为 **`17` `Clicks`、`2` `Cancels`、`Btn_LeakedIfOpen == 0`、`Btn_CancelTarget == 0`**，双端像素误差 `<= 1`。 |
| **`IM-DESK-01..02`** | 原生桌面会话人工复验边界（随集成批次记录） | 1) 有窗口聚焦遮罩内文本框唤起系统中文候选窗，触发祖先 Fail-Closed 目视候选窗当帧收起；<br/>2) 拖 `UiMaskCutoffSlider` 移出宿主窗口外松手。 | 在 [docs/testing-batches.md](../testing-batches.md) 中如实区分无头离屏已验证项（`IM-01 ~ IM-14`）与原生桌面会话复验项（`IM-DESK-01..02`）。 |

### 5.1 固定候选走查回填（task_0400124b）

复用 `task_3f81d152` 交接的 Windows x64 Release Editor。验收提交 `f926fc8` 与构建提交 `6da5723` 仅有台账差异。Editor SHA-256 为 `5cea83aa678ffcfac89b09f141d8cfb7c055dfc4809b3566c32f79cf540b8318`。当前检出的资产与验收提交一致，离屏入口从该检出生成隔离工程并烘焙遮罩图集。另从 QA 工程复制原生复验夹具，补项目清单后用同一 Editor 打开 Main，`--nographics` 启动检查退出 `0` 并返回 Ready。用 `crew-build -- <Editor> --nographics --verify-canvas-image-mask <out>` 复跑，10/10 组检查通过并退出 `0`。四张抓帧的 SHA-256 与 QA 同候选一致。实际命令及证据见索引。[Editor 交接][im-author-handoff] · [本轮证据索引][im-author-index]

| 用例 | 同候选离屏操作与判定 |
| --- | --- |
| IM-01 创建与组件操作 | 共用 `Menu_CreateUiMask` 创建 `160×160` 未绑图 Mask，缺 Canvas 时同笔创建 Canvas／EventSystem，撤销同撤、重做恢复。空实体 Add 单笔补 RectTransform，重复 Add 零笔并显示 Already added。Reset 和移除经组件命令验证，移除保留 UiImage、RectMask2D 与子节点，Stop 恢复阈值与入场脏标。四处创建入口按共用菜单接线核对，共用命令实跑一次。 |
| IM-02 阈值与取消 | 滑轨到 `0.75` 后 Esc 回到 `0.05`，迟到释放零笔。正常释放一笔，Undo 回到 `0.05`。`0.00` 保持全透明像素拒绝，UiImage tint alpha 不改孔径。A1／A2 对照使用同候选像素及输入真值。 |
| IM-03 显隐与作者点选 | A1 显示、A2 隐藏的颜色探针通过。离屏调用矩形工具拾取 `(568,176)`，命中 `Mask_HideGraphic`，执行拖动后一次 Undo 复位，隐藏遮罩仍裁剪子树。 |
| IM-08 微章与重绑 | 五态微章核对宽窄布局，196 px Hierarchy 边界内可见。`slice_id=9999` 原值保留，Relink 改到 1 且一笔 Undo 回到 9999，Full Rect 改到 0。QA 沿用已复验的断链孔径及隐藏颜色结果。图集缺页回退与缺图补图按钮未在本轮探针单独触发。 |
| IM-09 超限恢复 | 第九层 `MaskDepthExceeded`，诊断显示八个祖先。选祖先不写事务，转换 RectMask2D 和越过第八层各一笔，Undo 恢复。转换保持隐藏底图，降深保持画布位姿。 |
| IM-10 失效与输入取消 | 零尺寸修复为 `100×100`，零缩放修复为 1；非法数值拒绝提交，NaN 诊断保持原始位模式，规范化和 Undo 可往返。21 步回放复现 Step 05 零 Click／Cancel，Step 15 Wheel Cancel、Step 16 Host Cancel，Step 17 变更为 `960×540`。滚动区拖动触发 `ScrollCapture` 取消。失效注入以 `ReceiverInvalid` 取消，进程内 `preedit="遮罩"` 清除，已提交 `Keep` 保留，释放零 Click。 |
| IM-11 Scene 探针 | 五个指定点的探针赢家与运行时点击匹配，包含透明孔、阈值边缘、嵌套及缺图穿透。拒绝域三点显示虚影，115,636 个可见像素采样保持原值，开关前后 Game 全帧最大差 0 LSB。Player 零污染沿用双端对账。 |
| IM-12 模板页签与回放 | Stencil 页签通过 Push／MaskedDraw／Pop 检查。三步 Color0 变化像素数 `0／9860／0`，Zone C 深度 `1／2／1／0`，末步模板余量为零。无遮罩捕获页签禁用。 |
| IM-13 200 px 窄栏 | `880×640` 布局中 `184 px` 滑轨和 `64 px` 数值框中心命中，常态动作 `172 px`，重绑及超限恢复动作 `170 px`，八个祖先按钮 `54 px`，共核对 17 个控件中心。检查所覆盖树的横向边界、节点 ID 唯一性和细装饰圆角，Scene 孔径开关在 380／520／720 px 三档宽度均命中。 |

QA 同候选双端 21 步各 `17 Click／2 Cancel`，IM 四对全帧最大差 `0 LSB`。CGE 联验 `124/124` 通过，30 对全帧最大差 `0 LSB`。历史缺失索引及失败／取消记录继续引用原 QA 总回执。[双端及历史证据][im-author-qa]

| 原生用例 | 本轮判定 | 恢复原生走查时的记录 |
| --- | --- | --- |
| IM-DESK-01 | 未执行。后台覆盖内部 preedit 清除，系统候选窗无实测。 | 交互式 Windows 用同指纹 Editor 及证据目录的 `native-fixture` 独立副本，打开 Main。在遮罩内文本框以系统中文 IME 唤起候选窗，触发祖先 Fail-Closed。记 IME、DPI、实际窗口、候选窗收起时机、已提交文本与释放事件。 |
| IM-DESK-02 | 未执行。后台覆盖滑轨事务及 Esc，宿主窗口外松手无实测。 | 交互式 Windows 拖 `UiMaskCutoffSlider` 移出宿主后松手。记 DPI、窗口和栏宽、阈值和 Undo 深度前后值、捕获解除与是否发生迟到提交。 |

本轮仅可通过后台无窗口入口验收。原生证据将写入 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_0400124b/`。

[im-author-handoff]: ../../tmp/docs-artifacts/testing-batches/canvas-image-mask/task_3f81d152/f926fc8/editor-handoff.json
[im-author-qa]: ../../tmp/docs-artifacts/testing-batches/canvas-image-mask/task_3f81d152/f926fc8/receipt.json
[im-author-index]: ../../tmp/docs-artifacts/testing-batches/canvas-image-mask/task_0400124b/evidence-index.json
