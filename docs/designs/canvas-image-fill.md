# Canvas 图像条形与径向填充规格

- **任务编号**：`task_f49e15e3`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2B／2C（Canvas `UiImage` 条形进度与径向技能冷却裁剪闭环）
- **写作标准**：ASD-STE100（主动语态、短句、单一语义、术语唯一、零歧义）
- **源码与门禁基线**：`crates/me-base/src/{lib.rs, id.rs, sprite_geometry.rs}` · `crates/me-gpu/src/{projected_quad.rs, ordered_quad.rs, ordered_quad/stream.rs, ordered_quad.wgsl}` · `crates/me-asset/src/{meta.rs, sprite_atlas.rs, sprite_atlas/packing.rs}` · `crates/me-render/src/{sprite_pass.rs, sprite_assets.rs, frame_2d.rs}` · `crates/me-anim/src/anim2d/track.rs` · `crates/me-ui/src/{rect_layout.rs, canvas_clip.rs}` · `crates/me-scene/src/{canvas.rs, format.rs, format/binary.rs, canvas_transaction.rs, script_host.rs}` · `crates/me-ui-bridge/src/{canvas.rs, canvas_draw.rs, canvas_dropdown.rs}` · `crates/me-script/src/{host_api.rs, sdk_behavior.d.ts}` · `crates/me-editor/src/{inspector_2d.rs, inspector_2d_actions.rs, scene_ops.rs, headless_canvas.rs}` · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **前置规格**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [sprite-canvas-animation.md](sprite-canvas-animation.md) · [canvas-group.md](canvas-group.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md)

---

## 1. 条形与径向填充归一化几何裁剪、象限凸分解及边界退化契约

### 1.1 画布局部 Top-Down 坐标系与基准矩形求值顺序

`me-ui-bridge` 的投影路径（`projected == true`）与零旋转 Overlay 快路径（`projected == false`）统一使用 **Top-Down（左上原点，`+X` 向右，`+Y` 向下）** 轴对齐矩形 `UiRect { x, y, width, height }`。当 `UiImage.draw_mode == SpriteDrawMode::Filled` 时，渲染桥接层严格按以下四步顺序求取基准矩形 `base_rect`（禁止调换次序，禁止对移动裁剪前锋边二次取整）：

1. **提取原始节点矩形 `raw_rect`**：`projected == true` 取 `node.local_rect.top_down()`；否则取 `node.target_rect`。
2. **执行等比内切适配（`preserve_aspect`）**：当 `image.preserve_aspect == true` 且节点已解析到有效 `CanvasSprite`（子切片像素宽高均 `> 0`）时，取 `rect_1 = contain_aspect(raw_rect, sprite.size())`；否则取 `rect_1 = raw_rect`。
3. **执行整框像素对齐（`pixel_perfect`）**：当 `node.pixel_perfect == true` 时，取 `base_rect = snap_rect(rect_1)`；否则取 `base_rect = rect_1`。
4. **单位正方形裁剪与线性映射**：校验 `base_rect` 四分量有限且 `width > 0.0 && height > 0.0`（否则短路发射 `0` 个图元），在归一化单位正方形 `(u, v) ∈ [0, 1]^2`（`u: 0 左 -> 1 右`，`v: 0 上 -> 1 下`）内完成条形或径向凸分解，再线性映射回 `base_rect` 与精灵 UV。

```text
TopLeft (0.0, 0.0) ─────────── Top (0.5, 0.0) ─────────── TopRight (1.0, 0.0)
        │                             ▲                            │
        │                  θ = 3π/2   │  (0, -1)                   │
        │                             │                            │
Left (0.0, 0.5) ◄─────── Center (0.5, 0.5) ───────► Right (1.0, 0.5)    ───► +u (Right)
   (-1, 0), θ = π                     │            (+1, 0), θ = 0  │
        │                             │  (0, +1)                   │
        │                  θ = π/2    ▼                            │
        │                                                          │
BottomLeft (0.0, 1.0) ─────── Bottom (0.5, 1.0) ─────── BottomRight (1.0, 1.0)
        │
        ▼ +v (Down)
```

在 Top-Down 左手屏幕平面 `(+u 向右, +v 向下)` 下，单位方向向量为 $\mathbf{d}(\theta) = (\cos\theta, \sin\theta)$：$\theta$ 增大（`0 -> π/2 -> π -> 3π/2`）对应**屏幕顺时针旋转**（`clockwise = true`，$\sigma = +1$）；$\theta$ 减小对应**屏幕逆时针旋转**（`clockwise = false`，$\sigma = -1$）。屏幕顺时针凸多边形环满足有向面积二倍值 $\sum_i (u_i v_{i+1} - v_i u_{i+1}) > 0$ 且相邻边叉积 $(p_{i+1} - p_i) \times (p_{i+2} - p_i) > 0$。

### 1.2 绘制模式、填充方法与起点编码契约

在 `crates/me-base/src/sprite_geometry.rs` 中为 `SpriteDrawMode` 追加第 4 变体 `Filled`（2D 世界空间 `SpriteRenderer` 不暴露 `Filled`；`SpriteGeometry::build` 将 `Simple | Filled` 统一视为无九宫边框单矩形安全回退）。在新增纯算法模块 `crates/me-base/src/image_fill.rs`（`<= 260` 行，零 ECS、零 GPU、零 `serde_json`、零外部 `smallvec` 依赖）中定义 `ImageFillMethod` 与五组起点映射，默认值严格对齐 Unity uGUI `Image`（`method = Radial360, origin = 0 [Bottom], amount = 1.0, clockwise = true`）：

```rust
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteDrawMode {
    #[default]
    Simple,  // 0
    Sliced,  // 1
    Tiled,   // 2
    Filled,  // 3（仅 UiImage 启用填充裁剪）
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[repr(u8)]
pub enum ImageFillMethod {
    Horizontal = 0,
    Vertical = 1,
    Radial90 = 2,
    Radial180 = 3,
    #[default]
    Radial360 = 4,
}
```

| `ImageFillMethod` | 判别值 | `origin_count()` | 合法 `origin: u8` 序列（`origin_labels()`） | 最大扫角 $\Theta_{\max}$ | `clockwise` 生效 |
| :--- | :---: | :---: | :--- | :---: | :---: |
| `Horizontal` | `0` | `2` | `0 = "Left"`, `1 = "Right"` | 轴对齐条形 | 否（忽略但保留字段值） |
| `Vertical` | `1` | `2` | `0 = "Bottom"`, `1 = "Top"` | 轴对齐条形 | 否（忽略但保留字段值） |
| `Radial90` | `2` | `4` | `0 = "BottomLeft"`, `1 = "TopLeft"`, `2 = "TopRight"`, `3 = "BottomRight"` | `π / 2`（`90°`） | 是 |
| `Radial180` | `3` | `4` | `0 = "Bottom"`, `1 = "Left"`, `2 = "Top"`, `3 = "Right"` | `π`（`180°`） | 是 |
| `Radial360` | `4` | `4` | `0 = "Bottom"`, `1 = "Right"`, `2 = "Top"`, `3 = "Left"` | `2π`（`360°`） | 是 |

> [!NOTE]
> `Radial180`（`0=Bottom, 1=Left, 2=Top, 3=Right`）与 `Radial360`（`0=Bottom, 1=Right, 2=Top, 3=Left`）的 `origin = 1` 与 `origin = 3` 编码顺序不同，严格对齐 Unity uGUI `Origin180` 与 `Origin360`。

#### 1.2.1 条形填充与三类径向填充起点／转向真值表

设消毒后比例为 $\alpha \in (10^{-6}, 1 - 10^{-6})$：

1. **条形填充（`Horizontal` / `Vertical`）**：输出单个轴对齐子矩形 $[u_0, u_1] \times [v_0, v_1]$（保留面积恒为 $\alpha$）：
   - `Horizontal + Left(0)`：`[0.0, α] × [0.0, 1.0]`（从左向右推进）；
   - `Horizontal + Right(1)`：`[1.0 - α, 1.0] × [0.0, 1.0]`（从右向左推进）；
   - `Vertical + Bottom(0)`：**`[0.0, 1.0] × [1.0 - α, 1.0]`**（从下边缘 `v = 1.0` 向上推进至 `v = 1.0 - α`）；
   - `Vertical + Top(1)`：**`[0.0, 1.0] × [0.0, α]`**（从上边缘 `v = 0.0` 向下推进至 `v = α`）。
2. **`Radial90`（四角扇心，半轴 `(1.0, 1.0)`）**：设 $\alpha_p = (p - 1)\frac{\pi}{2}$，`clockwise = true` 从 $\alpha_p$ 扫至 $\alpha_p + \alpha \frac{\pi}{2}$，`clockwise = false` 从 $\alpha_p + \frac{\pi}{2}$ 逆扫至 $\alpha_p + (1 - \alpha)\frac{\pi}{2}$；射线恒位于闭象限 $[\alpha_p, \alpha_p + \frac{\pi}{2}]$ 内，绝不越出 `[0, 1]^2`：

| `origin` | 扇心 `C_p` | `cw = true` `0% -> 50% -> 100%` 边界点 | `cw = false` `0% -> 50% -> 100%` 边界点 |
| :--- | :---: | :--- | :--- |
| `0 = BottomLeft` | `(0.0, 1.0)` | `(0, 0) -> (1, 0) -> (1, 1)` | `(1, 1) -> (1, 0) -> (0, 0)` |
| `1 = TopLeft` | `(0.0, 0.0)` | `(1, 0) -> (1, 1) -> (0, 1)` | `(0, 1) -> (1, 1) -> (1, 0)` |
| `2 = TopRight` | `(1.0, 0.0)` | `(1, 1) -> (0, 1) -> (0, 0)` | `(0, 0) -> (0, 1) -> (1, 1)` |
| `3 = BottomRight` | `(1.0, 1.0)` | `(0, 1) -> (0, 0) -> (1, 0)` | `(1, 0) -> (0, 0) -> (0, 1)` |

3. **`Radial180`（四边中点扇心，上下半轴 `(0.5, 1.0)`、左右半轴 `(1.0, 0.5)`）**：将 `[0, 1]^2` 沿垂直于起始边的中轴线拆为两个 `0.5` 面积半矩形象限，`amount = 0.50` 时恒精确二等分：
   - `0 = Bottom (0.5, 1.0)`：`cw = true` 在 `50%` 保留左半 `[0.0, 0.5] × [0.0, 1.0]`，`cw = false` 保留右半 `[0.5, 1.0] × [0.0, 1.0]`；
   - `1 = Left (0.0, 0.5)`：`cw = true` 在 `50%` 保留上半 `[0.0, 1.0] × [0.0, 0.5]`，`cw = false` 保留下半 `[0.0, 1.0] × [0.5, 1.0]`；
   - `2 = Top (0.5, 0.0)`：`cw = true` 在 `50%` 保留右半 `[0.5, 1.0] × [0.0, 1.0]`，`cw = false` 保留左半 `[0.0, 0.5] × [0.0, 1.0]`；
   - `3 = Right (1.0, 0.5)`：`cw = true` 在 `50%` 保留下半 `[0.0, 1.0] × [0.5, 1.0]`，`cw = false` 保留上半 `[0.0, 1.0] × [0.0, 0.5]`。
4. **`Radial360`（中心扇心 `(0.5, 0.5)`，半轴 `(0.5, 0.5)`）**：起始角 $\theta_0(o) = (1 - o)\frac{\pi}{2} \pmod{2\pi}$，四个 `0.5 × 0.5` 子象限顺时针环为 `[Q_BL, Q_TL, Q_TR, Q_BR]`，起始下标 $q_{\text{start}} = (4 - o) \bmod 4$，第 $k \in \{0..3\}$ 步局部进度 $t_k = \operatorname{clamp}(4\alpha - k, 0.0, 1.0)$：
   - `0 = Bottom (0.5, 1.0)`：`cw = true` 遍历 `Q_BL -> Q_TL -> Q_TR -> Q_BR`；`cw = false` 遍历 `Q_BR -> Q_TR -> Q_TL -> Q_BL`；
   - `1 = Right (1.0, 0.5)`：`cw = true` 遍历 `Q_BR -> Q_BL -> Q_TL -> Q_TR`；`cw = false` 遍历 `Q_TR -> Q_TL -> Q_BL -> Q_BR`；
   - `2 = Top (0.5, 0.0)`：`cw = true` 遍历 `Q_TR -> Q_BR -> Q_BL -> Q_TL`；`cw = false` 遍历 `Q_TL -> Q_BL -> Q_BR -> Q_TR`；
   - `3 = Left (0.0, 0.5)`：`cw = true` 遍历 `Q_TL -> Q_TR -> Q_BR -> Q_BL`；`cw = false` 遍历 `Q_BL -> Q_BR -> Q_TR -> Q_TL`。

### 1.3 非正方形矩形精确映射定理与象限凸分解核

#### 1.3.1 归一化切线求值与非正方形对角线精确性

全部径向切线比（$\tan\phi_k = \sin\phi_k / \cos\phi_k$ 与 $\cot\phi_k = \cos\phi_k / \sin\phi_k$）**必须在归一化单位正方形 `[0, 1]^2` 内计算**，再经仿射双射 $\Phi_{\text{rect}}(u, v) = (x_0 + uW,\; y_0 + vH)$ 一次性映射至物理空间（**严禁在乘以 $(W, H)$ 后的像素空间按欧氏角求交**）。

- **非正方形精确穿过性质**：对任意 $W > 0, H > 0$ 的非正方形矩形（例如 `240 × 80`，宽高比 `3 : 1`）：
  1. `Radial360` 在八分位二进分数 $\alpha \in \{0.125, 0.250, 0.375, 0.500, 0.625, 0.750, 0.875\}$ 下，$t_k \in \{0.0, 0.5, 1.0\}$ 零舍入误差命中短路分支，物理裁剪边依次精确穿过四个物理角点与四个物理边中点；
  2. `Radial90` 在 `amount = 0.50` 时精确沿矩形物理对角线（如 `240 × 80` 下 $y = x / 3$ 或 $x + 3y = 240$）将其二等分为面积各 `9,600.0` 的直角三角形（若误在物理空间按 `45°` 裁剪，射线将落在 `(80, 80)` 而严重偏离对角点 `(240, 80)`）。

#### 1.3.2 零堆分配栈内联多边形与 $\mathbb{Z}_4$ 旋转对称裁剪核 `clip_quadrant`

当 `Radial360` 的 $\alpha > 0.50$ 时，整体填充区在 `(0.5, 0.5)` 处内角 $> 180^\circ$ 呈内凹缺口楔形；直接送入下游 Sutherland-Hodgman 半平面裁剪器会在截断扇心时产生跨缺口伪弦自交。因此 `me-base::image_fill` 必须先将其按象限拆分为 `1..=4` 个**严格凸多边形** `UnitPolygon`（每片 `3..=4` 顶点，栈内联预留容量 `5`，总三角形数上界恒为 `8`）：

```rust
pub const FILL_EPSILON: f32 = 1.0e-6;
pub const MAX_UNIT_POLYGON_VERTICES: usize = 5;
pub const MAX_FILL_POLYGONS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitPolygon {
    points: [Vec2; MAX_UNIT_POLYGON_VERTICES],
    len: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnitPolygonList {
    polygons: [UnitPolygon; MAX_FILL_POLYGONS],
    len: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImageFillGeometry {
    Empty,                  // 发射 0 个图元
    Full,                   // 完整单矩形快路径 [0, 0, 1, 1]（1 Quad = 2 三角形）
    Bar([f32; 4]),          // 轴对齐条形子矩形 [u0, v0, u1, v1]（1 Quad = 2 三角形）
    Radial(UnitPolygonList),// 1..=4 个屏幕顺时针严格凸多边形（共 1..=8 个三角形）
}

fn clip_quadrant([u0, v0, u1, v1]: [f32; 4], pivot_corner: u8, t: f32, clockwise: bool) -> Option<UnitPolygon> {
    if t <= FILL_EPSILON { return None; }
    let ring = [Vec2::new(u0, v1), Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1)]; // BL, TL, TR, BR
    let p = usize::from(pivot_corner & 3);
    let [c0, c1, c2, c3] = [ring[p], ring[(p + 1) & 3], ring[(p + 2) & 3], ring[(p + 3) & 3]];
    if t >= 1.0 - FILL_EPSILON {
        return Some(UnitPolygon::from_quad(c0, c1, c2, c3));
    }
    if (t - 0.5).abs() <= FILL_EPSILON {
        return Some(if clockwise { UnitPolygon::from_triangle(c0, c1, c2) } else { UnitPolygon::from_triangle(c0, c2, c3) });
    }
    let (sin, cos) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
    if sin < cos {
        let k = sin / cos;
        Some(if clockwise { UnitPolygon::from_triangle(c0, c1, c1.lerp(c2, k)) } else { UnitPolygon::from_triangle(c0, c3.lerp(c2, k), c3) })
    } else {
        let k = cos / sin;
        Some(if clockwise { UnitPolygon::from_quad(c0, c1, c2, c3.lerp(c2, k)) } else { UnitPolygon::from_quad(c0, c1.lerp(c2, k), c2, c3) })
    }
}
```

- **相邻象限零 T-Junction 裂缝保证**：当第 $k + 1$ 象限激活（$t_{k+1} > 10^{-6}$）时，前序第 $k$ 象限必已饱和（$t_k \equiv 1.0$），两多边形在公共分界边上的两个端点均直接取自字面量常量集 $\{0.0, 0.5, 1.0\}^2$（不经过 `sin/cos/lerp`），满足 IEEE-754 `to_bits()` 逐位全等且无边内第三顶点，WGPU 光栅化严格零裂缝、零重绘。

### 1.4 退化与异常输入消毒矩阵

| 异常／边界条件 | 触发判据 | 归一化与短路动作 | GPU 提交结果 |
| :--- | :--- | :--- | :--- |
| 空值、`NaN`、`-0.0`、负值或极小进度 | `amount.is_nan() \|\| amount <= 1.0e-6` | 钳制为 `+0.0_f32`，返回 `ImageFillGeometry::Empty`。 | **`0` 个图元**（零 GPU 实例）。 |
| 近满、满值或 `+Inf` | `!amount.is_nan() && amount >= 1.0 - 1.0e-6` | 钳制为 `1.0_f32`，返回 `ImageFillGeometry::Full`。 | **单 `Quad` 快路径**（与 `Simple` 位级一致）。 |
| 跨方法残留超界 `origin` | `origin >= method.origin_count()`（如 `Horizontal` 传入 `origin = 3`） | 执行上界钳制 **`origin.min(method.origin_count() - 1)`**（严禁用 `%` 取模）；Inspector 切方法时同事务同步写回。 | 按钳制后合法起点正常裁剪，零越界。 |
| 非有限或非正宽高 `base_rect` | 任一分量 `!is_finite()` 或 `width <= 0.0 \|\| height <= 0.0` | `is_valid_fill_rect` 返回 `false`，立即短路终止。 | **`0` 个图元**，零除零、零 `panic!`。 |

---

## 2. 切片 UV、图集采样隔离与重排回退、多级裁剪链及点击命中契约

### 2.1 `ProjectedQuad::from_unit_corners` 零着色器改动桥接

保持 [ordered_quad.wgsl](../../crates/me-gpu/src/ordered_quad.wgsl)（`135` 行）与 [textures.rs](../../crates/me-render/src/textures.rs)（`870` 行 3D 纹理库）**`0` 行改动**。在 `crates/me-gpu/src/projected_quad.rs` 中新增 `ProjectedQuad::from_unit_corners(quad, unit_corners, local_to_plane, plane_to_clip, clips, target_clip) -> Option<Self>`，并将 `ProjectedQuad::new` 重构为传入 `FULL_UNIT_CORNERS = [(0,0), (1,0), (1,1), (0,1)]` 的单行委托：

1. **条形快路径（`ImageFillGeometry::Bar([u0, v0, u1, v1])`）**：对局部轴对齐子矩形 `sub_rect = (x_b + u0 * W_b, y_b + v0 * H_b, (u1 - u0) * W_b, (v1 - v0) * H_b)`（运动边不二次 `snap_rect`），绑定有效 `sprite`（尺寸 `[w, h]`）时发出 `CanvasPrimitive::SpriteTile { sprite, source: [u0 * w, v0 * h, u1 * w, v1 * h], sample: [0.0, 0.0, w, h] }`。传入 `sample = full_source` 保证半纹素 `uv_clamp` 仅锁定整张子切片外框 $[0.5, w - 0.5] \times [0.5, h - 0.5]$，运动切边内部双线性插值不发生半纹素冻结变形，且在零旋转 `ScreenSpaceOverlay` 下直接走 `OrderedPrimitive::Quad` 与常规 UI 合批。
2. **径向扇片路径（`ImageFillGeometry::Radial(sectors)`）**：`CanvasDrawCommand` 内联携带 `sectors: Option<UnitPolygonList>`（`Copy` 零堆分配）；`emit_quads` 对整幅 `base_rect` 仅构造 **`1` 次**基准 `OrderedQuad`（`source = sample = [0, 0, w, h]`），随后对 `1..=4` 个凸扇片循环复用该 `quad` 调用 `ProjectedQuad::from_unit_corners`（在零旋转 `ScreenSpaceOverlay` 下传入 `local_to_plane = Mat4::IDENTITY` 与屏幕 `OrderedQuadSpace::Screen` 矩阵；在旋转节点、`ScreenSpaceCamera`、`WorldSpace` 与 `UiDropdown` 浮层下复用同一 `clips: Vec<OrientedClip>` 链）。旧版仅支持轴对齐平行四边形的 `append_quads` 对 `Full` 与 `Bar` 输出 `1` 个 `OrderedQuad`，对斜切 `Radial` 安全跳过（`me-editor` 与 `me-player` 均走 `append_primitives`）。
3. **无纹理 `Solid` 与损坏引用 `MissingSprite`**：
   - `Solid` 支持全部五种填充方法，且在 `Filled` 模式下**强制向 GPU 提交 `corner_radius: 0.0`**（跳过圆角 SDF 以防切边柔化混淆与 `1.0 -> 0.99` 跳变，作者态 `UiImage.corner_radius` 字段原样保留）；
   - `MissingSprite`（源图缺失或 `sprite_slice_id` 失效）基于整幅 `base_rect` 锚定 `in.corner ∈ [0, 1]^2` 裁剪，`8 × 8` 洋红／暗紫棋盘格随进度精准切开且绝不挤压变形。

### 2.2 `SpriteSlice` 子切片尊重、`border` 忽略与图集重排／回退零渗色契约

1. **子切片 UV 与忽略九宫 `border`**：
   - `UiImage` 通过 `(sprite_guid, sprite_path, sprite_slice_id)` 解析目标 `SpriteRegion`（`slice_id == 0` 取整图，`slice_id > 0` 取对应子切片 `[s_x, s_y, w, h]`）；`preserve_aspect` 严格按子切片自身宽高 `[w, h]` 计算等比框。
   - `draw_mode == SpriteDrawMode::Filled` 时**完全忽略 `SpriteTexture.border`**，不调用九宫格剖分，也不触发 `InvalidBorder` 或 `TileLimit` 告警。
2. **零邻图溢色与四态重排／回退一致性保证**：
   - 全部烘焙源图与图集页锁定单层 `mip_level_count == 1`（消除窄扇片尖端大偏导 `dpdx/dpdy` 跨 Mip 混色）；
   - `Nearest` 采用局部整数纹素寻址 $\lfloor \operatorname{clamp}(u \cdot w, 0.5, w - 0.5) \rfloor + o_x \in [o_x, o_x + w - 1]$，四态（散图 `Source`、图集 `padding_px = 2`、重排图集 `padding_px = 8`、缺页回退 `SourceFallback`）逐像素误差恒为 **`0 / 255`**；
   - `Linear` 采用半纹素内缩 `uv_clamp = [(o_x + 0.5)/T_w .. (o_x + w - 0.5)/T_w]` 配合图集 `padding_px ∈ 2..=8` 边缘像素外扩 `extrude`，对相邻 Sprite 纹素的采样权重恒为 **`0`**（零洋红邻图溢色），且在散图、改参重排与删页 `SourceFallback` 四态切换间的全屏每通道误差恒 **`<= 1 / 255`**。

### 2.3 多级裁剪链合成与指针点击命中解耦契约

```mermaid
flowchart LR
    S0["阶段 0: 严格凸扇片 P0\nunit_corners ⊂ [0, 1]^2"] --> S1["阶段 1: 局部 clip_edges\n4 半平面裁剪"]
    S1 --> S2["阶段 2: 祖先 OrientedClip 链\nRectMask2D / clip_children / ScrollRect"]
    S2 --> S3["阶段 3: 6 齐次相机视锥平面\n透视除法前裁剪 (含跨 z_c=0 近裁面)"]
    S3 --> S4["阶段 4: w_c > 0 与非零 NDC 面积守卫\n+ target_clip 视口硬裁剪 + UiMask 模板交集"]
```

1. **凸闭合多级裁剪**：每个严格凸扇片依次经局部 `clip_edges`、由外向内排列的祖先 `OrientedClip` 链（兼容带 `padding` 的 `RectMask2D`、旋转 `UiImage.clip_children` 与 `ScrollRect` 视口）及 6 个三维齐次相机视锥面（在除以 $w_c$ 前裁剪，安全保留跨越 `WorldSpace` 近裁面的扇片残部）求交，输出单个严格凸多边形并扇形剖分为无重叠 `ProjectedTriangle`。
2. **指针命中测试与填充进度严格解耦（零代码改动 `canvas.rs`）**：
   - `CanvasFrame::hit_test_detail` 命中充要条件**仅取决于** `node.raycast_target == true`、`effective_blocks_raycasts == true`、反投点位于完整 `RectTransform` 矩形内（`point.in_rect`）以及通过全部视口／视锥／`ClipChain` 遮罩（`!node.clipped_out && point.in_view && point.in_frustum && point.in_clip`），**完全独立于 `draw_mode == Filled`、`fill.amount`（含 `0.0` 全空）及已裁空扇区**：
     - **`HIT-01`（`0%` 充能技能按钮可点）**：`fill.amount = 0.0`（GPU `0` 图元）且 `raycast_target = true` 的按钮，完整矩形热区正常响应点击；
     - **`HIT-02`（纯视觉冷却层穿透）**：上层冷却遮罩 `raycast_target = false` 时，无论点击已扫扇区或未扫空扇区均直接穿透命中下层按钮；
     - **`HIT-03 / HIT-04`（冷却锁整格拦截）**：上层冷却遮罩 `raycast_target = true` 时，即便点击视觉透明的未扫 `75%` 空扇区亦确定性拦截，防止玩家绕过冷却锁误触底层按钮；冷却结束置 `raycast_target = false` 后立即恢复穿透；
     - **`HIT-05`（在途按下捕获不中断）**：按住按钮期间脚本将 `fill.amount` 动态递减至 `0.0`，不触发 `Cancel`，松开正常产生 `1` 次 `CanvasClick`；
     - **`HIT-06`（祖先遮罩外透明）**：被祖先 `RectMask2D` / `clip_children` / `ScrollRect` 裁掉的外侧区域 `point.in_clip == false`，不命中且继续向下穿透。

---

## 3. `UiImage.fill` Schema、旧档零增量兼容、动画脚本接口与编辑器撤销契约

### 3.1 `UiImage.fill` 持久化字段与旧档 `.mscene.ron` 零新增行保证

在 `crates/me-base/src/image_fill.rs` 定义 `ImageFillConfig`，并在 `crates/me-scene/src/canvas.rs` 的 `UiImage` 末尾追加单一聚合字段 `fill`：

```rust
#[derive(Archive, RkyvSerialize, RkyvDeserialize, Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct ImageFillConfig {
    pub method: ImageFillMethod,
    pub origin: u8,
    pub amount: f32,
    pub clockwise: bool,
}

impl ImageFillConfig {
    pub const DEFAULT: Self = Self {
        method: ImageFillMethod::Radial360,
        origin: 0, // Radial360Origin::Bottom
        amount: 1.0,
        clockwise: true,
    };

    #[inline]
    pub fn is_default(&self) -> bool {
        self.method == Self::DEFAULT.method
            && self.origin == Self::DEFAULT.origin
            && self.amount.to_bits() == Self::DEFAULT.amount.to_bits()
            && self.clockwise == Self::DEFAULT.clockwise
    }

    #[inline]
    pub const fn normalized(self) -> Self {
        Self {
            method: self.method,
            origin: self.method.sanitize_origin(self.origin),
            amount: normalize_fill_amount(self.amount), // NaN / <=0 / -0.0 -> +0.0; >=1.0 -> 1.0
            clockwise: self.clockwise,
        }
    }

    #[inline]
    pub fn build_geometry(self) -> ImageFillGeometry {
        build_image_fill(self.method, self.origin, self.amount, self.clockwise)
    }
}

// crates/me-scene/src/canvas.rs — UiImage 尾部增量字段：
// #[serde(default, skip_serializing_if = "me_base::ImageFillConfig::is_default")]
// pub fill: me_base::ImageFillConfig,
```

1. **既有场景保存 `0` 新增字段行**：所有 `Simple`、`Sliced`、`Tiled` 节点（及保持默认值的 `Filled` 节点）满足 `ImageFillConfig::is_default(&image.fill) == true`，`save_scene_ron` 完全省略 `fill` 键；历史 `.mscene.ron` 与 `.prefab.ron` 缺失 `fill`（或仅写出部分子字段如 `fill: (amount: 0.25)`）时，由双层 `#[serde(default)]` 无损回填 `ImageFillConfig::DEFAULT` 并经 `upgrade_scene`、`scene_for_save`、`spawn_record` 三级关卡幂等执行 `normalized()` 消毒。
2. **参数化 `.mscene.bin` 升版 `N -> N + 1`**：设合入前主线 `SCENE_SCHEMA_VERSION` 为 `N`（当前仓库基线 `N = 19`，魔数 `b"MSCENE19"`），合入时递增为 `N + 1`（如 `20`，魔数 `b"MSCENE20"`）：新增独立文件 `crates/me-scene/src/format/legacy/v{N}.rs`（复用既有冻结 `ImageV4` 与 `DrawModeV4`，`<= 125` 行）及 `crates/me-scene/src/format/image_fill.rs`（`<= 30` 行），在 `From<ImageV3>` 与 `From<ImageV4>` 补填 `fill: ImageFillConfig::DEFAULT`，确保 `v2..v{N}` 全部历史 `.mscene.bin` 无损加载。

### 3.2 QuickJS 脚本 API、`AnimationClip2D` 轨道与同帧零延迟时序

1. **零 `serde_json` QuickJS 接口（`crates/me-script/src/image_fill.rs` + `sdk_behavior.d.ts`）**：
   全局 `ME.*`（必传 `target`）与组件 `ctx.*`（可省略 `target` 默认作用于 `ctx.entity`）同步新增 4 个方法：
   - `getImageFill(target?: EntityId | null): ScriptImageFill | null`（返回冻结 `{ drawMode, method, origin, amount, clockwise }`）；
   - `getImageFillAmount(target?: EntityId | null): number | null`（零对象分配标量快读）；
   - `setImageFillAmount([target,] amount: number): void`（有限数值钳制至 `[+0.0, 1.0]`，`NaN/±Inf` 抛 `RangeError`，不隐式篡改 `drawMode`）；
   - `setImageFill([target,] patch: ScriptImageFillPatch): void`（合并子集字段后统一执行 `fill.normalized()`，如切至 `"Horizontal"` 自动将旧 `origin = 3` 钳制为 `1`；同值写入不触发 `Mut<UiImage>`，保持 `Changed<UiImage>` 为 `0`）。
   - **同帧零延迟保证**：`onCanvasClick`、`onFixedUpdate` 与 `onUpdate` 提交 `StagedOp::ImageFill` 后，当帧末尾 `CanvasRuntime::draw_commands(&app.world)` 直接读取最新 `UiImage.fill`，**`0` 帧延迟**更新屏幕像素。
2. **`AnimationClip2D` 连续标量轨道（`TrackProperty2D::ImageFillAmount`）**：
   - `me_anim::anim2d::TrackKind2D` 新增 `ImageFillAmount { interpolation: CurveInterpMode, keys: Vec<Key2D<f32>> }`（有效关键帧值域 `[0.0, 1.0]`，既有 `.anim2d.ron` 100% 兼容）；`AnimationChannel2D` 支持基线捕获并在 `AnimationRuntime2D::stop` 时精确还原初始 `fill.amount`；离散字段（`draw_mode, method, origin, clockwise`）不设插值轨道，统一由脚本控制。

### 3.3 Inspector 动态显隐、单事务滑条合并、Prefab 覆盖与 `Play/Stop` 契约

1. **模块拆分与高水位文件零净增门禁**：新建 `crates/me-editor/src/inspector_image_fill.rs`（`<= 180` 行）与 `inspector_image_fill_actions.rs`（`<= 220` 行）；2D 世界 `SpriteRenderer` 的 `"SpriteDrawModePickBtn"` 保持 3 项不变，Canvas `UiImage` 的 `"UiImgDrawModePickBtn"` 独立扩展为 4 项（`Simple / Sliced / Tiled / Filled`）。仓库高水位文件 `transaction.rs`（`803` 行）与 `scene_ops.rs`（`803` 行）保持 **`0` 行净增**（复用既有 `CanvasComponentEdit::Image(Option<UiImage>)` 整组件交换事务，仅在 `canvas_transaction.rs` 单行接入 `UiImage::normalized`）。
2. **`Fold_UiImage` 动态显隐规则**：
   - `Fill Method`、`Fill Origin`、`Fill Amount`（滑条 + 数值框，面板 `< 260 px` 自动折双行防重叠）仅在 `Filled` 模式显示；
   - `Clockwise` 仅在 `Filled` 且 `method` 为 `Radial90 / Radial180 / Radial360` 时显示（切至条形隐藏期间保留原布尔值不丢失）；
   - `Corner Radius` 仅在 `Simple` 模式显示；`Preserve Aspect` 在绑定有效源图且模式为 `Simple` 或 `Filled` 时显示。
3. **滑条拖拽单事务合并、Prefab 四子键覆盖与 `Play/Stop` 回滚**：
   - 拖动 `Fill Amount` 滑条期间实时预览、`TransactionLog` 入栈数为 `0`；松手时先还原 `before` 再提交**唯一 `1` 笔** `CommittedTransaction`（按 `Esc`／失焦／切选中项立即取消还原，`0` 脏标）；
   - Prefab 覆盖白名单注册 4 个正交子字段键 `"ui_image.fill.{method, origin, amount, clockwise}"`，支持实例覆盖初始 `amount` 的同时自动继承源模板 `method` 变更，并支持单字段与整组件还原；
   - `Enter Play -> 运行态脚本/动画改 fill -> Stop` 从 `EditWorldBackup` 逐位恢复作者态 `UiImage.fill`、Prefab 覆盖集、`scene_dirty` 与 `Undo/Redo` 历史栈。

---

## 4. 免版权夹具、几何图例、可证伪像素真值表及双端无头验收规程

### 4.1 原创确定性夹具资产（`assets/canvas-image-fill/`）

全部夹具资产由确定性程序生成，零外部版权依赖，配齐 `schema_version: 2` 且采用 16 字节双括号元组 `guid: ((b0, ..., b15))` 的 `.meta` 侧车：

| 工程相对路径 | `importer` | 固定 `AssetGuid` | 规格与可证伪职责 |
| :--- | :---: | :--- | :--- |
| `assets/canvas-image-fill/textures/quad_gauge.png` (+ `.meta`) | `Sprite` | `((16, 65, 110, 118, 97, 115, 68, 1, 128, 102, 105, 108, 108, 0, 0, 1))` | `64×64` `Linear` 滤波四象限纯色图（左上红 `#EF4444 [239,68,68,255]`、右上绿 `#22C55E [34,197,94,255]`、右下蓝 `#3B82F6 [59,130,246,255]`、左下黄 `#EAB308 [234,179,8,255]`）：含 `slice_id = 1`（整图 `[0, 0, 64, 64]`）与 `slice_id = 2`（偏置框 `[8, 8, 32, 32]` + 非对称九宫 `border = (20, 4, 4, 20)`）。 |
| `assets/canvas-image-fill/textures/neighbor_magenta.png` (+ `.meta`) | `Sprite` | `((32, 65, 110, 118, 97, 115, 68, 2, 128, 102, 105, 108, 108, 0, 0, 2))` | `64×64` 纯洋红 `#FF00FF [255, 0, 255, 255]` 紧邻干扰纹理，图集打包后紧贴夹在 `slice_id = 1` 与 `slice_id = 2` 之间检验零溢色。 |
| `assets/canvas-image-fill/fill_test.spriteatlas.ron` (+ `.meta`) | `SpriteAtlas` | `((48, 65, 110, 118, 97, 115, 68, 3, 128, 102, 105, 108, 108, 0, 0, 3))` | 初始 `padding_px: 2, max_page_size: 2048`（页尺寸 `[172, 68]`），支持副本改 `padding_px: 8`（`[208, 80]`）重排与删 `page-00.mcook` 触发 `SourceFallback`。 |
| `assets/canvas-image-fill/scenes/canvas_image_fill_matrix.mscene.ron` (+ `.meta`) | `Scene` | `((64, 65, 110, 118, 97, 115, 68, 4, 128, 102, 105, 108, 108, 0, 0, 4))` | `1280×720` 正交参考分辨率验收矩阵（清屏背景 `#111827 [17, 24, 39, 255]`，底层穿透按钮色 `#283750 [40, 55, 80, 255]`），同屏覆盖全部 17 组视觉与交互单元。 |
| `assets/canvas-image-fill/repros/fill_click_events.ron` (+ `.meta`) | `Raw` | `((80, 65, 110, 118, 97, 115, 68, 5, 128, 102, 105, 108, 108, 0, 0, 5))` | 双端共享 10 步指针点击脚本（`F1..F5` 测 `0%` 全空按钮中心与四角，`F6..F7` 测遮罩穿透，`F8` 测遮罩空扇区阻挡，`F9..F10` 测旧 `Simple/Sliced` 按钮回归）。 |

### 4.2 几何图例与 `240 × 80` 非正方形对角线证伪图

```text
  【quad_gauge 四象限与条形推进】                       【240 × 80 (3:1) Radial90 TopLeft CW 50% 对角证伪】
             Vert Top=1 (v: 0 ──► α)
      (0,0) ─────────(0.5,0)───────── (1,0)            (0,0) ═══════════════════════════════════════ (240,0)
        ┌───────────────┼───────────────┐                │ ╲ ╲___ 正确 [0,1]^2 映射对角线: y = x / 3    │
  Horiz │  Q_TL 红      │  Q_TR 绿      │ Horiz          │  ╲    ╲___         ● A=(132,38) ──► 绿可见!  │
  Left=0│  #EF4444      │  #22C55E      │ Right=1        │   ╲ 错误   ╲___ (120,40)                     │ 80px
  0──►α ├───────────────┼───────────────┤ 1-α◄──1        │    ╲ 物理45°    ╲___                         │
        │  Q_BL 黄      │  Q_BR 蓝      │                │     ╲ y = x         ╲___                     │
        │  #EAB308      │  #3B82F6      │                │      ╲  ○ B=(108,42)    ╲___                 │
        └───────────────┼───────────────┘                └───────╲──(正确=#111827背景; 错=黄!)─────────╲(240,80)
      (0,1) ─────────(0.5,1)───────── (1,1)            (0,80)  (80,80)
             Vert Bottom=0 (v: 1 ──► 1-α)
```

### 4.3 场景面板排布、可失败像素断言（容差 `±2/255`）与 10 步点击真值表

`canvas_image_fill_matrix.mscene.ron` 所有节点均采用左上锚点／枢轴 `(0.0, 1.0)`，单点像素断言判据为 $\max_{c \in \{R,G,B,A\}} |\text{Actual}_c(px, py) - \text{Expected}_c| \le 2$：

| 面板名称与屏幕像素框 `[x0, y0, x1, y1]` | 模式与 `fill` 配置 | 关键采样点 `(px, py)` 与期望 `RGBA8` | 可证伪覆盖目标 |
| :--- | :--- | :--- | :--- |
| **`P01_Rad360_000`** `[24, 24, 152, 152]` | `Filled` · `(Radial360, 2[Top], 0.00, true)` | `(88,88)`, `(56,56)`, `(120,56)` 全为背景 `[17, 24, 39, 255]` | **`0%` 全空短路**（证伪微三角形残留或误走 `Full`） |
| **`P02_Rad360_025_CW`** `[176, 24, 304, 152]` | `Filled` · `(Radial360, 2[Top], 0.25, true)` | `(272,56)` 绿 `[34,197,94,255]`；`(208,56)`, `(272,120)`, `(208,120)` 全为背景 `[17,24,39,255]` | **`25%` 顺时针**（证伪转向颠倒或 `origin` 错位） |
| **`P03_Rad360_050_CW`** `[328, 24, 456, 152]` | `Filled` · `(Radial360, 2[Top], 0.50, true)` | `(424,56)` 绿 `[34,197,94,255]`，`(424,120)` 蓝 `[59,130,246,255]`；左半 `(360,56/120)` 背景 | **`50%` 顺时针双象限无缝拼接** |
| **`P04_Rad360_100_CW`** `[480, 24, 608, 152]` | `Filled` · `(Radial360, 2[Top], 1.00, true)` | `(512,56)` 红、`(576,56)` 绿、`(576,120)` 蓝、`(512,120)` 黄 `[234,179,8,255]` | **`100%` 满进度单 Quad 快路径** |
| **`P05_Rad360_025_CCW`** `[632, 24, 760, 152]` | `Filled` · `(Radial360, 2[Top], 0.25, false)` | `(664,56)` 红 `[239,68,68,255]`；`(728,56)` 与 `(664,120)` 背景 `[17,24,39,255]` | **`clockwise = false` 逆时针反向扫掠** |
| **`P06_Horiz_Right_050`** `[784, 24, 912, 152]`<br/>**`P11_Horiz_Left_050`** `[552, 184, 680, 312]` | `Filled` · `(Horizontal, 1[Right] / 0[Left], 0.50)` | `P06`：`(880,56)` 绿、`(880,120)` 蓝、`(816,56)` 背景；`P11`：`(584,216)` 红、`(648,216)` 背景 | **水平正向／反向条形裁剪（原位 UV 零挤压）** |
| **`P07_Vert_Top_050`** `[936, 24, 1064, 152]`<br/>**`P12_Vert_Bottom_050`** `[704, 184, 832, 312]` | `Filled` · `(Vertical, 1[Top] / 0[Bottom], 0.50)` | `P07`：`(968,56)` 红、`(1032,56)` 绿、`(968,120)` 背景；`P12`：`(736,280)` 黄、`(736,216)` 背景 | **垂直上下起点裁剪（证伪 Top-Down `v` 轴颠倒）** |
| **`P13_Rad180_Bottom_050`** `[856, 184, 984, 312]` | `Filled` · `(Radial180, 0[Bottom], 0.50, true)` | `(888,216)` 红 `[239,68,68,255]`；`(952,216)` 背景 `[17,24,39,255]` | **`Radial180` 垂直中轴 `u = 0.5` 等半二等分** |
| **`P09_NonSq_Rad360_025`** `[24, 184, 264, 264]`（`240×80`） | `Filled` · `(Radial360, 2[Top], 0.25, true)` | `(256,220)` 绿 `[34,197,94,255]`；`(256,228)` 与 `(256,256)` 背景 `[17,24,39,255]` | **`3:1` 非方形 `Radial360` 精确停于右中点 `y=224`** |
| **`P10_NonSq_Rad90_050`** `[288, 184, 528, 264]`（`240×80`） | `Filled` · `(Radial90, 1[TopLeft], 0.50, true)` | **`(420,222)` 绿 `[34,197,94,255]`**，**`(396,226)` 背景 `[17,24,39,255]`**，`(504,252)` 蓝，`(480,256)` 背景 | **`3:1` 非方形对角线证伪**（物理 `45°` 在 `(396,226)` 会误出黄色！） |
| **`P14_SliceBorder_Filled`** `[1008, 184, 1136, 248]`（`128×64`） | `slice=2` · `Filled` · `(Horizontal, 0, 0.9375)` | **`(1096,200)` 红 `[239,68,68,255]`**，`(1116,200)` 绿，`(1132,200)` 背景 | **单点同时证伪忽略 `slice_id=2` 与误套用九宫 `border`** |
| **`P08_AtlasDiag_Bleed`** `[1088, 24, 1216, 152]` + **`P15_NeighborMagenta_Ref`** `[1088, 344, 1152, 408]` | `Filled` · `(Radial360, 2[Top], 0.375, true)` | `(1215,56)` 绿、`(1215,148)` 蓝、`(1186,120)` 蓝、`(1180,124)` 背景、`(1120,376)` 洋红 `[255,0,255,255]` | **`135°` 斜切边与右贴洋红零溢色** + **`S0..S3` 四态全屏 `max_diff <= 1`** |
| **`M01_RectMask_TopHalf`** `[24, 344, 152, 408]` → 子 `0.75 CCW`<br/>**`M02_ClipChildren_LeftHalf`** `[176, 344, 240, 472]` → 子 `0.75 CW` | `RectMask2D` / `clip_children = true` | `M01`：`(56,376)` 红、`(120,376)` 背景、掩膜外 `(56/120,440)` 背景；`M02`：`(208,440)` 黄、`(208,376)` 背景、掩膜外 `(272,376/440)` 背景 | **`RectMask2D` 与 `UiImage.clip_children` 硬裁除已扫扇区** |
| **`Btn_ZeroFill_Cooldown`** `[328, 344, 456, 472]`<br/>**`Btn_Under_PassThrough` + `Overlay_Mask_NoRaycast`** `[480, 344, 608, 472]`<br/>**`Btn_Under_Blocked` + `Overlay_Mask_Blocker`** `[632, 344, 760, 472]`<br/>**`Btn_LegacySimple`** `[784..912]` / **`Btn_LegacySliced`** `[936..1064]` | 交互叠层与旧版 `Simple` / `Sliced` 对照 | `Btn_ZeroFill` `(392,408)` 背景；`PassThrough` `(512,376)` 底色 `[40,55,80,255]` / `(576,376)` 遮罩绿；`LegacySimple` `(816,376)` 红 / `(880,440)` 蓝；`LegacySliced` `(948,360)` 红 / **`(1024,360)` 绿** | **10 步点击真值**：`F1..F5` `Btn_ZeroFill` 中心与四角连点计 `5` 次；`F6..F7` 穿透遮罩计 `2` 次；`F8` 空扇区被 `Overlay_Mask_Blocker` 拦截计 **`0`** 次；`F9..F10` 旧版 `Simple`/`Sliced` 各计 `1` 次 |

### 4.4 双端无头验收矩阵与零残留自清理 PowerShell 规程

下游实现遵循 `AGENTS.md` 批次测试规则，通过以下无窗口脚本一次性完成静态门禁、`me-base / me-gpu / me-anim / me-scene / me-script / me-ui-bridge` 单测、`S0(散图) / S1(pad=2) / S2(pad=8 重排) / S3(删页 SourceFallback)` 四态逐像素 `<= 1/255` 一致性核验、全部 `60` 个 RGBA 探针核验、10 步点击日志比对及 `me-editor --nographics --verify-canvas-image-fill` 双端同构验收，并在 `finally` 块强制销毁全部临时工程、烘焙缓存与未压缩截图（若需人工 `view_image` 抽检，必须先缩放压缩至长边 `<= 1024 px` 且体积 `<= 250 KB`）：

```powershell
#Requires -Version 7.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot  = (Resolve-Path 'G:\work\github\MEgine').Path
$RunId     = [guid]::NewGuid().ToString('N').Substring(0, 12)
$StageRoot = Join-Path ([System.IO.Path]::GetTempPath()) "mengine-image-fill-qa-$RunId"

try {
    Push-Location $RepoRoot
    New-Item -ItemType Directory -Force -Path $StageRoot | Out-Null

    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch failed" }
    npm run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-base -p me-gpu -p me-anim -p me-scene -p me-script -p me-ui-bridge
    if ($LASTEXITCODE -ne 0) { throw "unit tests failed" }
    cargo build --locked --release -p me-cli -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    $ProjDir   = Join-Path $StageRoot 'project'
    $FixtureTo = Join-Path $ProjDir 'assets/canvas-image-fill'
    New-Item -ItemType Directory -Force -Path (Split-Path $FixtureTo -Parent) | Out-Null
    Copy-Item -Recurse -Force 'assets/canvas-image-fill' $FixtureTo

    $SceneRel  = 'assets/canvas-image-fill/scenes/canvas_image_fill_matrix.mscene.ron'
    $EventsAbs = Join-Path $ProjDir 'assets/canvas-image-fill/repros/fill_click_events.ron'
    $AtlasFile = Join-Path $FixtureTo 'fill_test.spriteatlas.ron'

    # S0: 散图直采；S1: pad=2 图集 + 10 步点击；S2: pad=8 重排；S3: 删页 SourceFallback
    .\target\release\me-player.exe --project $ProjDir --scene $SceneRel --width 1280 --height 720 --frames 0 --headless-capture "$StageRoot/s0-source.png"
    .\target\release\me-cli.exe cook $ProjDir --clean
    .\target\release\me-player.exe --project $ProjDir --scene $SceneRel --width 1280 --height 720 --canvas-event-script $EventsAbs --headless-capture "$StageRoot/s1-atlas-pad2.png" | Tee-Object "$StageRoot/player.log"
    (Get-Content $AtlasFile -Raw) -replace 'max_page_size:\s*2048', 'max_page_size: 4096' -replace 'padding_px:\s*2', 'padding_px: 8' | Set-Content -NoNewline -Encoding UTF8 $AtlasFile
    .\target\release\me-cli.exe cook $ProjDir --clean
    .\target\release\me-player.exe --project $ProjDir --scene $SceneRel --width 1280 --height 720 --frames 0 --headless-capture "$StageRoot/s2-atlas-pad8.png"
    Get-ChildItem -Path (Join-Path $ProjDir 'Library/Cache/sprite-atlas/generations') -Recurse -Filter 'page-*.mcook' | Remove-Item -Force
    .\target\release\me-player.exe --project $ProjDir --scene $SceneRel --width 1280 --height 720 --frames 0 --headless-capture "$StageRoot/s3-fallback.png"

    # Editor 无头全链路验收（含滑条单事务合并、Play->Stop 回滚与双端 <= 1/255 对账）
    .\target\release\me-editor.exe --nographics --verify-canvas-image-fill "$StageRoot/editor"
    if ($LASTEXITCODE -ne 0) { throw "me-editor verification failed" }
}
finally {
    Pop-Location -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $StageRoot) {
        Remove-Item -LiteralPath $StageRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```
