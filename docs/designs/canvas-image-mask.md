# Canvas 图像遮罩与嵌套裁剪规格（`UiMask`）

- **任务编号**：`task_37ee3b8f`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2B 进阶（Canvas 异形图像遮罩、混合裁剪与输入闭环）
- **前置规格**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-standard-controls.md](canvas-standard-controls.md) · [canvas-focus-navigation.md](canvas-focus-navigation.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [frame-debugger.md](frame-debugger.md)
- **核对源码基线**：`crates/me-scene/src/{canvas.rs, canvas_controls.rs, format.rs, canvas_transaction.rs}`（当前 `SCENE_SCHEMA_VERSION = 12` / `MSCENE12`）、`crates/me-ui/src/canvas_clip.rs`、`crates/me-ui-bridge/src/{canvas.rs, canvas_projection.rs, canvas_draw.rs, canvas_input.rs, canvas_scroll.rs, canvas_input_field.rs}`、`crates/me-gpu/src/{ordered_quad.rs, projected_quad.rs, ordered_quad.wgsl}`、`crates/me-render/src/{frame_2d.rs, sprite_assets.rs}`、`crates/me-player/src/presentation.rs`、`scripts/check-arch.py`

---

图像自身的可选指针采样见 [Canvas Image Alpha 命中](canvas-image-alpha-hit.md)。

## 1. 范围、模块职责与 `UiMask` 组件契约

本规格在三模式 Canvas 投影（`ScreenSpaceOverlay`、`ScreenSpaceCamera`、`WorldSpace`）与 `RectMask2D` 有向几何裁剪链（`ClipChain`）的共享契约上，定义以同实体 `UiImage` 绑定的 Sprite 原始纹理 Alpha 通道为裁剪形状的 **`UiMask`** 组件，涵盖遮罩图与子树归属、`alpha_cutoff` 阈值、矩形与图像混合嵌套、图集防渗色采样、无效资源 Fail-Closed 回退、射线透明孔穿透、触发区失效捕获取消、旧场景零回归兼容及原创双端验收夹具。半透明灰度模板软羽化、脱离 `UiCanvas` 的世界空间 `SpriteMask` 及跨实体图形引用不在本规格范围。

### 1.1 Crate 模块职责切分（遵守 `scripts/check-arch.py`）

实现必须通过 `python scripts/check-arch.py` 的全部六项门禁（单文件 `<= 600` 行软上限／`<= 1000` 行硬上限、无环依赖图、`me-ui` 与 `me-gpu` 物理零 ECS、热路径零 `serde_json`）：

| Crate 与模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-ui/src/{canvas_clip.rs, image_mask.rs}` | 各 `< 450` 行 | 零 ECS 纯算法层：提供 `effective_alpha_cutoff` 规范化、`Simple / Sliced / Tiled` 与 `preserve_aspect` 局部坐标到纹素映射、CPU `Point / Bilinear` Alpha 采样器 `CpuMaskSampler` 及扩展后的 `CanvasClip` 混合求交链。 |
| `crates/me-scene/src/{canvas_controls.rs, format.rs, format/legacy/, canvas_transaction.rs}` | 子模块 `< 500` 行 | 定义持久化组件 `UiMask`（`SerializedUiMask`），在 `EntityRecord` 增量追加 `ui_mask: Option<SerializedUiMask>`，顺序升版 `SCENE_SCHEMA_VERSION` 与 `MSCENE` 二进制魔数，接入 `CanvasComponentEdit::UiMask` 单事务 `Undo / Redo`。 |
| `crates/me-ui-bridge/src/{canvas_mask.rs, canvas_draw.rs, canvas_input.rs}` | 各 `< 520` 行 | 拆出 `canvas_mask.rs`（避免膨胀已达临界行数的 `canvas.rs`）：维护双轨正交裁剪栈、Fail-Closed 传播、`MaskPush / MaskedDraw / MaskPop` 图元流、`UiDropdown` 顶层浮层逃逸、透明孔穿透命中及三类捕获取消状态机。 |
| `crates/me-gpu/src/{ordered_mask.rs, ordered_quad.rs, ordered_quad.wgsl}` | 各 `< 560` 行 | 扩展 `OrderedPrimitive` 支持 `MaskPush`、`MaskPop` 与 `stencil_ref: u8` 批次；管理 `TextureFormat::Stencil8` 四类管线变体与片元 `alpha_cutoff` 丢弃；向 `OrderedPassTrace` 逐事件上报并支持逐步截断回放。 |
| `crates/me-render/src/{frame_2d.rs, sprite_assets.rs}` | 各 `< 450` 行 | 在 `SpriteAssets` 驻留单字节 `1 B/px` 只读 Alpha 表（随 `FileStamp` / 图集 `generation` 同步刷新）；当帧含 `UiMask` 时惰性绑定并清零单张 `Stencil8` 附件，无遮罩帧保持零模板开销。 |
| `crates/me-editor` / `crates/me-player` | 子模块 `< 500` 行 | Editor 接入 `UI > Mask` 菜单、Inspector、Frame Debugger 模板检视与 `--nographics --verify-canvas-image-mask`；Player 在 `Presentation` 对失效遮罩图执行非致命跳过以对齐双端 Fail-Closed 行为。 |

### 1.2 `UiMask` 组件定义与字段规范化

```rust
pub const MAX_UI_MASK_DEPTH: u8 = 8;

#[derive(
    Component, Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiMask {
    pub enabled: bool,
    pub show_mask_graphic: bool,
    pub alpha_cutoff: f32,
}

impl Default for UiMask {
    fn default() -> Self {
        Self { enabled: true, show_mask_graphic: true, alpha_cutoff: 0.05 }
    }
}
```

| 字段 | 默认值 | 运行态规范化与语义契约 |
| --- | --- | --- |
| `enabled` | `true` | `false` 时完全旁路 `UiMask`：不压入模板或 CPU Alpha 裁剪步、不占 `MAX_UI_MASK_DEPTH` 配额、忽略 `show_mask_graphic`、不触发遮罩资源诊断，同实体 `UiImage` 与后代按常规无遮罩节点绘制与命中。 |
| `show_mask_graphic` | `true` | 仅在 `enabled == true` 且遮罩有效时生效：`true` 时 `MaskPush` 开启 `ColorWrites::ALL` 输出同实体 `UiImage` 可见颜色；`false` 时 `MaskPush` 置 `ColorWrites::empty()` 隐藏底图颜色，仅写入模板缓冲并保留遮罩形状裁剪。 |
| `alpha_cutoff` | `0.05` | 经 `effective_alpha_cutoff(v)` 求得有效阈值 $\tau$：若 `!v.is_finite()`（`NaN` / `±Inf`），回退 $\tau = 0.05$ 并按 `(view_id, entity)` 去重记录单次 `CanvasIssue::InvalidMaskCutoff`；若有限则静默钳制至闭区间 `[0.0, 1.0]`（`-0.0` 归一为 `+0.0`）。运行态求值绝不反向篡改 `World` 中持久化的作者值。 |

- **唯一遮罩形状源**：`UiMask` 强制复用同一 `Entity` 上的激活 `UiImage` 作为唯一遮罩形状与几何源（读取 `sprite_guid`、`sprite_path`、`sprite_slice_id`、`draw_mode`、`preserve_aspect`），不新增任何重复纹理字段。

---

## 2. 子树归属、混合嵌套绘制先后与 Frame Debugger 规范

### 2.1 同实体与层级子树归属矩阵

设激活实体 $E$ 挂载有效 `UiMask`（`enabled == true`、同实体 `UiImage` 资源有效、局部宽高 $W > 0 \land H > 0$ 且进入前模板深度 $d < 8$）：

| 目标节点（相对实体 $E$） | 绘制先后次序 | 几何 `ClipChain` 归属 | 硬件 `Stencil8` 状态 | 裁剪归属结论 |
| --- | --- | --- | --- | --- |
| **祖先与前序兄弟子树** | 在 `MaskPush(E)` 之前完成（前序兄弟若有 `UiMask` 已先完成 `MaskPop` 归还至 `d`） | 各自原裁剪链 | 测试 `Equal(d_prev)`，`Keep` | **不受 $E$ 裁剪**。 |
| **同实体 `UiImage`（遮罩源）** | 可见时在父深度先绘 Shadow、Outline，再执行 **第 1 步 `MaskPush(E)`**。**第 4 步 `MaskPop(E)`** 在子树末步执行 | 继承父级 `E.clip_chain`（不受 $E$ 自身 `RectMask2D.padding` 内缩影响） | 效果只测试父深度，写掩码为零。`MaskPush`：`Equal(d) -> IncrementClamp(d + 1)`；<br/>`MaskPop`：`Equal(d + 1) -> DecrementClamp(d)` | 原图独立定义孔径；隐藏时源图与源图效果零颜色写入，模板仍成对执行。`Sliced / Tiled` 多分块由深度门控，接缝不重复增减。 |
| **同实体 `UiInputField` 边框与 `UiText`** | **第 2 步**：紧随 `MaskPush(E)` 之后、首个子节点之前 | 继承 `E.clip_chain` | 测试 **`Equal(d + 1)`**，`Keep` | 绘于 `E.UiImage` 之上、子节点之下，**受 $E$ 的 `UiMask` 裁剪**且不改写模板。 |
| **同实体 `RectMask2D` / `clip_children`** | 布局阶段求交压入 `E.children_clip_chain`（`0` GPU Draw） | 向严格后代注入有向矩形 `OrientedClip` | **零模板消耗**（不递增 `d`） | 与 $E$ 的 `UiMask` 取交集裁剪严格后代。 |
| **严格后代子树（`children` DFS）** | **第 3 步**：同实体 `UiText` 之后、`MaskPop(E)` 之前按层级前序遍历 | 继承 `E.children_clip_chain` 及子孙新增几何裁剪 | 测试 **`Equal(d + 1)`**（内嵌 `UiMask` 递归使用 `d + 2 ..= 8`） | **绘制与指针命中全部受 $E$ 裁剪**。 |
| **后序兄弟节点及其子树** | 在 `MaskPop(E)` 将模板复原为 `d` 之后输出 | 父节点 `children_clip_chain` | 测试 `Equal(d)`（$d=0$ 为 `Always`），`Keep` | **不受 $E$ 裁剪**。 |
| **展开态 `UiDropdown` 顶层浮层** | 在所属 `CanvasRoot` 全部常规节点与全部 `MaskPop` 结束（`d == 0`）后置顶输出 | 脱离宿主 `ClipChain`，仅受画布视口与浮层内框裁剪 | 固定在 **`stencil_depth = 0`**（`Always / Keep`） | **双通道逃逸外层 `UiMask` 与 `RectMask2D`**；若宿主被遮罩完全裁空则当帧自动收起（`0` 回调）。 |

### 2.2 矩形与图像混合嵌套前序／后序状态机与深度上限

```mermaid
flowchart TD
    A["前序进入节点 E (继承 clip_chain, clipped_out, 模板深度 d)"] --> B{"E.clipped_out 为 true?"}
    B -- "是" --> Z["整棵子树跳过: 0 Push, 0 Draw, 0 Pop"]
    B -- "否" --> C["合并 E 的 RectMask2D / clip_children 至 children_clip_chain (0 模板消耗)"]
    C --> D{"E 含启用态 UiMask?"}
    D -- "否" --> E1["按深度 d 绘制 E 自身图元 -> 递归 children(d) -> 退出"]
    D -- "是" --> F{"资源有效 & W,H > 0 & d < 8?"}
    F -- "否 (缺图/零尺寸/d==8 超限)" --> G["Fail-Closed: 记录单次诊断, 置 children_clipped_out=true, 跳过 E 与全部后代 (模板保持 d)"]
    F -- "是" --> H["构建遮罩图元 Q_E (若被父级视口全裁空则短路跳过子树)"]
    H --> I["1. 显示时父深度绘源图效果；MaskPush(E, Q_E): Equal(d)->IncrementClamp(d+1), ColorWrites 按 show_mask_graphic"]
    I --> J["2. 同实体边框/UiText: Equal(d+1), Keep"]
    J --> K["3. 递归严格后代 children(children_clip_chain, d+1)"]
    K --> L["4. 后序 MaskPop(E, Q_E): Equal(d+1)->DecrementClamp(d), ColorWrites::empty()"]
```

1. **严格配对守恒**：凡发出非空 `MaskPush(E)`，即使后代为空或全被内层几何裁空，退出 $E$ 时**必须**发出携带同一 $Q_E$ 与同一 $\tau$ 的 `MaskPop(E)`，确保模板缓冲零残留。
2. **`MAX_UI_MASK_DEPTH = 8` 计数与超限统一 Fail-Closed**：
   - 仅统计同一根到叶路径上同时打开的有效 `UiMask` 祖先层数（`1..=8`）；`RectMask2D`、`UiImage.clip_children` 及并列兄弟 `UiMask` 均不累积深度（滚动列表内任意多个并列带 `UiMask` 条目深度恒为 `1`）。
   - 当进入第 9 层嵌套 `UiMask`（进入前 $d == 8$）时，GPU 与 CPU 统一执行 **Fail-Closed**：记录单次去重 `CanvasIssue::MaskDepthExceeded`，将该节点及后代置为 `clipped_out = true`（不发 `MaskPush/Pop`，后代 `0` 绘制、`0` 命中），确保双端渲染与命中边界 `100%` 一致且绝不污染 8 层外层模板。

### 2.3 Frame Debugger 事件可见性与逐步截断回放契约

- **按需暴露模板附件**：当帧存在至少 1 对 `MaskPush / MaskPop` 时，`DebugPass.stencil` 暴露 `"canvas_mask_stencil"`（常规帧 `StoreOp::Discard`，调试采集／回放态 `StoreOp::Store`）；无遮罩帧保持 `None`。
- **独立批次屏障**：`MaskPush` 与 `MaskPop`（即使 `ColorWrites::empty()`）均为强制合批屏障，严禁被静默过滤或跨遮罩边界合批。逐步截断回放停在 `MaskPush(show=false)` 时颜色画面零变化而模板附件升为 `d + 1`；停在 `MaskPop` 时颜色画面与末个子图元一致而模板附件精确复原为 `d`。

---

## 3. 局部坐标逆投影、图集防渗色采样、阈值与失效回退

### 3.1 三模式局部逆投影闭式公式（$p_T \to p_{\text{plane}} \to p_{\text{local}}$）

绘制与命中统一将目标像素 $p_T = (x_T, y_T)$（左上原点，Y 向下）还原至 `UiMask` 未旋转局部 Y-up 空间 $R_{\text{local}} = [-v_x W, (1 - v_x) W] \times [-v_y H, (1 - v_y) H]$：

1. **根平面坐标 $p_{\text{plane}}$**：
   - `ScreenSpaceOverlay`：由 `ScreenMap` 矩形 $(o_x, o_y, w_S, h_S)$ 与逻辑尺寸 $(L_w, L_h)$ 线性反投 $x_p = \frac{x_T - o_x}{w_S} L_w$，$y_p = \frac{o_y + h_S - y_T}{h_S} L_h$。
   - `ScreenSpaceCamera` 与 `WorldSpace`：由相机 `inv_view_proj` 构造近远裁面射线 $S \to S + L_{\text{ray}}\hat{d}$，与画布世界平面 $(O_{\text{plane}}, \hat{n}_{\text{plane}})$ 求交（$|\hat{n}_{\text{plane}} \cdot \hat{d}| > 10^{-6}$ 且 $0 \le t_{\text{ray}} \le L_{\text{ray}}$），再左乘精确逆矩阵 $M_{\text{plane}\leftarrow\text{world}}$（`WorldSpace` 下 $M_{\text{world}\leftarrow\text{plane}} = M_{\text{world}} \cdot \operatorname{diag}(\text{PPU}_w^{-1}, \text{PPU}_w^{-1}, 1, 1)$）得 $p_{\text{plane}}$。
2. **遮罩局部逆变换**：取实际渲染二维仿射矩阵 $M_{\text{paint}}$ 的精确逆矩阵 $M_{\text{local}\leftarrow\text{plane}} = M_{\text{paint}}^{-1}$ 求 $[x, y, 1]^T = M_{\text{local}\leftarrow\text{plane}} [x_p, y_p, 1]^T$。因同画布图元共面于 $z_{\text{plane}} = 0$，GPU 硬件透视正确插值得到的片元局部坐标与 CPU 射线求交结果严格同源。落在 $R_{\text{local}}$ 外或矩阵奇异时固定 $A_{\text{sprite}} = 0.0$。

### 3.2 四类绘制几何映射与图集防渗色采样

设源切片像素宽高 $(w, h)$、像素每单位 $\text{PPU} \ge 1.0$、九宫像素边距 $[b_L, b_B, b_R, b_T]$、参考缩放 $k_{\text{ref}} = 100.0 / \text{PPU}$、基准边距 $(B_L, B_B, B_R, B_T) = (b_L, b_B, b_R, b_T) k_{\text{ref}}$，局部点相对左上角偏移为 $\Delta x = x - x_{\min} \in [0, W]$、$\Delta y_{\text{top}} = y_{\max} - y \in [0, H]$：

1. **`Simple` 与 `preserve_aspect`**：当 `draw_mode == Simple && preserve_aspect == true` 时，求居中最大等比内接矩形 $R_{\text{fit}} \subseteq R_{\text{local}}$；**凡 $(x, y) \notin R_{\text{fit}}$（留白带）强制 $A_{\text{sprite}} = 0.0$**，框内线性映射至 $[0, w] \times [0, h]$。
2. **`Sliced` 九宫格与窄框按比例折叠**：当 $W < B_L + B_R$ 时中心跨度归零、左右目标边距按 $B'_L = W \frac{B_L}{B_L + B_R}, B'_R = W \frac{B_R}{B_L + B_R}$ 比例折叠（纵向同理）；按左／中／右、上／中／下 9 段分段线性映射至源切片纹素（若命中中心段但源中心宽 $w_C = 0$ 或 $h_C = 0$，返回 $A_{\text{sprite}} = 0.0$）。
3. **`Tiled` 平铺取模与分块隔离**：四角同 `Sliced`；边与中心以 $(B'_L, B'_T)$ 为相位原点按周期 $(T_x, T_y) = (w_C k_{\text{ref}}, h_C k_{\text{ref}})$ 实数取模；若分块总数 $> 4096$ 自动回退 `Sliced`。**`Tiled` 下采样钳制框固定为点所属的完整源九宫子块**，严禁跨入相邻边框纹素。
4. **`Point` 与 `Bilinear` 防渗色钳制闭式公式**（绑定页／源图尺寸 $(P_w, P_h)$，有效子矩形 `rect_px = [x, y, w, h]`，连续归一化坐标 $(u, v)$）：
   - **`Point`（`Nearest`）**：整数纹素钳制 $i = \operatorname{clamp}(\lfloor u P_w \rfloor, x, x + w - 1)$，$j = \operatorname{clamp}(\lfloor v P_h \rfloor, y, y + h - 1)$，GPU `textureLoad` 与 CPU `alpha_u8[j * P_w + i] / 255.0` 零误差全同。
   - **`Bilinear`（`Linear`）**：半纹素中心内缩钳制：
     $$u_c = \operatorname{clamp}\!\left(u,\; \frac{x + 0.5}{P_w},\; \frac{x + w - 0.5}{P_w}\right), \qquad v_c = \operatorname{clamp}\!\left(v,\; \frac{y + 0.5}{P_h},\; \frac{y + h - 0.5}{P_h}\right)$$
     即使图集配置 `padding = 0` 使高饱和不透明邻图紧贴透明边缘，邻图外侧纹素插值权重恒为 `0`，**彻底杜绝颜色与遮罩 Alpha 跨子图渗漏**。

### 3.3 Alpha 阈值谓词与无效资源回退真值表

1. **固定通过谓词与原始通道隔离**：
   $$\operatorname{MaskPass}(A_{\text{sprite}}, \text{alpha\_cutoff}) \iff \bigl(A_{\text{sprite}} > 0.0\bigr) \;\land\; \bigl(A_{\text{sprite}} \ge \tau\bigr)$$
   - 当 $\tau = 0.0$（含负值钳制）时，$A_{\text{sprite}} = 0.0$（`u8 = 0` 或框外）因不满足 $A_{\text{sprite}} > 0.0$ **恒被拒绝**；`u8 >= 1` 通过。
   - 默认 $\tau = 0.05$ 时：`u8 = 0..=12`（$\le 0.04706$）拒绝，`u8 = 13..=255`（$\ge 0.05098$）通过。
   - $\tau = 1.0$（含 `> 1.0` 钳制）时：仅 `u8 = 255`（$1.0$）通过。
   - **$A_{\text{sprite}}$ 仅取 Sprite 原始纹理 Alpha**，严禁乘算 `UiImage.color[3]` 或交互控件状态 Alpha。
2. **分级回退与双端一致 Fail-Closed**：

| 状态类别 | 触发条件（`UiMask.enabled == true`） | 遮罩与采样行为 | 后代绘制与命中 | 双端诊断与恢复契约 |
| --- | --- | --- | --- | --- |
| **图集回退可用** | 图集页缺失／未烘焙／过期，但源纹理与子图有效 | 自动走 `SpriteSampling::SourceFallback` 采源图，**遮罩正常生效** | 正常按源图 Alpha 裁剪 | 单次图集回退告警；重烘焙后自动切回图集页 |
| **缺 `UiImage` 或失活** | 同实体无激活 `UiImage` 组件 | **Fail-Closed**（`clipped_out = true`） | **`0` 绘制、`0` 命中** | 单次诊断；补挂有效 `UiImage` 当帧自愈 |
| **未绑定 Sprite** | `sprite_guid == None && sprite_path.is_empty()` | **Fail-Closed**（禁止退化为全白实心放行） | **`0` 绘制、`0` 命中** | 单次诊断；绑定 Sprite 当帧自愈 |
| **源图或子图失效** | 源资产／GUID 缺失、或 `sprite_slice_id` 不存在（如 `Missing(9999)`） | **Fail-Closed**（Editor 与 Player `Presentation` 均不中止进程） | **`0` 绘制、`0` 命中** | 单次结构化告警；重绑有效切片或修复资产当帧自愈 |
| **几何退化或深度超限** | 局部 $W \le 0 \lor H \le 0$、逆矩阵奇异，或进入前模板深度 $d == 8$ | **Fail-Closed** | **`0` 绘制、`0` 命中** | 单次诊断；尺寸／层级恢复后当帧自愈 |

---

## 4. 输入命中仲裁、透明孔穿透与捕获取消规范

### 4.1 透明孔完全穿透契约（含宿主自身 `UiImage`）

每个 `CanvasNode` 区分后代裁剪链 `children_clip_chain` 与自身命中链 `hit_clip_chain`：当节点 $M$ 挂载 `UiMask(enabled = true)` 时，**`M.hit_clip_chain` 同步压入 $M$ 自身的 `UiMask` 裁剪步**。`CanvasFrame::hit_test_detail` 按画布合成逆序与同画布节点逆绘制序扫描：
- 当指针位于任一启用态 `UiMask` 的透明孔、阈值以下区（$A_{\text{sprite}} = 0 \lor A_{\text{sprite}} < \tau$）或 `preserve_aspect` 留白带时，不仅 $M$ 的**全部后代控件禁止命中**，**$M$ 同实体自身的 `UiImage`（即便 `raycast_target == true`）在该点亦禁止阻挡射线**，射线必须完全穿透透明孔继续命中底层兄弟节点或更低序 `UiCanvas`。
- 当指针位于可见孔内（$A_{\text{sprite}} > 0 \land A_{\text{sprite}} \ge \tau$）且未命中后代子控件时：若 `M.UiImage.raycast_target == true`（无论 `show_mask_graphic` 真假），由宿主 $M$ 接住射线（支撑隐藏底图的异形 `ScrollRect` 视口拖拽与滚轮消费）；若 `raycast_target == false` 则继续下穿；透明孔内同样**禁止消费滚轮**。

### 4.2 三类触发区失效与捕获取消状态机

扩展 `crates/me-ui-bridge/src/canvas_input.rs` 的 `valid_capture` 要求目标节点同时满足 `!node.clipped_out && node.local_from_plane.is_some() && node.local_rect.size().cmpgt(Vec2::ZERO).all()`，完整覆盖三类动态失效分支：

1. **分支 A（遮罩失效闭锁／裁空／目标滚入透明孔整块不可见 -> 即时 `Cancel`）**：
   - 按住 `UiButton / UiToggle / UiDropdown`、拖动 `UiSlider`、待聚焦 `UiInputField` 或滚动拖拽期间，若祖先 `UiMask` 进入 **Fail-Closed**、遮罩／内缩框尺寸归零使目标 `clipped_out = true`，或目标失活／销毁，当帧立即向 `cancels` 队列派发 `CanvasPointerEvent::Cancel`（`CanvasCancelReason::ReceiverInvalid`），释放捕获、按钮退回 `Normal`、滑块保留最后已提交 `value` 停止跟手、保持 `left_down = true` 与 `scroll = Suppressed`，后续松开左键产生 **`0` 次**点击与 **`0` 次**额外回调。
   - 若按住 `ScrollRect` 子按钮期间触发可见孔内滚轮滚动（如将子按钮滚入透明孔），按 `CanvasCancelReason::Wheel` 当帧立即派发 `Cancel` 并置 `Suppressed`，后续松手产生 **`0` 次**点击。
   - **焦点与 IME 同步清理**：当聚焦 `UiInputField` 触发分支 A 时，同帧调用 `blur()` **清空 `ime_preedit`**、关闭系统候选窗（`ime_request.allowed = false`）并保留已提交 `text`（`0` 次回调）；键盘／手柄 `SubmitLatch` 同帧清零并按 5 级 `LastFocusSnapshot` 恢复链迁移焦点。
2. **分支 B（遮罩有效但释放点落入透明孔或动态旋走 -> 释放失靶 `0` 点击）**：
   - 在可见孔内按下子按钮 $B$ 进入 `Pressed` 后，指针移入 `UiMask` 透明孔（即便仍在 $B.\text{local\_rect}$ 内），或脚本／动画旋转平移 `UiMask`、调高 `alpha_cutoff` 使指针落入透明孔：`Move` 或重布局时 $B$ 从 `Pressed` 退回 `Normal`（无 `Cancel` 事件；松手前移回可见孔可恢复 `Pressed`）；在透明孔内 `Release(Left)` 时对 $B$ 与孔下底层按钮 $U$ 均触发 **`0` 次** `CanvasClick`（防底层串击）。
3. **分支 C（超 `drag_threshold_px = 6.0` 滚动拖拽接管 -> 即时 `Cancel`）**：
   - 在可见孔内按住子按钮拖动位移 $\ge 6.0\text{ px}$ 匹配祖先 `ScrollRect` 启用轴时，当帧派发 `Cancel(CanvasCancelReason::ScrollCapture)` 取消子按钮，后续跨透明孔拖动保持连续滚动，松手触发 **`0` 次**点击。

---

## 5. 场景归档演进、旧档零回归兼容与编辑事务

1. **顺序升版与历史档兼容**：
   - 合入时读取集成候选的 `N = SCENE_SCHEMA_VERSION`，冻结 `crates/me-scene/src/format/legacy/v{N}.rs` 并将当前格式升至 `N+1`。已核查 `59977ba` 为 MSCENE30，CGE 检出 `42cfd2c` 已使用 MSCENE31。保留两版读取见证，按实际合入顺序冻结上一版布局。
   - `EntityRecord` 新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub ui_mask: Option<SerializedUiMask>`。历史 `.mscene.ron`、`.prefab.ron` 和受支持的旧 BIN 加载后 `ui_mask == None`，既有 `UiImage.clip_children` 与 `RectMask2D` 场景保持逐像素、逐事件零差异。
2. **原子编辑事务与 `Play / Stop` 恢复**：
   - `CanvasComponentEdit` 新增 `UiMask(Option<UiMask>)`：新建 `UI > Mask`、挂载／移除组件（移除 `UiMask` 保留同实体 `UiImage` 与子树）、修改三字段、删除含 `UiMask` 子树后 `Undo / Redo` 均完整恢复持久 `SceneRecordId` 与裁剪链；`Play -> 运行时修改 alpha_cutoff / 旋移遮罩 -> Stop` 完整恢复作者态快照、撤销栈与 `scene_dirty`。

---

## 6. 原创双端验收夹具与逐像素／命中真值

原创夹具固定于 `assets/canvas-image-mask/`（全部资产配齐 `.meta` 侧车并通过 `npm run check:asset-meta`，纹理 100% 由确定性公式生成）：

### 6.1 程序化源纹理 `Textures/mask_sheet.png`（`256 × 128` RGBA8）与 `MaskUiAtlas`（`padding: 0`, `Linear`）

- **`slice_id = 1` `RingFrame` `(0, 0, 128, 128)`**：中心 `48×48` 透明孔 `px, py ∈ [40, 87]` 为 `[0, 0, 0, 0]`（$\alpha = 0.0$）；内缘 `16 px` 过渡环 `px, py ∈ [24, 103]`（孔外）为 `[255, 200, 0, 102]`（$\alpha = 0.40$）；外环 `24 px` 为琥珀金 `[255, 200, 0, 255]`（$\alpha = 1.0$）。
- **`slice_id = 2` `BleedNeighbor` `(128, 0, 64, 128)`**：全幅纯品红 `[255, 0, 255, 255]`，左贴 `RingFrame` 右缘 `px = 127`，右贴 `DiamondMask` 透明左缘 `px = 192`，专门检验 `padding = 0` 下 Bilinear 半纹素钳制零渗色／零渗 Alpha。
- **`slice_id = 3` `DiamondMask` `(192, 0, 64, 64)`**：记 $du = px - 192, dv = py$，当 $|du - 31.5| + |dv - 31.5| \le 30.0$ 输出 `[0, 220, 255, 255]`（$\alpha = 1.0$），其余（含四条 `1 px` 外缘）输出 `[0, 0, 0, 0]`。

### 6.2 主场景 `scenes/Main.mscene.ron`（`1280 × 720` 基准 + `960 × 540` `0.75×` 缩放，背景 `#181C24` `[24, 28, 36, 255]`）

| 分区 | 精确屏幕几何（`1280 × 720` 左上原点）与组件配置 | 核心验证目标 |
| --- | --- | --- |
| **Zone A（左上）**<br/>透明孔、阈值、`show_mask_graphic` 与防渗色 | **A1 `[48,304]×[48,304]`**：底层 `Btn_UnderHole` `[96,256]×[96,256]` 玫红 `[255,0,128,255]`；`Mask_ShowGraphic(RingFrame, show=true, cutoff=0.05)`；子 `Btn_MaskedA1` `[48,256]×[48,304]` 翠绿 `[0,255,102,255]`（留空右环 `[256,304)`）。<br/>**A2 `[336,592]×[48,304]`**：底层 `Btn_UnderBandA2` `[384,544]×[96,256]` 亮橙 `[255,102,0,255]`；`Mask_HideGraphic(RingFrame, show=false, cutoff=0.50)`；子 `Btn_MaskedA2` `[336,544]×[48,304]` 翠绿。 | 中心孔穿透命中底层；$\alpha=0.40$ 环带在 `0.05` 放行、在 `0.50` 裁切穿透；右外环检验 `show_mask_graphic` 显隐及最右列 `(303, 176)` 零品红渗色；分支 B 移入孔内松手零点击。 |
| **Zone B（右上）**<br/>`+45°` 旋转图像遮罩 | 中心 `(960, 184)`：底层 `Btn_UnderCornerB` `[864,1056]×[88,280]` 钢灰 `[51,68,85,255]`；`Mask_Rot45(RingFrame, 192×192, rot=+45°, show=false, raycast=false)`；抵消旋转对齐屏幕的子按钮 `Btn_RotClippedSquare` `[864,1056]×[88,280]` 紫罗兰 `[153,51,255,255]` 与子色带 `Band_Horizontal` `[784,1136]×[172,196]` 纯青 `[0,255,255,255]`。 | 未旋转子按钮左上角 `(876, 100)` 被 `45°` 遮罩斜边裁切穿透，上中 `(960, 96)` 放行，中心 `(960, 184)` 旋转孔穿透，色带翼端 `(800, 184)` 裁切。 |
| **Zone C（左下）**<br/>四层矩形×图像混合嵌套 | 中心 `(320, 536)`，`[192,448]×[408,664]`：底层 `Btn_UnderNestC` `[68,85,102,255]`；L1 `RectMask2D(padding=[40,0,40,0])` $\to$ L2 `UiMask(RingFrame)` $\to$ L3 `RectMask2D(Y∈[436,636])` $\to$ L4 `UiMask(DiamondMask)` $\to$ 子按钮 `Btn_DeepTarget` 明黄 `[255,238,0,255]`。 | 五点正交隔离验证 `L1 ∩ L2 ∩ L3 ∩ L4`：单层各自独立裁切，交集点 `(256, 536)` 放行明黄并命中 `Btn_DeepTarget`。 |
| **Zone D（右下）**<br/>失效回退与捕获取消 | **D1 `[688,912]×[400,656]`**：底层 `Btn_SafeUnderMissing` 海蓝 `[0,128,255,255]`；`Mask_MissingSlice(slice_id=9999)`；子 `Btn_LeakedIfOpen` 纯红 `[255,0,0,255]`。<br/>**D2 `[960,1216]×[400,656]`**：`Mask_CancelBench(RingFrame, 孔 [1040,1136)×[480,576))` $\to$ `Scroll_CancelBench(sensitivity=64, threshold=6)` $\to$ `Btn_CancelTarget` `[1048,1128]×[576,640]` 薄荷青 `[51,255,204,255]`。 | D1 双端 Fail-Closed 零红光泄漏、点击穿透命中 `Btn_SafeUnderMissing`；D2 覆盖按压期间滚轮入孔取消、超 `6 px` 拖拽接管取消及运行期遮罩失效 `ReceiverInvalid` 取消。 |

**`scenes/WorldTilt.mscene.ron`（`WorldSpace` 3D 共享投影验证）**：透视相机位于 `(0, 0, 10)`、`fov_y = 60°`；`World_TiltCanvas` 逻辑尺寸 `256 × 256`、`world_pixels_per_unit = 50.0`、`scale = [1.0, 1.0, 1.0]`、绕 `+Y` 轴旋转 `+30°`（赤道精确双射 $x = 640 + \frac{1080 \cdot cx}{1000 + cx}$）：断言中心孔 `(640, 360)` 穿透命中 `Btn_TiltUnderHole` `[255, 0, 128, 255]`，近端左环 `(520, 360)` 与 `(500, 360)`、远端右环 `(736, 360)` 放行命中 `Btn_TiltMasked` `[0, 255, 102, 255]`，而对称点 `(780, 360)` 因远端透视缩窄精确脱靶为背景 `[24, 28, 36, 255]`（`None`）。

### 6.3 双端关键像素与 `repros/mask_flow.ron` 事件真值表

**关键采样点 RGBA 真值**（`Rgba8UnormSrgb`，`0/255` 精确相等，中间值容差 `±1`，同适配器双端差 `<= 1`）：
- **Zone A**：`(176,176)` 孔 `[255,0,128,255]`；`(112,176)` A1 过渡环 `[0,255,102,255]`；`(280,176)` 与最右列 `(303,176)` `[255,200,0,255]`；`(400,176)` A2 过渡环被 `0.50` 裁切 `[255,102,0,255]`；`(360,176)` A2 外环 `[0,255,102,255]`；`(568,176)` A2 隐藏底图 `[24,28,36,255]`。
- **Zone B**：`(800,184)` 色带翼外 `[24,28,36,255]`；`(856,184)` 色带尖内 `[0,255,255,255]`；`(876,100)` 左上裁角与 `(960,184)` 旋转孔均为 `[51,68,85,255]`；`(960,96)` 上环内 `[153,51,255,255]`。
- **Zone C**：`(216,536)` L1 裁切、`(320,536)` L2 孔裁切、`(320,424)` L3 顶裁切、`(256,456)` L4 斜边裁切四点均为 `[68,85,102,255]`；四层全通点 `(256,536)` 为 `[255,238,0,255]`。
- **Zone D**：`(800,528)` D1 失效遮罩中心 `[0,128,255,255]`（零红色泄漏）；`(1088,620)` 首帧为 `[51,255,204,255]`，滚轮入孔后终态 `960×540` 对应 `(816,465)` 与孔内 `(816,408)` 均为背景 `[24,28,36,255]`。

**`repros/mask_flow.ron` 21 步确定性交互序列双端一致真值**：
1. **Step 01–04（Zone A）**：点击 `(176,176)` 命中 `Btn_UnderHole(1)`；点击 `(112,176)` 命中 `Btn_MaskedA1(1)`；点击 `(400,176)` 命中 `Btn_UnderBandA2(1)`；点击 `(360,176)` 命中 `Btn_MaskedA2(1)`。
2. **Step 05（分支 B · 移入透明孔松手防串击）**：`Press(360,176) -> Move(464,176) -> Release(464,176)`（从 A2 左外环按住移入中心透明孔释放）：产出 **`0` 次 `Click`、`0` 次 `Cancel`**（`Btn_MaskedA2` 保持 `1`，孔下 `Btn_UnderBandA2` 保持 `1`）。
3. **Step 06–08（Zone B `45°` 旋转）**：点击 `(876,100)` 与 `(960,184)` 命中 `Btn_UnderCornerB(1, 2)`；点击 `(960,96)` 命中 `Btn_RotClippedSquare(1)`。
4. **Step 09–13（Zone C 四层嵌套）**：点击 `(216,536)`、`(320,536)`、`(320,424)`、`(256,456)` 依次穿透命中 `Btn_UnderNestC(1..4)`；点击 `(256,536)` 命中 `Btn_DeepTarget(1)`。
5. **Step 14（Zone D1 Fail-Closed）**：点击 `(800,528)` 命中 `Btn_SafeUnderMissing(1)`，`Btn_LeakedIfOpen` 恒为 `0`。
6. **Step 15–16（分支 C 滚轮入孔取消 & 宿主失焦取消）**：`Press(1088,620) -> Wheel(1088,620,0,-1) -> Release(1088,544)` 产出 **`Cancel #1`（`Wheel`）** 且 `Btn_CancelTarget == 0`；`Press(256,536) -> FocusLost -> Release(256,536)` 产出 **`Cancel #2`（`Host`）**；此外 Editor `--verify-canvas-image-mask` 的 `IM-RuntimeInvalidationCancel` 专项在按住按钮与编辑 `UiInputField(preedit="遮罩")` 期间将遮罩设为 `slice_id = 9999` 与零宽高，断言当帧产出 **`Cancel(ReceiverInvalid)`**、清空 `ime_preedit` 且释放 `0` 点击。
7. **Step 17–21（`Resize(960, 540)` `0.75×` 缩放复验）**：执行 `Resize(960, 540)` 后依次点击 `(132,132)`、`(720,72)`、`(192,402)`、`(600,396)`，分别精确递增 `Btn_UnderHole(2)`、`Btn_RotClippedSquare(2)`、`Btn_DeepTarget(2)`、`Btn_SafeUnderMissing(2)`（总计 `17` 次 `Click`、`2` 次脚本 `Cancel`，`Btn_LeakedIfOpen == 0`，`Btn_CancelTarget == 0`）。

## 7. 与投影描边的集成候选和复验

- 沿 `task_6cb0982d` 的现有检出复用 `42cfd2c` 的投影描边、夹具和对账器。回执见该提交的 `docs/testing-batches.md`「Canvas 投影与描边集成」，确认轮 `mask_shown`、`mask_hidden`、`mask_control` 及阴性对照共 20 项待修。运行、Editor 接线与遮罩夹具合入后冻结同源 Release Editor／Player，以含 `UiMask` 的实物候选为 CGE 复验前置。
- 同一候选按 §2～6 和 [UE §5](canvas-image-mask-ue.md#5-全链路可复现操作走查清单im-01--im-14) 核验 IM-01～14，同时用已有 `assets/canvas-graphic-effects/README.md` 和 `scripts/verify-canvas-graphic-effects.py --compare` 原样复验 CGE-03、CGE-UE-06 遮罩项。保留同帧颜色、模板截断回放和点击证据。将候选提交、二进制指纹、命令、退出码与逐项结果登记在 `docs/testing-batches.md`。
- 普通后代的效果使用与宿主颜色相同的祖先模板测试。若宿主是遮罩源 Image，按 §2.1 在父深度绘制其效果；同实体 Text 的颜色及效果在推入遮罩后测试 `d+1`。所有效果通道保持模板写入为零。开关效果前后，原图孔径、模板深度、配对 Push／Pop 和指针赢家一致。隐藏源 Image 时比较 `MaskHidden` 与 `MaskControl`，源图及其效果颜色零输出；失效遮罩保持闭锁。
