# Canvas 屏幕安全区与横竖屏适配规格

- **文档路径**：`docs/designs/canvas-safe-area.md`
- **关联任务**：`task_c9ee09ea`
- **状态**：Approved Specification（供程序实现、视觉界面设计与批次验收执行）
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2B（跨平台异形屏安全区、动态屏幕旋转与非破坏性容器布局闭环）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-auto-layout.md](canvas-auto-layout.md) · [canvas-content-fit.md](canvas-content-fit.md) · [canvas-group.md](canvas-group.md) · [webgpu-player-build.md](webgpu-player-build.md) · [android-player-build.md](android-player-build.md) · `crates/me-platform/src/window.rs` · `crates/me-ui/src/{rect_layout.rs, pointer.rs}` · `crates/me-scene/src/{canvas.rs, format.rs, canvas_transaction.rs}` · `crates/me-ui-bridge/src/{canvas.rs, canvas_controls.rs, canvas_input.rs, canvas_replay.rs}` · `crates/me-editor/src/{canvas_menus.rs, canvas_ops.rs, inspector_2d.rs, game_input.rs, viewport_tabs.rs}` · `crates/me-player/src/{main.rs, canvas.rs, canvas_events.rs}`
- **写作准则**：ASD-STE100（主动语态、单句单一规则、受控术语、零歧义）

---

## 0. 设计目标与跨子系统统一契约

本规格基于现有 `ScreenSpaceOverlay`、`ScreenSpaceCamera`、`CanvasScaler`、四阶段自适应布局与视口映射体系，定义平台安全区内缩（`SafeAreaInsets`）、屏幕方向（`ScreenOrientation`）、安全区容器组件（`UiSafeArea`）、四边距到 Y-up 画布逻辑坐标系的闭式换算、信箱／柱箱黑边吸收、窗口／DPI／方向变化的同帧更新序（`M1..M5`），以及平台帧参数无头注入与双端确定性验收真值。

全篇强制锁定以下六项跨模块核心契约：

1. **桌面端零边距默认与旧档零差异兼容**：Windows / macOS / Linux 原生桌面窗口与未注入安全区参数的离屏视口默认恒返回 `SafeAreaInsets::ZERO`（`(0.0, 0.0, 0.0, 0.0)`）。不含 `UiSafeArea` 的既有 `.mscene.ron` 往返保存保持 `0` 字节差异，全部既有 Canvas 测试脚本零修改原样通过。
2. **非破坏性布局求解铁律**：`UiSafeArea` 仅在 `me-ui-bridge` 布局求解期（`CanvasFrame::rebuild_with_text`）动态派生有效父矩形 `effective_parent_rect`，**严禁**回写或篡改 ECS `World` 中任何实体的作者 `RectTransform`，切换设备预设或旋转方向绝不置脏场景或污染撤销栈。
3. **先判有效、再做净化、后判幂等（`M1a -> M1b -> M1c`）**：收到视口／DPI／方向／安全区通知时，先执行 `CanvasViewport::is_valid()` 拦截零尺寸或非法 DPI 进入挂起态；仅在合法正尺寸内容槽上执行 `sanitize_safe_insets`（非有限／负值归零并单次告警，对边超限按比例收敛至接缝）；最后与 `last_applied_metrics` 比对，相同度量直接幂等短路（`0` 次重建、`0` 次取消）。
4. **信箱裁切统一吸收与嵌套幂等**：`ScreenSpaceCamera` 将目标像素安全框与相机可见框 $V = R \cap T$ 求交后再逆映射回画布平面，使 `PixelPerfectCamera2D` 信箱／柱箱黑边自动抵扣对应侧刘海，且父子多层 `UiSafeArea` 嵌套恒收敛至单一安全边界（零双倍内缩）。
5. **同帧更新序（`M1..M5`）零帧错位**：视口、DPI、方向或安全区变更在事件出队当刻立即同帧完成相机投影更新、四遍自动布局重排、`ScrollRect` 钳制、在途指针捕获对账与 `OrderedQuad` 提取，严禁延迟至下一渲染帧导致视觉与点击热区脱节。
6. **单文件行数与无环分层硬门禁**：严格遵守 `scripts/check-arch.py` 的 `<= 600` 行软上限与 `me-platform -> me-ui -> me-ecs -> me-app -> me-render -> me-scene -> me-ui-bridge -> {me-editor, me-player}` 单向依赖，严禁向 `me-platform` / `me-ui` 引入 ECS，严禁向已超限文件堆叠业务实现。

---

## 1. 模块架构预算、平台帧参数模型与 `UiSafeArea` 组件兼容契约

### 1.1 架构门禁边界与六包职责切分表（`scripts/check-arch.py`）

所有新增与修改代码必须通过 `python scripts/check-arch.py` 校验（退出码 `0`、新增软上限告警数 `0`），不向 `Cargo.lock` 引入新第三方包，不触碰 `me-script`（保持热路径零 `serde_json`）。

当前主线以下文件已超过或逼近 `600` 行软上限，列为**禁堆叠文件**，仅允许 `1` 至 `3` 行字段挂载或薄委托转发调用：
- `crates/me-scene/src/transaction.rs`：`UiSafeArea` 可逆编辑统一接入 `crates/me-scene/src/canvas_transaction.rs`（当前 `384` 行）。
- `crates/me-scene/src/format.rs`（当前 `559` 行）：仅在 `EntityRecord` 与 `snapshot_record` 各增加 `1` 处字段映射，保持总行数 `<= 575` 行。
- `crates/me-ui-bridge/src/canvas_nav_input.rs`（当前 `609` 行）：零改动。
- `crates/me-editor/src/{controls.rs, scene_ops.rs, state.rs, panels.rs, control_actions.rs, main.rs, controls_ctx.rs, dock_host.rs}`：禁止直接内联安全区 UI、菜单、事务或预览线框逻辑，全部拆入独立 `safe_area.rs` 子模块。

| 目标 Crate | 新增子模块与修改路径 | 单文件行数预算 | 模块核心职责边界 |
| :--- | :--- | :---: | :--- |
| **`me-platform`** | 新增 `src/safe_area.rs`<br>扩展 `src/window.rs`、`src/lib.rs` | 新增 `<= 160` 行<br>既有 `<= 80` 行 | 物理零 ECS、零 `serde`。定义 `SafeAreaInsets`、`ScreenOrientation`、桌面零默认常量、宽高方向推导函数及机身单侧刘海四向旋转置换纯函数；在 `PlatformEvent` 增量定义 `SafeAreaChanged` 与 `OrientationChanged`。 |
| **`me-ui`** | 新增 `src/safe_area.rs`<br>扩展 `src/rect_layout.rs`、`src/lib.rs` | 新增 `<= 200` 行<br>`rect_layout.rs <= 340` 行 | 物理零 ECS、零 `serde_json`。重导出 `SafeAreaInsets` 与 `ScreenOrientation`；定义 `SafeAreaIssue`、异常输入净化与比例缩放函数 `sanitize_safe_insets`、幂等比较键 `AppliedViewportMetrics`；扩展 `CanvasViewport`、有效性谓词 `is_valid` 及安全区闭式求解纯函数。 |
| **`me-scene`** | 新增 `src/safe_area.rs`、`src/format/legacy/v{N}.rs`<br>扩展 `src/canvas.rs`、`src/canvas_transaction.rs`、`src/format.rs`、`src/format/{binary.rs, legacy.rs, spawn.rs}` | 新增 `<= 160` 行<br>`canvas.rs <= 300` 行<br>`format.rs <= 575` 行 | 定义 `UiSafeArea` 组件并在 `canvas.rs` 与 `lib.rs` 公开重导出；在 `EntityRecord` 追加可选字段 `ui_safe_area`；执行 `MSCENE` 参数化 `N -> N + 1` 升版并冻结 `legacy/v{N}.rs`；在 `CanvasComponentEdit` 新增 `SafeArea(Option<UiSafeArea>)` 单步撤销变体。 |
| **`me-ui-bridge`** | 新增 `src/safe_area.rs`<br>扩展 `src/canvas_controls.rs`、`src/canvas.rs`、`src/canvas_nodes.rs`、`src/canvas_projection.rs`、`src/canvas_content_fit.rs`、`src/canvas_input.rs`、`src/canvas_replay.rs`、`src/lib.rs` | 新增 `<= 240` 行<br>既有均 `<= 580` 行 | 在 `GameUiBridgePlugin` 注册 `UiSafeArea`；维护视图级 `last_applied_metrics` 重复通知短路、无效视口挂起与单次 `PointerAction::Cancel` 锁存、`SafeAreaIssue::InvalidInset` 与 `CanvasControlIssue::SafeAreaOnCanvasRoot` 单次去重诊断；在四遍布局与常规节点求解期动态派生安全父框。 |
| **`me-editor`** | 新增 `src/safe_area.rs`、`src/headless_canvas/safe_area.rs`<br>薄委托接入 `src/{canvas_menus.rs, canvas_ops.rs, inspector_2d.rs, game_input.rs, viewport_tabs.rs, headless_canvas.rs}` | 新增均 `<= 280` 行<br>既有未超限文件 `<= 580` 行 | 提供 `GameObject > UI > Safe Area` 创建动作、`Component` 挂载动作、Inspector 五开关检视与 `TransactionLog` 单步提交、Game View 设备预设会话状态 `SafeAreaPreviewState` 与装饰层参考线框，以及 `Play / Stop` 状态隔离与 `--verify-canvas-safe-area` 验证器。 |
| **`me-player`** | 新增 `src/safe_area.rs`<br>薄委托接入 `src/canvas.rs`、`src/canvas_events.rs`、`src/native_canvas.rs`、`src/main.rs` | 新增 `<= 200` 行<br>`main.rs <= 560` 行 | 桌面窗口默认注入零安全区；接入宿主 `SafeAreaChanged` / `OrientationChanged` 与 `--canvas-event-script` 安全区／方向／标签抓图回放事件；输出去重诊断、度量回执与取消日志。 |

---

### 1.2 平台安全区与屏幕方向帧参数模型

#### 1.2.1 `SafeAreaInsets` 数据结构、坐标语义与分平台默认策略

`crates/me-platform/src/safe_area.rs` 定义 `SafeAreaInsets`，并在 `me_platform`、`me_ui`、`me_ui_bridge` 顶层公开重导出：

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SafeAreaInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl SafeAreaInsets {
    pub const ZERO: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };

    pub fn is_zero(self) -> bool {
        self.left == 0.0 && self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0
    }
}
```

1. **物理像素坐标系固定语义**：
   - `left`、`top`、`right`、`bottom` 固定表示在**当前屏幕方向**下，相对游戏内容槽 `window_slot`（以内容槽左上角 `(window_slot.x, window_slot.y)` 为原点，`+X` 向右，`+Y` 向下）四条边界向内的**物理像素内缩距离**（单位：`px`）。
   - 在内容槽局部物理像素空间 `[0, slot.width] × [0, slot.height]` 内，净化后的安全矩形左上角为 `(left, top)`，宽高为 `(slot.width - left - right, slot.height - top - bottom)`。
   - 换算至 Y 轴向上（左下原点）的 Canvas 逻辑空间时，`bottom` 抬高下边界 `min_y`，`top` 压低上边界 `max_y`。
2. **分平台默认采集与显式覆写优先级**：
   - **Windows / macOS / Linux 桌面端**：原生窗口宿主默认恒返回 `SafeAreaInsets::ZERO`，确保既有桌面项目与测试夹具像素 100% 零偏移。
   - **WebGPU 浏览器端（`wasm32-unknown-unknown`）**：宿主读取 CSS `env(safe-area-inset-left / top / right / bottom)` 逻辑像素值并乘以当前 `window.devicePixelRatio` 换算为物理像素上报；浏览器未暴露该变量或值为 `0` 时上报 `SafeAreaInsets::ZERO`。
   - **Android 移动端（`aarch64-linux-android` / `x86_64-linux-android`）**：宿主 `MEngineActivity` 在当前方向下按四边分别取物理挖孔 `DisplayCutout.getSafeInset*` 与强制系统手势区 `MandatorySystemGestureInsets.*` 的最大值上报物理像素；临时边缘轻扫滑出的半透明状态栏不计入 `SafeAreaInsets`。
   - **显式覆写通道（最高优先级）**：当 Editor Game View 启用非 `DesktopNone` 的设备安全区预设，或 `me-editor --nographics` / `me-player --canvas-event-script` 显式注入 `SafeAreaInsets` 时，运行时使用覆写值替代宿主默认值，并送入同一输入净化与幂等校验管线。

#### 1.2.2 `ScreenOrientation` 枚举、缺省推导与单侧刘海四向标准置换表

`crates/me-platform/src/safe_area.rs` 定义屏幕方向枚举 `ScreenOrientation`：

```rust
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum ScreenOrientation {
    #[default]
    LandscapeLeft,
    Portrait,
    LandscapeRight,
    PortraitUpsideDown,
}

impl ScreenOrientation {
    pub fn from_dimensions(width: u32, height: u32) -> Self {
        if width >= height { Self::LandscapeLeft } else { Self::Portrait }
    }

    pub fn from_slot_size(width: f32, height: f32) -> Self {
        if width < height { Self::Portrait } else { Self::LandscapeLeft }
    }

    pub fn is_landscape(self) -> bool {
        matches!(self, Self::LandscapeLeft | Self::LandscapeRight)
    }
}
```

1. **宿主缺省确定性推导规则**：
   - 宿主未显式上报方向时，系统固定按 `width >= height => ScreenOrientation::LandscapeLeft`、`width < height => ScreenOrientation::Portrait` 推导方向；正方形尺寸（含 `0 × 0` 初始占位）确定性落入 `LandscapeLeft`。
   - 宿主通过 `PlatformEvent::OrientationChanged`、Editor 设备模拟器或无头回放脚本显式指定方向（含 `LandscapeRight` 与 `PortraitUpsideDown`）时，视口保留该显式方向值。
2. **物理机身单侧异形刘海在四方向旋转下的标准置换表**：
   - 以直板手机**正立竖屏（`Portrait`）**为物理机身参考姿态：设机身物理顶边存在深度为 $C > 0$（物理像素）的单侧硬件挖孔，其余三边硬件挖孔为 $0$；设可选软件系统底部手势条高度为 $G \ge 0$（物理像素，始终锚定在当前屏幕底边）。
   - 对齐 Unity `ScreenOrientation` 与 Android `Surface.ROTATION_*` 物理旋转定义（设备从 `Portrait` 逆时针旋转 $90^\circ$ 进入 `LandscapeLeft`，机身顶边转至屏幕左侧；顺时针旋转 $90^\circ$ 进入 `LandscapeRight`，机身顶边转至屏幕右侧）：

| `ScreenOrientation` 枚举值 | 相对 `Portrait` 机身旋转 | 物理刘海所在当前屏幕边 | 纯硬件单侧刘海置换 `(left, top, right, bottom)` | 叠加系统底部手势条 $G$ 后 `(left, top, right, bottom)` | 参考分辨率横竖映射（竖屏基准 $W_p < H_p$） |
| :--- | :--- | :---: | :--- | :--- | :---: |
| **`Portrait`** | $0^\circ$（正立竖屏） | 上边（`top`） | **`(0.0, C, 0.0, 0.0)`** | **`(0.0, C, 0.0, G)`** | `(W_p, H_p)` |
| **`LandscapeLeft`**（`#[default]`） | 机身逆时针旋转 $90^\circ$ | 左边（`left`） | **`(C, 0.0, 0.0, 0.0)`** | **`(C, 0.0, 0.0, G)`** | `(H_p, W_p)` |
| **`LandscapeRight`** | 机身顺时针旋转 $90^\circ$ | 右边（`right`） | **`(0.0, 0.0, C, 0.0)`** | **`(0.0, 0.0, C, G)`** | `(H_p, W_p)` |
| **`PortraitUpsideDown`** | 机身旋转 $180^\circ$（倒立竖屏） | 下边（`bottom`） | **`(0.0, 0.0, 0.0, C)`** | **`(0.0, 0.0, 0.0, max(C, G))`** | `(W_p, H_p)` |

3. **通用四边机身挖孔刚体旋转纯函数**：
   - `SafeAreaInsets::rotate_cutout_from_portrait(p: SafeAreaInsets, orientation: ScreenOrientation) -> SafeAreaInsets` 提供通用四边硬件挖孔置换，供 Editor 设备模拟器与无头测试统一调用：
     - `Portrait`：`SafeAreaInsets { left: p.left, top: p.top, right: p.right, bottom: p.bottom }`；
     - `LandscapeLeft`：`SafeAreaInsets { left: p.top, top: p.right, right: p.bottom, bottom: p.left }`；
     - `LandscapeRight`：`SafeAreaInsets { left: p.bottom, top: p.left, right: p.top, bottom: p.right }`；
     - `PortraitUpsideDown`：`SafeAreaInsets { left: p.right, top: p.bottom, right: p.left, bottom: p.top }`。
   - 若预设同时包含软件系统底部手势条 `gesture_bottom_px: f32`，则在完成 `rotate_cutout_from_portrait` 后执行 `insets.bottom = insets.bottom.max(gesture_bottom_px.max(0.0))`。

#### 1.2.3 `PlatformEvent` 与 `CanvasViewport` 扩展契约

1. **`crates/me-platform/src/window.rs` 事件扩展**：
   ```rust
   SafeAreaChanged { window: WindowId, insets: SafeAreaInsets },
   OrientationChanged { window: WindowId, orientation: ScreenOrientation },
   ```
2. **`crates/me-ui/src/rect_layout.rs` 中 `CanvasViewport` 扩展**：
   ```rust
   #[derive(Clone, Copy, Debug, PartialEq)]
   pub struct CanvasViewport {
       pub window_slot: UiRect,
       pub target_size: [u32; 2],
       pub dpi_scale: f32,
       pub safe_insets: SafeAreaInsets,
       pub orientation: ScreenOrientation,
   }

   impl CanvasViewport {
       pub fn from_target(width: u32, height: u32, dpi_scale: f32) -> Self {
           Self::from_slot_and_target(
               UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 },
               [width, height],
               dpi_scale,
           )
       }

       pub fn from_slot_and_target(window_slot: UiRect, target_size: [u32; 2], dpi_scale: f32) -> Self {
           Self {
               window_slot,
               target_size,
               dpi_scale,
               safe_insets: SafeAreaInsets::ZERO,
               orientation: ScreenOrientation::from_slot_size(window_slot.width, window_slot.height),
           }
       }

       pub fn with_safe_area(mut self, safe_insets: SafeAreaInsets, orientation: ScreenOrientation) -> Self {
           self.safe_insets = safe_insets;
           self.orientation = orientation;
           self
       }

       pub fn is_valid(self) -> bool {
           let slot = self.window_slot;
           [slot.x, slot.y, slot.width, slot.height, self.dpi_scale].into_iter().all(f32::is_finite)
               && slot.width > 0.0
               && slot.height > 0.0
               && !self.target_size.contains(&0)
               && self.dpi_scale > 0.0
       }
   }
   ```
   - `from_target` 与 `from_slot_and_target` 默认将 `safe_insets` 置为 `SafeAreaInsets::ZERO` 并按槽宽高推导方向，使既有结构体构造点可无损迁移。
   - `CanvasViewport::is_valid` 补齐 `self.dpi_scale > 0.0` 约束，统一收口所有宿主的合法视口判定标准。

---

### 1.3 无效尺寸挂起、异常边距净化与重复通知幂等短路

```mermaid
flowchart TD
    In["收到宿主视口 / DPI / SafeArea / Orientation 通知"] --> ValidCheck{"M1a: viewport.is_valid()?<br/>slot.w > 0 && slot.h > 0 &&<br/>!target.contains(0) && dpi > 0 && finite"}
    ValidCheck -- "否 (无效尺寸 / 非法 DPI)" --> Suspend["进入挂起态 viewport_suspended = true<br/>清空 last_applied_metrics = None<br/>清空活动根与节点 (0 绘制 / 0 命中)"]
    Suspend --> HasPress{"存在活动按压或捕获?"}
    HasPress -- "是" --> CancelOnce["派发单次 PointerAction::Cancel(ViewUnavailable)<br/>若物理左键未松则置 Suppressed 防恢复误触"]
    HasPress -- "否" --> EndSuspend["挂起态幂等结束 (rebuild_delta = 0)"]
    CancelOnce --> EndSuspend
    ValidCheck -- "是 (合法正尺寸)" --> Sanitize["M1b: sanitize_safe_insets(raw_insets, slot)<br/>1. NaN / 非有限 / < 0 置 +0.0 并单次去重 InvalidInset<br/>2. 超宽/超高按比例因子 sx / sy 缩放至接缝"]
    Sanitize --> Canon["M1c: 规范化 -0.0 -> +0.0 构造 AppliedViewportMetrics"]
    Canon --> Dedup{"Some(candidate) == last_applied_metrics<br/>且无待处理场景/相机脏标记?"}
    Dedup -- "是 (重复通知)" --> ShortCircuit["幂等短路: rebuild_delta = 0<br/>完整保留 Hovered / Focused / 指针捕获 / IME"]
    Dedup -- "否 (首次应用 / 度量变化 / 挂起恢复)" --> Rebuild["更新 last_applied_metrics = Some(candidate)<br/>置 viewport_suspended = false<br/>当帧立即执行 M2..M5 重建 (rebuild_delta = 1)"]
```

#### 1.3.1 无效视口尺寸挂起与合法正尺寸当帧自愈恢复（`M1a`）

1. **挂起触发充要条件**：
   当视口满足 `!viewport.is_valid()`（即 `slot.width <= 0.0`、`slot.height <= 0.0`、`target_size` 含 `0`、`dpi_scale <= 0.0` 或任一浮点分量非有限）时，立即进入挂起分支，不在无效尺寸上调用 `sanitize_safe_insets`。
2. **进入挂起态的原子清理动作**：
   - 置 `viewport_suspended = true`，并**立即清空 `last_applied_metrics = None`**（确保后续恢复至与挂起前完全相同的合法尺寸时，不会被旧缓存误短路）。
   - 清空 `CanvasFrame` 的活动 `roots` 与 `nodes`；挂起期间 `draw_commands` 产出 `0` 个图元，`hit_test`、`route_pointer`、`route_wheel` 一律不命中任何控件且不建立新捕获。
   - **单次取消回执与松手防误触锁存**：
     - 若进入挂起态当刻存在任何在途指针按压或拖拽捕获（含 `UiButton`、`ScrollRect`、`UiSlider`、`UiToggle`、`UiDropdown`、`UiInputField`），立即向接收者派发**单次** `PointerAction::Cancel`，其 Rust 枚举原因为 `CanvasCancelReason::ViewUnavailable`。
     - `crates/me-player/src/canvas.rs` 沿用既有标准输出分支：当 `target_size.contains(&0)`（如 `0×0` 或 `1280×0`）时打印 `Canvas cancel: reason=ZeroViewport`；当 `target_size` 非零而因非法 `dpi_scale` 或无效 `window_slot` 挂起时打印 `Canvas cancel: reason=ViewUnavailable`。
     - 若物理鼠标左键或主触点此时仍按住未松（`left_down == true`），将该指针置为抑制锁存态（`ScrollGesture::Suppressed`），直至收到匹配的物理 `Release` 事件方才解除。
     - 挂起期间继续收到其他无效视口通知时，触发 **`0` 次**额外 `Cancel` 与 **`0` 次** `rebuild`。
3. **恢复合法正尺寸当帧自愈重建**：
   - 一旦收到 `viewport.is_valid() == true` 的新视口参数，当帧在执行后续排队输入路由与渲染提取**之前**，立即置 `viewport_suspended = false`，执行 `M1b` 净化与 `M2..M5` 全树重建（`rebuild_delta = 1`）。
   - 挂起前按住按钮、经历挂起取消并在视口恢复后才到达的孤立 `Release(MouseButton::Left)` 仅清除 `Suppressed` 锁存，产生 **`0` 次** `CanvasClick`；此后全新的 `Press + Release` 正常触发 `1` 次点击。

#### 1.3.2 异常边距净化与接缝比例缩放钳制（`M1b`：`sanitize_safe_insets`）

`crates/me-ui/src/safe_area.rs` 定义诊断枚举 `SafeAreaIssue` 与纯函数 `sanitize_safe_insets(raw: SafeAreaInsets, slot: UiRect) -> (SafeAreaInsets, Option<SafeAreaIssue>)`，在正尺寸合法 `slot` 上按严格两步顺序执行：

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SafeAreaIssue {
    InvalidInset,
}
```

1. **步骤 1（单边非有限值与负值净化）**：
   - 逐一检查 `[raw.left, raw.top, raw.right, raw.bottom]`：凡满足 `v.is_nan() || !v.is_finite() || v < 0.0`（覆盖 `NaN`、`±Inf` 及负浮点数）的分量，立即置为 `+0.0`，并标记本次调用返回 `Some(SafeAreaIssue::InvalidInset)`。
   - 其余合法分量执行零符号规范化：`canon_zero(v) = if v == 0.0 { 0.0 } else { v }`（将 `-0.0` 统一转为 `+0.0`）。
   - **去重告警锁存规则**：`CanvasRuntime` 按 `view_id` 维护 `invalid_inset_latched: bool`。返回 `Some(SafeAreaIssue::InvalidInset)` 且锁存位为 `false` 时，输出 **1 次** `SafeAreaIssue::InvalidInset` 诊断并将锁存位置 `true`；连续异常期间不重复刷屏；当收到四边均为有限非负数的新输入（返回 `None`）时复位为 `false`。
2. **步骤 2（对边之和超限按比例缩放至接缝）**：
   - 设步骤 1 输出的非负有限四边为 `(l, t, r, b)`。
   - **水平轴钳制**：若 `l + r > slot.width`，令比例因子 $s_x = \text{slot.width} / (l + r) \in (0.0, 1.0)$：
     - 当 `r == 0.0` 时，取 `l_out = slot.width, r_out = 0.0`；
     - 当 `l == 0.0` 时，取 `l_out = 0.0, r_out = slot.width`；
     - 当 `l > 0.0 && r > 0.0` 时，取 `l_out = (l * s_x).clamp(0.0, slot.width)`，`r_out = (slot.width - l_out).max(0.0)`；
     - 钳制后精确满足 `l_out + r_out == slot.width`，剩余水平安全宽度精确为 `+0.0`，消除 IEEE-754 `f32` 双乘法 `1 ULP` 越界翻转。
   - **垂直轴钳制**：若 `t + b > slot.height`，令 $s_y = \text{slot.height} / (t + b)$：
     - 当 `b == 0.0` 时，取 `t_out = slot.height, b_out = 0.0`；当 `t == 0.0` 时，取 `t_out = 0.0, b_out = slot.height`；当 `t > 0.0 && b > 0.0` 时，取 `t_out = (t * s_y).clamp(0.0, slot.height)`，`b_out = (slot.height - t_out).max(0.0)`；
     - 钳制后精确满足 `t_out + b_out == slot.height`，剩余垂直安全高度精确为 `+0.0`。
   - 四边原为有限非负数而仅触发步骤 2 超限比例缩放（如小尺寸编辑器视口小于预设刘海像素宽度）时，安静执行比例缩放，**不触发** `SafeAreaIssue::InvalidInset`。

#### 1.3.3 重复通知幂等短路（`M1c`：`last_applied_metrics`）

`crates/me-ui/src/safe_area.rs` 定义规范化视口度量快照 `AppliedViewportMetrics`，由 `me-ui-bridge` 按 `view_id` 维护 `last_applied_metrics: Option<AppliedViewportMetrics>`：

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppliedViewportMetrics {
    pub window_slot: UiRect,
    pub target_size: [u32; 2],
    pub dpi_scale: f32,
    pub sanitized_insets: SafeAreaInsets,
    pub orientation: ScreenOrientation,
}
```

1. **规范化构造**：对 `window_slot` 四分量、`dpi_scale` 及净化后的 `sanitized_insets` 四分量全部执行 `canon_zero`（`-0.0 -> +0.0`）。
2. **幂等短路保证**：当 `Some(candidate) == last_applied_metrics` 且本帧无待处理的场景组件、层级或相机投影变更时，立即短路返回：
   - **`0` 次** `CanvasFrame::rebuild`（`CanvasRuntime::rebuild_count(&self) -> u64` 增量为 `0`）；
   - **`0` 次** `PointerAction::Cancel`；
   - 完整保持当前悬停目标（`Hovered`）、导航焦点（`focused_entity`）、`ButtonPointer` 按压捕获、`ScrollRect` / `UiSlider` 拖拽会话、`UiInputField` 光标与 IME 预编辑及展开态 `OpenDropdownState`。
3. **跨视图失效**：当 `CanvasRuntime` 的活动 `view.id` 改变时，同步清空 `last_applied_metrics = None`。

---

### 1.4 `UiSafeArea` 容器组件契约与非破坏性布局铁律

#### 1.4.1 `UiSafeArea` 组件结构与默认值

`crates/me-scene/src/safe_area.rs` 定义持久化作者组件 `UiSafeArea`，并在 `crates/me-scene/src/canvas.rs` 与 `crates/me-scene/src/lib.rs` 公开重导出（含类型别名 `pub type SerializedUiSafeArea = UiSafeArea;`）：

```rust
#[derive(
    Component, Clone, Copy, Debug, Eq, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiSafeArea {
    pub enabled: bool,
    pub apply_left: bool,
    pub apply_right: bool,
    pub apply_top: bool,
    pub apply_bottom: bool,
}

impl Default for UiSafeArea {
    fn default() -> Self {
        Self {
            enabled: true,
            apply_left: true,
            apply_right: true,
            apply_top: true,
            apply_bottom: true,
        }
    }
}
```

| 字段名 | 类型 | 默认值 | 生效规则 |
| :--- | :---: | :---: | :--- |
| `enabled` | `bool` | `true` | 组件总开关。为 `false` 时跳过安全区内缩，节点沿用常规父框求解。 |
| `apply_left` | `bool` | `true` | 为 `true` 时应用当前视图左边界安全内缩；为 `false` 时左内缩取 `0.0`。 |
| `apply_right` | `bool` | `true` | 为 `true` 时应用当前视图右边界安全内缩；为 `false` 时右内缩取 `0.0`。 |
| `apply_top` | `bool` | `true` | 为 `true` 时应用当前视图上边界安全内缩；为 `false` 时上内缩取 `0.0`。 |
| `apply_bottom` | `bool` | `true` | 为 `true` 时应用当前视图下边界安全内缩；为 `false` 时下内缩取 `0.0`。 |

#### 1.4.2 挂载拓扑、渲染模式与旋转祖先行为矩阵

| 挂载位置与画布上下文 | 布局内缩行为 | 诊断输出（`CanvasControlDiagnostic`） | 设计依据 |
| :--- | :--- | :--- | :--- |
| **`ScreenSpaceOverlay` 或 `ScreenSpaceCamera` 下的零旋转祖先非根子节点** | `enabled == true` 时按四边布尔掩码动态夹取有效父框；`enabled == false` 时透传常规父框 | 无告警 | 标准 HUD 安全区容器用法；未挂 `UiSafeArea` 的全屏底图兄弟节点继续铺满挖孔区与手势条下方。 |
| **直接挂载在 `UiCanvas` 根实体自身**（含嵌套子 `UiCanvas` 根） | **忽略安全区内缩**（根画布维持完整视口逻辑框） | 输出**单次去重** `CanvasControlIssue::SafeAreaOnCanvasRoot` | 根画布几何由视口与 `CanvasScaler` 唯一决定；按 `(view_id, canvas, entity, issue)` 去重上报 `1` 次。 |
| **祖先链存在非零旋转**（从画布根到父节点的累积 `rotation_degrees % 360.0 != 0.0`） | **透传常规父框（`0` 内缩）** | 无告警 | 旋转后的父局部坐标轴不再平行于物理屏幕四边，避免轴向混叠畸变。 |
| **`CanvasRenderMode::WorldSpace` 画布下的任意子节点** | **安全无动作（`0` 内缩）**，沿用常规 `RectTransform` 求解 | 无告警 | `WorldSpace` 画布位于世界空间，不与屏幕物理边缘固定对齐。 |
| **无激活 `UiCanvas` 祖先的孤立节点** | 不进入 `CanvasFrame`，无动作 | 无运行态告警（Inspector 显示既有孤立 UI 提示） | 与 `UiImage`、`UiButton` 等全部 Canvas 子组件保持一致。 |

---

### 1.5 场景持久化、旧档零字节差异兼容与参数化升版契约

#### 1.5.1 `EntityRecord` 字段与 `.mscene.ron` 零字节差异保证

1. **`EntityRecord` 增量字段**：在 `crates/me-scene/src/format.rs` 的 `EntityRecord` 末尾（隐藏字段 `snapshot_record_id` 之前）新增：
   ```rust
   #[serde(default, skip_serializing_if = "Option::is_none")]
   pub ui_safe_area: Option<UiSafeArea>,
   ```
   `snapshot_record` 采集 `world.get::<UiSafeArea>(e).copied()`；`spawn_record` 在 `Some(safe_area)` 时插入组件（`#[require(RectTransform)]` 自动保障 `RectTransform`）；`PrefabAsset` 同步复用。
2. **旧 `.mscene.ron` 加载与重存零差异契约**：
   - 所有历史版本 `.mscene.ron` 经 `#[serde(default)]` 无损加载为 `ui_safe_area: None`；手写部分省略字段如 `Some((enabled: true))` 自动将其余边开关补齐为 `true`。
   - 未挂载 `UiSafeArea` 的实体受 `skip_serializing_if = "Option::is_none"` 控制，严禁写出 `ui_safe_area: None`。
   - 打开旧场景或进入／退出 Play 仅在内存升级，严禁改写磁盘源 `.mscene.ron` 或配对 `.meta`。对已处于最新 `SCENE_SCHEMA_VERSION` 且不含 `UiSafeArea` 的场景执行往返保存，输出字节流与输入保持 **`0` 字节差异**。

#### 1.5.2 二进制 `.mscene.bin` 参数化 `N -> N + 1` 升版规程

设代码合入主线当刻的实时基线 `SCENE_SCHEMA_VERSION = N`（当前工作区主线实测为 `N = 19` / `MSCENE19`；合入时按实时基线参数化推进至 `N + 1`，例如 `19 -> 20` / `MSCENE20`）：

1. **冻结 `crates/me-scene/src/format/legacy/v{N}.rs`**：原样冻结不含 `ui_safe_area` 的 `EntityV{N}` 与 `SceneV{N}`（`<= 160` 行），在 `From<EntityV{N}> for EntityRecord` 中补 `ui_safe_area: None`，实现 `decode_bin_v{N}` 校验 `schema_version == N` 后交由 `upgrade_scene` 提升至 `N + 1`。
2. **补齐历史解码链**：在 `legacy.rs`（`decode_bin_v2`）及直接构造 `EntityRecord` 的历史解码器中补齐 `ui_safe_area: None`，保证无魔数 `v2` 与 `MSCENE03..MSCENE{N:02}` 全系列历史归档无损解码。
3. **更新当前魔数**：`SCENE_SCHEMA_VERSION` 更新为 `N + 1`，`binary.rs` 中 `SCENE_BIN_MAGIC` 更新为 `b"MSCENE{N+1:02}"` 并挂载 `SCENE_BIN_MAGIC_V{N}` 分派分支；未知魔数与损坏字节流继续返回 `SceneFormatError::Binary`。

---

### 1.6 Editor 交互工作流、单步撤销与 `Play / Stop` 状态隔离

1. **`GameObject > UI > Safe Area` 创建动作（`CreateUiSafeAreaBtn`）**：
   - 同时挂载于顶部菜单与 Hierarchy 右键 `UI > Safe Area`（`is_playing == true` 时禁用）。
   - 父节点自动决议：选中项位于某 `UiCanvas` 层级内则挂为该节点子项；否则挂入按 `order_key` 排序的首个激活 `UiCanvas`；若场景无激活 `UiCanvas`，在同一 `TransactionBatch` 内先建默认根 `"Canvas"` 再建子项 `"SafeArea"`。
   - 默认生成纯透明全屏拉伸容器（`name: "SafeArea"`, `anchor_min = [0, 0]`, `anchor_max = [1, 1]`, `pivot = [0.5, 0.5]`, `anchored_position = [0, 0]`, `size_delta = [0, 0]`, `UiSafeArea::default()`, 无 `UiImage`），单次 `Ctrl+Z` 原子回退。
2. **`Component` 挂载与 Inspector 五开关单步撤销（`Add2D_SafeArea` / `Fold_UiSafeArea`）**：
   - 选中 `UiCanvas` 根实体时 `Add2D_SafeArea` 置灰禁用并提示 `"Create Safe Area on a child under Canvas"`；普通实体挂载时经 `CanvasComponentEdit::SafeArea(Some(..))` 自动补齐 `RectTransform` 并支持撤销时同步剥离。
   - Inspector 展示 `Enabled`、`Left`、`Right`、`Top`、`Bottom` 五个复选框（`< 260 px` 窄栏自适应紧凑排布零裁切）及根误挂／`WorldSpace` 提示条；每次点击提交单笔 `SceneOp::EditCanvasComponent`，不触碰任何实体的作者 `RectTransform`。
3. **Game View 会话级设备预览 `SafeAreaPreviewState` 与 `Play / Stop` 隔离**：
   - `EditorState` 持有仅驻留内存的 `SafeAreaPreviewState { preset, orientation_override, custom_insets, show_guides }`，默认 `DesktopNone` + `orientation_override: None` + `ZERO` + `show_guides: false`。
   - 内置 `Portrait` 基准预设：`DesktopNone (C=0, G=0)`、`PhoneNotch (C=96, G=48)`、`PhoneIsland (C=132, G=68)`、`TabletGesture (C=0, G=36)`、`Custom`，切换方向时统一调用 `rotate_cutout_from_portrait` 并叠加底部手势条 `G`。
   - 安全区参考线框仅绘制于编辑器宿主 `UiTree` 面板装饰层（`overlay: true`），**严禁画入游戏 `FrameTarget` 纹理**，严禁写入场景／工程文件，切换预设不置脏场景且事务增量为 `0`。
   - `Enter Play` 备份纯净作者快照并保留当前 `SafeAreaPreviewState`；`Stop` 精确还原编辑态实体、作者 `UiSafeArea`、作者 `RectTransform`、撤销栈与 `pre_play_dirty` 脏标，并立即按当前会话预览状态重算一次视口布局。

---

## 2. 安全区坐标换算、信箱裁切吸收、同帧更新序与坐标算例

### 2.1 四边距到 Y-up 画布逻辑坐标系的闭式换算

#### 2.1.1 输入符号、坐标轴方向与目标像素安全框

在通过 `M1a` 有效性校验与 `M1b` 净化后，系统提取以下输入量：

| 符号 | 对应源码字段 | 坐标系与单位 | 有效性与前置约束 |
| :--- | :--- | :--- | :--- |
| $S = (S_x, S_y, W_{\text{slot}}, H_{\text{slot}})$ | `CanvasViewport.window_slot` (`UiRect`) | 宿主窗口左上原点，物理像素 | 有限浮点数，且 $W_{\text{slot}} > 0$，$H_{\text{slot}} > 0$。 |
| $T = [W_T, H_T]$ | `CanvasViewport.target_size` (`[u32; 2]`) | 渲染目标左上原点，目标像素 | $W_T > 0$，$H_T > 0$；全屏目标框为 `UiRect { x: 0, y: 0, width: W_T, height: H_T }`。 |
| $\text{dpi\_scale}$ | `CanvasViewport.dpi_scale` (`f32`) | 无量纲倍率 | 有限正浮点数；`CanvasScaleSpec::solve` 取 $\max(\text{dpi\_scale}, 0.5)$。 |
| $I = (I_L, I_T, I_R, I_B)$ | `sanitized_insets` (`SafeAreaInsets`) | 内容槽 $S$ 左上原点，物理像素 | 有限非负浮点数，满足 $I_L + I_R \le W_{\text{slot}}$ 且 $I_T + I_B \le H_{\text{slot}}$。 |

系统先将物理内缩 $I$ 按 $T$ 与 $S$ 的宽高比线性映射至目标纹理空间（左上原点，`+X` 向右，`+Y` 向下），得到目标像素安全边界：

$$x_{T,\min} = \frac{I_L}{W_{\text{slot}}} W_T, \qquad x_{T,\max} = \left(1 - \frac{I_R}{W_{\text{slot}}}\right) W_T$$

$$y_{T,\min} = \frac{I_T}{H_{\text{slot}}} H_T, \qquad y_{T,\max} = \left(1 - \frac{I_B}{H_{\text{slot}}}\right) H_T$$

恒满足 $0 \le x_{T,\min} \le x_{T,\max} \le W_T$ 与 $0 \le y_{T,\min} \le y_{T,\max} \le H_T$。

#### 2.1.2 `ScreenSpaceOverlay` 模式闭式换算方程

`ScreenSpaceOverlay` 画布铺满整个内容槽 $S$ 与渲染目标 $T$（覆盖信箱黑边）。`CanvasScaleSpec::solve(viewport)` 按既有规则解得缩放因子 $s$ 与逻辑尺寸 $[L_w, L_h] = [W_s / s,\; H_s / s]$（其中 $[W_s, H_s] = [\max(W_{\text{slot}}, 1.0),\; \max(H_{\text{slot}}, 1.0)]$）：

- `ConstantPixelSize { scale_factor }`：$s = \operatorname{clamp}(\text{scale\_factor},\; 0.01,\; 100.0) \times \max(\text{dpi\_scale},\; 0.5)$；
- `ScaleWithScreenSize { reference_resolution: [W_{\text{ref}}, H_{\text{ref}}], match_width_or_height }`：令 $t = \operatorname{clamp}(\text{match\_width\_or\_height},\; 0.0,\; 1.0)$，$r_x = W_s / \max(W_{\text{ref}}, 1.0)$，$r_y = H_s / \max(H_{\text{ref}}, 1.0)$，则 $s = 2^{(1 - t)\log_2(r_x) + t\log_2(r_y)}$。

Y-up 画布根空间为 $[0, 0] \;\text{to}\; [L_w, L_h]$（左下原点，`+X` 向右，`+Y` 向上）。`ScreenSpaceOverlay` 的 Y-up 画布根安全框闭式解为：

$$S_{\text{canvas}}^{\text{Overlay}} = \left[\frac{I_L}{s},\; \frac{I_B}{s}\right] \;\text{to}\; \left[L_w - \frac{I_R}{s},\; L_h - \frac{I_T}{s}\right]$$

- **Y 轴翻转不变量**：物理顶内缩 $I_T$ 扣减画布上界 $L_h$（降为 $L_h - I_T / s$），物理底内缩 $I_B$ 抬高画布下界 $0$（升为 $I_B / s$）。
- 代入 `CanvasLayout::to_target`（$s_x = W_T / L_w$，$s_y = H_T / L_h$）精确闭环还原目标框 $(x_{T,\min},\; y_{T,\min},\; x_{T,\max} - x_{T,\min},\; y_{T,\max} - y_{T,\min})$；当 `pixel_perfect == true` 且累积变换轴对齐时，`snap_rect` 对四边独立取整对齐像素边界。

#### 2.1.3 `ScreenSpaceCamera` 模式与 `PixelPerfectCamera2D` 信箱／柱箱／小窗裁切统一公式

`ScreenSpaceCamera` 画布绑定活动场景相机 `FrameCamera`，由相机提供目标空间完整投影框 $R = (R_x, R_y, R_w, R_h)$（`FrameCamera.projection_rect`，小窗居中裁切时允许 $R_x < 0$ 或 $R_y < 0$，$R_w > 0, R_h > 0$）与目标空间实际可见框 $V = R \cap T = (V_x, V_y, V_w, V_h)$（`FrameCamera.visible_rect`，$V_w > 0, V_h > 0$）。

`prepare_root` 按投影框占目标纹理的比例折算相机物理槽尺寸 $W_{\text{slot,cam}} = W_{\text{slot}} \cdot (R_w / W_T)$、$H_{\text{slot,cam}} = H_{\text{slot}} \cdot (R_h / H_T)$，解得相机画布缩放因子 $s_{\text{cam}}$ 与逻辑尺寸 $[L_w, L_h] = [W_{\text{slot,cam}} / s_{\text{cam}},\; H_{\text{slot,cam}} / s_{\text{cam}}]$，并按两步统一求解 `ScreenSpaceCamera` 根安全框：

1. **目标空间有效可见安全交集**（先钳下界入 $[V_{\min}, V_{\max}]$，再钳上界入 $[x_0, V_{\max}]$ 保证非负宽高）：
   $$x_0 = \operatorname{clamp}(x_{T,\min},\; V_x,\; V_x + V_w), \qquad x_1 = \operatorname{clamp}(x_{T,\max},\; x_0,\; V_x + V_w)$$
   $$y_0 = \operatorname{clamp}(y_{T,\min},\; V_y,\; V_y + V_h), \qquad y_1 = \operatorname{clamp}(y_{T,\max},\; y_0,\; V_y + V_h)$$

2. **经 `ScreenMap::to_plane` 逆映射至画布逻辑平面 $[0, L_w] \times [0, L_h]$**：
   $$S_{\text{canvas}}^{\text{Camera}} = \left[\frac{x_0 - R_x}{R_w} L_w,\; \frac{(R_y + R_h) - y_1}{R_h} L_h\right] \;\text{to}\; \left[\frac{x_1 - R_x}{R_w} L_w,\; \frac{(R_y + R_h) - y_0}{R_h} L_h\right]$$

该闭式方程同时统一三种视口形态：
1. **满屏普通相机（$R = V = T$）**：代数化简后与 $S_{\text{canvas}}^{\text{Overlay}}$ 逐分量全等。
2. **`PixelPerfectCamera2D` 信箱／柱箱黑边吸收（$R = V \subset T$）**：设四侧黑边目标像素厚度为 $B_L = R_x$、$B_T = R_y$、$B_R = W_T - (R_x + R_w)$、$B_B = H_T - (R_y + R_h)$。当某侧目标安全内缩不超过同侧黑边（如 $y_{T,\min} \le B_T$）时，$y_0 - R_y = 0$，黑边将该侧刘海**完全吸收**（画布残余内缩为 `0`）；当安全内缩超出黑边（如 $x_{T,\min} > B_L$）时，黑边厚度 $B_L$ 自动抵扣，仅残余量 $(x_{T,\min} - B_L) \cdot (L_w / R_w)$ 进入画布（**部分吸收**）。
3. **小窗负原点裁切保护（$R$ 超出 $T$，$V = R \cap T$）**：越出屏幕四边的不可见裁切带与窗口内物理刘海合并夹取，保证 `UiSafeArea` 子节点完整落在可见视口 $V$ 与物理安全区的交集内。

#### 2.1.4 `UiSafeArea` 节点求解、典型形态与父子嵌套幂等方程

设当前画布根安全框为 $S = S_{\text{canvas}} = [S.\min_x, S.\min_y] \;\text{to}\; [S.\max_x, S.\max_y]$，挂载 `UiSafeArea` 的非根子节点其父节点在轴对齐根空间中的矩形为 $P = P_{\text{canvas}} = [P.\min_x, P.\min_y] \;\text{to}\; [P.\max_x, P.\max_y]$。

当 `UiSafeArea.enabled == true`、所属画布为 `ScreenSpaceOverlay` 或 `ScreenSpaceCamera` 且祖先链零旋转轴对齐时，按四边开关独立求解有效父空间矩形 `effective_parent_rect` $= [\min_x', \min_y'] \;\text{to}\; [\max_x', \max_y']$：

$$\min_x' = \begin{cases} \max(P.\min_x,\; S.\min_x), & \text{apply\_left} = \text{true} \\ P.\min_x, & \text{apply\_left} = \text{false} \end{cases}$$

$$\max_x' = \begin{cases} \max(\min_x',\; \min(P.\max_x,\; S.\max_x)), & \text{apply\_right} = \text{true} \\ \max(\min_x',\; P.\max_x), & \text{apply\_right} = \text{false} \end{cases}$$

$$\min_y' = \begin{cases} \max(P.\min_y,\; S.\min_y), & \text{apply\_bottom} = \text{true} \\ P.\min_y, & \text{apply\_bottom} = \text{false} \end{cases}$$

$$\max_y' = \begin{cases} \max(\min_y',\; \min(P.\max_y,\; S.\max_y)), & \text{apply\_top} = \text{true} \\ \max(\min_y',\; P.\max_y), & \text{apply\_top} = \text{false} \end{cases}$$

> [!NOTE]
> 若父节点启用 `UiLayoutGroup` 并控制某轴（且子项 `ignore_layout == false`），父布局组分配槽位优先控制该轴；`UiSafeArea` 作用于非父组受控轴，并在 `ContentSizeFitter` 与 `RectTransformSpec::solve` 之前将 `effective_parent_rect` 平移回父局部空间 `effective_parent_local = effective_parent_rect - (P.min - parent_local.min)` 参与求解。当父矩形整体位于左刘海内部（$P.\max_x < S.\min_x$）时，$\max(\min_x', \dots)$ 将有效宽度安全归零，防止负父尺寸反转锚点。

三种标准 UI 形态代数性质（设 $S_{\text{canvas}} = [d_L, d_B] \;\text{to}\; [L_w - d_R, L_h - d_T]$）：
1. **形态 A（全屏拉伸安全容器 `anchor [0,0]->[1,1], size_delta [0,0]`）**：求解输出精确等于 $[d_L, d_B] \;\text{to}\; [L_w - d_R, L_h - d_T]$。
2. **形态 B（顶边固定高 `80` 横幅 `anchor [0,1]->[1,1], pivot [0.5,1], size_delta [0,80], apply_top=true`）**：根空间输出为 $[d_L,\; L_h - d_T - 80] \;\text{to}\; [L_w - d_R,\; L_h - d_T]$（若 `apply_left = apply_right = false` 则 X 为 $[0, L_w]$），整体沿 Y 轴下移 $d_T$ 且高度恒保 `80.0`，不压扁。
3. **形态 C（父子多层 `UiSafeArea` 嵌套幂等）**：外层 `OuterSafe` 输出 $P_{\text{inner}} = S_{\text{canvas}}$ 后，内层 `InnerSafe` 对 $P_{\text{inner}}$ 与 $S_{\text{canvas}}$ 求交仍精确等于 $S_{\text{canvas}}$（$\max(d_L, d_L) = d_L$，$\min(L_w - d_R, L_w - d_R) = L_w - d_R$），恒为 `1 × d` 单倍内缩，绝不产生 `2 × d` 双倍扣减。

---

### 2.2 窗口、DPI、方向与安全区变化的同帧更新序（`M1..M5`）

宿主（Editor 与 Player）严格沿输入与平台事件队列 FIFO 顺序逐事件推进，变更事件之前的样本使用变更前旧 `CanvasFrame` 路由，变更事件出队当帧立即按 `M1 -> M5` 顺序同步：

| 阶段 | 阶段名称 | 执行模块与强制动作 |
| :--- | :--- | :--- |
| **M1** | **有效性挂起、异常净化与幂等短路** | 1. **`M1a`**：执行 `viewport.is_valid()`；若无效则置 `viewport_suspended = true`、清空 `last_applied_metrics = None` 与 `CanvasFrame`、对在途捕获发出单次 `PointerAction::Cancel(ViewUnavailable)` 并锁存未松左键为 `Suppressed`，跳过 `M2..M4`。<br>2. **`M1b`**：合法正尺寸下执行 `sanitize_safe_insets(raw, slot)`，产出净化内缩 $I$ 与去重 `SafeAreaIssue::InvalidInset`。<br>3. **`M1c`**：构造规范化 `AppliedViewportMetrics`；若等于 `last_applied_metrics` 且无待处理场景／相机脏标，立即幂等短路（`rebuild_delta = 0`），跳过 `M2..M4`。 |
| **M2** | **相机投影 `R / V` 与视口同步** | 按新 `target_size` 同步活动相机的投影矩阵、`PixelPerfectCamera2D` 投影框 $R$ 与可见框 $V = R \cap T$，构造携带最新 `viewport` 与 `FrameCamera` 的 `CanvasView`。若某 `Camera` / `WorldSpace` 根可见宽高为 `0`，仅暂停该根提取并按 `M4` 取消其名下捕获，同视图 `Overlay` 正常继续。 |
| **M3** | **四遍自动布局重排与像素取整** | 调用 `CanvasRuntime::layout_frame_with_text` 同帧完成：<br>1. 求解各根 `CanvasLayout` 与根安全框 $S_{\text{canvas}}$；<br>2. 执行零迭代四遍自动布局（`Pass 1` 水平测量 -> `Pass 2` 水平排布［含 `UiSafeArea` 水平夹取］ -> `Pass 3` 垂直测量［含文本重折行］ -> `Pass 4` 垂直排布［含 `UiSafeArea` 垂直夹取］）；<br>3. 同帧重算 `ScrollRect` 边界并硬钳制滚动偏移；<br>4. 生成 `CanvasNode` 并在 `pixel_perfect == true` 轴对齐节点上执行 `snap_rect` / `snap_to_screen`，保证绘制矩阵、逆矩阵、`target_rect` 与裁剪链共用同一整数像素边界。 |
| **M4** | **在途捕获对账与悬停即时刷新** | 调用 `CanvasRuntime::refresh_pointers`：<br>1. 若被捕获控件失活、销毁、不可交互、画布失效，或因内缩／裁剪导致可见屏幕矩形为空（`clipped_screen_rect == None`），立即派发单次 `PointerAction::Cancel`（`ReceiverInvalid` 或 `CanvasInvalid`）并将未松左键置为 `Suppressed`；<br>2. 若被捕获控件仍有效且可见面积 `> 0`，保留捕获句柄 `(entity, canvas)`；<br>3. 以指针最后已知物理坐标在新 `CanvasFrame` 上重跑 `hit_test_detail`，即时刷新按钮悬停／按下视觉态与 `InputField` `ime_cursor_area`。 |
| **M5** | **后续输入命中与 `OrderedQuad` 同帧出图** | 变更事件之后的同帧队列输入一律基于 `M3` 新 `CanvasFrame` 命中；同一渲染帧按 `WorldSpace -> ScreenSpaceCamera -> ScreenSpaceOverlay` 与 `(sorting_order, 层级先序号)` 提取图元出图，实现零帧视觉／命中错位。 |

#### 跨旋转／跨 Resize／跨安全区变更按住按钮释放真值表（`C1..C4`）

| 序号 | 事件序列（FIFO） | 中途捕获与状态变化 | 释放时 `Click` 次数与后置状态 |
| :---: | :--- | :--- | :--- |
| **C1** | `Press(p_1)` 命中可交互 `Btn` -> 合法尺寸旋转／Resize／安全区变化 -> 在 `Btn` **新 `target_rect` 可见区内** `Release(p_2)` | `M4` 保留捕获；`M5` 在新 `CanvasFrame` 下命中同一 `Btn` | **`1` 次 `Click`**；释放后清除捕获。 |
| **C2** | `Press(p_1)` 命中可交互 `Btn` -> 内缩增大或旋转使 `Btn` 移开 -> 在旧坐标 `Release(p_1)`（落在 `Btn` **新 `target_rect` 之外**） | `M4` 保留捕获但退出按下高亮；释放时即时命中不为 `Btn` | **`0` 次 `Click`**；释放后正常清空捕获，不发 `Cancel`。 |
| **C3** | `Press(p_1)` 命中可交互 `Btn` -> 经无效尺寸挂起（如 `0×0`） -> 恢复有效尺寸 -> 在 `Btn` 新框内 `Release(p_2)` | 挂起当刻 `M1a` 派发 **`1` 次 `Cancel(ViewUnavailable)`** 并置 `Suppressed` | **`0` 次 `Click`**；`Release` 解除 `Suppressed`；后续新 `Press + Release` 产 `1` 次 `Click`。 |
| **C4** | `Press(p_1)` 命中可交互 `Btn` -> 内缩或裁剪使 `Btn` 可见框坍缩为 `0` 面积 -> 恢复 -> 在 `Btn` 内 `Release(p_2)` | 坍缩当刻 `M4` 派发 **`1` 次 `Cancel(ReceiverInvalid)`** 并置 `Suppressed` | **`0` 次 `Click`**；释放后重置指针状态。 |

---

### 2.3 确定性坐标算例集（`E1..E4`）

算例共用作者节点参数：
- **`SafePanel`**（画布根直接子节点）：`UiSafeArea` 四边全 `true`，全屏拉伸 `anchor_min = [0, 0], anchor_max = [1, 1], pivot = [0.5, 0.5], anchored_position = [0, 0], size_delta = [0, 0], rotation_degrees = 0`。
- **`TopLeftBtn`**（`SafePanel` 直接子节点，逻辑 `120 × 60`）：`anchor_min = [0, 1], anchor_max = [0, 1], pivot = [0, 1], anchored_position = [0, 0], size_delta = [120, 60], rotation_degrees = 0`；画布开启 `pixel_perfect = true`。

#### 2.3.1 算例 E1：非对称边距 + `ScaleWithScreenSize` 横屏 `1280×720`
- **输入**：`ScreenSpaceOverlay`，$S = (0, 0, 1280, 720)$（`LandscapeLeft`），$T = [1280, 720]$，`dpi_scale = 1.0`，`ScaleWithScreenSize { reference_resolution: [1920, 1080], match_width_or_height: 0.5 }`，$I = (80, 0, 40, 24)$。
- **求解**：
  1. $r_x = 1280 / 1920 = 2/3$，$r_y = 720 / 1080 = 2/3 \implies s = 2/3 \approx 0.6667$，$[L_w, L_h] = [1920.0000, 1080.0000]$。
  2. $S_{\text{canvas}} = [80 / (2/3),\; 24 / (2/3)] \;\text{to}\; [1920 - 40 / (2/3),\; 1080 - 0] = [120.0000, 36.0000] \;\text{to}\; [1860.0000, 1080.0000]$（逻辑宽高 `[1740.0000, 1044.0000]`），目标像素框 `(80, 0, 1160, 696)`。
  3. `TopLeftBtn` 画布框 `[120.0000, 1020.0000] -> [240.0000, 1080.0000]`，目标像素框 **`(80, 0, 80, 40)`**（中心物理坐标 `(120.0000, 20.0000)`，命中半开域 $[80, 160) \times [0, 40)$）。

#### 2.3.2 算例 E2：横竖屏切换（`1280×720 LandscapeLeft` -> `720×1280 Portrait`）
- **输入**：模式与 `CanvasScaler` 同 E1；切换为竖屏 $S = (0, 0, 720, 1280)$（`Portrait`），$T = [720, 1280]$，$I = (0, 88, 0, 34)$。
- **求解**：
  1. $r_x = 720 / 1920 = 3/8$，$r_y = 1280 / 1080 = 32/27 \implies s = \sqrt{(3/8)(32/27)} = 2/3 \approx 0.6667$，$[L_w, L_h] = [1080.0000, 1920.0000]$（`f32` `exp2/log2` 存在 `1 ULP` 约 `1080.0001 / 1920.0001`，连续断言容差 `2e-4`，`snap_rect` 整数框严格恒等）。
  2. $S_{\text{canvas}} = [0.0000,\; 34 / (2/3)] \;\text{to}\; [1080.0000,\; 1920 - 88 / (2/3)] = [0.0000, 51.0000] \;\text{to}\; [1080.0000, 1788.0000]$（逻辑宽高 `[1080.0000, 1737.0000]`），目标像素框 `(0, 88, 720, 1158)`。
  3. `TopLeftBtn` 画布框 `[0.0000, 1728.0000] -> [120.0000, 1788.0000]`，目标像素框 **`(0, 88, 80, 40)`**（新中心 `(40.0000, 108.0000)`；旧横屏中心 `(120, 20)` 落入顶刘海禁区 `y < 88`，点击 `0` 命中）。

#### 2.3.3 算例 E3：不同 DPI `ConstantPixelSize`（`dpi_scale = 1.0` vs `dpi_scale = 2.0`）
- **输入**：`ScreenSpaceOverlay`，$S = (0, 0, 1280, 720)$，$T = [1280, 720]$，`ConstantPixelSize { scale_factor: 1.0 }`，$I = (80, 40, 0, 24)$。
- **求解对照**：
  1. **工况 A（`dpi_scale = 1.0`）**：$s = 1.0$，$[L_w, L_h] = [1280, 720]$，$S_{\text{canvas}} = [80, 24] \;\text{to}\; [1280, 680]$，安全框目标像素 `(80, 40, 1200, 656)`；`TopLeftBtn` 画布框 `[80, 620] -> [200, 680]`，目标像素框 **`(80, 40, 120, 60)`**（中心 `(140, 70)`）。
  2. **工况 B（`dpi_scale = 2.0`）**：$s = 2.0$，$[L_w, L_h] = [640, 360]$，$S_{\text{canvas}} = [40, 12] \;\text{to}\; [640, 340]$，安全框目标像素仍为 **`(80, 40, 1200, 656)`**（物理安全边界对 DPI 严格不变）；`TopLeftBtn` 画布框 `[40, 280] -> [160, 340]`，目标像素框按 `2×` 放大为 **`(80, 40, 240, 120)`**（中心 `(200, 100)`）。

#### 2.3.4 算例 E4：`PixelPerfectCamera2D` 信箱黑边完全吸收与部分吸收
- **输入**：$S = (0, 0, 1024, 768)$，$T = [1024, 768]$，`dpi_scale = 1.0`，$I = (60, 80, 0, 140)$。相机启用 `PixelPerfectCamera2D`（参考 `320×180`），取 `3×` 整数倍率（$960 \times 540$），左右柱箱黑边各 `32 px`、上下信箱黑边各 `114 px`，$R = V = (32, 114, 960, 540)$。两画布均设 `ConstantPixelSize { scale_factor: 1.0 }`。
- **求解对照**：
  1. **`OverlayCanvas`（覆盖全屏含黑边）**：$s = 1.0$，$[L_w, L_h] = [1024, 768]$，$S_{\text{canvas}}^{\text{Overlay}} = [60, 140] \;\text{to}\; [1024, 688]$，目标像素安全框 `(60, 80, 964, 548)`，`TopLeftBtn` 目标像素框 **`(60, 80, 120, 60)`**。
  2. **`CameraCanvas`（信箱黑边抵扣吸收）**：$s_{\text{cam}} = 1.0$，$[L_w, L_h] = [960, 540]$。将目标安全界 $[60, 1024] \times [80, 628]$ 钳入 $V = [32, 992] \times [114, 654]$ 得 $[x_0, x_1] = [60, 992]$、$[y_0, y_1] = [114, 628]$：
     - 左界 `60 px` 被左柱箱 `32 px` **部分吸收**，残余 `28 px`（$\min_x = 28$）；
     - 右界无内缩，贴齐 `V` 右边 `992`（$\max_x = 960$）；
     - 顶界 `80 px` 被顶信箱 `114 px` **完全吸收**，残余 `0 px`（$\max_y = 540$）；
     - 底界 `140 px` 被底信箱 `114 px` **部分吸收**，残余 `26 px`（$\min_y = 26$）。
     - 得 $S_{\text{canvas}}^{\text{Camera}} = [28.0000, 26.0000] \;\text{to}\; [960.0000, 540.0000]$，目标像素安全框 `(60, 114, 932, 514)`，`TopLeftBtn` 目标像素框 **`(60, 114, 120, 60)`**（中心 `(120, 144)`）。

#### 2.3.5 `E1..E4` 真值速查总表

| 算例与模式 | 视口 $S = T$ / `dpi` | 内缩 $I = (L, T, R, B)$ | $s$ / 逻辑尺寸 $[L_w, L_h]$ | 画布安全框 $S_{\text{canvas}}$ (`min -> max`) | 安全框目标像素 `(x, y, w, h)` | `TopLeftBtn (120×60)` 画布框 / 目标像素框 `(x, y, w, h)` |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **E1 · Overlay (`Scale`)** | `1280×720` / `1.0` | `(80, 0, 40, 24)` | `0.6667` / `[1920.0, 1080.0]` | `[120.0, 36.0] -> [1860.0, 1080.0]` | `(80, 0, 1160, 696)` | `[120.0, 1020.0] -> [240.0, 1080.0]` / `(80, 0, 80, 40)` |
| **E2 · Overlay (`Scale` 竖屏)** | `720×1280` / `1.0` | `(0, 88, 0, 34)` | `0.6667` / `[1080.0, 1920.0]` | `[0.0, 51.0] -> [1080.0, 1788.0]` | `(0, 88, 720, 1158)` | `[0.0, 1728.0] -> [120.0, 1788.0]` / `(0, 88, 80, 40)` |
| **E3-A · Overlay (`Const`)** | `1280×720` / `1.0` | `(80, 40, 0, 24)` | `1.0000` / `[1280.0, 720.0]` | `[80.0, 24.0] -> [1280.0, 680.0]` | `(80, 40, 1200, 656)` | `[80.0, 620.0] -> [200.0, 680.0]` / `(80, 40, 120, 60)` |
| **E3-B · Overlay (`Const`)** | `1280×720` / `2.0` | `(80, 40, 0, 24)` | `2.0000` / `[640.0, 360.0]` | `[40.0, 12.0] -> [640.0, 340.0]` | `(80, 40, 1200, 656)` | `[40.0, 280.0] -> [160.0, 340.0]` / `(80, 40, 240, 120)` |
| **E4-A · Overlay (`Const`)** | `1024×768` / `1.0` | `(60, 80, 0, 140)` | `1.0000` / `[1024.0, 768.0]` | `[60.0, 140.0] -> [1024.0, 688.0]` | `(60, 80, 964, 548)` | `[60.0, 628.0] -> [180.0, 688.0]` / `(60, 80, 120, 60)` |
| **E4-B · Camera (`PixelPerfect`)** | `1024×768` (`R=32,114,960,540`) / `1.0` | `(60, 80, 0, 140)` | `1.0000` / `[960.0, 540.0]` | `[28.0, 26.0] -> [960.0, 540.0]` | `(60, 114, 932, 514)` | `[28.0, 480.0] -> [148.0, 540.0]` / `(60, 114, 120, 60)` |

---

## 3. 原创确定性夹具、帧参数注入语法、双端像素／命中真值表与零残留验证规程

### 3.1 平台帧参数无头注入契约（`--canvas-event-script` 与 Editor 验证器）

#### 3.1.1 `--canvas-event-script <RON>` 事件枚举增量扩展

`crates/me-ui-bridge/src/canvas_replay.rs` 在保持 `me-platform` 零 `serde` 依赖的前提下，增量扩展 `CanvasEvent` 与 `ScriptEvent`（既有 `Resize`、`Move`、`Press`、`Release`、`Wheel`、`Key*`、`Text`、`Ime*`、`Gamepad*`、`StepMs`、`Frame`、`FocusLost` 原样保留）：

```rust
use me_platform::{SafeAreaInsets, ScreenOrientation};

pub enum CanvasEvent {
    Resize(u32, u32),
    Dpi(f32),
    SetFrameMetrics {
        width: u32,
        height: u32,
        dpi_scale: f32,
        insets: SafeAreaInsets,
        orientation: ScreenOrientation,
    },
    Capture(String),
    // 既有变体原样保留...
}

#[derive(Clone, Copy, Debug, Deserialize)]
enum ScriptOrientation {
    LandscapeLeft,
    Portrait,
    LandscapeRight,
    PortraitUpsideDown,
}

#[derive(Deserialize)]
enum ScriptEvent {
    SetFrameMetrics(u32, u32, f32, (f32, f32, f32, f32), ScriptOrientation),
    Capture(String),
    // 既有变体原样保留...
}
```

1. **`SetFrameMetrics(width, height, dpi_scale, (left, top, right, bottom), orientation)`**：
   - 将五元组组装为单次原子视口更新，严格按 §2.2 `M1 -> M5` 同帧流水线执行（严禁拆成 `Resize + Dpi + SafeArea` 三次独立重排）。允许传入 `width = 0` 或 `height = 0` 验证最小化挂起；当 `width > 0 && height > 0` 且超过 GPU `max_texture_dimension_2d` 时报错终止。
   - 未执行 `SetFrameMetrics` 或仅单独执行既有 `Resize(w, h)` 时，保持 `dpi_scale = 1.0`、`SafeAreaInsets::ZERO` 及 `ScreenOrientation::from_dimensions(w, h)`，保障全部历史 `.ron` 脚本 100% 零修改兼容。
2. **`Capture(tag)`**：
   - 校验 `!tag.is_empty() && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')`（含空串、路径分隔符或 `..` 立即非零退出）。
   - 执行前先同步未刷新的场景激活与视口状态；有效视口下以 `Rgba8UnormSrgb` 写出 `<dir>/<capture_stem>-<tag>.png` 并输出 `me-player headless capture OK -> <path> (<width>x<height>, tag=<tag>, draws=<N>, mean_luma=<L>)`；挂起态下跳过写出并输出 `me-player headless capture suspended (<width>x<height>, tag=<tag>)`。

#### 3.1.2 标准观测日志与 Editor 后台验证入口

1. **`me-player` 标准观测日志格式**：
   - 度量回执：`Canvas frame metrics: size=<W>x<H> dpi=<dpi:.4> insets=(<L:.1>,<T:.1>,<R:.1>,<B:.1>) orientation=<Orientation> suspended=<true|false> rebuild_delta=<0|1> rebuild_total=<N>`（有效态打印净化后 `insets`，挂起态打印原始输入）。
   - 异常边距去重诊断：`Canvas safe-area issue: view=<id> reason=InvalidInset`。
   - 根误挂去重诊断：`Canvas control issue: view=<id> canvas="<CanvasName>" entity="<EntityName>" reason=SafeAreaOnCanvasRoot`。
   - 既有按钮点击与取消日志保持不变：`Canvas click: button="<ButtonName>" count=<N>`；零目标尺寸挂起输出 `Canvas cancel: reason=ZeroViewport`，非零目标非法视口挂起输出 `Canvas cancel: reason=ViewUnavailable`。
2. **Editor 无头验证入口（`--nographics --verify-canvas-safe-area <输出目录>`）**：
   - 在 `crates/me-editor/src/headless_canvas.rs` 委托至 `crates/me-editor/src/headless_canvas/safe_area.rs`（后台无窗口运行，不抢占前台焦点）。
   - 完整覆盖：夹具与回归包连同 `.meta` 复制、菜单创建与保底建根、组件挂载与根禁用拦截、Inspector 五开关单步撤销重做、RON 零字节差异与二进制 `MSCENE{N+1:02}` 升版回读、`SafeAreaOnCanvasRoot` 去重、`WorldSpace` 零内缩、`SafeAreaPreviewState` 参考线不污染 `FrameTarget`、`Play / Stop` 快照恢复、非零宿主内容槽偏移 `S = (120, 70, 1280, 720)` 坐标映射，以及 `SA-01..SA-07` 与 `me-player` 的逐点像素一致性断言。

---

### 3.2 原创确定性纯色夹具包（`assets/canvas-safe-area/`）

#### 3.2.1 资产与 `.meta` 侧车配对表（`schema_version: 2`）

夹具全部采用无贴图纯色 `UiImage`（`sprite_guid: None, sprite_path: "", corner_radius: 0.0`），零外部图片依赖、零版权风险，全部配齐 `.meta` 侧车并通过 `npm run check:asset-meta` 检查：

| 相对仓库根路径 | `ImporterKind` | 固定确定性 `AssetGuid` 字节组 | 用途 |
| :--- | :---: | :--- | :--- |
| `assets/canvas-safe-area/scenes/MainSafeArea.mscene.ron` + `.meta` | `Scene` | `((118, 230, 114, 109, 61, 198, 89, 56, 167, 50, 180, 175, 221, 65, 221, 1))` | 场景 1：`ScreenSpaceOverlay` + `ScaleWithScreenSize [1920, 1080], match=0.5`，覆盖 `SA-01, SA-02, SA-03, SA-06, SA-07`、单边开关与嵌套幂等。 |
| `assets/canvas-safe-area/scenes/LetterboxAndDpiSafeArea.mscene.ron` + `.meta` | `Scene` | `((214, 170, 21, 225, 48, 248, 93, 161, 182, 230, 152, 37, 5, 51, 230, 117))` | 场景 2：`PixelPerfectCamera2D (320×180, PPU=32)` + `ScreenSpaceCamera` + `ScreenSpaceOverlay`（`ConstantPixelSize=1.0`），覆盖 `SA-04, SA-05`。 |
| `assets/canvas-safe-area/repros/main-safe-area-events.ron` + `.meta` | `Raw` | `((234, 220, 106, 168, 99, 178, 94, 247, 151, 30, 213, 13, 152, 197, 76, 13))` | 场景 1 连续事件与 `Capture` 脚本。 |
| `assets/canvas-safe-area/repros/letterbox-dpi-events.ron` + `.meta` | `Raw` | `((19, 215, 188, 170, 40, 60, 82, 222, 167, 138, 153, 250, 93, 27, 96, 212))` | 场景 2 连续事件与 `Capture` 脚本。 |

#### 3.2.2 精确 sRGB 实色调色板（`Rgba8UnormSrgb` 零舍入漂移）

所有交互按钮的 `UiButton` 五态乘色统一设为 `(1.0, 1.0, 1.0, 1.0)`。下表颜色经 `f32` `srgb_to_linear` 与 `Rgba8UnormSrgb` 往返验算，残差 `< 3.1e-6`，跨 GPU 后端唯一还原为精确整数 `[R, G, B]`：

| 语义角色 | 适用节点 | RON `color` / `clear_color` (`f32`) | 期望 sRGB `[R, G, B]` | Hex |
| :--- | :--- | :--- | :---: | :---: |
| 信箱／柱箱黑边 | 像素相机画幅 `V` 外区域 | `(0.0, 0.0, 0.0, 1.0)` | `[0, 0, 0]` | `#000000` |
| 全屏暗灰底板 | 场景 1 `FullBleedBg` | `(0.1254902, 0.14117648, 0.17254902, 1.0)` | `[32, 36, 44]` | `#20242C` |
| 安全区青蓝底框 | 场景 1 `SafeRoot` | `(0.09411765, 0.28235295, 0.40784314, 1.0)` | `[24, 72, 104]` | `#184868` |
| 像素相机清屏底色 | 场景 2 `MainCamera` | `(0.09411765, 0.1254902, 0.1882353, 1.0)` | `[24, 32, 48]` | `#182030` |
| 相机安全区深青底框 | 场景 2 `CameraSafeRoot` | `(0.0627451, 0.21960784, 0.28235295, 1.0)` | `[16, 56, 72]` | `#103848` |
| 纯绿交互按钮 | `TopLeftBtn` / `OverlayBottomLeftBtn` | `(0.0, 1.0, 0.0, 1.0)` | `[0, 255, 0]` | `#00FF00` |
| 纯青交互按钮 | `TopRightBtn` / `CameraTopLeftBtn` | `(0.0, 1.0, 1.0, 1.0)` | `[0, 255, 255]` | `#00FFFF` |
| 纯红交互按钮 | `BottomLeftBtn` / `CameraBleedProbeBtn` | `(1.0, 0.0, 0.0, 1.0)` | `[255, 0, 0]` | `#FF0000` |
| 纯黄交互按钮 | `BottomRightBtn` / `CameraBottomRightBtn` | `(1.0, 1.0, 0.0, 1.0)` | `[255, 255, 0]` | `#FFFF00` |
| 纯品红探针／按钮 | `TopOnlyBanner` / `OverlayTopRightBtn` | `(1.0, 0.0, 1.0, 1.0)` | `[255, 0, 255]` | `#FF00FF` |
| 纯蓝嵌套不双扣徽标 | 场景 1 `NestedLeftBadge` | `(0.0, 0.0, 1.0, 1.0)` | `[0, 0, 255]` | `#0000FF` |
| 纯白点击状态灯 | 全部 `Marker_*`（初始 `active: false`） | `(1.0, 1.0, 1.0, 1.0)` | `[255, 255, 255]` | `#FFFFFF` |

#### 3.2.3 场景 1：`MainSafeArea.mscene.ron` 实体层级表

| `stable_id` | `name` | `parent_id` / `sibling` | `RectTransform` 作者参数 | 组件配置 | 验证职责 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| `1` | `MainCamera2D` | `None` / `0` | 世界 `translation: (0, 0, 10)` | `Camera3D(Orthographic, size: 5.0, SolidColor, clear: (0,0,0,1), active: true)` | 基础活动相机。 |
| `10` | `RootCanvas` | `None` / `1` | 全屏拉伸 `[0,0]->[1,1]` | `UiCanvas(ScreenSpaceOverlay, pixel_perfect: true, ScaleWithScreenSize, ref: (1920, 1080), match: 0.5)` | 缩放根画布（`1280×720` 与 `720×1280` 下 $s = 2/3$）。 |
| `11` | `FullBleedBg` | `Some(10)` / `0` | 全屏拉伸 `[0,0]->[1,1]`, `size_delta: (0,0)` | 无 `UiSafeArea`；`UiImage(#20242C, raycast_target: false)` | 全屏铺底，覆盖刘海与手势带且不挡射线。 |
| `12` | `SafeRoot` | `Some(10)` / `1` | 全屏拉伸 `[0,0]->[1,1]`, `size_delta: (0,0)` | `UiSafeArea` 四边全 `true`；`UiImage(#184868, raycast_target: false)` | 形态 A 四边主安全容器。 |
| `21` | `TopLeftBtn` | `Some(12)` / `0` | `anchor: (0,1)->(0,1)`, `pivot: (0,1)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#00FF00)` + `UiButton(ToggleEntityActive("Marker_TopLeft"))` | 左上角代表按钮（算例 `E1 / E2`）。 |
| `22` | `TopRightBtn` | `Some(12)` / `1` | `anchor: (1,1)->(1,1)`, `pivot: (1,1)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#00FFFF)` + `UiButton(ToggleEntityActive("Marker_TopRight"))` | 右上角代表按钮（右刘海迁移）。 |
| `23` | `BottomLeftBtn` | `Some(12)` / `2` | `anchor: (0,0)->(0,0)`, `pivot: (0,0)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#FF0000)` + `UiButton(ToggleEntityActive("Marker_BottomLeft"))` | 左下角按钮（按压期间重复通知存活）。 |
| `24` | `BottomRightBtn` | `Some(12)` / `3` | `anchor: (1,0)->(1,0)`, `pivot: (1,0)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#FFFF00)` + `UiButton(ToggleEntityActive("Marker_BottomRight"))` | 右下角按钮（零尺寸挂起与自愈恢复）。 |
| `30` | `NestedSafeProbe` | `Some(12)` / `4` | 全屏拉伸 `[0,0]->[1,1]`, `size_delta: (0,0)` | `UiSafeArea` 四边全 `true`（无 `UiImage`） | 形态 C 嵌套子安全容器（零双倍内缩）。 |
| `31` | `NestedLeftBadge` | `Some(30)` / `0` | `anchor: (0, 0.5)->(0, 0.5)`, `pivot: (0, 0.5)`, `pos: (0,0)`, `size: (90, 60)` | `UiImage(#0000FF, raycast_target: false)` | 贴齐嵌套容器左缘中点采样验证。 |
| `41..44` | `Marker_TopLeft` / `TopRight` / `BottomLeft` / `BottomRight` | `Some(12)` / `5..8` | `anchor: (0.5, 0.5)`, `pivot: (0.5, 0.5)`, `pos: (-72, 0)` / `(-24, 0)` / `(24, 0)` / `(72, 0)`, `size: (24, 24)` | 初始 `active: false`；`UiImage(#FFFFFF, raycast_target: false)` | 居中独立状态指示灯。 |
| `50` | `TopOnlyBanner` | `Some(10)` / `2` | `anchor: (0,1)->(1,1)`, `pivot: (0.5, 1)`, `pos: (0, -90)`, `size: (0, 30)` | `UiSafeArea(enabled: true, apply_top: true, apply_left: false, apply_right: false, apply_bottom: false)`；`UiImage(#FF00FF, raycast_target: false)` | 形态 B 仅顶边内缩横幅，横向铺满左右禁区。 |

#### 3.2.4 场景 2：`LetterboxAndDpiSafeArea.mscene.ron` 实体层级表

| `stable_id` | `name` | `parent_id` / `sibling` | `RectTransform` 作者参数 | 组件配置 | 验证职责 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| `1` | `MainCamera` | `None` / `0` | `translation: (0, 0, 10)` | `Camera3D(Orthographic, orthographic_size: 2.8125, SolidColor, clear: #182030, pixel_perfect_2d: Some((reference_resolution: (320, 180), assets_pixels_per_unit: 32)), near: 0.1, far: 100.0, active: true)` | `1280×720` 下 `4×` 满屏；`1024×768` 下 `3×` 信箱 `R=V=(32,114,960,540)`。 |
| `10` | `CameraSafeCanvas` | `None` / `1` | 全屏拉伸 `[0,0]->[1,1]` | `UiCanvas(ScreenSpaceCamera, camera_binding: Entity(1), plane_distance: 1.0, pixel_perfect: true, ConstantPixelSize, scale_factor: 1.0)` | 相机空间画布（算例 `E4-B`）。 |
| `11` | `CameraSafeRoot` | `Some(10)` / `0` | 全屏拉伸 `[0,0]->[1,1]`, `size_delta: (0,0)` | `UiSafeArea` 四边全 `true`；`UiImage(#103848, raycast_target: false)` | 验证左／底部分吸收与顶完全吸收。 |
| `12` | `CameraTopLeftBtn` | `Some(11)` / `0` | `anchor: (0,1)->(0,1)`, `pivot: (0,1)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#00FFFF)` + `UiButton(ToggleEntityActive("Marker_CameraTopLeft"))` | 验证 `Camera` 左上安全界与 `dpi=2.0` 放大 `2×`。 |
| `13` | `CameraBottomRightBtn` | `Some(11)` / `1` | `anchor: (1,0)->(1,0)`, `pivot: (1,0)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#FFFF00)` + `UiButton(ToggleEntityActive("Marker_CameraBottomRight"))` | 验证贴齐右界 `x=992` 与底界 `y=628`。 |
| `14` | `CameraBleedProbeBtn` | `Some(10)` / `1` | `anchor: (0.5, 1)->(0.5, 1)`, `pivot: (0.5, 1)`, `pos: (0, 20)`, `size: (80, 40)` | 无 `UiSafeArea`；`UiImage(#FF0000)` + `UiButton(ToggleEntityActive("Marker_CameraBleed"))` | 跨越 `R.y = 114`，验证 `y < 114` 黑边裁剪绘制与点击。 |
| `20` | `OverlaySafeCanvas` | `None` / `2` | 全屏拉伸 `[0,0]->[1,1]` | `UiCanvas(ScreenSpaceOverlay, pixel_perfect: true, ConstantPixelSize, scale_factor: 1.0)` | 全屏覆盖画布（算例 `E3 / E4-A`）。 |
| `21` | `OverlaySafeRoot` | `Some(20)` / `0` | 全屏拉伸 `[0,0]->[1,1]`, `size_delta: (0,0)` | `UiSafeArea` 四边全 `true`（无 `UiImage`） | 全屏目标安全容器。 |
| `22` | `OverlayTopRightBtn` | `Some(21)` / `0` | `anchor: (1,1)->(1,1)`, `pivot: (1,1)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#FF00FF)` + `UiButton(ToggleEntityActive("Marker_OverlayTopRight"))` | 验证 `Overlay` 在黑边区 `[992, 1024)` 与 `[80, 114)` 正常绘制命中。 |
| `23` | `OverlayBottomLeftBtn` | `Some(21)` / `1` | `anchor: (0,0)->(0,0)`, `pivot: (0,0)`, `pos: (0,0)`, `size: (120, 60)` | `UiImage(#00FF00)` + `UiButton(ToggleEntityActive("Marker_OverlayBottomLeft"))` | 验证 `Overlay` 左下安全落点与 `dpi=2.0` 放大 `2×`。 |
| `31..35` | `Marker_CameraTopLeft` 等 5 盏状态灯 | `Some(21)` / `2..6` | `anchor: (0.5, 0.5)`, `pivot: (0.5, 0.5)`, `pos: (-96..96, 0)`, `size: (16, 16)` | 初始 `active: false`；`UiImage(#FFFFFF, raycast_target: false)` | 独立状态指示灯。 |

---

### 3.3 七大验收维度像素与点击真值表（`SA-01..SA-07`）

目标像素框 `(x, y, w, h)` 均以左上角为原点，像素命中遵循半开区间 $[x, x+w) \times [y, y+h)$。

#### 3.3.1 `SA-01`：桌面默认零边距（场景 1，`1280×720, dpi=1.0, insets=(0, 0, 0, 0)`）
- `SafeRoot` 与 `NestedSafeProbe` 像素框均为 `(0, 0, 1280, 720)`；`TopLeftBtn = (0, 0, 80, 40)`；`BottomRightBtn = (1200, 680, 80, 40)`；`TopOnlyBanner = (0, 60, 1280, 20)`；`NestedLeftBadge = (0, 340, 60, 40)`。

| 采样／点击坐标 `(x, y)` | 几何语义 | 点击前像素 `[R, G, B]` | 点击结果与后置变化 |
| :---: | :--- | :---: | :--- |
| `(0, 0)` | 屏幕与 `TopLeftBtn` 左上首像素 | `[0, 255, 0]` | — |
| `(40, 20)` | 零边距下 `TopLeftBtn` 中心 | `[0, 255, 0]` | 命中 **`TopLeftBtn`（`count=1`）**，`Marker_TopLeft` `(584, 352, 16, 16)` 中心 `(592, 360)` 变 `[255, 255, 255]` |
| `(79, 39)` / `(80, 20)` | `TopLeftBtn` 右下内缘 / 右外 1px | `[0, 255, 0]` / `[24, 72, 104]` | 半开右边界核对 |
| `(1240, 700)` | `BottomRightBtn` 中心 | `[255, 255, 0]` | — |

#### 3.3.2 `SA-02`：非对称边距、单边开关与嵌套不双扣（场景 1，`1280×720, dpi=1.0, insets=(80, 0, 40, 24), LandscapeLeft`）
- `SafeRoot = NestedSafeProbe = (80, 0, 1160, 696)`；`TopLeftBtn = (80, 0, 80, 40)`；`TopRightBtn = (1160, 0, 80, 40)`；`BottomLeftBtn = (80, 656, 80, 40)`；`BottomRightBtn = (1160, 656, 80, 40)`；`TopOnlyBanner = (0, 60, 1280, 20)`；`NestedLeftBadge = (80, 328, 60, 40)`。

| 采样／点击坐标 `(x, y)` | 几何语义 | 期望像素 `[R, G, B]` | 点击行为与期望 `count` |
| :---: | :--- | :---: | :--- |
| `(40, 20)` | 原零边距按钮中心（现处左 `80px` 刘海禁区） | **`[32, 36, 44]`**（`FullBleedBg`） | 点击 **`0` 命中** |
| `(79, 20)` / `(80, 20)` | 左安全界外 1px / 内 1px | `[32, 36, 44]` / `[0, 255, 0]` | 无命中 / 命中 `TopLeftBtn` |
| `(120, 20)` | 内移后 `TopLeftBtn` 新中心 | **`[0, 255, 0]`** | 点击命中 **`TopLeftBtn`（`count=1`）**，`Marker_TopLeft` `(604, 340, 16, 16)` 中心 `(612, 348)` 变 `[255, 255, 255]` |
| `(1239, 695)` | `BottomRightBtn` 右下内角点 | `[255, 255, 0]` | 命中域内 |
| `(1240, 676)` / `(1200, 696)` | 右侧 `40px` 内缩区 / 底部 `24px` 手势条禁区 | `[32, 36, 44]` / `[32, 36, 44]` | 点击均 **`0` 命中** |
| `(40, 70)` / `(1260, 70)` | 左右禁区内的 `TopOnlyBanner` 横幅采样点 | `[255, 0, 255]` / `[255, 0, 255]` | 验证 `apply_left = apply_right = false` 横向不内缩 |
| `(110, 348)` | `NestedLeftBadge` 中心 | **`[0, 0, 255]`** | 验证嵌套 `NestedSafeProbe` 零双倍内缩 |

#### 3.3.3 `SA-03`：横竖屏三态连续切换与命中迁移（场景 1，`LandscapeLeft -> Portrait -> LandscapeRight`）

| 姿态阶段与参数 | 逻辑宽高与 `SafeRoot` 像素框 | 四角按钮像素框 `(x, y, w, h)` | 关键像素探针 | 点击迁移断言 |
| :--- | :--- | :--- | :--- | :--- |
| **态 3A · `LandscapeLeft`**<br>`1280×720, (80, 0, 40, 24)` | `[1920, 1080]`<br>`(80, 0, 1160, 696)` | `TL=(80,0,80,40)` · `TR=(1160,0,80,40)`<br>`BL=(80,656,80,40)` · `BR=(1160,656,80,40)` | `(40,20)->#20242C`<br>`(120,20)->#00FF00` | 点击 `(120, 20)` -> `TopLeftBtn` `count=1` |
| **态 3B · `Portrait`**<br>`720×1280, (0, 88, 0, 34)` | `[1080, 1920]`<br>`(0, 88, 720, 1158)`<br>`Banner=(0, 148, 720, 20)` | `TL=(0,88,80,40)` · `TR=(640,88,80,40)`<br>`BL=(0,1206,80,40)` · `BR=(640,1206,80,40)` | `(40,87)->#20242C`<br>`(40,88)->#00FF00`<br>`(40,158)->#FF00FF` | 点击旧 `(120, 20)` -> **`0` 命中**；点击新 `(40, 108)` -> `TopLeftBtn` `count=2`；点击 `(680, 108)` -> `TopRightBtn` `count=1` |
| **态 3C · `LandscapeRight`**<br>`1280×720, (40, 0, 80, 24)` | `[1920, 1080]`<br>`(40, 0, 1160, 696)`<br>`Banner=(0, 60, 1280, 20)` | `TL=(40,0,80,40)` · `TR=(1120,0,80,40)`<br>`BL=(40,656,80,40)` · `BR=(1120,656,80,40)` | `(39,20)->#20242C`<br>`(40,20)->#00FF00`<br>`(1200,20)->#20242C` | 点击旧 `(40, 108)` 与 `(1200, 20)` -> **`0` 命中**；点击新 `(1160, 20)` -> `TopRightBtn` `count=2` |

#### 3.3.4 `SA-04`：不同 DPI 缩放（场景 2，`1280×720, ConstantPixelSize=1.0, insets=(80, 40, 0, 24)`，`dpi=1.0` vs `dpi=2.0`）

| 指标 | 工况 4A：`dpi_scale = 1.0` | 工况 4B：`dpi_scale = 2.0` | 核心不变量与差异验证 |
| :--- | :--- | :--- | :--- |
| 根逻辑尺寸 `[Lw, Lh]` / $S_{\text{canvas}}$ | `[1280, 720]` / `[80, 24]->[1280, 680]` | `[640, 360]` / `[40, 12]->[640, 340]` | 逻辑尺寸折半，乘回 $s=2$ 后物理安全界恒等 |
| 安全框目标像素框 | `(80, 40, 1200, 656)` | **`(80, 40, 1200, 656)`** | `(79, 60) -> [24, 32, 48]`，`(80, 40) -> [0, 255, 255]` |
| `CameraTopLeftBtn` / `OverlayTopRightBtn` | `(80, 40, 120, 60)` / `(1160, 40, 120, 60)` | **`(80, 40, 240, 120)` / `(1040, 40, 240, 120)`** | 贴齐同一物理安全边界，按钮宽高精确放大 `2×` |
| 探针 `(260, 120)` 与 `(1100, 120)` | 像素均为 `[16, 56, 72]`，点击 **`0` 命中** | 像素分别为 `[0, 255, 255]` 与 `[255, 0, 255]`，**双双命中** | 同一物理坐标在 `1×` 位于按钮外，在 `2×` 落入放大按钮内 |

#### 3.3.5 `SA-05`：像素相机信箱裁切吸收与黑边交互隔离（场景 2，`1024×768, dpi=1.0, insets=(60, 80, 0, 140)`）
- `MainCamera` `R = V = (32, 114, 960, 540)`；`CameraSafeRoot = (60, 114, 932, 514)`，`CameraTopLeftBtn = (60, 114, 120, 60)`，`CameraBottomRightBtn = (872, 568, 120, 60)`，`CameraBleedProbeBtn` 可见裁剪框 `(472, 114, 80, 20)`；`OverlayTopRightBtn = (904, 80, 120, 60)`，`OverlayBottomLeftBtn = (60, 568, 120, 60)`。

| 采样／点击坐标 `(x, y)` | 区域归属与吸收语义 | 期望像素 `[R, G, B]` | 点击命中断言 |
| :---: | :--- | :---: | :--- |
| `(16, 200)` | 左柱箱黑边 `[0, 32)` | `[0, 0, 0]` | **`0` 命中** |
| `(46, 200)` | `R` 内左刘海残余 `28px` 排除带 `[32, 60)` | `[24, 32, 48]` | **`0` 命中** |
| `(60, 113)` / `(60, 114)` | 顶信箱黑边末行 / `CameraTopLeftBtn` 首行 | `[0, 0, 0]` / **`[0, 255, 255]`** | 证顶信箱 `114px` 完全吸收 `80px` 顶刘海；点击 `(120, 144)` 命中 `CameraTopLeftBtn` |
| `(932, 627)` / `(932, 628)` / `(932, 654)` | `CameraBottomRightBtn` 底内 1px / 底残余 `26px` 带 / 底黑边 | `[255, 255, 0]` / `[24, 32, 48]` / `[0, 0, 0]` | 点击 `(932, 598)` 命中 `CameraBottomRightBtn`（`count=1`） |
| `(512, 104)` / `(512, 124)` | `CameraBleedProbeBtn` 伸入顶黑边上半部 / `V` 内下半部 | **`[0, 0, 0]`** / `[255, 0, 0]` | `(512, 104)` **`0` 命中**；`(512, 124)` 命中 `CameraBleedProbeBtn`（`count=1`） |
| `(1008, 96)` / `(120, 598)` | 黑边之上的 `OverlayTopRightBtn` / `OverlayBottomLeftBtn` | `[255, 0, 255]` / `[0, 255, 0]` | 分别命中 `OverlayTopRightBtn` 与 `OverlayBottomLeftBtn` |

#### 3.3.6 `SA-06`：重复通知幂等短路与按压捕获保持（场景 1）
1. 连续发送 `3` 条相同 `SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft)`：`rebuild_delta` 序列精确为 `(1, 0, 0)`。
2. `Press(120, 676)`（按下 `BottomLeftBtn`）-> 连续注入 `2` 条相同 `SetFrameMetrics`（`rebuild_delta == 0`，`0` 次 `Cancel`）-> `Release(120, 676)`：精确输出 `Canvas click: button="BottomLeftBtn" count=1`。

#### 3.3.7 `SA-07`：无效尺寸挂起、单次取消与自愈恢复（场景 1）

| 步骤 | 注入事件 | `suspended` | `rebuild_delta` | 累计 `Cancel` | `BottomRightBtn` 累计 `Click` | 强制断言 |
| :---: | :--- | :---: | :---: | :---: | :---: | :--- |
| `1` | `Press(1200, 676)` | `false` | `0` | `0` | `0` | 建立 `BottomRightBtn` 捕获，`left_down = true`。 |
| `2` | `SetFrameMetrics(0, 0, 1.0, (80,0,40,24), LandscapeLeft)` | **`true`** | **`0`** | **`1`** | `0` | 清空 `last_applied_metrics` 与节点；输出唯一 `1` 行 `Canvas cancel: reason=ZeroViewport`，置 `Suppressed`。 |
| `3` | `SetFrameMetrics(1280, 0, 1.0, (80,0,40,24), LandscapeLeft)` | **`true`** | **`0`** | **`1`（新增 `0`）** | `0` | 保持挂起，禁止重复派发第 `2` 次取消。 |
| `4` | `SetFrameMetrics(1280, 720, 1.0, (80,0,40,24), LandscapeLeft)` | **`false`** | **`1`** | `1` | `0` | 当帧自愈重建 `1` 次。 |
| `5` | `Release(1200, 676)` | `false` | `0` | `1` | **`0`** | 孤立释放仅清除 `Suppressed`，零误触。 |
| `6` | `Frame([Press(1200, 676), Release(1200, 676), Capture("d7-recovered")])` | `false` | `0` | `1` | **`1`** | 全新点击产 `count=1`，`Marker_BottomRight` 中心 `(708, 348)` 变 `[255, 255, 255]`。 |

#### 3.3.8 随包确定性事件脚本（`assets/canvas-safe-area/repros/`）

1. **`assets/canvas-safe-area/repros/main-safe-area-events.ron`**：
   ```ron
   [
       Frame([SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft), Capture("d2-asymmetric-ll")]),
       Frame([Press(40.0, 20.0), Release(40.0, 20.0)]),
       Frame([Press(120.0, 20.0), Release(120.0, 20.0)]),
       Frame([SetFrameMetrics(720, 1280, 1.0, (0.0, 88.0, 0.0, 34.0), Portrait), Capture("d3-portrait")]),
       Frame([Press(120.0, 20.0), Release(120.0, 20.0)]),
       Frame([Press(40.0, 108.0), Release(40.0, 108.0), Press(680.0, 108.0), Release(680.0, 108.0)]),
       Frame([SetFrameMetrics(1280, 720, 1.0, (40.0, 0.0, 80.0, 24.0), LandscapeRight), Capture("d3-landscape-right")]),
       Frame([Press(40.0, 108.0), Release(40.0, 108.0), Press(1200.0, 20.0), Release(1200.0, 20.0)]),
       Frame([Press(1160.0, 20.0), Release(1160.0, 20.0)]),
       SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       Press(120.0, 676.0),
       SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       Release(120.0, 676.0),
       Press(1200.0, 676.0),
       SetFrameMetrics(0, 0, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       SetFrameMetrics(1280, 0, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       SetFrameMetrics(1280, 720, 1.0, (80.0, 0.0, 40.0, 24.0), LandscapeLeft),
       Release(1200.0, 676.0),
       Frame([Press(1200.0, 676.0), Release(1200.0, 676.0), Capture("d7-recovered")]),
   ]
   ```

2. **`assets/canvas-safe-area/repros/letterbox-dpi-events.ron`**：
   ```ron
   [
       Frame([SetFrameMetrics(1280, 720, 1.0, (80.0, 40.0, 0.0, 24.0), LandscapeLeft), Capture("d4-dpi1")]),
       Frame([Press(260.0, 120.0), Release(260.0, 120.0), Press(1100.0, 120.0), Release(1100.0, 120.0)]),
       Frame([Press(140.0, 70.0), Release(140.0, 70.0), Press(1220.0, 70.0), Release(1220.0, 70.0)]),
       Frame([SetFrameMetrics(1280, 720, 2.0, (80.0, 40.0, 0.0, 24.0), LandscapeLeft), Capture("d4-dpi2")]),
       Frame([Press(260.0, 120.0), Release(260.0, 120.0), Press(1100.0, 120.0), Release(1100.0, 120.0)]),
       Frame([SetFrameMetrics(1024, 768, 1.0, (60.0, 80.0, 0.0, 140.0), LandscapeLeft), Capture("d5-letterbox")]),
       Frame([Press(16.0, 200.0), Release(16.0, 200.0), Press(512.0, 104.0), Release(512.0, 104.0)]),
       Frame([Press(512.0, 124.0), Release(512.0, 124.0)]),
       Frame([Press(120.0, 144.0), Release(120.0, 144.0), Press(932.0, 598.0), Release(932.0, 598.0)]),
       Frame([Press(1008.0, 96.0), Release(1008.0, 96.0), Press(120.0, 598.0), Release(120.0, 598.0)]),
   ]
   ```

---

### 3.4 六包定向单元测试与双端后台零残留验证规程

#### 3.4.1 六包单元测试清单（`cargo test --locked`）

| Crate 与模块 | 必测用例函数名 | 核心断言内容 |
| :--- | :--- | :--- |
| **`me-platform`** `src/safe_area.rs` | `orientation_fallback_and_cutout_rotation_table` | `1280×720`、`512×512`、`0×0` 推导为 `LandscapeLeft`，`720×1280` 推导为 `Portrait`；`rotate_cutout_from_portrait` 四向置换与叠加手势条 `max(C, G)` 匹配 §1.2.2。 |
| **`me-ui`** `src/{safe_area.rs, rect_layout.rs}` | `sanitize_insets_clamps_nonfinite_negative_and_overwide_edges`<br>`safe_area_closed_form_matches_examples_e1_to_e4`<br>`nested_safe_area_and_selective_edges_are_idempotent` | `NaN`/`±Inf`/负值归零并报 `InvalidInset`，超宽／超高精确收敛至 `l_out + r_out == slot.width` 且无告警；核对 `E1..E4` 与形态 A／B／C；核对 `dpi_scale <= 0.0` 被 `is_valid` 拦截。 |
| **`me-scene`** `src/{safe_area.rs, format/}` | `ui_safe_area_ron_zero_byte_diff_and_partial_defaults`<br>`ui_safe_area_bin_upgrade_from_frozen_legacy`<br>`safe_area_transaction_undo_redo_cleans_added_rect` | 不含 `UiSafeArea` 场景 RON 往返 `0` 字节差异；`MSCENE{N+1:02}` 往返与历史 `v2..v{N}` 升级无损；`CanvasComponentEdit::SafeArea` 单步撤销重做及自动补建 `RectTransform` 回退剥离。 |
| **`me-ui-bridge`** `src/{safe_area.rs, canvas_replay.rs}` | `duplicate_metrics_short_circuit_and_retain_button_capture`<br>`zero_viewport_cancels_once_suppresses_orphan_release_and_heals`<br>`safe_area_diagnostics_dedup_and_preserve_authored_rect`<br>`event_script_parses_set_frame_metrics_capture_and_rejects_bad_tags` | 重复度量 `rebuild_count` 增量 `(1, 0, 0)` 且保留按压捕获；`0×0 -> 1280×0 -> 1280×720` 单次 `ViewUnavailable` 取消与孤立释放零误触；去重告警与作者 `RectTransform` 零改写；脚本非法 `tag` 拦截。 |
| **`me-editor`** `src/safe_area.rs` | `create_safe_area_menu_and_preview_session_isolation` | 菜单创建与保底建根单步撤销；切换 `SafeAreaPreviewState` 保持 `scene_dirty == false` 且事务增量 `0`；`Stop` 完整恢复作者快照。 |
| **`me-player`** `src/canvas_events.rs` | `headless_replay_executes_frame_metrics_and_tagged_captures` | `SetFrameMetrics` 与 `Capture(tag)` 输出 `<stem>-<tag>.png` 及挂起跳过日志，旧 `[Press, Resize, Release]` 脚本 100% 兼容。 |

#### 3.4.2 双端后台验收执行要点（`--nographics` 零前台干扰、零残留）

批次集成验证阶段使用系统临时目录下的独立随机目录 `$stageDir` 运行双端无窗口验证，并在 `finally` 块强制销毁子进程与删除 `$stageDir`：
1. 执行门禁检查：`python scripts/check-arch.py` 与 `npm run check:asset-meta`。
2. 执行定向单测与构建：`cargo test --locked -p me-platform -p me-ui -p me-scene -p me-ui-bridge -p me-player` 及 `cargo build --locked --release -p me-editor -p me-player`。
3. 运行 Editor 后台验证：`.\target\release\me-editor.exe --nographics --verify-canvas-safe-area "$stageDir\editor"`。
4. 运行 Player 后台验证：依次对 `MainSafeArea.mscene.ron`（默认零边距首帧 + `--simulate-click 40,20` + `main-safe-area-events.ron`）、`LetterboxAndDpiSafeArea.mscene.ron`（`letterbox-dpi-events.ron`）及 `assets/canvas-render-modes/scenes/Main.mscene.ron`（旧版 `Resize` 回归脚本）执行离屏捕获，按 §3.3 逐点核对 PNG sRGB 字节、唯一 `1` 行 `Canvas cancel: reason=ZeroViewport`、`>= 4` 行 `suspended=false rebuild_delta=0` 及精确点击计数，完成后清理 `$stageDir` 确保零残留。
