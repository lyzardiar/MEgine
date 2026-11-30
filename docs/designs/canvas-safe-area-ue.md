# Canvas 安全区配置（UiSafeArea）与 Game 视口预览 UE 规范

- **文档路径**：`docs/designs/canvas-safe-area-ue.md`
- **关联任务**：`task_2194d51f`（前置界面 UE 设计与实现后界面走查基准）
- **上游系统规格**：[canvas-safe-area.md](canvas-safe-area.md)（`task_c9ee09ea`，提交基线 `48cec20`）
- **关联界面基线**：[canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md) · [canvas-auto-layout-ue.md](canvas-auto-layout-ue.md) · [canvas-content-fit-ue.md](canvas-content-fit-ue.md) · [canvas-group-ue.md](canvas-group-ue.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md)
- **源码衔接锚点**：[canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [canvas_ops.rs](../../crates/me-editor/src/canvas_ops.rs) · [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [viewport_tabs.rs](../../crates/me-editor/src/viewport_tabs.rs) · [game_input.rs](../../crates/me-editor/src/game_input.rs) · [canvas_transaction.rs](../../crates/me-scene/src/canvas_transaction.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **写作准则**：ASD-STE100（主动语态、单句单一规则、受控术语唯一、零歧义）

---

## 0. 模块切分、视觉令牌与渲染隔离铁律

### 0.1 架构预算与禁堆叠文件边界

实现代码必须通过 `python scripts/check-arch.py` 检查（退出码 `0`，新增软上限告警 `0`）。高水位文件 `controls.rs`、`scene_ops.rs`、`transaction.rs`、`panels.rs`、`control_actions.rs`、`main.rs`、`controls_ctx.rs` 与 `dock_host.rs` 禁止内联安全区业务逻辑；`state.rs` 仅允许挂载 `1` 行 `SafeAreaPreviewState` 字段。编辑器侧职责按表 0-1 拆分：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/safe_area.rs`（新增） | `<= 280` 行 | 定义 `SafeAreaPreviewState` 与 `SafeAreaPreset`；构建 `Fold_UiSafeArea` 检视面板、窄栏自适应布局、`GameSafeAreaBtn` 工具栏入口、`GameSafeAreaPopover` 弹层、宿主装饰层边界线框，以及菜单／事务／预设切换动作处理。 |
| `crates/me-editor/src/headless_canvas/safe_area.rs`（新增） | `<= 280` 行 | 承载 `--nographics --verify-canvas-safe-area <out>` 后台验证器，校验挂载与撤销、窄栏盒模型、保存隔离、`FrameTarget` 纯净度及 `SA-01..SA-07` 像素与点击对账。 |
| `canvas_menus.rs` / `canvas_ops.rs` / `inspector_2d.rs` / `viewport_tabs.rs` / `game_input.rs` | 各文件 `<= 580` 行 | 仅执行 `1` 至 `3` 行薄委托调用，接入菜单项、Inspector 折叠区、Game 工具栏按钮、装饰层绘制与 `CanvasViewport.with_safe_area(..)` 注入。 |

### 0.2 视觉色彩与排版令牌表

| 界面元素 | 视觉令牌／色值 | 几何与样式约束 |
| :--- | :--- | :--- |
| **Inspector 标题与图标** | 图标 `ic::MAXIMIZE_2`（或 `ic::SQUARE_DASHED`），着色 `pk::IC_CANVAS`（`#38BDF8`） | 复用 `insp_widgets::component_header`，折叠键 `Fold_UiSafeArea`，右侧菜单键 `CompMenu_UiSafeArea`。 |
| **Hierarchy 行尾徽标** | `SAFE`：启用态 `#38BDF8`，`enabled == false` 时降为 `pk::MUTED`（`#8B8B8B`） | 字号 `10.0 px` `FontKind::SansSemibold`，圆角胶囊，仅在挂载 `UiSafeArea` 的实体行显示。 |
| **Prefab 子字段覆盖条** | 左侧 `2 px` 宽竖条 `pk::IC_CANVAS`（`#38BDF8`）+ 标题 `pk::HI`（`#E7E7E7`） | `corner_radius: 0.0`；独立标记 `"ui_safe_area.{enabled, apply_left, apply_right, apply_top, apply_bottom}"`。 |
| **Game 工具栏预览按钮** | 默认态 `pk::TEXT`（`#CCCCCC`）；非 `DesktopNone` 或开启参考线时高亮 `pk::IC_CANVAS`（`#38BDF8`）；弹层展开态描边 `pk::PINK`（`#F0507A`） | 高度 `22.0 px`，置于 `GameToolbar` 内 `GameAspectBtn` 右侧紧邻位。 |
| **Game 排除带半透明遮罩** | 暗琥珀警示罩 `[0.96, 0.65, 0.14, 0.16]`（基于 `pk::WARN` `#F5A524` 降透明度） | 覆盖目标槽四侧物理不安全边带，`overlay: true`，`corner_radius: 0.0`，不拦截鼠标事件。 |
| **Game 全屏目标安全框线** | 青色实线 `[0.22, 0.74, 0.97, 0.90]`（`#38BDF8E6`） | 线宽 `1.0 px`，`overlay: true`，`corner_radius: 0.0`，标示 `ScreenSpaceOverlay` 安全边界。 |
| **Game 相机吸收安全框线** | 翠绿实线 `[0.18, 0.75, 0.44, 0.92]`（`pk::OK` `#2FBF71EB`） | 线宽 `1.0 px`，仅当活动相机存在信箱／柱箱／小窗裁切且与全屏安全框不重合时叠加绘制，标示 `ScreenSpaceCamera` 吸收后有效安全框。 |
| **`Scene · 2D` 选中节点安全父框** | 青色细辅线 `[0.22, 0.74, 0.97, 0.75]`（`#38BDF8BF`） | 线宽 `1.0 px`，`corner_radius: 0.0`，仅在 `Scene · 2D`（`view_id == 0`）选中启用 `UiSafeArea` 节点且非 Play 态时显示。 |
| **诊断提示文本色** | 误挂根告警 `pk::WARN`（`#F5A524`）；`WorldSpace`／旋转透传说明 `pk::MUTED`（`#8B8B8B`）；非法数值框 `pk::ERR`（`#F04D58`） | 复用 `canvas_binding_ui::wrapped_label` 按面板内宽自动折行，零横向截断。 |

### 0.3 自绘 UI 与渲染目标纯净三条铁律

1. **装饰子节点 `"::"` 命名冒泡铁律**：所有按钮、复选框、预设条目内部的图标与文本子节点 ID 必须包含 `"::"`（例如 `"GameSafeAreaBtn::label"`、`"SafeAreaLeftToggle::Label"`），保证指针命中准确冒泡至可交互父节点。
2. **细边框与参考线 `corner_radius: 0.0` 铁律**：所有 `1 px` 安全区边界线、排除带色块、分隔线及 Prefab `2 px` 覆盖条必须显式设置 `corner_radius: 0.0`。
3. **游戏 `FrameTarget` 绝对纯净铁律**：Game 视口安全区遮罩与边界线仅挂载于编辑器宿主 `UiTree` 的 `game_view` 装饰子节点（`overlay: true`），`Scene · 2D` 辅助线仅挂载于 `scene_view`（`view_id == 0`）。任何参考线**严禁写入游戏 `FrameTarget` 离屏纹理、`RenderTexture` 或 `me-player` 输出**。

---

## 1. 创建与挂载入口、拓扑拦截及撤销规范

### 1.1 四处创建与挂载入口矩阵

编辑器在对象创建菜单与组件挂载菜单中提供统一入口。当 `state.is_playing == true` 时，所有创建与挂载入口统一置灰并显示原因 `"Read-only while playing"`。

| 入口路径 | 菜单项文案 | 固定 Action ID | 启用前置条件与挂载动作 |
| :--- | :--- | :--- | :--- |
| `GameObject > UI > Safe Area`<br/>`Hierarchy 右键 / + > UI > Safe Area` | `Safe Area` | `CreateUiSafeAreaBtn` | • 编辑态常驻可用（置于 `Panel` 下方）。<br/>• **父节点自动决议**：① 当前选中实体位于某 `UiCanvas` 子树内且未锁定时，作为该选中实体的子节点创建；② 否则挂入按 `order_key` 排序的首个激活 `UiCanvas`；③ 若场景不存在激活 `UiCanvas`，在同一笔 `TransactionBatch` 内先创建默认根 `"Canvas"`（`UiCanvas::default()` + `CanvasScaler::default()` + 全屏 `RectTransform`），再在其下创建子项 `"SafeArea"`。<br/>• **默认作者参数**：`name = "SafeArea"`，`layer = 5 (UI)`，`RectTransform` 为全屏拉伸（`anchor_min = [0.0, 0.0]`, `anchor_max = [1.0, 1.0]`, `pivot = [0.5, 0.5]`, `anchored_position = [0.0, 0.0]`, `size_delta = [0.0, 0.0]`, `rotation_degrees = 0.0`），挂载 `UiSafeArea::default()`，**不附加 `UiImage`**（纯透明零绘制开销容器）。创建后自动选中 `"SafeArea"`、展开父节点并激活 `RectTool`。 |
| `Component > Layout > Safe Area`<br/>`Component > UI > Safe Area`<br/>`+ Add Component` 搜索 `"Safe Area"` | `Safe Area` | `Add2D_SafeArea` | • 未选中实体或实体已锁定时置灰。<br/>• **根画布拦截**：选中挂载 `UiCanvas` 的根实体（含嵌套子 `UiCanvas` 根）时，`Add2D_SafeArea` **强制置灰禁用**，右侧／悬停显示原因 `"Create Safe Area on a child under Canvas"`。<br/>• **防重拦截**：选中实体已含 `UiSafeArea` 时置灰并显示 `"Already added"`。<br/>• **对称补齐 `RectTransform`**：若目标普通子实体尚无 `RectTransform`，在同一笔 `TransactionBatch` 内先插入 `CanvasComponentEdit::Rect(Some(stretch_rect()))` 再插入 `CanvasComponentEdit::SafeArea(Some(UiSafeArea::default()))`。 |

### 1.2 创建与挂载的撤销／重做闭环

1. **菜单创建单步原子回退**：点击 `CreateUiSafeAreaBtn` 提交唯一 `1` 条 `TransactionBatch`（标签 `"Create UI Safe Area"`）。当触发无画布保底建根时，单次 `Ctrl+Z` 同时移除新建的 `"SafeArea"` 与自动补建的根 `"Canvas"`；单次 `Ctrl+Y` 完整恢复父子双实体及选中态。
2. **组件挂载对称剥离回退**：在无 `RectTransform` 的空子节点上点击 `Add2D_SafeArea` 提交唯一 `1` 条 `TransactionBatch`（标签 `"Add Safe Area"`）。单次 `Ctrl+Z` 同时剥离 `UiSafeArea` 与本次自动补挂的 `RectTransform`；在原本已有 `RectTransform` 的子节点（如既有 `Panel`）上挂载后按 `Ctrl+Z`，仅剥离 `UiSafeArea` 并原样保留原有 `RectTransform`。

---

## 2. Inspector `UiSafeArea` 字段布局、恢复默认、窄栏与诊断规范

### 2.1 `Fold_UiSafeArea` 字段定义与固定控件 ID

`Fold_UiSafeArea` 渲染于 `inspector_2d.rs` 的布局组件区（紧邻 `Layout Element` / `Content Size Fitter`）。组件包含五个持久化 `bool` 字段，默认值全部为 `true`：

| 字段名 | Inspector 标签 | 固定控件 ID | 默认值 | 交互与布局语义 |
| :--- | :--- | :--- | :---: | :--- |
| `enabled` | `Enabled` | `SafeAreaEnabledToggle` | `true` | 组件总开关。取消勾选后四边子开关置为视觉弱化态（仍保留原布尔值并允许预编辑），运行期跳过内缩直接透传常规父框。 |
| `apply_left` | `Left` | `SafeAreaLeftToggle` | `true` | 控制是否将有效父框左界夹取至画布根安全框 $\max(P.\min_x, S.\min_x)$。 |
| `apply_right` | `Right` | `SafeAreaRightToggle` | `true` | 控制是否将有效父框右界夹取至画布根安全框 $\min(P.\max_x, S.\max_x)$。 |
| `apply_top` | `Top` | `SafeAreaTopToggle` | `true` | 控制是否将有效父框上界夹取至画布根安全框 $\min(P.\max_y, S.\max_y)$（对应物理屏幕顶刘海 $I_T$）。 |
| `apply_bottom` | `Bottom` | `SafeAreaBottomToggle` | `true` | 控制是否将有效父框下界夹取至画布根安全框 $\max(P.\min_y, S.\min_y)$（对应物理屏幕底手势条 $I_B$）。 |

辅助快捷与菜单控件 ID 固定如下：
- 组件头折叠按钮：`Fold_UiSafeArea`
- 组件头右侧 `[⋮]` 菜单按钮：`CompMenu_UiSafeArea`
- 组件菜单重置项：`Reset2D_SafeArea`（文案 `"Reset"`）
- 组件菜单移除项：`Remove2D_SafeArea`（文案 `"Remove Component"`）
- 面板内四边全开快捷按钮：`SafeAreaApplyAllBtn`（文案 `"Apply All Edges"`，仅当至少有一边为 `false` 时显示）
- 只读有效内缩摘要行：`SafeAreaEffectiveSummary`

### 2.2 正常宽栏与 `< 260 px` 极窄栏双态布局图例

面板读取 `insp_widgets::inspector_available_width(tree, body)`，以 `iw < 260.0 px` 作为响应式断点，适配 `1600×900`、`1024×720` 与 `880×640`（右侧 `200 px` 极窄 Inspector）：

```text
【正常宽栏（iw >= 260 px）】
▾ ⤢ Safe Area (Fold_UiSafeArea)                                        ⋮
  Enabled                 [✓]                    (SafeAreaEnabledToggle)
  Apply Edges             [✓] Left    [✓] Right  (SafeAreaEdgesRow_H)
                          [✓] Top     [✓] Bottom (SafeAreaEdgesRow_V)
  ──────────────────────────────────────────────────────────────────────
  Effective Parent Inset  L 120.0 · T 0.0 · R 60.0 · B 36.0 (Canvas u)

【存在部分边关闭时（如 TopOnlyBanner：仅 Top 为 true）】
▾ ⤢ Safe Area (Fold_UiSafeArea)                                        ⋮
  Enabled                 [✓]
  Apply Edges             [ ] Left    [ ] Right
                          [✓] Top     [ ] Bottom
                          [ Apply All Edges ]    (SafeAreaApplyAllBtn)
  ──────────────────────────────────────────────────────────────────────
  Effective Parent Inset  L 0.0 · T 132.0 · R 0.0 · B 0.0 (Canvas u)

【极限窄栏（200 <= iw < 260 px，如 880×640 下 200 px Inspector）】
▾ ⤢ Safe Area                                                          ⋮
  [✓] Enabled
  Apply Edges
  [✓] Left      [✓] Right        <-- 双列等分 (每列 >= 80 px，热区 >= 20×22 px)
  [✓] Top       [✓] Bottom
  [ Apply All Edges ]            <-- 全宽按钮 (height: 22 px)
  ──────────────────────────────
  Inset: L 120 · T 0 · R 60 · B 36
```

- **极窄栏硬几何约束**：
  1. 当 `200.0 <= iw < 260.0` 时，`Enabled` 切换为左置复选框单行；`Apply Edges` 标题独占上行，`Left / Right` 与 `Top / Bottom` 排为两行双列等分网格（每列宽 `(inner - 8.0) * 0.5 >= 78.0 px`）；当 `iw < 190.0` 时自动退化为四行单列垂直排布。
  2. 所有复选框点击热区、快捷按钮及 `[⋮]` 菜单按钮尺寸均满足 `width >= 20.0 px, height >= 20.0 px`，零文本裁切、零控件交叠。

### 2.3 上下文拓扑诊断卡与一键修复动作

当 `UiSafeArea` 处于特殊层级上下文（如手写 `.mscene.ron` 挂载于根画布、位于 `WorldSpace` 画布或祖先存在旋转）时，`Fold_UiSafeArea` 顶部自动插入对应诊断提示：

| 触发条件 | 控件 ID 与视觉等级 | 提示文案 | 附带快捷动作 |
| :--- | :--- | :--- | :--- |
| **直接挂载于 `UiCanvas` 根实体**（手写存档或旧档载入） | `SafeAreaRootWarn`<br/>琥珀告警 `pk::WARN` | `"⚠ Safe Area on Canvas root is ignored. Attach it to a child container under Canvas."` | 编辑态显示 `[Extract Child SafeArea]`（`SafeAreaExtractChildBtn`，单事务在根下新建子 `"SafeArea"` 承接该组件并从根移除）或 `[Remove Component]`。运行态按 `(view_id, canvas, entity, issue)` 仅输出 **1 次** `SafeAreaOnCanvasRoot` 诊断。 |
| **祖先链累积旋转非零**（`rotation_degrees % 360.0 != 0.0`） | `SafeAreaRotatedHint`<br/>次级提示 `pk::MUTED` | `"ℹ Ancestor rotation is non-zero; Safe Area passes through parent rect without inset."` | 只读说明，无运行态报错刷屏。 |
| **所属画布为 `CanvasRenderMode::WorldSpace`** | `SafeAreaWorldSpaceHint`<br/>次级提示 `pk::MUTED` | `"ℹ Ignored in World Space Canvas (0 inset)."` | 只读说明，与 `CanvasScalerIgnored::label` 视觉口径一致。 |
| **无激活 `UiCanvas` 祖先的孤立节点** | `SafeAreaOrphanWarn`<br/>琥珀告警 `pk::WARN` | `"⚠ Outside active Canvas: Safe Area is inactive."` | 编辑态复用 `[Move Under Canvas]`（`FixOrphanUiBtn`）。 |
| **父节点 `UiLayoutGroup` 接管某轴**（且本节点 `ignore_layout == false`） | `SafeAreaLayoutDrivenHint`<br/>信息提示 `pk::INFO` | `"ℹ Controlled axis is driven by parent Layout Group."` | 明确告知受父布局组控制轴优先服从槽位分配，非受控轴正常应用安全区内缩。 |

### 2.4 Inspector 编辑、恢复默认与撤销／Prefab 流程

1. **单复选框切换零 `RectTransform` 污染**：
   - 编辑态每次点击 `SafeAreaEnabledToggle` 或任一边开关时，动作处理器仅提交 **`1` 条 `TransactionBatch`**（包含唯一操作 `SceneOp::EditCanvasComponent { entity, edits: vec![CanvasComponentEdit::SafeArea(Some(next))] }`，标签 `"Edit Safe Area"`）。
   - **铁律**：切换开关或撤销重做期间，**严禁**修改该实体或其后代实体的 `RectTransform` 作者字段（`RectTransform` 面板显示的 `Left / Right / Top / Bottom` 或 `Pos X / Pos Y / Width / Height` 保持 `0` 变动）。
   - Play 模式下点击复选框直接修改运行态 `World` 中的 `UiSafeArea` 并立即触发当帧重排预览，不写入编辑撤销栈；点击 `Stop` 后自动还原。
2. **作者组件恢复默认（`Reset` 与 `Apply All Edges`）**：
   - 点击右上角 `[⋮]`（`CompMenu_UiSafeArea`）展开两项：
     1. **`Reset`（`Reset2D_SafeArea`）**：将组件恢复为 `UiSafeArea::default()`（五项全 `true`），提交 `1` 条标签为 `"Reset Safe Area"` 的 `TransactionBatch`；当当前值已等于 `UiSafeArea::default()` 或处于 Play／锁定态时，该菜单项置灰禁用。
     2. **`Remove Component`（`Remove2D_SafeArea`）**：提交 `1` 条 `CanvasComponentEdit::SafeArea(None)` 事务（标签 `"Remove Safe Area"`）；单次 `Ctrl+Z` 原位恢复移除前的五项开关配置。
   - 当任一边开关为 `false` 时，点击面板内 `[Apply All Edges]`（`SafeAreaApplyAllBtn`）保持 `enabled` 当前值不变，将四边 `apply_*` 一键恢复为 `true`，提交 `1` 条事务。
3. **Prefab 五子键正交覆盖**：
   - Prefab 覆盖系统独立比对 `"ui_safe_area.enabled"`、`"ui_safe_area.apply_left"`、`"ui_safe_area.apply_right"`、`"ui_safe_area.apply_top"` 与 `"ui_safe_area.apply_bottom"`。
   - 实例仅取消勾选 `Bottom` 时，仅 `Bottom` 复选框旁显示 `2 px` 蓝色覆盖竖条；支持单字段 `Revert to Prefab` 与整组件还原（各记 `1` 条事务）。

---

## 3. Game 视口安全区预览、预设切换、边界显示与恢复默认

### 3.1 会话状态模型 `SafeAreaPreviewState` 与五档内置预设

`EditorState` 持有纯内存预览状态 `SafeAreaPreviewState`：

```rust
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SafeAreaPreset {
    #[default]
    DesktopNone,
    PhoneNotch,
    PhoneIsland,
    TabletGesture,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeAreaPreviewState {
    pub preset: SafeAreaPreset,
    pub orientation_override: Option<ScreenOrientation>,
    pub custom_insets: SafeAreaInsets,
    pub show_guides: bool,
}

impl Default for SafeAreaPreviewState {
    fn default() -> Self {
        Self {
            preset: SafeAreaPreset::DesktopNone,
            orientation_override: None,
            custom_insets: SafeAreaInsets::ZERO,
            show_guides: false,
        }
    }
}
```

五档设备预设参数与旋转换算规则（严格对齐 [canvas-safe-area.md](canvas-safe-area.md) §1.2.2 与 §1.6）：

| 枚举变体 | 下拉菜单显示名 | 工具栏简写 | `Portrait` 顶刘海 $C$ (`px`) | 底部手势条 $G$ (`px`) | 各方向有效物理内缩 `(left, top, right, bottom)` 派生公式 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **`DesktopNone`**（默认） | `Desktop (None)` | `Safe Area` | `0.0` | `0.0` | 四方向恒为 `(0.0, 0.0, 0.0, 0.0)`。 |
| **`PhoneNotch`** | `Phone Notch (96 / 48 px)` | `Notch` | `96.0` | `48.0` | • `Portrait`：`(0, 96, 0, 48)`<br/>• `LandscapeLeft`：`(96, 0, 0, 48)`<br/>• `LandscapeRight`：`(0, 0, 96, 48)`<br/>• `PortraitUpsideDown`：`(0, 0, 0, 96)`（$\max(96, 48) = 96$） |
| **`PhoneIsland`** | `Phone Island (132 / 68 px)` | `Island` | `132.0` | `68.0` | • `Portrait`：`(0, 132, 0, 68)`<br/>• `LandscapeLeft`：`(132, 0, 0, 68)`<br/>• `LandscapeRight`：`(0, 0, 132, 68)`<br/>• `PortraitUpsideDown`：`(0, 0, 0, 132)`（$\max(132, 68) = 132$） |
| **`TabletGesture`** | `Tablet Gesture (0 / 36 px)` | `Tablet` | `0.0` | `36.0` | 四方向恒为 `(0.0, 0.0, 0.0, 36.0)`。 |
| **`Custom`** | `Custom Insets (px)` | `Custom` | 用户输入 | 用户输入 | 直接读取当前方向下的四边物理像素输入 `custom_insets = (L, T, R, B)`，经 `sanitize_safe_insets(raw, slot)` 净化与超限比例钳制后生效。 |

**方向决议与 `GameAspect` 协同规则**：
1. 有效方向计算为 `eff_ori = preview.orientation_override.unwrap_or_else(|| ScreenOrientation::from_slot_size(slot.width, slot.height))`。
2. 当 `orientation_override == None`（UI 显示 `"Auto (From Slot)"`）时：在 `GameAspect::Ratio16x9` / `16:10` / `4:3` 或宽屏 `Free`（`gw >= gh`）下自动推导为 `LandscapeLeft`；切换 `GameAspect` 为 `Ratio9x16` 或拉窄视口使 `gw < gh` 时，自动切换为 `Portrait` 并同步旋转硬件刘海边！
3. 当用户显式选择 `Portrait`、`LandscapeLeft`、`LandscapeRight` 或 `PortraitUpsideDown` 时，`CanvasViewport.orientation` 锁定为该显式方向（支持在 `16:9` 下直接测试 `LandscapeLeft` 与 `LandscapeRight` 左右刘海翻转）。若显式方向横竖属性与当前 `slot` 宽高比相反（如 `slot` 为 `16:9` 横屏而显式选 `Portrait`），弹层底部展示柔和提示 `"Slot is landscape · Click [Swap 16:9 ↔ 9:16] to match aspect"`，点击 `Btn_GameSafeAreaSwapAspect` 即可一键翻转 `GameAspect`（绝不后台静默篡改用户的 `GameAspect` 选择）。

### 3.2 `GameToolbar` 响应式按钮与 `GameSafeAreaPopover` 弹层布局

#### 3.2.1 `GameToolbar` 窄栏多级降级规范

`GameSafeAreaBtn` 位于 `GameToolbar` 的 `GameAspectBtn` 紧右侧，遵循与 `viewport_tabs.rs` 一致的宽度断点：

| `GamePane` 宽度区间 | `GameSafeAreaBtn` 展现形态 | 颜色与状态指示 |
| :--- | :--- | :--- |
| **宽栏 `width >= 520 px`**（含 PixelPerfect 徽标时 `>= 660 px`） | 图标 `ic::SMARTPHONE` + 完整摘要 + 下拉箭头：<br/>• 默认态：`"Safe Area ▾"`<br/>• 激活态：`"Safe: Notch (LL) ▾"` / `"Safe: Island (P) ▾"` / `"Safe: Custom ▾"` | 默认 `pk::TEXT`；当 `preset != DesktopNone`、`orientation_override.is_some()` 或 `show_guides == true` 时高亮 `pk::IC_CANVAS`（`#38BDF8`）。 |
| **中窄栏 `360 <= width < 520 px`** | 短文案按钮：默认 `"Safe ▾"`，激活 `"Notch ▾"` / `"Island ▾"` / `"Custom ▾"` | 同上。 |
| **极窄栏 `width < 360 px`**（含 `< 250 px` tight 模式） | 纯图标按钮 `kit::icon_btn`（`22 × 22 px`，图标 `ic::SMARTPHONE` `13.0 px`） | 激活态图标与边框亮起 `pk::IC_CANVAS`，展开弹层时亮起 `pk::PINK`，确保 `< 250 px` 零横向挤压溢出。 |

#### 3.2.2 `GameSafeAreaPopover` 弹层结构与控件 ID

点击 `GameSafeAreaBtn` 打开浮动面板 `GameSafeAreaPopover`（`popup: true, fill_color: pk::POPOVER, shadow_blur: 18.0`，宽度 `min(284.0, win_w - 8.0)`，屏幕边缘自动防越界钳制）：

```text
┌─ Safe Area Simulator (Session Only) ────────── [Reset] ─┐ (Btn_GameSafeAreaReset)
│ Device Preset                                           │
│   (•) Desktop (None)            0 / 0 px                │ (Pick_SafePreset_DesktopNone)
│   ( ) Phone Notch              96 / 48 px               │ (Pick_SafePreset_PhoneNotch)
│   ( ) Phone Island            132 / 68 px               │ (Pick_SafePreset_PhoneIsland)
│   ( ) Tablet Gesture            0 / 36 px               │ (Pick_SafePreset_TabletGesture)
│   ( ) Custom Insets (px)                                │ (Pick_SafePreset_Custom)
│   ┌─ Custom Physical Insets (px) ─────────────────────┐ │ (仅 preset == Custom 时展开)
│   │ Left  [ 80.0 ]   Right  [ 40.0 ]                  │ │ (Edit_SafeInsetL / R)
│   │ Top   [  0.0 ]   Bottom [ 24.0 ]  [Swap L↔R]      │ │ (Edit_SafeInsetT / B / Btn_SafeSwapLR)
│   └───────────────────────────────────────────────────┘ │
│ Orientation                                             │
│   [ Auto (LL) ] [ LL ] [ P ] [ LR ] [ PU ]              │ (Btn_SafeOri_{Auto,LL,P,LR,PU})
│   [ Swap Aspect 16:9 ↔ 9:16 ]                           │ (Btn_GameSafeAreaSwapAspect)
│ Overlay Guides                                          │
│   [✓] Show Safe Area Guides in Game View                │ (Chk_GameSafeAreaGuides)
│ ─────────────────────────────────────────────────────── │
│ Active: 1280×720 · LL · Insets (80, 0, 40, 24) px       │ (Lbl_GameSafeAreaTelemetry)
└─────────────────────────────────────────────────────────┘
```

- **预设与自定义衔接**：当用户从 `PhoneNotch`（当前解算为 `(96, 0, 0, 48)`）点击切换至 `Custom` 且 `custom_insets` 仍为全 `0` 时，编辑器保留 `custom_insets` 当前可编辑值（初始为 `0, 0, 0, 0`，输入框支持直接键入任意物理像素值）；当用户在 `Edit_SafeInset{L,T,R,B}` 输入负数或非数字时：
  - 非数字字符（如 `"abc"`）：输入框描红框 `pk::ERR`，按 `Esc` 或失焦回退上一有限值；
  - 有限负值或超视口大值（如 `-10` 或 `2000`）：送入底层 `M1b` `sanitize_safe_insets` 管线（负值归 `+0.0` 并输出单次去重 `InvalidInset` 诊断，对边之和超过 `slot` 宽高时按比例平滑收敛至接缝 `l_out + r_out == slot.width`，弹层 `Lbl_GameSafeAreaTelemetry` 实时显示净化后的实际生效像素值）。
- **临时预览一键恢复默认（`Btn_GameSafeAreaReset`）**：
  - 点击弹层右上角 `[Reset]`（当 `SafeAreaPreviewState != Default::default()` 时可点，已处于默认态时置灰），立即将 `preset` 置为 `DesktopNone`、`orientation_override` 置为 `None`、`custom_insets` 置为 `SafeAreaInsets::ZERO`、`show_guides` 置为 `false`。
  - 重置后当帧重算 `Game` 与 `Scene` 参考视口布局，撤销栈新增 **`0` 条事务**，`scene_dirty` 保持不变。

### 3.3 安全区边界显示规范（Game 装饰层与 `Scene · 2D` 联动）

1. **开关自动联动与手动独立控制**：
   - 从 `DesktopNone` 首次切换至任意非零预设（`PhoneNotch` / `PhoneIsland` / `TabletGesture` / `Custom`）时，自动将 `show_guides` 置为 `true`，无需额外二次点击即可看见安全边界；用户随后可随时勾选或取消 `Chk_GameSafeAreaGuides`（取消勾选后安全区内缩继续对布局生效，仅隐藏参考线框，便于纯净检视 UI 成品视觉）。
   - 点击 `[Reset]` 恢复默认时，`show_guides` 同步复位为 `false`。
2. **Game 视口装饰层几何绘制（仅在 `show_guides == true` 且视口非挂起有效态时绘制）**：
   - 设 `game_view` 逻辑槽矩形宽为 `gw`、高为 `gh`，目标像素尺寸为 `[W_T, H_T]`，经 `M1b` 净化后的物理安全边界折算至 `game_view` 局部逻辑坐标为 `[x_min, y_min] -> [x_max, y_max]`：
     - **四侧物理排除带半透明罩**（`game_view::safe_area_band_{top,bottom,left,right}`）：以不重叠四条矩形拼接覆盖 `[0, 0, gw, y_min]`、`[0, y_max, gw, gh - y_max]`、`[0, y_min, x_min, y_max - y_min]`、`[x_max, y_min, gw - x_max, y_max - y_min]`，填充暗琥珀色 `[0.96, 0.65, 0.14, 0.16]`（避免四角二次叠加变深）。
     - **全屏目标安全框线**（`game_view::safe_area_rect_overlay`）：在 `[x_min, y_min, x_max - x_min, y_max - y_min]` 绘制 `1.0 px` 青色实线框 `#38BDF8E6`。
     - **相机信箱吸收后有效安全框线**（`game_view::safe_area_rect_camera`）：当场景存在活动 `ScreenSpaceCamera` 画布且相机可见框 $V \subset T$（如 `PixelPerfectCamera2D` 信箱／柱箱模式）导致相机有效安全交集框 $[x_0, y_0] \to [x_1, y_1]$ 异于全屏安全框时，额外叠加绘制 `1.0 px` 翠绿实线框 `#2FBF71EB`，直观呈现黑边完全吸收或部分抵扣后的真实相机 UI 安全边界！
3. **`Scene · 2D` 参考视口同步与辅助线**：
   - `EditorState::canvas_reference` 同步携带当前 `SafeAreaPreviewState` 解析出的 `safe_insets` 与 `orientation`，保证 `Scene · 2D` 与 `Game` 视口看到的 UI 锚点排布 100% 一致（消除编辑视口与运行视口错位）。
   - 在 `Scene · 2D`（`view_id == 0`）非 Play 态下选中启用态 `UiSafeArea` 子节点且 `show_gizmos == true` 时，以 `1.0 px` `#38BDF8BF` 绘制该节点派生后的 `effective_parent_rect` 辅助框 `scene_view::safe_area_guide`。

---

## 4. 作者配置与临时预览参数的保存及状态隔离规则

本节明确界定持久化作者数据与临时会话预览参数在磁盘存档、撤销历史、脏标及 `Play / Stop` 生命周期中的严格边界：

| 维度 | 作者配置（`UiSafeArea` 组件及挂载层级） | Game 视口临时预览参数（`SafeAreaPreviewState`） |
| :--- | :--- | :--- |
| **数据载体与归属** | ECS `World` 实体组件 `me_scene::UiSafeArea { enabled, apply_left, apply_right, apply_top, apply_bottom }`。 | `EditorState.safe_area_preview` 纯内存结构体 `{ preset, orientation_override, custom_insets, show_guides }`。 |
| **场景与预制体保存（`Ctrl+S` / Apply Prefab）** | **写入磁盘**：序列化至 `.mscene.ron` 的 `EntityRecord.ui_safe_area`、`.mscene.bin`（`MSCENE{N+1:02}`）及 `.prefab.ron`。未挂载 `UiSafeArea` 的实体受 `skip_serializing_if = "Option::is_none"` 约束写出 **`0` 字节增量**；不含 `UiSafeArea` 的旧场景往返保存保持 **`0` 字节差异**。 | **严禁写入任何项目文件**：绝不写入 `.mscene.ron`、`.mscene.bin`、`.prefab.ron`、`project.ron` 或任何 `.meta` 文件。 |
| **编辑器全局配置持久化（`EditorSettings`）** | 不写入全局 `EditorSettings`。 | **仅限当次进程内存会话，严禁写入磁盘 `EditorSettings`**：重启编辑器或启动新的 `--nographics` 进程时，恒确定性初始化为 `DesktopNone + None + ZERO + show_guides: false`，杜绝上次调试残留异形屏边距污染桌面新会话。 |
| **对其他实体 `RectTransform` 的影响** | **非破坏性求解**：仅在 `me-ui-bridge` 布局求解期动态计算 `effective_parent_rect`，**严禁**回写或修改自身及子孙实体的作者 `RectTransform`。 | **零作者数据改动**：切换预设、旋转方向或输入自定义边距时，ECS `World` 内全部实体的 `RectTransform` 与 `UiSafeArea` 字节级保持不变。 |
| **撤销／重做栈（`TransactionLog`）与 `scene_dirty`** | **计入撤销栈并置脏场景**：编辑态创建、挂载、移除、重置及切换五个布尔开关均生成 `1` 条 `TransactionBatch` 并将 `scene_dirty` 置为 `true`（标题栏场景名显示 `*`）。 | **`0` 事务、`0` 脏标**：切换设备预设、切换方向、修改 `Custom` 边距、开关 `show_guides` 或点击 `[Reset]` 均**不生成** `TransactionBatch`（撤销栈长度增量 `== 0`），且**不改变** `scene_dirty` 状态。 |
| **`Enter Play -> Stop` 生命周期** | `Enter Play` 前备份编辑态快照；Play 期间脚本或临时点击 Inspector 修改的 `UiSafeArea` 在点击 `Stop` 时 **100% 回滚**至 `Enter Play` 前的作者配置，同步恢复编辑态撤销栈与 `pre_play_dirty`。 | **跨 `Play / Stop` 会话保持**：`Enter Play` 继承当前 `SafeAreaPreviewState` 直接在设备预览下运行；Play 期间在 `GameToolbar` 切换方向或预设后点击 `Stop`，保留当前 `SafeAreaPreviewState` 会话值并按还原后的作者场景立即重算一次视口布局。 |
| **切换／新建场景（`File > Open / New Scene`）** | 从新场景磁盘文件加载对应实体的 `UiSafeArea` 配置。 | 保持当前编辑器会话已选的 `SafeAreaPreviewState`（便于在多张 HUD 场景间使用同一机型预设连续走查），直至点击 `[Reset]` 或关闭编辑器。 |
| **构建导出（Windows / WebGPU / Android）** | 随场景资产打入导出包，在目标平台运行期按真实宿主上报的 `SafeAreaInsets` 与 `ScreenOrientation` 生效。 | **完全剥离**：导出包不包含编辑器模拟预设状态；桌面独立 Player 默认恒为 `SafeAreaInsets::ZERO`，WebGPU 与 Android 读取真实设备刘海／手势条。 |

---

## 5. `SA-01`～`SA-07` 可复现界面走查步骤与验收清单

以下走查步骤将基线、非对称边距、单边开关、嵌套幂等、横竖屏切换、DPI 缩放、像素相机信箱裁切、重复通知短路及无效视口自愈逐一映射至 [canvas-safe-area.md](canvas-safe-area.md) §2.3（`E1..E4`）与 §3.2–§3.3（`SA-01..SA-07`）的原创夹具与精确真值。所有目标像素框 `(x, y, w, h)` 均以左上角为原点。

### 5.1 映射 `SA-01`～`SA-07` 的七步走查规程

#### 步骤 1 — 映射 `SA-01`：桌面默认零边距基线、挂载撤销与恢复默认走查
1. **夹具与参数**：打开 `assets/canvas-safe-area/scenes/MainSafeArea.mscene.ron`，确认 `GameToolbar` 默认处于 `Desktop (None)`（`1280×720, dpi=1.0, insets=(0, 0, 0, 0), LandscapeLeft`）。
2. **界面与几何核对**：
   - 在 Hierarchy 选中 `#12 SafeRoot`，核对行尾显示青色 `SAFE` 徽标，Inspector `Fold_UiSafeArea` 五个复选框全为 `[✓]`，`Effective Parent Inset` 显示全 `0.0`。
   - 核对 `SafeRoot` 与 `#30 NestedSafeProbe` 像素框均为 `(0, 0, 1280, 720)`，`#21 TopLeftBtn` 为 `(0, 0, 80, 40)`，`#24 BottomRightBtn` 为 `(1200, 680, 80, 40)`，`#50 TopOnlyBanner` 为 `(0, 60, 1280, 20)`，`#31 NestedLeftBadge` 为 `(0, 340, 60, 40)`。
   - 核对首像素 `(0, 0) = [0, 255, 0]`，右内缘 `(79, 39) = [0, 255, 0]`，右外 `1px` `(80, 20) = [24, 72, 104]`；Play 态点击 `(40, 20)` 命中 `TopLeftBtn (count=1)`，`Marker_TopLeft` 中心 `(592, 360)` 变为 `[255, 255, 255]`。
3. **挂载拦截与撤销核对**：
   - 编辑态选中 `#10 RootCanvas`，打开 `Component > Layout`：确认 `Safe Area`（`Add2D_SafeArea`）置灰禁用并提示 `"Create Safe Area on a child under Canvas"`。
   - 点击 `GameObject > UI > Safe Area`（`CreateUiSafeAreaBtn`）：确认新建纯透明全屏拉伸子容器 `"SafeArea"`（无 `UiImage`），按一次 `Ctrl+Z` 完整撤除。

#### 步骤 2 — 映射 `SA-02`（算例 `E1`）：非对称边距、单边开关、嵌套零双扣与参考线隔离走查
1. **夹具与参数**：保持 `MainSafeArea.mscene.ron`（`1280×720, dpi=1.0`），打开 `GameSafeAreaBtn` 弹层，选择 `Custom Insets (px)`，输入 `Left = 80, Top = 0, Right = 40, Bottom = 24`，方向选 `LL (LandscapeLeft)`。
2. **界面与保存隔离核对**：
   - 确认切换预设后 `show_guides` 自动开启，视口左侧 `80px`、右侧 `40px`、底部 `24px` 呈现半透明暗琥珀遮罩，目标框 `(80, 0, 1160, 696)` 呈现 `1 px` 青色实线；同时确认标题栏**未出现 `*`（`scene_dirty == false`）**，撤销栈新增 `0` 条，且离屏抓取的 `FrameTarget` 纹理完全不含参考线颜色。
3. **像素与命中真值核对**：
   - `SafeRoot` 与 `NestedSafeProbe` 像素框收敛至 `(80, 0, 1160, 696)`，`TopLeftBtn = (80, 0, 80, 40)`。
   - 原零边距中心 `(40, 20)` 现处左刘海禁区，像素为 `FullBleedBg [32, 36, 44]`，点击 **`0` 命中**；左界外 `(79, 20) = [32, 36, 44]`，左界内 `(80, 20) = [0, 255, 0]`；新中心 `(120, 20) = [0, 255, 0]`，点击命中 `TopLeftBtn (count=1)`，`Marker_TopLeft` 中心 `(612, 348)` 变 `[255, 255, 255]`。
   - 右禁区 `(1240, 676)` 与底手势条禁区 `(1200, 696)` 均为 `[32, 36, 44]`，点击均 **`0` 命中**。
   - **单边开关核对**：选中 `#50 TopOnlyBanner`（仅 `Top` 勾选，显示 `[Apply All Edges]` 按钮），核对其横向铺满左右禁区，采样 `(40, 70)` 与 `(1260, 70)` 均为品红 `[255, 0, 255]`。
   - **嵌套幂等核对**：选中 `#31 NestedLeftBadge`（父 `#30 NestedSafeProbe` 与祖父 `#12 SafeRoot` 双重开启四边安全区），采样 `(110, 348)` 为纯蓝 `[0, 0, 255]`（像素框 `(80, 328, 60, 40)`，严格 `1×` 内缩零双扣）。
   - **开关单步撤销核对**：编辑态选中 `#12 SafeRoot`，取消勾选 `SafeAreaLeftToggle`，确认左边界立即扩回 `x = 0` 且 `RectTransform` 作者字段保持 `[0, 0, 0, 0]` 不变；按 `Ctrl+Z` 单步恢复 `x = 80`。

#### 步骤 3 — 映射 `SA-03`（算例 `E1 -> E2`）：横竖屏三态连续切换与点击热区同帧迁移走查
1. **夹具与参数**：在 `MainSafeArea.mscene.ron` 下按序切换三组帧参数（无头脚本注入或 Game 预览切换方向与尺寸）：
   - **态 3A（`LandscapeLeft`）**：`1280×720, insets=(80, 0, 40, 24)` -> `SafeRoot = (80, 0, 1160, 696)`，点击 `(120, 20)` 命中 `TopLeftBtn (count=1)`。
   - **态 3B（`Portrait`）**：切换至竖屏 `720×1280, insets=(0, 88, 0, 34)` -> 逻辑尺寸变为 `[1080, 1920]`，`SafeRoot = (0, 88, 720, 1158)`，`TopLeftBtn = (0, 88, 80, 40)`，`TopRightBtn = (640, 88, 80, 40)`，`TopOnlyBanner = (0, 148, 720, 20)`。核对顶界外 `(40, 87) = [32, 36, 44]`、顶界内 `(40, 88) = [0, 255, 0]`、横幅 `(40, 158) = [255, 0, 255]`；点击旧横屏坐标 `(120, 20)` **`0` 命中**；同帧点击新中心 `(40, 108)` 命中 `TopLeftBtn (count=2)`，点击 `(680, 108)` 命中 `TopRightBtn (count=1)`。
   - **态 3C（`LandscapeRight`）**：切换至右横屏 `1280×720, insets=(40, 0, 80, 24)`（或在内置预设 `PhoneNotch / PhoneIsland` 下点击 `LL <-> LR` 观察刘海从左移至右） -> `SafeRoot = (40, 0, 1160, 696)`，`TopLeftBtn = (40, 0, 80, 40)`，`TopRightBtn = (1120, 0, 80, 40)`。核对 `(39, 20) = [32, 36, 44]`、`(40, 20) = [0, 255, 0]`、右刘海禁区 `(1200, 20) = [32, 36, 44]`；点击旧竖屏 `(40, 108)` 与右禁区 `(1200, 20)` 均 **`0` 命中**，点击新中心 `(1160, 20)` 命中 `TopRightBtn (count=2)`。
2. **非破坏性核对**：三次旋转后检查所有实体的 `RectTransform` 作者值与 `scene_dirty` 标志，确认零篡改、零脏标。

#### 步骤 4 — 映射 `SA-04`（算例 `E3`）：不同 DPI 缩放物理边界恒定与控件 `2×` 放大走查
1. **夹具与参数**：打开场景 2 `assets/canvas-safe-area/scenes/LetterboxAndDpiSafeArea.mscene.ron`，设置 `1280×720, ConstantPixelSize = 1.0, insets=(80, 40, 0, 24), LandscapeLeft`，对比 **工况 4A（`dpi_scale = 1.0`）** 与 **工况 4B（`dpi_scale = 2.0`）**。
2. **真值核对**：
   - 根画布逻辑尺寸由 `[1280, 720]`（$S_{\text{canvas}} = [80, 24] \to [1280, 680]$）折半为 `[640, 360]`（$S_{\text{canvas}} = [40, 12] \to [640, 340]$），但**目标像素安全框在两档 DPI 下严格恒等于 `(80, 40, 1200, 656)`**（`(79, 60) = [24, 32, 48]`，`(80, 40) = [0, 255, 255]`）。
   - `CameraTopLeftBtn` 目标像素框从 `(80, 40, 120, 60)` 放大 `2×` 至 **`(80, 40, 240, 120)`**；`OverlayTopRightBtn` 从 `(1160, 40, 120, 60)` 放大 `2×` 至 **`(1040, 40, 240, 120)`**。
   - 探针坐标 `(260, 120)` 与 `(1100, 120)`：在 `dpi = 1.0` 下均落在按钮外（像素 `[16, 56, 72]`，点击 **`0` 命中**）；切换至 `dpi = 2.0` 后当帧落入放大按钮内（像素分别为 `[0, 255, 255]` 与 `[255, 0, 255]`，点击**双双命中**）。

#### 步骤 5 — 映射 `SA-05`（算例 `E4`）：像素相机信箱裁切吸收、黑边交互隔离与双框参考线走查
1. **夹具与参数**：保持 `LetterboxAndDpiSafeArea.mscene.ron`，注入 `1024×768, dpi=1.0, insets=(60, 80, 0, 140), LandscapeLeft`。此时 `MainCamera`（`PixelPerfectCamera2D 320×180`）取 `3×` 整数画幅 `R = V = (32, 114, 960, 540)`（左右柱箱黑边各 `32px`，上下信箱黑边各 `114px`）。
2. **视觉参考线与吸收真值核对**：
   - 开启 `show_guides` 时，Game 装饰层同时清晰呈现青色全屏 `Overlay` 安全框 `(60, 80, 964, 548)` 与翠绿色 `Camera` 吸收后有效安全框 `(60, 114, 932, 514)`。
   - **左柱箱部分吸收**（`60 - 32 = 28px`）：左黑边 `(16, 200) = [0, 0, 0]` 与残余排除带 `(46, 200) = [24, 32, 48]` 点击均 **`0` 命中**。
   - **顶信箱完全吸收**（`80 <= 114`，残余 `0px`）：顶黑边末行 `(60, 113) = [0, 0, 0]`，紧接首行 `(60, 114) = [0, 255, 255]`（`CameraTopLeftBtn` 直接贴齐相机可见顶边）；点击 `(120, 144)` 命中 `CameraTopLeftBtn`。
   - **底信箱部分吸收**（`140 - 114 = 26px`）：按钮底内缘 `(932, 627) = [255, 255, 0]`，残余排除带 `(932, 628) = [24, 32, 48]`，底黑边 `(932, 654) = [0, 0, 0]`；点击 `(932, 598)` 命中 `CameraBottomRightBtn (count=1)`。
   - **无安全区越界裁剪与 `Overlay` 全屏覆盖**：`CameraBleedProbeBtn` 伸入顶黑边的上半部 `(512, 104) = [0, 0, 0]` 点击 **`0` 命中**，`V` 内下半部 `(512, 124) = [255, 0, 0]` 点击命中（`count=1`）；黑边之上的 `OverlayTopRightBtn (1008, 96) = [255, 0, 255]` 与 `OverlayBottomLeftBtn (120, 598) = [0, 255, 0]` 正常绘制并命中。

#### 步骤 6 — 映射 `SA-06`（`M1c`）：重复通知幂等短路与按压捕获保持走查
1. **步骤与断言**：在 `MainSafeArea.mscene.ron` 下：
   - 连续发送 `3` 次相同度量 `SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft)`（或在 `GameSafeAreaPopover` 重复点击当前已激活的预设项）：验证 `rebuild_delta` 序列精确为 **`(1, 0, 0)`**。
   - 在 `(120, 676)` 按下左键捕获 `#23 BottomLeftBtn` 不松手 -> 连续注入 `2` 条相同 `SetFrameMetrics` -> 在 `(120, 676)` 释放左键：验证中途 `rebuild_delta == 0`、**`0` 次 `PointerAction::Cancel`**、按钮按下态不丢失，释放时精确触发 **`BottomLeftBtn count=1`**。

#### 步骤 7 — 映射 `SA-07`（`M1a` + `C3`）与窄栏：无效视口挂起自愈及 `200 px` 窄栏几何走查
1. **无效尺寸挂起与自愈恢复核对**（对应窗口最小化、拖拽分割条将 `GamePane` 压至 `0` 高后再拉开，或执行事件脚本）：
   - 在 `MainSafeArea.mscene.ron`（`1280×720, (80, 0, 40, 24)`）下执行 `Press(1200, 676)` 按住 `#24 BottomRightBtn`。
   - 注入 `SetFrameMetrics(0, 0, 1.0, (80, 0, 40, 24), LandscapeLeft)`：当帧进入 `suspended = true, rebuild_delta = 0`，清空活动节点与 `last_applied_metrics`（挂起期间不绘制安全区参考线且 `0` 命中），精确发出**唯一 `1` 次**取消（`Canvas cancel: reason=ZeroViewport`）并将未松左键锁存为 `Suppressed`。
   - 连续注入第二个无效尺寸 `SetFrameMetrics(1280, 0, ...)`：保持 `suspended = true, rebuild_delta = 0`，新增 **`0` 次**取消（严禁重复告警刷屏）。
   - 恢复合法尺寸 `SetFrameMetrics(1280, 720, 1.0, (80, 0, 40, 24), LandscapeLeft)`：当帧立即自愈 `suspended = false, rebuild_delta = 1`。
   - 发送挂起前残留的孤立 `Release(1200, 676)`：仅解除 `Suppressed` 锁存，产生 **`0` 次点击**；紧接执行全新的 `Press(1200, 676) + Release(1200, 676)`：正常触发 **`BottomRightBtn count=1`**，`Marker_BottomRight` 中心 `(708, 348)` 变 `[255, 255, 255]`。
2. **双处极限窄栏与 `Play / Stop` 走查**：
   - 将窗口调至 `880×640` 并将右侧 Inspector 收窄至 `200 px`、将 `GamePane` 收窄至 `< 250 px`：确认 `Fold_UiSafeArea` 自动切换为双列等分网格，`GameSafeAreaBtn` 自动降级为 `22×22 px` 图标钮，`GameSafeAreaPopover` 贴屏内侧完整展开，所有可交互节点 `width >= 20 px, height >= 20 px`，零横向裁切、零重叠。
   - 在 `PhoneIsland` 预设下执行 `Enter Play -> 临时取消勾选 SafeRoot.Enabled -> Stop -> Click [Reset] in GameSafeAreaPopover`：验证 `Stop` 恢复 `SafeRoot.Enabled == true` 且保留 `PhoneIsland` 预览；点击 `[Reset]` 一键回到 `Desktop (None)` 零边距基线。

### 5.2 标准后台零残留复现命令

批次验收在系统临时目录或 `tmp/docs-artifacts/testing-batches/canvas-safe-area` 下的随机子目录执行，并在 `finally` 块强制清理（严禁向 `docs/` 写入截图或日志；若需人工抽检抓图，必须先将图片压缩至长边 `<= 1024 px` 且体积 `<= 250 KB`，单轮最多读取 `2` 张）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("me-safe-area-ue-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-platform -p me-ui -p me-scene -p me-ui-bridge -p me-editor -p me-player -- safe_area
    if ($LASTEXITCODE -ne 0) { throw "safe_area unit tests failed" }

    cargo build --locked --release -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) Editor 无窗口全链路验证（挂载/根禁用/单步撤销/窄栏盒模型/保存隔离/参考线零污染/SA-01..SA-07 双端对账）
    & .\target\release\me-editor.exe --nographics --verify-canvas-safe-area "$stage\editor"
    if ($LASTEXITCODE -ne 0) { throw "verify-canvas-safe-area failed ($LASTEXITCODE)" }

    # 2) Player 无窗口夹具脚本验证（SA-01..SA-07 像素、点击计数、rebuild_delta 与 ZeroViewport 单次取消）
    $proj = "$stage\editor\project"
    & .\target\release\me-player.exe --project $proj `
        --scene 'assets/canvas-safe-area/scenes/MainSafeArea.mscene.ron' `
        --width 1280 --height 720 `
        --canvas-event-script (Join-Path $proj 'assets/canvas-safe-area/repros/main-safe-area-events.ron') `
        --headless-capture "$stage\main-safe.png"
    if ($LASTEXITCODE -ne 0) { throw "me-player main-safe-area replay failed ($LASTEXITCODE)" }

    & .\target\release\me-player.exe --project $proj `
        --scene 'assets/canvas-safe-area/scenes/LetterboxAndDpiSafeArea.mscene.ron' `
        --width 1280 --height 720 `
        --canvas-event-script (Join-Path $proj 'assets/canvas-safe-area/repros/letterbox-dpi-events.ron') `
        --headless-capture "$stage\letterbox-dpi.png"
    if ($LASTEXITCODE -ne 0) { throw "me-player letterbox-dpi replay failed ($LASTEXITCODE)" }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

### 5.3 实现后界面走查逐项验收清单（`CSAU-01`～`CSAU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`CSAU-01`** | **架构门禁与行数预算** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`；高水位文件零业务逻辑堆叠，`safe_area.rs` 与 `headless_canvas/safe_area.rs` 均 `<= 280` 行。 |
| **`CSAU-02`** | **创建与根挂载拦截** | `CreateUiSafeAreaBtn` 支持选中子树挂载、首画布挂载与无画布同事务保底建根，默认生成无 `UiImage` 纯透明全屏拉伸容器；选中 `UiCanvas` 根时 `Add2D_SafeArea` 置灰并提示 `"Create Safe Area on a child under Canvas"`。 |
| **`CSAU-03`** | **五字段布局与拓扑诊断** | `Fold_UiSafeArea` 准确渲染 `Enabled / Left / Right / Top / Bottom`、`[Apply All Edges]` 与有效内缩摘要；根误挂、`WorldSpace`、非零旋转祖先与孤立节点提示准确且运行态去重不刷屏。 |
| **`CSAU-04`** | **两套恢复默认解耦** | `CompMenu_UiSafeArea > Reset` 恢复 `UiSafeArea` 五项为 `true` 并记 `1` 条事务（默认态置灰）；`Btn_GameSafeAreaReset` 一键复位 `SafeAreaPreviewState` 至 `DesktopNone + Auto + ZERO + show_guides: false` 且 `0` 事务、`scene_dirty` 不变。 |
| **`CSAU-05`** | **单步撤销与非破坏求解** | 创建、保底建根、对称补齐 `RectTransform` 挂载、五开关切换与组件移除均支持单次 `Ctrl+Z / Ctrl+Y` 精确往返；全程任何实体的作者 `RectTransform` 保持 `0` 篡改。 |
| **`CSAU-06`** | **作者配置与临时预览保存隔离** | `UiSafeArea` 正常存入 `.mscene.ron` / `.mscene.bin` / `.prefab.ron`，不含该组件的旧档往返 `0` 字节差异；`SafeAreaPreviewState` 严禁写入任何场景、工程或 `EditorSettings` 文件，新进程恒默认 `DesktopNone`。 |
| **`CSAU-07`** | **预设旋转置换与异常净化** | `DesktopNone`、`PhoneNotch (96/48)`、`PhoneIsland (132/68)`、`TabletGesture (0/36)` 在四方向下严格匹配 `rotate_cutout_from_portrait` + `max(C, G)`；`Custom` 非有限／负值归零并单次报 `InvalidInset`，超视口按比例收敛至接缝。 |
| **`CSAU-08`** | **参考线双框区分与 `FrameTarget` 纯净** | `show_guides` 在宿主 `UiTree` 装饰层（`overlay: true, corner_radius: 0.0`）绘制暗琥珀排除带、青色全屏安全框及像素相机翠绿吸收框；游戏 `FrameTarget` 与 `me-player` 纹理 `0` 像素污染。 |
| **`CSAU-09`** | **`SA-01`～`SA-03` 像素与旋转热区对账** | 零边距、非对称 `(80, 0, 40, 24)`、`TopOnlyBanner` 单边内缩、`NestedSafeProbe` 零双扣，以及 `LandscapeLeft -> Portrait -> LandscapeRight` 连续旋转下的像素采样与按钮点击计数 100% 匹配真值表。 |
| **`CSAU-10`** | **`SA-04`～`SA-05` DPI 与像素相机吸收对账** | `dpi=1.0` 与 `dpi=2.0` 物理安全框恒为 `(80, 40, 1200, 656)` 且按钮精确 `2×` 放大；`1024×768` 像素相机左／底部分吸收、顶完全吸收、黑边越界裁剪及 `Overlay` 命中 100% 匹配真值表。 |
| **`CSAU-11`** | **`SA-06`～`SA-07` 幂等短路与挂起自愈** | 连续相同度量 `rebuild_delta == (1, 0, 0)` 且保持在途按压不取消；`0×0 -> 1280×0 -> 1280×720` 仅派发唯一 `1` 次 `ZeroViewport` 取消、抑制孤立释放误触并在恢复当帧自愈重建。 |
| **`CSAU-12`** | **双处极窄栏与 `Play / Stop` 隔离** | `200 px` Inspector 与 `< 250 px` `GameToolbar` 下全部可交互控件 `>= 20×20 px`、零裁切零交叠；`Stop` 完整回滚运行期组件改动并保留当前会话 `SafeAreaPreviewState`，验证临时目录零残留。 |
