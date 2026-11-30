# Light2D 锥形投光 Inspector 与 Scene 扇区引导线 UE 设计规格

- **任务编号**：`task_25a71228`
- **所属分期**：Phase 2D（2D 锥形聚光创建入口、全圆／锥形切换、Inspector 双滑条耦合夹取、Scene 2D 扇区引导线及可复现走查规范）
- **写作标准**：ASD-STE100（主动语态、短句、单句单规则、术语唯一、定量边界）
- **上游技术规格**：[light-2d-cone.md](light-2d-cone.md)（`task_8dbeecc1`）
- **同系前置规格**：[lighting-2d.md](lighting-2d.md) · [lighting-2d-ue.md](lighting-2d-ue.md) · [testing-batches.md](../testing-batches.md)
- **源码与门禁基线**：[menus.rs](../../crates/me-editor/src/menus.rs) · [context_menus.rs](../../crates/me-editor/src/context_menus.rs) · [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs) · [lighting_2d_actions.rs](../../crates/me-editor/src/lighting_2d_actions.rs) · [lighting_2d_gizmos.rs](../../crates/me-editor/src/lighting_2d_gizmos.rs) · [lighting_2d_input.rs](../../crates/me-editor/src/lighting_2d_input.rs) · [lighting_2d_panel.rs](../../crates/me-editor/src/lighting_2d_panel.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py) · [verify-lighting-2d.py](../../scripts/verify-lighting-2d.py)

---

## 0. 视觉语义令牌、架构行数预算与视口渲染铁律

### 0.1 视觉语义色彩与线型令牌表

所有新增 Inspector 控件、Hierarchy 徽章、`Lighting` 混音台行与 `Scene · 2D` 扇区引导线必须复用 [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) 与 [lighting_2d_gizmos.rs](../../crates/me-editor/src/lighting_2d_gizmos.rs) 的既有令牌，禁止硬编码脱离主题的随机色值。

| 语义角色 | 令牌或常量 | RGBA 浮点值 / 十六进制 | 适用部位与几何规格 |
| --- | --- | --- | --- |
| 外锥截止边界与主光色 | `pk::IC_LIGHT` | `[0.910, 0.773, 0.278, 1.0]`（`#E8C547`） | `2D Point` / `2D Spot` 徽章、外锥实线圆弧、两侧实线边界射线（`1.5 px`）、`8 × 8 px` 外半径与外锥角手柄 |
| 内锥满强核与半影过渡线 | `INNER` | `[0.353, 0.663, 1.000, 1.0]`（`#5AA9FF`） | 内锥虚线圆弧、内半角过渡虚线射线（`1.0 px`，`6 px` 实 / `4 px` 空）、`7 × 7 px` 内半径与内锥角手柄 |
| 全局光与世界朝向读数 | `pk::IC_CANVAS` | `[0.220, 0.741, 0.973, 1.0]`（`#38BDF8`） | `2D Global` 徽章、`Light2dMixerStats` 计数行、`Light2dWorldAim` 世界光轴方位角提示 |
| 退化变换暂停告警 | `pk::WARN` | 主题琥珀色告警令牌 | `Light2dConeDirWarn`（世界 `+Y` 在 XY 平面投影长度 `<= 1e-6` 时暂停锥光与扇区引导线） |
| 非法参数阻断诊断 | `pk::ERR` | 主题红色错误令牌 | `! Light2D` 徽章、`Light2dDiagnostic` 非法聚光角诊断卡片及一键自愈按钮边框 |
| 手柄激活悬停高亮 | `pk::ACCENT` / `pk::HI` | 主题主强调色 / 高亮白 | 当前悬停或拖拽中的半径／锥角方形手柄填充与浮动角度读数胶囊文字 |

### 0.2 600 行单文件架构预算与禁改文件红线

实现代码必须通过 `python scripts/check-arch.py` 的全部 6 项静态检查（单 `.rs` 文件软上限 `<= 600` 行）。

> [!WARNING]
> **超限大文件零触碰铁律**：`crates/me-scene/src/transaction.rs`（`803` 行）、`crates/me-editor/src/controls.rs`（`988` 行）与 `crates/me-editor/src/scene_ops.rs`（`803` 行）已超过 `600` 行软上限。实现阶段**严禁**向这 3 个文件新增任何代码行（允许净增行数 `= 0`）。所有菜单路由、双滑条夹取、扇区引导线与撤销事务必须落入下表指定的独立模块。

| 目标模块路径 | 现行行数 | 合入后预算上限 | UI 与交互职责边界 |
| --- | :---: | :---: | --- |
| [menus.rs](../../crates/me-editor/src/menus.rs) | `537` | `<= 555` 行 | 在 `GameObject > Light 2D` 与 `Hierarchy + > Light 2D` 注册 `Create_SpotLight2D`。 |
| [context_menus.rs](../../crates/me-editor/src/context_menus.rs) | `251` | `<= 275` 行 | 在 Hierarchy 右键菜单 `Light 2D` 分组注册 `Create_SpotLight2D`。 |
| [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) | `100` | `<= 120` 行 | 在 `Scene · 2D` 右键 `Create Object Here > Light 2D` 注册 `Create_SpotLight2D`（落点取右键世界坐标 `(x, y, 0.0)`）。 |
| [inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs) | `347` | `<= 450` 行 | 构建 `Spot Angle (Full Cone °)` 分区、全圆／锥形快捷预设胶囊、双滑条与数值框、世界朝向／镜像提示、退化变换告警卡、`Light2DIssue::SpotAngles` 恢复卡及 `< 260 px` 双行窄栏布局。 |
| [lighting_2d_actions.rs](../../crates/me-editor/src/lighting_2d_actions.rs)<br/>`crates/me-editor/src/lighting_2d_actions/fields.rs` | `325`<br/>`176` | `<= 390` 行<br/>`<= 240` 行 | 实现 `Create_SpotLight2D` 预设生成、`set_spot_angle` 双向耦合夹取、快捷全圆／聚光预设切换、非法角度一键交换／钳制修复及单笔 `SceneOp::UpdateLight2D` 事务提交。 |
| [lighting_2d_gizmos.rs](../../crates/me-editor/src/lighting_2d_gizmos.rs)<br/>`crates/me-editor/src/lighting_2d_gizmos/spot.rs`（新增） | `343`<br/>`0` | `<= 380` 行<br/>`<= 240` 行 | `lighting_2d_gizmos.rs` 保留全圆 `360°` 8 手柄路径与通用拖拽状态机；新增子模块 `spot.rs` 承载扇区圆弧、内外割线、6 个对称手柄几何、光标偏角反算与浮动角度胶囊。 |
| [lighting_2d_panel.rs](../../crates/me-editor/src/lighting_2d_panel.rs) | `131` | `<= 165` 行 | 更新 Hierarchy 徽章（区分 `2D Point` 与 `2D Spot`）、混音台摘要行角度区间展示、悬停错误气泡及底部 `[+ Spot Light 2D]` 按钮。 |
| `crates/me-editor/src/headless_light_2d_cone.rs`（新增） | `0` | `<= 480` 行 | 承载 `--nographics --verify-light-2d-cone <out>` 全套编辑器交互自检与 3 张 `640 × 360` 场景渲染导出。 |

### 0.3 自绘 UI 与双端视口三项强制铁律

1. **装饰子节点 `"::"` 命中冒泡**：所有菜单项、预设切换按钮、五层掩码行、异常恢复按钮及混音台列表行内部的图标／文本子节点 ID 必须包含 `"::"`（如 `"Btn_Light2dPresetSpot::label"`），确保鼠标点击稳定冒泡至父交互节点；`Scene · 2D` 纯装饰线段统一使用 `"scene_view::"` 前缀。
2. **细线段、滑条轨道与方形手柄显式直角（`corner_radius: 0.0`）**：`Scene · 2D` 中的 `1.0 px ~ 1.5 px` 扇区弧线／射线、`7 × 7 px` 与 `8 × 8 px` 方形控制手柄、Inspector `4 px` 滑条轨道／填充条及角度衰减预览条，凡经 `UiTree` 生成均必须显式指定 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认圆角裁切细几何。
3. **扇区引导线严格隔离于 `Scene · 2D`（`view_id = 0`）**：扇区弧线、割线、手柄与浮动角度胶囊仅在 `view_id == 0 && state.scene_is_2d && state.show_gizmos` 时生成，**严禁**进入 `Game` 视口（`view_id = 2`）或 `me-player`，确保 Editor `Game` 与 `me-player` 离屏画面满足 `MAE_RGB <= 0.50`、`MaxChannelDiff <= 2`、`MaxAlphaDiff == 0`。

---

## 1. 创建与挂载入口、全圆／锥形统一切换及层级混音台反馈

### 1.1 五处创建入口与组件挂载预设矩阵

系统在既有 `Global Light 2D` 与 `Point Light 2D` 旁并列新增 `Spot Light 2D` 预设入口，全部动作复用单一固定 Action ID **`"Create_SpotLight2D"`**。

| 入口位置 | 菜单层级或控件文案 | 固定 Action ID | 生成实体名与 `Light2D` 初始状态 | 初始变换与事务规则 |
| --- | --- | --- | --- | --- |
| 顶部主菜单 `GameObject` | `Light 2D ▸ Spot Light 2D` | `Create_SpotLight2D` | 实体名 `"Spot Light 2D"`；`kind: Point`，`color: [1.0, 1.0, 1.0]`，`intensity: 1.0`，`inner_radius: 0.5`，`outer_radius: 5.0`，**`inner_spot_angle_deg: 30.0`**，**`outer_spot_angle_deg: 60.0`**，`falloff_exponent: 1.0`，`shadows_enabled: true`，`shadow_strength: 1.0`，`target_sorting_layers: All` | 局部位置 `(0.0, 0.0, 0.0)`，`Quat::IDENTITY`（局部 `+Y` 指向世界正上方），`scale: (1, 1, 1)`；自动选中新实体并记入 1 笔 `TransactionBatch`。 |
| Hierarchy 顶栏 `+` 菜单（`OpenMenu::Create`） | `Light 2D ▸ Spot Light 2D` | `Create_SpotLight2D` | 同上 | 若当前选中有效父实体则挂为其子节点，否则置于根级；自动展开父节点并选中新实体，记 1 笔事务。 |
| Hierarchy 右键菜单（`OpenMenu::HierContext`） | `Light 2D ▸ Spot Light 2D` | `Create_SpotLight2D` | 同上 | 挂为右键目标实体的子节点（空白处右键挂根级），自动选中新实体，记 1 笔事务。 |
| `Scene · 2D` 空白处右键菜单 | `Create Object Here ▸ Light 2D ▸ Spot Light 2D` | `Create_SpotLight2D` | 同上 | 世界坐标取右键点击处 **`(cursor_world.x, cursor_world.y, 0.0)`**，`Quat::IDENTITY`；自动选中新实体并立即显示 `30° / 60°` 扇区引导线，记 1 笔事务。 |
| `Lighting` 面板（`Realtime Lights` 页签） | 底部按钮 `[+ Spot Light 2D]` | `Create_SpotLight2D` | 同上（位于 `[+ Global Light 2D]` 与 `[+ Point Light 2D]` 下方） | 根级 `(0.0, 0.0, 0.0)` 生成并自动选中，混音台立即新增对应 `Spot · 30°–60°` 摘要行。 |
| 既有全圆点光入口（零回归） | `Light 2D ▸ Point Light 2D` / `[+ Point Light 2D]` | `Create_PointLight2D` | 实体名 `"Point Light 2D"`；`kind: Point`，**`(inner_spot_angle_deg, outer_spot_angle_deg) = (360.0, 360.0)`**，其余同上 | 保持全圆无方向衰减与 8 手柄双圆环引导线不变；保存 `.mscene.ron` 时省略默认 `360.0` 字段。 |
| 既有全局光入口（零回归） | `Light 2D ▸ Global Light 2D` / `[+ Global Light 2D]` | `Create_GlobalLight2D` | 实体名 `"Global Light 2D"`；`kind: Global`，默认携带隐藏 `(360.0, 360.0)` | 原点 `(0.0, 0.0, 0.0)` 生成，单步可撤销。 |
| 组件菜单挂载入口 | `Component ▸ Rendering 2D ▸ Light 2D` / Inspector `Add Component` | `AddComp_Light2D` | 保持原实体名称不变；挂载 `Light2D::default()`（`kind: Point`，`(360.0, 360.0)`） | 保持原实体 `LocalTransform` 不变；若实体已含 `Light2D`，菜单项置灰并提示 `Already added`。 |

### 1.2 `Point` 全圆与锥形统一状态模型及快捷切换规则

`Light2DKind` 不新增 `Spot` 枚举变体，统一由 `Light2DKind::Point` 配合全锥角区间 `[0.0°, 360.0°]` 表达全圆点光与锥形聚光：

```mermaid
stateDiagram-v2
    [*] --> OmniPoint: Create_PointLight2D / AddComp_Light2D\n(360.0°, 360.0°)
    [*] --> ConicalSpot: Create_SpotLight2D\n(30.0°, 60.0°)

    OmniPoint --> ConicalSpot: 调低任一锥角 < 360°\n或点击 Btn_Light2dPresetSpot [Spot 30°–60°]
    ConicalSpot --> OmniPoint: 将内外锥角均设为 360°\n或点击 Btn_Light2dPresetOmni [Full 360°]

    OmniPoint --> GlobalMode: 点击 Seg_Light2dKind_Global\n(内存保留 360°/360°)
    ConicalSpot --> GlobalMode: 点击 Seg_Light2dKind_Global\n(内存原样保留当前 inner/outer)
    GlobalMode --> ConicalSpot: 点击 Seg_Light2dKind_Point\n(若保留角含 < 360° 无损恢复锥形)
    GlobalMode --> OmniPoint: 点击 Seg_Light2dKind_Point\n(若保留角为 360°/360° 恢复全圆)
```

1. **连续无感切换**：当 `kind == Light2DKind::Point` 时，只要用户通过滑条、数值框或 `Scene · 2D` 扇区手柄令 `inner_spot_angle_deg < 360.0 || outer_spot_angle_deg < 360.0`，光源当帧自动进入锥形模式（局部 `+Y` 方向生效、扇区 6 手柄激活、Hierarchy 徽章切换为 `"2D Spot"`）；当用户将 `inner_spot_angle_deg` 推至 `360.0`（耦合带动 `outer_spot_angle_deg = 360.0`），光源当帧自动回归全圆模式（跳过 `atan2` 角度衰减、恢复 8 手柄双圆环、徽章恢复 `"2D Point"`、RON 保存省略两个角度字段）。
2. **Inspector 一键张角预设胶囊**：在 `Spot Angle (Full Cone °)` 分区标题右侧提供一对互斥高亮胶囊按钮，方便作者在不拖拽长滑条的情况下一键往返全圆与锥形：
   - **`"Btn_Light2dPresetOmni"`（文案 `Full 360°`）**：当 `light.is_omnidirectional_point()` 为真时呈选中态；点击时先把当前非全圆 `(inner, outer)` 缓存在编辑器会话瞬态映射 `state.lighting_last_spot_angles: HashMap<Entity, [f32; 2]>` 中，再提交 1 笔 `SceneOp::UpdateLight2D` 将内外锥角设为 `(360.0, 360.0)`。
   - **`"Btn_Light2dPresetSpot"`（文案 `Spot`）**：当 `!light.is_omnidirectional_point()` 且参数合法时呈选中态；在全圆态下点击时，优先读取 `state.lighting_last_spot_angles` 中该实体最近一次合法非全圆锥角（若无记录则取默认预设 `(30.0, 60.0)`），提交 1 笔 `SceneOp::UpdateLight2D` 立即切入锥形聚光。
3. **`Global <-> Point` 跨类型内存保值（对齐上游 `V-09`）**：点击 `"Seg_Light2dKind_Global"` 切换为全局光时，Inspector 隐藏 `Radial Attenuation`、`Spot Angle (Full Cone °)` 与 `2D Hard Shadows` 三个子组，且 `Light2D::validate()` 在 `Global` 模式下跳过聚光角校验，但**严禁清零或重置**组件内存中的 `(inner_spot_angle_deg, outer_spot_angle_deg)`；再次点击 `"Seg_Light2dKind_Point"` 切回点光时，原锥角数值与扇区引导线 100% 原样重现。

### 1.3 Hierarchy 徽章、悬停气泡与 `Lighting` 混音台状态表

[lighting_2d_panel.rs](../../crates/me-editor/src/lighting_2d_panel.rs) 按实体实时状态同步刷新层级树右侧胶囊徽章与 `Realtime Lights` 页签摘要：

| 光源运行期状态 | Hierarchy 胶囊徽章 | 徽章／文字配色 | `Lighting` 混音台详情行（`Light2dMixerLayers_{bits}`） | `Active 2D Lights` 计入与悬停气泡（`Lighting2dTooltip::text`） |
| --- | --- | --- | --- | --- |
| `Global`（合法） | `2D Global` | `pk::IC_CANVAS` | `Global · Layers: {layers}` | 计入；无错误气泡 |
| `Point` 且 `360° / 360°`（合法全圆） | `2D Point` | `pk::IC_LIGHT` | `Point · R {r_in:.2}–{r_out:.2} · Layers: {layers}` | 计入（即便 `scale = (1, 0, 1)` 亦保持全圆发光与无告警） |
| `Point` 且 `< 360°`、世界 `+Y` 有效（`len_y > 1e-6`） | **`2D Spot`** | `pk::IC_LIGHT` | **`Spot · {inner:.0}°–{outer:.0}° · R {r_in:.2}–{r_out:.2} · Layers: {layers}`** | 计入；当 `(inner, outer) == (0.0, 0.0)` 时追加 `· Closed (0°)` 提示（仍计入激活暗场光源，提交 `0` GPU 实例） |
| `Point` 且 `< 360°`、退化变换（`len_y <= 1e-6`） | **`! Light2D`** | `pk::WARN` | `Spot · Paused (world +Y length ~0 in XY) · Layers: {layers}` | **不计入**；悬停行弹出 `"Light 2D: cone point light requires a nonzero world +Y projection in the XY plane"` |
| `light.validate().is_err()`（含非法 `SpotAngles`） | **`! Light2D`** | `pk::ERR` | `Invalid Light 2D · {issue}` | **不计入**；悬停行弹出 `"Light 2D: point spot angles must satisfy 0 <= inner <= outer <= 360"` |
| `!light.enabled` 或祖先失活 | 对应徽章文本不变 | 原色 Alpha `× 0.48` | 原详情文本（整體降权显示） | **不计入** |

---

## 2. Inspector 双滑条双向夹取、世界方向反馈、异常恢复与窄栏规范

### 2.1 `Fold_Light2D` 完整分区线框图（标准宽栏 `>= 260 px` 与 `200 px` 窄栏）

当 `light.kind == Light2DKind::Point` 时，[inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs) 在 `Radial Attenuation` 下方、`2D Hard Shadows` 上方插入 `Spot Angle (Full Cone °)` 分区。所有角度均以**完整锥体全角（Full Cone Apex Angle，`0.0° ..= 360.0°`）**展示与编辑，严禁混用半角。

```text
┌─ 标准宽栏布局 (inspector_available_width >= 260 px) ──────────────────────────┐
│ [✓] 💡 Light 2D                                                        [⋯]  │
│  Kind                  [ Global        | ● Point       ]                    │
│  Color                 [██] [#FFFFFF                   ]                    │
│  Intensity             [════════●═══════════] [   0.95 ]                    │
│  ── Radial Attenuation ──────────────────────────────────────────────────── │
│  Inner Radius          [   1.00 ]       Outer Radius   [   4.00 ]           │
│  Falloff Exponent      [═══●════════════════] [   1.00 ]                    │
│  [▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒░░░░░░░░░░░░░░░░░░░░]  (Light2dFalloffCurve, r=0.0)   │
│  ── Spot Angle (Full Cone °) ──────────────────── [Full 360°] [● Spot] ──── │
│  Inner Spot Angle      [════●═══════════════] [  60.0° ]                    │
│  Outer Spot Angle      [════════●═══════════] [ 120.0° ]                    │
│  [░░░░░░▒▒▒▒▒████████████▒▒▒▒▒░░░░░░]  (Light2dAngularPreview, r=0.0)       │
│  World +Y Aim: (-0.71, +0.71) · +135.0° · Mirrored (det < 0)                │
│  ── 2D Hard Shadows ─────────────────────────────────────────────────────── │
│  Cast Shadows          [✓] Enabled                                          │
│  Shadow Strength       [══════════●═════════] [   0.50 ]                    │
│  ── Target Sorting Layers ─────────────────────────── [All] [None] ──────── │
│  [✓] Background  [✓] Default  [✓] Gameplay  [✓] Foreground  [✓] Overlay2D   │
└─────────────────────────────────────────────────────────────────────────────┘

┌─ 200 px 极限窄栏响应式布局 (inspector_available_width < 260 px) ──────────────┐
│ [✓] 💡 Light 2D                                 [⋯] │
│  Kind                                               │
│  [ Global        | ● Point       ]                  │
│  ...                                                │
│  ── Spot Angle (°) ──────────── [360°] [●Spot] ──── │
│  Inner Spot Angle                                   │
│  [════●═══════════] [  60.0 ]                       │
│  Outer Spot Angle                                   │
│  [════════●═══════] [ 120.0 ]                       │
│  [░░░░▒▒▒████████▒▒▒░░░░]                           │
│  Aim: (-0.71, +0.71) · +135° (Mirror)               │
│  ── Target Sorting Layers ─────── [All] [None] ──── │
│  [ Layers: Gameplay (1/5)                       ▾ ] │  (< 230 px 折叠下拉)
└─────────────────────────────────────────────────────┘
```

### 2.2 Inspector 控件标识、值域与双向耦合夹取表

| 控件功能 | 固定 Widget ID / 字段键 | 取值范围与步进 | 交互语义与耦合夹取规则（`lighting_2d_actions::set_spot_angle`） |
| --- | --- | --- | --- |
| 全圆快捷胶囊 | `"Btn_Light2dPresetOmni"` | 离散触发 | 点击将内外锥全角一键设为 `(360.0, 360.0)`，提交 1 笔 `SceneOp::UpdateLight2D`。 |
| 锥形快捷胶囊 | `"Btn_Light2dPresetSpot"` | 离散触发 | 全圆态下点击恢复上次非全圆锥角或默认 `(30.0, 60.0)`；已处于锥形态下点击无空事务产生。 |
| 内锥全角滑条 | `"Slider_Light2dInnerSpotAngle"` | 归一化比例 `inner / 360.0 ∈ [0.0, 1.0]` | 拖拽时按 `ratio * 360.0`（按住 `Shift` 以 `5.0°` 吸附）调用 `set_spot_angle(light, true, deg)`：**若新 `inner > outer`，当帧同步推高 `outer = outer.max(inner)`（上限 `360.0°`）**。 |
| 内锥全角数值框 | `"Input_Light2dInnerSpotAngle"`<br/>字段键 `"Light2dInnerSpotAngle"` | `[0.0, 360.0]`（水平擦除灵敏度 `0.5° / px`） | 支持直接键入度数（如 `60` 或 `60.0`）或左右拖拽擦除；提交时过滤 `NaN / ±Inf`（非法输入拒绝修改并回填原值，`0` 事务），合法值经 `set_spot_angle(light, true, val)` 自动钳制 `[0.0, 360.0]` 并在 `inner > outer` 时推高 `outer`。 |
| 外锥全角滑条 | `"Slider_Light2dOuterSpotAngle"` | 归一化比例 `outer / 360.0 ∈ [0.0, 1.0]` | 拖拽时按 `ratio * 360.0`（按住 `Shift` 以 `5.0°` 吸附）调用 `set_spot_angle(light, false, deg)`：**若新 `outer < inner`，当帧同步压低 `inner = inner.min(outer)`（下限 `0.0°`）**。 |
| 外锥全角数值框 | `"Input_Light2dOuterSpotAngle"`<br/>字段键 `"Light2dOuterSpotAngle"` | `[0.0, 360.0]`（水平擦除灵敏度 `0.5° / px`） | 提交合法值时经 `set_spot_angle(light, false, val)` 自动钳制 `[0.0, 360.0]` 并在 `outer < inner` 时同步压低 `inner`。 |
| 角度羽化示意条 | `"Light2dAngularPreview"` | 只读 24 段条带（`height: 6.0`，`corner_radius: 0.0`） | 以中心对称绘制 `[-180°, +180°]` 角度响应窗：`[-α_in, +α_in]` 满亮、`[α_in, α_out]` Hermite 渐变、`> α_out` 暗底，直观区分软锥、硬边锥（`inner == outer`）与闭合零锥（`0° / 0°`）。 |
| 世界朝向与镜像读数 | `"Light2dWorldAim"` | 只读单行说明（仅 `!is_omnidirectional_point() && len_y > 1e-6` 时显示） | 读取 `WorldTransform::to_mat4()` 双精度归一化方向 `(dx, dy)` 与方位角 `atan2(dy, dx).to_degrees()`；当 2D 行列式 `det_2d = x_raw.x * d_raw.y - x_raw.y * d_raw.x < 0.0` 时追加 `· Mirrored`，直观解释父节点负缩放翻转。 |
| 零张角暗场提示 | `"Light2dZeroConeNote"` | 只读单行说明（仅 `outer_spot_angle_deg == 0.0` 时显示） | 显示 `"0° closed cone · active dark-baseline light (0 GPU instances)"`，帮助作者区分闭合暗场光与组件禁用。 |

### 2.3 世界变换方向、负缩放镜像非交换性与退化暂停提示

Inspector 与 `Scene · 2D` 引导线严格复用渲染提取器的 `f64` 矩阵列提取公式，禁止从四元数反推欧拉角：

1. **旋转与父子负缩放镜像实时反馈**：
   - 当作者在 `Transform` 组件修改 `Rotation Z`（如 `-90°`）时，`Light2dWorldAim` 当帧更新为 `World +Y Aim: (+1.00, +0.00) · +0.0°`（正右 `+X`）。
   - 当光源作为负缩放父节点（如 `MirrorParentX` `scale = (-1, 1, 1)`）的子节点且局部旋转为 `-45°`（未镜像前朝右上 `+45°`）时，`world.y_axis.xy` 经矩阵左乘水平翻转为左上 `(-0.71, +0.71)`，`det_2d < 0`，`Light2dWorldAim` 明确显示 `World +Y Aim: (-0.71, +0.71) · +135.0° · Mirrored`。
   - 当作者仅对光源**自身**设置 `scale = (-1, 1, 1)` 时，由于 `M_local = T · R · S` 中局部水平缩放先作用于局部 `+Y = (0, 1)` 且 `S(-1, 1) · (0, 1) = (0, 1)`，世界光轴方向保持不变，仅 `det_2d < 0` 显示 `Mirrored`；当对光源自身设置 `scale = (1, -1, 1)`（如 `VerticalMirrorSpot`）时，局部 `+Y` 翻转为世界 `-Y (0.00, -1.00) · -90.0° · Mirrored`。界面读数与渲染真值保持 `0` 歧义。
2. **退化光轴暂停告警卡（`Light2dConeDirWarn`）**：
   - 当 `!light.is_omnidirectional_point()` 且世界 `+Y` 轴在 XY 平面的投影模长 `len_y = ||world.y_axis.xy||_2 <= 1.0e-6`（例如实体或祖先 `scale.y == 0.0` 如 `DegenerateZeroScaleY`，或绕世界 X 轴旋转 `±90°` 使局部 `+Y` 平行世界 `±Z`）时，`Spot Angle` 下方立即插入琥珀色告警卡 `"Light2dConeDirWarn"`：
     - 文案：`"Cone direction degenerate: world +Y length in XY plane is ~0. Cone emission and sector gizmo are paused until Scale Y / X-Rotation is restored."`
   - 一旦作者恢复非零 `scale.y` 或非正交 X 旋转，告警卡与扇区引导线当帧自动恢复；若作者点击 `"Btn_Light2dPresetOmni"` 切为 `360° / 360°` 全圆点光，告警卡亦立即消失并正常全向发光。

### 2.4 手写非法 RON 诊断卡片与一键自愈交互（`Light2dDiagnostic`）

当外部手写或合并冲突导致场景文件中的 `Light2D` 违反 `0.0 <= inner_spot_angle_deg <= outer_spot_angle_deg <= 360.0`（含 `inner > outer`、负数、`> 360.0` 或 `NaN / ±Inf`）时：

1. **只读加载保留现场**：Editor 打开场景时严禁静默覆写磁盘文件或篡改内存中的原始错误值；渲染管线跳过该光源（单次去重 `tracing::warn!`），`Fold_Light2D` 顶部紧接组件头渲染红色边框卡片 `"Light2dDiagnostic"`。
2. **明确错误文案**：显示 `"Invalid Light 2D: point spot angles must satisfy 0 <= inner <= outer <= 360 (got inner={inner}, outer={outer})"`。
3. **三枚一键自愈按钮（全部子节点含 `"::"`，单次点击生成 1 笔 `SceneOp::UpdateLight2D` 撤销事务）**：
   - **`"Btn_Light2dSwapSpotAngles"`（文案 `Swap Inner / Outer`）**：将两个角度中的非有限值映射至边界（`NaN / -Inf -> 0.0`，`+Inf -> 360.0`）并钳制到 `[0.0, 360.0]`，再令 `inner = a.min(b)`、`outer = a.max(b)`（例如手写 `inner: 120.0, outer: 45.0` 一键变为 `inner: 45.0, outer: 120.0`）。
   - **`"Btn_Light2dClampSpotAngles"`（文案 `Clamp Inner <= Outer`）**：先将 `outer` 规范化至 `[0.0, 360.0]`，再将 `inner` 钳制为 `inner.clamp(0.0, outer)`（例如 `inner: 120.0, outer: 45.0` 一键变为 `inner: 45.0, outer: 45.0` 硬边锥）。
   - **`"Btn_Light2dRepair"`（文案 `Repair Component`）**：调用统一修复函数一次性规范化 `Color`、`Intensity`、`Radii`、`SpotAngles`、`FalloffExponent` 与 `ShadowStrength` 全部越界字段，当帧恢复发光且支持 `Ctrl+Z` 退回原始非法态。

### 2.5 `200 px` 窄栏响应式断点与键盘焦点隔离规则

1. **两级宽度自适应断点**：
   - 当 `inspector_available_width >= 260.0 px` 时，`Inner Spot Angle` 与 `Outer Spot Angle` 采用单行三列布局（`92 px` 标签 + 自适应滑条 + `52 px` 数值框）。
   - 当 `inspector_available_width < 260.0 px`（含 `880 × 640` 窗口下的 `200 px` 极限窄栏验收门禁）时，自动切换为上下双行堆叠布局（第 1 行：`18 px` 高标题标签；第 2 行：`flex_grow: 1.0` 滑条 `min_width >= 84 px` + `52 px` 数值框，间距 `4 px`），标题右侧快捷胶囊缩略为 `[360°]` 与 `[Spot]`；当 `< 230.0 px` 时，底部五层勾选框同步折叠为 `"Drop_Light2dLayers"` 多选下拉按钮。全窄栏下任意交互控件均满足 `rect.width >= 20.0 px`、`rect.height >= 18.0 px` 且 `rect.right <= panel.right`（零水平溢出、零重叠）。
2. **键盘焦点移动与全局快捷键屏蔽**：
   - 当 `"Input_Light2dInnerSpotAngle"` 或 `"Input_Light2dOuterSpotAngle"` 持有文本编辑焦点时，编辑器必须完全屏蔽 `Q / W / E / R / T`（变换工具切换）、`F`（视口聚焦）、`Delete / Backspace`（删除实体）、`Space` 与 `Ctrl+D` 等场景快捷键，按键事件仅作用于输入框光标与字符编辑。
   - `Tab` / `Shift+Tab` 按视觉顺序在 `InnerRadius -> OuterRadius -> FalloffExponent -> InnerSpotAngle -> OuterSpotAngle -> ShadowStrength` 之间循环焦点；`Enter` 确认提交，`Esc` 放弃未提交文本并还原组件当前值（`0` 事务）。

---

## 3. `Scene · 2D` 扇区引导线、对称手柄操纵与事务／Play-Stop 隔离

### 3.1 全圆双圆环与锥形扇区几何对比图

`lighting_2d_gizmos.rs` 与子模块 `lighting_2d_gizmos/spot.rs` 根据 `light.is_omnidirectional_point()` 严格分流绘制：

```text
  (A) 全圆模式 (360° / 360°)          (B) 软边锥形 (0° < inner < outer < 360°)     (C) 硬边锥形 (inner == outer < 360°)
   保持既有 8 手柄双圆环零变化           2 轴向半径手柄 + 4 对称角度手柄 = 6 手柄      内角手柄锚定 0.70*R_out 防止与外角重叠

          ■ (Outer +Y)                        ■ OuterRadius (L + R_out*D)                  ■ OuterRadius
       ╭──────╮                         ■───────────●───────────■                    ■───────────●───────────■
     ╭─┼──▫───┼─╮                     ╱  ╲    ╭─────▫─────╮    ╱  ╲                ╱  ╲                     ╱  ╲
    │  │(In+Y)│  │                   ╱    ▫  ╱  InnerRad   ╲  ▫    ╲              ╱    ▫ (0.70*R_out)      ▫    ╲
   ■┼─▫┼──────┼▫─┼■                 ╱      ╲╱  (虚线内弧)   ╲╱      ╲            ╱      ╲                 ╱      ╲
    │  │  L   │  │                 (外实线)  ╲      ▲ D     ╱ (半影虚线)          ╲       ╲      ▲ D     ╱       ╱
     ╰─┼──▫───┼─╯                             ╲     │      ╱                       ╲       ╲     │      ╱       ╱
       ╰──────╯                                ╲    │     ╱                         ╲       ╲    │     ╱       ╱
          ■ (Outer -Y)                          ╲   │    ╱                           ╲       ╲   │    ╱       ╱
                                                 ╲  │   ╱                             ╲       ╲  │   ╱       ╱
   • 实线外圆 + 虚线内圆                          ╲ │  ╱                               ╲       ╲ │  ╱       ╱
   • ±X, ±Y 共 8 个方形手柄                        ╲│ ╱                                 ╲       ╲│ ╱       ╱
   • 0 条扇区割线、0 个角度手柄                      L (世界锥顶)                          L (内外割线重合为实线)
```

### 3.2 扇区线框分情况绘制规约（`lighting_2d_gizmos/spot.rs`）

设世界光源锥顶为 $\mathbf{L} = \text{world.w\_axis.xy}$，双精度提取的局部 `+Y` 世界投影模长为 $\ell_y = \|\text{world.y\_axis.xy}\|_2$，世界半径缩放因子为 $\text{scale\_xy} = \max(\ell_x, \ell_y)$，世界内外半径为 $R_{\text{in}}, R_{\text{out}}$，单位世界光轴 $\hat{\mathbf{D}} = (\cos\theta_0, \sin\theta_0)$，内外半角弧度为 $\alpha_{\text{in}}, \alpha_{\text{out}} \in [0, \pi]$。圆弧折线统一按每步 `<= 5.0°`（段数 `ceil(span_deg / 5.0).clamp(4, 72)`）离散生成，全部线段 `corner_radius: 0.0`：

| 模式分支与角度条件 | 外锥引导线（`pk::IC_LIGHT`，`1.5 px` 实线） | 内锥与半影引导线（`INNER`，`1.0 px` 虚线） | 手柄布局（仅当前选中且未锁定实体绘制） |
| --- | --- | --- | --- |
| **1. 全圆点光**<br/>`inner == 360° && outer == 360°` | `360°` 闭合实线外圆（半径 $R_{\text{out}}$），**不画割线** | $R_{\text{in}} > 0$ 时画 `360°` 闭合虚线内圆，**不画过渡射线** | **严格保持既有 `8` 个** `"scene_view::light2d_handle"` 半径手柄（世界 `±X, ±Y` 各内外 4 对），零角度手柄 |
| **2. 标准软边锥形**<br/>`0° < inner < outer < 360°` 且 $\ell_y > 10^{-6}$ | $R_{\text{out}}$ 处绘制 $[\theta_0 - \alpha_{\text{out}}, \theta_0 + \alpha_{\text{out}}]$ 实线圆弧 + 从 $\mathbf{L}$ 连至弧两端点的 **2 条实线外边界射线** | $R_{\text{in}} > 0$ 时在 $R_{\text{in}}$ 处画 $[\theta_0 - \alpha_{\text{in}}, \theta_0 + \alpha_{\text{in}}]$ 虚线内弧 + 沿 $\theta_0 \pm \alpha_{\text{in}}$ 从 $\mathbf{L}$ 连至 $R_{\text{out}}$ 的 **2 条半影过渡虚线** | **共 `6` 个方形手柄**：沿 $+\hat{\mathbf{D}}$ 放置内外半径手柄各 1 个 + 外弧两端 `2` 个外锥角手柄 + 过渡线 $R_{\text{handle\_in}} = \max(R_{\text{in}}, 0.70 R_{\text{out}})$ 处 `2` 个内锥角手柄 |
| **3. 宽外全圆 + 锥内羽化**<br/>`0° <= inner < 360° && outer == 360°` 且 $\ell_y > 10^{-6}$ | $R_{\text{out}}$ 处绘制完整 `360°` 实线外圆，**省略外边界割线**（外截止在 $-\hat{\mathbf{D}}$ 处自然闭合） | $R_{\text{in}} > 0$ 且 `inner > 0°` 时画内虚线弧；`inner > 0°` 时画 $\theta_0 \pm \alpha_{\text{in}}$ 两条过渡虚线 | `6` 个手柄：外锥角手柄位于背向轴 $\mathbf{L} - R_{\text{out}}\hat{\mathbf{D}}$ 两侧，拖向 $+\hat{\mathbf{D}}$ 即可收窄外锥角 |
| **4. 硬边锥形**<br/>`0° < inner == outer < 360°` 且 $\ell_y > 10^{-6}$ | $R_{\text{out}}$ 实线外弧 + $\theta_0 \pm \alpha_{\text{out}}$ 两条实线边界射线 | $R_{\text{in}} > 0$ 时画 $R_{\text{in}}$ 虚线内弧；因 `inner == outer` 无半影带，省略重复过渡虚线 | `6` 个手柄：外锥角手柄位于 $1.00 R_{\text{out}}$，**内锥角手柄强制退避至 $R_{\text{handle\_in}} = 0.70 R_{\text{out}}$**，保证拖拉内角即可单独拉开软边羽化带而不被外角手柄遮挡 |
| **5. 尖心软锥**<br/>`inner == 0° && 0° < outer <= 360°` 且 $\ell_y > 10^{-6}$ | 同分支 2（或 `360°` 整圆） | 沿中心轴 $+\hat{\mathbf{D}}$ 绘制 1 条虚线中心脊线表示峰值轴 | `6` 个手柄：内锥角手柄位于 $+\hat{\mathbf{D}}$ 轴上 $\max(R_{\text{in}}, 0.70 R_{\text{out}})$ 处，向任一侧外拉即可张开满强内核 |
| **6. 闭合零张角光锥**<br/>`inner == 0° && outer == 0°` 且 $\ell_y > 10^{-6}$ | 沿 $+\hat{\mathbf{D}}$ 绘制 **1 条长 $R_{\text{out}}$ 的中心轴实线** | 不绘制扇区弧 | 轴向半径手柄 + 位于 $\mathbf{L} + R_{\text{out}}\hat{\mathbf{D}}$ / $0.70 R_{\text{out}}\hat{\mathbf{D}}$ 的锥角手柄，侧向拖开即可恢复张角 |
| **7. 退化光轴或非法配置**<br/>`(!is_omnidirectional && len_y <= 1e-6)` 或 `validate().is_err()` | **暂停绘制全部扇区弧与割线**（与渲染器 `ConeDirection` / `SpotAngles` 跳过严格同步） | 暂停绘制 | 不生成可拖拽半径／角度手柄，仅保留中心光源图标供点选定位 |

### 3.3 六枚锥形手柄命中优先级、拖拽反算与光标浮动读数

1. **手柄精确规格与屏幕命中优先级**：
   - 所有手柄均为 `corner_radius: 0.0` 的直角实心带描边方块，屏幕命中半径统一为 `8.0 px`。当多个手柄在极小半径或零角度下屏幕投影接近时，命中检测按以下固定优先级自高向低判定，确保内层手柄永不被锁死：
     1. `InnerSpotAngle { sign: +1 | -1 }`（`7 × 7 px`，`INNER` 蓝底白边）
     2. `OuterSpotAngle { sign: +1 | -1 }`（`8 × 8 px`，`pk::IC_LIGHT` 金底深边）
     3. `InnerRadius`（`7 × 7 px`，`INNER` 蓝底白边，位于 $\mathbf{L} + R_{\text{in}}\hat{\mathbf{D}}$）
     4. `OuterRadius`（`8 × 8 px`，`pk::IC_LIGHT` 金底深边，位于 $\mathbf{L} + R_{\text{out}}\hat{\mathbf{D}}$）
2. **角度手柄拖拽反算公式（天然兼容旋转与父子负缩放镜像）**：
   - 拖拽任一侧 `InnerSpotAngle` 或 `OuterSpotAngle` 手柄时，将当前鼠标屏幕坐标反投影至世界 XY 平面点 $\mathbf{P}_{\text{cursor}}$，计算偏移向量 $\mathbf{v} = \mathbf{P}_{\text{cursor}} - \mathbf{L}$：
     - **锥顶奇点保护**：若 $\|\mathbf{v}\|_2 \le 10^{-5}$（鼠标恰好掠过光源中心 $\mathbf{L}$），保持上一有效帧锥角不变，严禁产生 `NaN` 或跳变至 `0°`。
     - **双侧对称全角反算**：当 $\|\mathbf{v}\|_2 > 10^{-5}$ 时，取单位向量 $\hat{\mathbf{v}} = \mathbf{v} / \|\mathbf{v}\|_2$，直接相对于已包含全部旋转与父子镜像的世界单位光轴 $\hat{\mathbf{D}}$ 计算全锥角：
       $$\theta_{\text{deg}} = 2.0 \cdot \operatorname{atan2}\bigl(|\hat{D}_x \hat{v}_y - \hat{D}_y \hat{v}_x|,\; \hat{D}_x \hat{v}_x + \hat{D}_y \hat{v}_y\bigr) \cdot \frac{180}{\pi} \in [0^\circ, 360^\circ]$$
       （与 `2.0 * acos(clamp(dot(v_hat, D_hat), -1.0, 1.0)).to_degrees()` 数学等价且在 $0^\circ / 360^\circ$ 附近无单精度截断抖动）。
     - **按键修饰**：按住 `Shift` 拖拽时，将 $\theta_{\text{deg}}$ 吸附至 `5.0°` 整数倍（`0°, 5°, 10°, ..., 360°`）。
     - **双向耦合刷新**：调用 `lighting_2d_actions::set_spot_angle(&mut light, is_inner, theta_deg)`，当帧同步更新两侧对称扇区边界、`Scene · 2D` `LightMap2D` 实时光照（含硬阴影裁剪）及 Inspector 双滑条／数值框。
3. **光标旁浮动角度读数胶囊（`"scene_view::light2d_angle_badge"`）**：
   - 在角度手柄拖拽期间，于鼠标光标右上方 `(+12 px, -22 px)` 挂载 `popup: true`、`FontKind::Mono`（`10.0 px`）的深底描边胶囊（自动钳制在 `Scene · 2D` 视口矩形内防止裁切）：
   - 拖拽内角时显示 `θ_in: 60.0° · θ_out: 120.0°`；拖拽外角时显示 `θ_out: 120.0° · θ_in: 60.0°`；若发生耦合推拉（如 `inner` 推高 `outer`），两数实时同步跳动。

### 3.4 拖拽中途取消、单笔原子 `Undo / Redo` 与 `Play / Stop` 状态隔离

[lighting_2d_input.rs](../../crates/me-editor/src/lighting_2d_input.rs)、[lighting_2d_actions.rs](../../crates/me-editor/src/lighting_2d_actions.rs) 与 `crates/me-scene/src/lighting_transaction.rs` 共同保证以下状态机不变量：

| 交互阶段或异常中断 | 内部状态迁移 | `TransactionLog` 写入笔数 | `scene_dirty` 与视觉结果 |
| --- | --- | :---: | --- |
| `MouseDown`（点中扇区手柄、滑条或数值擦除） | 捕获 `(entity, before = light.clone())` 存入 `lighting_gizmo` / `lighting_slider` / `lighting_number` | `0` | `scene_dirty` 不变 |
| `PointerMove`（连续拖拽 1..N 帧） | 直接更新 ECS `Light2D` 组件并触发 `tick_edit_only()` 重绘扇区与 `LightMap2D` | `0` | `scene_dirty` 暂不翻转；Inspector 与视口零延迟联动 |
| 拖拽途中按 `Esc`、窗口失焦、切换选中实体或点击 `Play` | 调用 `lighting_2d_input::finish(state, app, false)`，用 `before` 覆写还原 ECS `Light2D` 并清空拖拽瞬态 | **`0`** | **`(undo_len, redo_len)` 与 `scene_dirty` 100% 保持按下前原值**；耦合被推拉的另一角度一并无损复原 |
| `MouseUp`（左键正常释放且 `after != before`） | 先将组件临时回写 `before`，再通过 `lighting_transaction.rs` 执行 `SceneOp::UpdateLight2D { entity, before, after }` | **严格 `1` 笔** | `scene_dirty = true`；单次 `Ctrl+Z` 同时还原耦合联动后的 `inner` 与 `outer`，单次 `Ctrl+Y` 同步重做 |
| `MouseUp`（原地点击未改变数值 `after == before`） | 清空拖拽瞬态，跳过事务提交 | **`0`** | 不产生空事务，不污染 `scene_dirty` |
| 删除含锥形 `Light2D` 的实体后按 `Ctrl+Z` | 实体级删除／恢复事务回放 | `1` 笔删除 / `1` 笔撤销 | 完整恢复实体层级父子关系、`LocalTransform` 四元数／负缩放及 `(inner_spot_angle_deg, outer_spot_angle_deg)` |
| `Play -> 运行期修改 -> Stop` | `enter_play_mode` 冻结完整场景快照；`Play / Pause` 期间在 Inspector 或脚本修改锥角、旋转或开关当帧生效；点击 `Stop` 调用 `exit_play_mode` 并执行 `lighting_2d_input::reset_document` | **`0` 笔新增作者事务** | **100% 恢复进入 `Play` 前的内外锥角、位姿、选中实体、撤销栈深度与 `scene_dirty` 标志** |

---

## 4. 可复现走查步骤、三套确定性场景探针对映与验收清单

### 4.1 编辑器交互全链路手工／无头走查规程

按以下 6 步顺序可在交互窗口或 `headless_light_2d_cone.rs` 中确定性复现全部 UE 闭环：

1. **创建入口、徽章与全圆／锥形往返走查**：
   - 新建或打开 2D 场景，依次从 `GameObject > Light 2D > Spot Light 2D`、Hierarchy `+`、Hierarchy 右键、`Scene · 2D` 右键 `Create Object Here` 及 `Lighting` 面板 `[+ Spot Light 2D]` 各创建 1 盏聚光灯，核对默认参数均为 `kind = Point`、`(inner, outer) = (30.0°, 60.0°)`、Hierarchy 徽章为 `"2D Spot"`、`Lighting` 混音台显示 `Spot · 30°–60° · R 0.50–5.00 · Layers: All`，且 `Ctrl+Z` 可逐一单步撤销。
   - 选中保留的 `Spot Light 2D`，点击 Inspector `"Btn_Light2dPresetOmni"`（`Full 360°`）：核对徽章当帧切为 `"2D Point"`，`Scene · 2D` 引导线切为 8 手柄双圆环（0 条扇区割线）；再点击 `"Btn_Light2dPresetSpot"`（`Spot`）：核对无损恢复 `(30.0°, 60.0°)` 与 6 手柄扇区；点击 `"Seg_Light2dKind_Global"` 再切回 `"Seg_Light2dKind_Point"`，核对 `(30.0°, 60.0°)` 原样保留。
2. **双滑条双向夹取、拖拽 `Esc` 取消与单笔 `Undo / Redo` 走查**：
   - 将 `"Slider_Light2dInnerSpotAngle"` 从 `30.0°` 拖至 `95.0°`（越过原 `outer = 60.0°`）后松开：核对拖拽途中 `outer` 实时跟涨至 `95.0°`，松开后仅新增 **1 笔**撤销事务；按 1 次 `Ctrl+Z`，核对内外锥角同时退回 `(30.0°, 60.0°)`；按 1 次 `Ctrl+Y` 同时恢复 `(95.0°, 95.0°)`。
   - 在 `Scene · 2D` 按住右侧外锥角手柄拖至 `150.0°`（观察浮动胶囊 `"θ_out: 150.0° · θ_in: 95.0°"`），**松开左键前按 `Esc`**：核对扇区与滑条立即弹回 `(95.0°, 95.0°)`，且撤销栈深度零增加。
3. **`200 px` 极限窄栏与文本焦点屏蔽走查**：
   - 将窗口设为 `880 × 640` 并收窄右侧 Inspector 宽度至 `200 px`：核对 `Inner Spot Angle` 与 `Outer Spot Angle` 自动折为上下双行、五层掩码折为 `"Drop_Light2dLayers"`，所有控件宽度 `>= 20 px` 且无右边界裁切。
   - 点击 `"Input_Light2dOuterSpotAngle"` 进入编辑态，依次按下 `W`、`E`、`R`、`F`、`Delete`：核对当前工具未切换、实体未被删除；输入 `120` 按 `Enter`，核对外锥角更新为 `120.0°`。
4. **场景 1（`ConeFalloffAndLegacyPoint.mscene.ron`）走查**：
   - 打开 `assets/light-2d-cone/scenes/ConeFalloffAndLegacyPoint.mscene.ron`，在 `Scene · 2D` 依次选中：
     - `#4 SoftConeLeft`（`(60°, 120°)` 绿光）：核对暖金外弧 `120°`、亮蓝虚线内弧 `60°`、2 条半影虚线与 6 枚手柄；
     - `#5 HardConeTop`（`(90°, 90°)` 红光硬边锥）：核对内外割线重合无半影虚线，且 2 枚内锥角手柄自动退避在 `0.70 * R_out` 处可独立点选；
     - `#6 LegacyOmniPoint`（RON 省略聚光角字段的旧版蓝光）：核对反序列化为 `(360.0°, 360.0°)`，徽章为 `"2D Point"`，保持 **8 枚**轴向半径手柄及上下左右四向对称受光。
5. **场景 2（`TransformMirrorAndLayers.mscene.ron`）与非法 RON 自愈走查**：
   - 打开 `assets/light-2d-cone/scenes/TransformMirrorAndLayers.mscene.ron`，依次选中：
     - `#5 RotatedZSpot`（`rot_z = -90°`）：核对扇区引导线与红色光锥一致指向正右 `+X`；
     - `#6 DirectObliqueSpot` 与 `#7 MirrorParentX`（`scale = (-1, 1, 1)`）下的 `#8 MirroredObliqueSpot`：核对子光源世界光轴水平镜像至左上 `+135°`，Inspector `Light2dWorldAim` 标注 `Mirrored`；
     - `#9 VerticalMirrorSpot`（`scale = (1, -1, 1)`）：核对扇区朝正下 `-Y`；
     - `#10 LayerFilterSpot`（`Layers(["Gameplay"])`）：核对 `y = +2.8` 交界线下方 `GameplayBoard` 受青色满强照射，交界线上方 `BackgroundBoard` 保持底光隔离；
     - `#11 DegenerateZeroScaleY`（`scale = (1, 0, 1)`，`intensity = 10.0`）：核对画面无黄光污染、Hierarchy 徽章为 `"! Light2D"`、扇区引导线暂停绘制、Inspector 显示 `"Light2dConeDirWarn"`；临时在 Inspector 将 `Scale Y` 改为 `1.0`，核对黄光与扇区当帧自愈，按 `Ctrl+Z` 退回。
   - 在内存或沙盒副本构造 `inner = 140.0, outer = 50.0`，验证红色 `"Light2dDiagnostic"` 卡片出现，点击 `"Btn_Light2dSwapSpotAngles"` 一键修复为 `(50.0°, 140.0°)` 并当帧恢复发光。
6. **场景 3（`ConeShadowOcclusion.mscene.ron`）与 `Play -> Stop` 隔离走查**：
   - 打开 `assets/light-2d-cone/scenes/ConeShadowOcclusion.mscene.ron`：
     - 左半场 `#4 HardShadowCone`：核对同层 `#5 GameplayOccluder` 正面受光（`self_shadows: false`）、背面投出完全本影，而异层 `#6 WrongLayerOccluder`（`Background`）不遮挡 `Gameplay` 底板；
     - 右半场 `#7 SoftShadowCone`（外全角 `90°` 即半角 `45°`，`shadow_strength = 0.5`）：核对 `#8 HalfShadowOccluder` 锥内背面呈 `50%` 半透明绿光，且超过 `45°` 外锥边界的阴影模板外推楔形区（`45° .. 57.53°`）严格保持底光无漏光；
     - 切换至 `Game` 视口标签（`view_id = 2`），确认无任何扇区线框或手柄残留；点击 `Play`，运行期将 `#7 SoftShadowCone` 外锥角拖至 `180°` 并旋转实体，再点击 `Stop`，核对内外锥角 `(60°, 90°)`、旋转四元数、撤销栈与未修改状态 100% 复原。

### 4.2 三套验收场景（`640 × 360`）全量 31 探针 UI／视觉对映表

所有验收夹具位于 `assets/light-2d-cone/scenes/`，正交相机 `MainCamera` 固定位于 `(0.0, 0.0, 10.0)`、`orthographic_size = 4.5`、分辨率 `640 × 360`（`40.0 px / unit`，底光 `Global(1, 1, 1, intensity = 0.05)` 对应 `sRGB (63, 63, 63, 255)`，每 RGB 通道验收容差 **`±2` LSB**，`Alpha == 255`）。

#### 4.2.1 场景 1：`ConeFalloffAndLegacyPoint.mscene.ron`（11 探针）

| 探针 ID | 像素 `(px, py)` | 关联实体与 UI 状态 | 精确 `sRGB` `RGBA` 真值 | 走查验证要点 |
| --- | :---: | --- | :---: | --- |
| `S1_P01_ConeCore` | `(160, 236)` | `#4 SoftConeLeft`（`2D Spot`，`60°–120°`） | **`(63, 255, 63, 255)`** | 内半径与内半角 `30°` 核心区满强绿光 |
| `S1_P02_ConeRadialMid` | `(160, 160)` | `#4 SoftConeLeft` 光轴中段 | **`(63, 193, 63, 255)`** | 轴向纯径向平滑衰减中点（`atten_ang = 1.0`） |
| `S1_P03_ConeAngularMid` | `(184, 235)` | `#4 SoftConeLeft` 半影带 `45.0°` | **`(63, 192, 63, 255)`** | 内半径内纯角度 Hermite 半羽化点（`u_θ = 0.5 -> atten_ang = 0.5`） |
| `S1_P04_ConeCompound` | `(224, 195)` | `#4 SoftConeLeft` 复合衰减区 | **`(63, 157, 63, 255)`** | 径向衰减与角度羽化乘积区平滑过渡无色带断层 |
| `S1_P05_ConeOutside` | `(240, 260)` | `#4 SoftConeLeft` 外弧割线外侧 | **`(63, 63, 63, 255)`** | 位于 $R_{\text{out}}$ 圆内但偏角 `90.36° > 60°`，扇区外严格截断为底光 |
| `S1_P06_HardConeInside` | `(312, 48)` | `#5 HardConeTop`（`90° == 90°` 硬边） | **`(236, 63, 63, 255)`** | 内外角相等硬边锥内部正常发光，零除零 `NaN`，内角手柄分离于 `0.70 R_out` |
| `S1_P07_HardConeOutside` | `(360, 68)` | `#5 HardConeTop` 硬边割线外侧 | **`(63, 63, 63, 255)`** | 越过 `45°` 半角边界锐利截止为底光 |
| `S1_P08_LegacyUp` | `(480, 119)` | `#6 LegacyOmniPoint`（`2D Point`，省略字段） | **`(63, 63, 221, 255)`** | 旧版点光 `+Y` 正上方受光（8 手柄双圆环零退化） |
| `S1_P09_LegacyDown` | `(480, 240)` | `#6 LegacyOmniPoint` `-Y` 正下方 | **`(63, 63, 221, 255)`** | 与 `P08` 等距同值，证明省略字段默认全圆发光 |
| `S1_P10_LegacyRight` | `(540, 179)` | `#6 LegacyOmniPoint` `+X` 正右方 | **`(63, 63, 221, 255)`** | 与 `P08` 等距同值 |
| `S1_P11_LegacyLeft` | `(419, 179)` | `#6 LegacyOmniPoint` `-X` 正左方 | **`(63, 63, 221, 255)`** | 四向 `0 LSB` 严格对称 |

#### 4.2.2 场景 2：`TransformMirrorAndLayers.mscene.ron`（11 探针）

| 探针 ID | 像素 `(px, py)` | 关联实体与变换／图层状态 | 精确 `sRGB` `RGBA` 真值 | 走查验证要点 |
| --- | :---: | --- | :---: | --- |
| `S2_P01_RotZ_PreAxis` | `(88, 220)` | `#5 RotatedZSpot` 原 `+Y` 上方 | **`(63, 63, 63, 255)`** | 绕 Z 旋转 `-90°` 后原上方处于锥外底光 |
| `S2_P02_RotZ_PostCore` | `(112, 260)` | `#5 RotatedZSpot` 新 `+X` 轴核 | **`(255, 63, 63, 255)`** | 旋转后扇区引导线与红光核心指向正右 `+X` |
| `S2_P03_RotZ_PostTrans` | `(136, 224)` | `#5 RotatedZSpot` 右上过渡带 | **`(163, 63, 63, 255)`** | 旋转后斜向双衰减区与闭式真值一致 |
| `S2_P04_RefOblique` | `(280, 244)` | `#6 DirectObliqueSpot`（`-45°` 右上） | **`(63, 215, 63, 255)`** | 未镜像斜向基准绿光受光点 |
| `S2_P05_MirrorXOblique` | `(359, 244)` | `#8 MirroredObliqueSpot`（父 `#7` `scale.x = -1`） | **`(63, 215, 63, 255)`** | 父级负 X 缩放将子光轴精确镜像至左上 `+135°`，与 `P04` 严格对称 |
| `S2_P06_MirrorXWrongDir` | `(408, 244)` | `#8 MirroredObliqueSpot` 右上反侧 | **`(63, 63, 63, 255)`** | 镜像后原右上方向已落入锥外，确认非仅平移而是真实翻转光轴 |
| `S2_P07_MirrorYDownLit` | `(180, 132)` | `#9 VerticalMirrorSpot`（自身 `scale.y = -1`） | **`(63, 63, 242, 255)`** | 垂直负缩放将局部 `+Y` 翻转朝下 `-Y` 照亮下方区域 |
| `S2_P08_MirrorYUpDark` | `(180, 76)` | `#9 VerticalMirrorSpot` 上方背面 | **`(63, 63, 63, 255)`** | 垂直翻转后原上方背面保持底光 |
| `S2_P09_LayerGameplayHit` | `(420, 80)` | `#10 LayerFilterSpot` -> `GameplayBoard` | **`(63, 255, 255, 255)`** | 命中 `Gameplay` 目标排序层，青色满强发光 |
| `S2_P10_LayerBgIsolated` | `(420, 55)` | `#10 LayerFilterSpot` -> `BackgroundBoard` | **`(63, 63, 63, 255)`** | 同光锥对称角度内 `Background` 层被掩码过滤，保持底光 |
| `S2_P11_DegenZeroScaleY` | `(552, 240)` | `#11 DegenerateZeroScaleY`（`scale = (1, 0, 1)`，`! Light2D`） | **`(63, 63, 63, 255)`** | 触发 `ConeDirection` 跳过、显示 `Light2dConeDirWarn`、扇区暂停，零 `NaN` 污染 |

#### 4.2.3 场景 3：`ConeShadowOcclusion.mscene.ron`（9 探针）

| 探针 ID | 像素 `(px, py)` | 关联实体与硬阴影状态 | 精确 `sRGB` `RGBA` 真值 | 走查验证要点 |
| --- | :---: | --- | :---: | --- |
| `S3_P01_HardCenterWing` | `(160, 228)` | `#4 HardShadowCone` 中央走廊 | **`(243, 63, 63, 255)`** | 无遮挡走廊正常按锥形径向受光 |
| `S3_P02_HardCasterSelf` | `(128, 244)` | `#5 GameplayOccluder` 本体表面 | **`(251, 63, 63, 255)`** | `self_shadows: false` 遮挡体正面位于锥内正常受光 |
| `S3_P03_HardFullUmbra` | `(108, 196)` | `#5 GameplayOccluder` 背面本影 | **`(63, 63, 63, 255)`** | `shadow_strength = 1.0` 完全阻断锥光，仅剩全局底光 |
| `S3_P04_WrongLayerNoShad` | `(211, 196)` | `#6 WrongLayerOccluder`（`Background`）背面 | **`(152, 63, 63, 255)`** | 异层遮挡体不向 `Gameplay` 层投射阴影 |
| `S3_P05_HardConeOutside` | `(80, 280)` | `#4 HardShadowCone` 外锥外侧 | **`(63, 63, 63, 255)`** | 偏角 `70.92° > 50°` 锥外截断 |
| `S3_P06_SoftLitWing` | `(440, 204)` | `#7 SoftShadowCone` 左翼未遮挡基准 | **`(63, 185, 63, 255)`** | 未遮挡侧绿光贡献 `0.43376` |
| `S3_P07_SoftCasterSelf` | `(512, 244)` | `#8 HalfShadowOccluder` 本体表面 | **`(63, 251, 63, 255)`** | 宽遮挡条正面正常受光 |
| `S3_P08_SoftHalfUmbra` | `(519, 204)` | `#8 HalfShadowOccluder` 锥内半透本影 | **`(63, 141, 63, 255)`** | `shadow_strength = 0.5` 使点光贡献精确降为 `P06` 的 `50%`（`0.21688`） |
| `S3_P09_SoftStencilOut` | `(576, 224)` | `#8` 外推阴影模板内（`49.13°`）但外锥外（`> 45°`） | **`(63, 63, 63, 255)`** | **半透明本影 Pass 在外锥外输出精确 `0.0`，杜绝锥外模板漏光伪影** |

### 4.3 定量验收门禁清单（`L2CU-01 ~ L2CU-12`）

| 验收编号 | 验收维度 | 定量判定标准 |
| :---: | --- | --- |
| `L2CU-01` | 五处创建入口与旧入口兼容 | `Create_SpotLight2D` 在 5 处入口均生成 `(30.0°, 60.0°)` 的 `"Spot Light 2D"`；`Create_PointLight2D` 与 `AddComp_Light2D` 保持 `(360.0°, 360.0°)` 且保存 `.mscene.ron` 省略默认角度字段。 |
| `L2CU-02` | 全圆／锥形切换与 `Global` 保值 | `"Btn_Light2dPresetOmni"` 与 `"Btn_Light2dPresetSpot"` 支持一键往返全圆与锥形；切换 `Global -> Point` 100% 保留原内外锥角；徽章准确区分 `"2D Point"`、`"2D Spot"` 与 `"! Light2D"`。 |
| `L2CU-03` | 双滑条与数值框双向耦合夹取 | `Slider_Light2dInnerSpotAngle` / `Slider_Light2dOuterSpotAngle` 及配对 `Input_*` 严格执行 `0.0° <= inner <= outer <= 360.0°` 实时双向推拉；非法文本与 `NaN/±Inf` 被安全拦截。 |
| `L2CU-04` | 全圆 8 手柄零退化与锥形 6 手柄分离 | `360° / 360°` 模式严格生成 `8` 枚轴向手柄且零割线；锥形模式生成 `6` 枚手柄，且 `inner == outer` 硬边锥内角手柄退避至 `0.70 R_out` 无重叠锁死，全部细几何与手柄满足 `corner_radius == 0.0` 及子节点 `"::"` 冒泡。 |
| `L2CU-05` | 旋转、非均匀缩放与父子镜像一致性 | 扇区引导线、手柄反算、`Light2dWorldAim` 与着色器统一读取 `world.y_axis.xy`（`f64`），`S2_P01..S2_P08` 旋转与水平／垂直镜像探针全部落在 `±2 LSB` 内。 |
| `L2CU-06` | 退化变换暂停与当帧自愈 | 非全圆锥光在 `len_y <= 1e-6`（如 `scale = (1, 0, 1)` 或 `rot_x = ±90°`）时触发 `ConeDirection` 跳过、暂停扇区绘制并展示 `"Light2dConeDirWarn"`（`S2_P11 = (63, 63, 63, 255)`）；全圆 `360°` 在同变换下保持零告警发光。 |
| `L2CU-07` | 非法 RON 诊断与三键一键自愈 | 手写非法聚光角只读加载不改写磁盘，展示 `"Light2dDiagnostic"` 红色卡片；`"Btn_Light2dSwapSpotAngles"`、`"Btn_Light2dClampSpotAngles"` 与 `"Btn_Light2dRepair"` 均单步修复并支持 `Ctrl+Z`。 |
| `L2CU-08` | `200 px` 极限窄栏与快捷键隔离 | `880 × 640` 窗口下 `200 px` Inspector 窄栏自动切换双行布局与 `"Drop_Light2dLayers"`，全部交互控件 `width >= 20 px` 且无水平溢出；角度输入框聚焦期间 `Q/W/E/R/T/F/Delete` 100% 屏蔽。 |
| `L2CU-09` | 拖拽 `Esc` 取消、单笔事务与 `Play/Stop` | 滑条／扇区手柄连续拖拽 + 释放仅记 **1 笔** `SceneOp::UpdateLight2D`；途中按 `Esc` 恢复 `before` 且 `0` 事务；`Play -> 运行期热改 -> Stop` 100% 还原作者态角度、位姿、`undo_len` 与 `scene_dirty`。 |
| `L2CU-10` | 硬阴影耦合与半透本影锥外零漏光 | 场景 3 全部 9 个探针（尤其 `S3_P08_SoftHalfUmbra = (63, 141, 63, 255)` 与锥外模板覆盖点 `S3_P09_SoftStencilOut = (63, 63, 63, 255)`）误差 `<= 2 LSB`。 |
| `L2CU-11` | 双端视口等价与 Gizmo 零泄漏 | Editor `Game`（`view_id = 2`）与 `me-player` 在 3 套 `640 × 360` 场景上满足 **`MAE_RGB <= 0.50`**、**`MaxChannelDiff <= 2`**、**`MaxAlphaDiff == 0`**。 |
| `L2CU-12` | 架构红线、侧车完整性与零残留 | `python scripts/check-arch.py`、`npm run check:asset-meta` 与 `python scripts/verify-lighting-2d.py` 退出码均为 `0`；禁改超限文件 `0` 改动；`docs/` 与资产目录零临时截图／日志残留。 |

### 4.4 双端无头批次验证命令参考（零残留沙盒）

功能实现合入测试批次执行时，统一采用 [light-2d-cone.md §5.3.2](light-2d-cone.md) 定义的带 `120 s` 超时熔断与 `try ... finally` 自清理 PowerShell 规程（临时输出仅写入 `tmp/docs-artifacts/testing-batches/light-2d-cone/run-<id>`，严禁写入 `docs/`）：

```powershell
# 1. 架构门禁、资产侧车完整性与既有 2D 光照回归
python scripts/check-arch.py
npm run check:asset-meta
python scripts/verify-lighting-2d.py

# 2. 分包单元与编辑器交互回归测试
cargo test --offline -p me-render lighting_2d extract_lighting_2d lighting_frame_2d
cargo test --offline -p me-scene lighting_2d
cargo test --offline -p me-gpu lightmap_2d
cargo test --offline -p me-editor lighting_2d

# 3. Editor (--verify-light-2d-cone) 与 Player (640x360) 31 探针及全幅 MAE 对拍
# 执行 docs/designs/light-2d-cone.md §5.3.2 的自清理 PowerShell 验证脚本
```
