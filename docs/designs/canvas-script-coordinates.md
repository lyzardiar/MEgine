# Canvas 脚本坐标转换

## 1. 范围与 Unity 对照

本轮交付运行时只读 API 规格。接口将运行视图中的屏幕点转换到目标 `RectTransform` 的连续局部坐标，并可独立判断该点是否落在几何矩形内。覆盖 Overlay、Screen Space Camera 和 World Space。Inspector、输入事件分发、像素对齐和序列化沿用现行规则。

Unity `ScreenPointToLocalPointInRectangle` 的成功值表示命中矩形所在平面，矩形外点仍可返回局部点。`RectangleContainsScreenPoint` 独立判断屏幕点是否落入矩形。Unity 要求 Overlay 传 `null` 相机，其他模式传对应相机。MEgine 从目标 Canvas 的运行视图解析相机，调用方只传目标和屏幕点。[Unity 平面转换](https://docs.unity3d.com/2022.3/Documentation/ScriptReference/RectTransformUtility.ScreenPointToLocalPointInRectangle.html) · [Unity 矩形判定](https://docs.unity3d.com/2022.3/Documentation/ScriptReference/RectTransformUtility.RectangleContainsScreenPoint.html)

## 2. 脚本接口

加入 `ScriptHostApi`，在有效脚本回调中的 `ME` 和 `ctx` 上使用相同签名。

```ts
screenPointToLocalPointInRectangle(target: EntityId, screenPoint: readonly [number, number]): readonly [number, number] | null;
rectangleContainsScreenPoint(target: EntityId, screenPoint: readonly [number, number]): boolean;
```

- `target` 使用当前 ECS 世界中的完整 `EntityId`（含代次），必须显式传入。`null`、省略、非实体句柄、陈旧句柄、无 `RectTransform` 或当前快照无目标几何时，前者返回 `null`，后者返回 `false`。屏幕点必须是恰好两个有限数值的数组。非数值、缺项、额外项、`NaN`、无穷或转换后不可表示的值按同样结果处理。参数失败不抛异常、不记录逐次告警、不影响同一回调中已排队的写入。回调作用域及令牌检查沿用现有宿主规则。
- `screenPoint` 使用当前 Game 运行视图所在宿主客户区的物理像素，左上原点、X 向右、Y 向下。允许分数和负数。它包含 Game 视口在宿主中的偏移。原生指针可直接使用相同坐标系。Web 的 CSS 点须由宿主按画布客户矩形与实际 backing 尺寸换算后再传入。API 自身不乘 DPR，也不读取全局桌面或 DOM 坐标。
- 返回值使用 Canvas 布局单位，原点为目标 pivot，X 向右、Y 向上。根节点依照运行时布局坐标系，屏幕 Canvas 根的 `(0,0)` 为布局左下角，World 根的 `(0,0)` 为根 pivot。每次成功返回独立的坐标对。矩形范围使用解析后的 `local_rect`，沿用 `CanvasRect::contains` 的左、上包含与右、下排除规则 `minX <= x < maxX && minY < y <= maxY`，零面积恒为 `false`。边界比较不加容差。矩形外仍可得到非空局部点。
- 两个调用共享同一转换路径。后者只判断该局部点和目标矩形。视口外点照常外推。可见视口、遮挡、排序、Mask、滚动裁剪、CanvasGroup、Raycast Target 和指针捕获均不参与矩形判定。深度超出远裁面但仍在射线前向时保留交点。屏幕主表面之外的独立 RenderTexture 表面、编辑器 Scene 预览和相机覆盖参数不在本轮范围。

## 3. 几何与运行时接入

1. **布局快照**。`me-ui-bridge` 从当前运行视图已完成的 Canvas 布局发布只读快照，包含实际 `CanvasViewport`、根投影和节点的 `local_rect`、`plane_from_local` 及其有限逆矩阵。只收录当前参与布局的节点，包括没有 Graphic 的 `RectTransform`。保留锚点、pivot、滚动位移、受驱动布局和祖先旋转的最终结果。目标没有有效逆矩阵时按转换失败返回。
2. **窗口到目标**。对实际物理 slot `[sx,sy,sw,sh]` 和目标 `[tw,th]`，使用连续、无边界裁剪的 `target = ((px-sx)*tw/sw, (py-sy)*th/sh)`。空视口、无有效快照或结果非有限时失败。使用实际呈现尺寸和原点，不取整，不加半像素，不使用参考分辨率充当视口。
3. **根平面**。Overlay 用 `ScreenMap` 的实际目标矩形反解 Y 向上的根平面。Screen Space Camera 使用绑定且已呈现的活动 Camera，以及有效的 `plane_distance`（严格在相机 near 与 far 之间）。World Space 使用已绑定的活动呈现 Camera。仅当绑定为 `Unassigned` 时，World Space 沿用视图的 presented camera 回退。显式 `Missing`、未呈现、无 Camera 组件、禁用或无有效投影时失败。World 面由运行时呈现的根 `WorldTransform` 与 `1 / world_pixels_per_unit` 建立，保留三维倾斜和比例。
4. **射线与逆变换**。Camera 和 World 以 `FrameCamera.projection_rect` 的有符号原点和尺寸将目标点转为 NDC，`ndc = (2*(tx-rx)/rw-1, 1-2*(ty-ry)/rh)`。用 `inv_view_proj` 解投影 WGPU 深度 0 与 1。射线从 near 采样出发，方向为归一化后的 `farPoint - nearPoint`。以归一化平面法线 `n` 求 `d = dot(n, planeOrigin - rayStart) / dot(n, rayDir)`。矩阵、齐次除法、方向、法线、距离和输出须有限且可用。`abs(dot(n, rayDir)) <= 1e-6` 或 `d < 0` 时失败。`d = 0` 接受。`d > length` 只表示超出远面。交点转为根平面后，用 `inverse(plane_from_local)` 求目标局部坐标。
5. **脚本桥接**。`me-script` 持有只读快照数据和查询入口，`me-ui-bridge` 向其发布布局结果，沿用现有依赖方向。SDK 和 `host_api.js` 提供公共入口，QuickJS `host_api/dispatch.rs` 与 Web `host_api/web_dispatch.rs` 做等价参数解码和返回值转换。宿主快照在现有脚本快照捕获点引用已发布数据，并用脚本实体快照核对目标实体仍存在。调用不排队 `StagedOp`，不重跑布局、不派发回调。回调中的暂存写入在布局发布新快照之前不可见。首次发布前返回 `null`/`false`。resize、主表面或场景替换、视口失效时撤销旧视图快照，在对应视图下一次完整布局后恢复。一个回调里的两个读操作使用同一版本。Native 与 Web 必须用相同的查询规则和实际运行视图。

现有实现核对如下。

| 路径 | 可复用数据与接入点 |
| --- | --- |
| `crates/me-ui/src/rect_layout.rs` | `CanvasViewport::window_to_target_unbounded`、`CanvasScaleSpec`、`CanvasRect::contains`。 |
| `crates/me-ui-bridge/src/canvas.rs`、`canvas_nodes.rs`（同目录） | `prepare_root`、相机呈现与 `plane_from_local` 已具备。`window_to_local` 走 `local_at`，可使用绘制逆矩阵与 legacy 像素映射。脚本查询取 `paint_geometry` 前的布局几何。 |
| `crates/me-ui-bridge/src/canvas_projection.rs`、`crates/me-render/src/frame_camera.rs` | `ScreenMap`、射线、投影矩形与可见矩形已具备。当前 `unproject` 只保留深度布尔，无法区分 near 背向和 far 超限。脚本路径保留带符号距离或等价信息，现有绘制和输入调用行为保持原语义。 |
| `crates/me-script/src/host_api.js`、`host_api/staging.rs`、`host_api/dispatch.rs`、`host_api/web_dispatch.rs`、`sdk_behavior.d.ts`（同一 `src/`） | 现有回调作用域、只读快照、QuickJS/Web 调度和 SDK 声明。基线未暴露上述两个转换方法。 |
| `crates/me-player/src/canvas.rs`、`crates/me-web-player/src/runner/frame.rs`、`runner/hooks.rs`（Web 同一 `src/`） | 两端已有运行视图和布局入口。当前 tick 可先于布局，调用使用最近一次有效发布。Web hook 的 `offset_x/y` 为 CSS 坐标，若用于调用本 API，宿主先按实际表面比例归一到物理坐标。 |

## 4. 独立坐标真值

两档夹具用 `ConstantPixelSize`，配置 `scale_factor = 1.25`。屏幕 Canvas 的每布局单位物理窗口像素 `q = 1.25 × DPR`。表内输入一律为宿主物理坐标。所有测试固定 Canvas 模式、相机矩阵、根与子节点布局，独立计算期望，禁止用生产投影、绘制顶点、拾取结果或 API 正向变换反推期望。所有坐标误差每轴不超过 `0.0002` 布局单位，包含值和 `null` 精确匹配。边界样本用二进制可精确表示的输入，比较规则本身无容差。

| 档位 | Game 物理 slot `(x,y,w,h)` | 目标尺寸 | DPR / `q` | 相机 `projection_rect` / `visible_rect`（目标像素） |
| --- | --- | --- | --- | --- |
| A | `(24,40,800,500)` | `1000×625` | `1.25 / 1.5625` | `(125,100,625,375)` / 同值 |
| B | `(100,28,1024,640)` | `1536×960` | `1.5 / 1.875` | `(-96,120,960,600)` / `(0,120,864,600)` |

- **Overlay**。固定左下锚点，子节点 pivot 在根平面 `(100.25,70.5)`，尺寸 `(40,20)`，pivot 比例 `(.25,.75)`，局部范围 `[-10,30] × [-15,5]`。`P` 为根平面时，窗口点是 `(sx + q*P.x, sy + sh - q*P.y)`。根逻辑尺寸 A 为 `(512,320)`，B 为 `(8192/15,1024/3)`。
- **嵌套 Overlay**。父节点固定左下锚点，根平面 pivot `(160.25,110.5)`，逆时针 `90°`。取父尺寸 `(80,60)`、pivot `(0,0)`；子固定左下锚点，父局部 pivot `(30.5,20.25)`，逆时针 `-45°`，尺寸和 pivot 比例同 Overlay。子根平面 pivot 为 `(140,141)`，净旋转 `45°`。子点 `L=(u,v)` 的根平面点为 `(140+(u-v)/√2, 141+(u+v)/√2)`。
- **Screen Space Camera**。使用相机实际投影矩形，正交相机 near `1`、far `10`，Canvas `plane_distance = 4`。固定左下锚点，子 pivot `(20.25,90.5)`，尺寸和 pivot 比例同 Overlay。相机根布局尺寸 A 为 `(320,192)`，B 为 `(1024/3,640/3)`。对根平面 `P`，目标点 `T=(rx + P.x*q*tw/sw, ry + rh - P.y*q*th/sh)`，由 `S=(sx+T.x*sw/tw, sy+T.y*sh/th)` 得窗口输入。
- **World Space**。用上表相机投影矩形，透视相机在世界原点朝 `-Z`，`+Y` 朝上，垂直 FOV `90°`，宽高比 `rw/rh`，near `1`、far `10`。查询 World Canvas 根，尺寸 `(80,60)`，pivot `(0.5,0.5)`，PPU `20`，单位缩放。根世界原点 `(0.5,-0.25,-4)`，局部 X/Y 单位方向分别为 `(3/5,0,4/5)`、`(0,1,0)`。局部 `L=(u,v)` 对应世界 `(X,Y,Z)=(0.5+3u/100,-0.25+v/20,-4+u/25)`。目标点是 `(rx+rw/2+rh*X/(-2Z), ry+rh/2-rh*Y/(-2Z))`，再用上一条的 `S` 转回窗口。World 尺寸由 PPU 决定。

| 编号 | 样本 | A 窗口输入 | B 窗口输入 | 局部返回 / 矩形内 |
| --- | --- | --- | --- | --- |
| CSC-01 | Overlay 分数点，分别开启与关闭 `pixel_perfect` | `(184.546875,434.921875)` | `(292.65625,541.90625)` | `(2.5,-3.25)` / `true`，两种状态相同 |
| CSC-02 | Overlay 矩形外 | `(229.078125,434.921875)` | `(346.09375,541.90625)` | `(31,-3.25)` / `false` |
| CSC-03 | Overlay 实际 slot 左侧 | `(-6.859375,417.34375)` | `(62.96875,520.8125)` | `(-120,8)` / `false` |
| CSC-04 | Camera 子矩形内，B 落在相机投影覆盖但被实际表面裁掉的位置 | `(159.546875,283.671875)` | `(78.65625,344.40625)` | `(2.5,-3.25)` / `true` |
| CSC-05 | Camera 矩形外 | `(204.078125,283.671875)` | `(132.09375,344.40625)` | `(31,-3.25)` / `false` |
| CSC-06 | World 透视与倾斜 | `(399.657894737,274.934210526)` | `(390.210526316,314.578947368)` | `(5,2.5)` / `true` |
| CSC-07 | World 矩形外 | `(500.136363636,287.045454545)` | `(524.181818182,330.727272727)` | `(45,0)` / `false` |
| CSC-08 | 嵌套旋转 | `(250.483980419,317.477791309)` | `(371.780776503,400.973349571)` | `(4.5,-2.5)` / `true` |
| CSC-09 | 嵌套旋转，投影 AABB 内但局部矩形外 | `(277.000484714,285.437015286)` | `(403.600581656,362.524418344)` | `(31,0)` / `false` |

## 5. 验收补充

| 编号 | 操作 | 预期 |
| --- | --- | --- |
| CSC-10 | Overlay A 分别查询左 `(165.015625,429.84375)`、右 `(227.515625,429.84375)`、上 `(180.640625,422.03125)`、下 `(180.640625,453.28125)` | `(-10,0)/true`、`(30,0)/false`、`(0,5)/true`、`(0,-15)/false`。 |
| CSC-11 | 分别传 `null`、省略、陈旧 `EntityId`（同一索引新代次已复用）、无 `RectTransform` 的活实体、Canvas 之外的 `RectTransform`、非有限点和错误长度。Camera 分别改用 `Unassigned`、`Missing`、已禁用及未呈现引用。World 的显式无效绑定另行验证。将 slot 宽设为 0 或使投影矩阵不可逆。 | 所有失败样本为 `null` / `false`，不中断回调及已暂存的合法写入。World 恢复 `Unassigned` 且有有效 presented camera 时重跑 CSC-06，应恢复原结果。 |
| CSC-12 | World 根原点改为 `(0,0,-4)`，Y 轴保持 `(0,1,0)`，X 轴改为 `(δ,0,√(1-δ²))`。输入相机中心射线 A `(374,270)`、B `(356,308)`。依次置 `δ=0`、`5e-7`、`2e-6`。 | 前两项 `null` / `false`。第三项 `(0,0)` / `true`。夹具向几何层注入解析轴，避免姿态编码改变阈值样本。 |
| CSC-13 | World 根改为朝向相机的 XY 面，原点顺序设为 `(0,0,-0.5)`、`(0,0,-1)`、`(0,0,-12)`，使用 CSC-12 的中心点。 | near 之前 `null` / `false`，near 上 `(0,0)` / `true`，far 之外 `(0,0)` / `true`。 |
| CSC-14 | 用 CSC-01 目标移除 Graphic，并使祖先遮罩排除样本点，关闭 CanvasGroup 的 `blocks_raycasts`。另以同位置节点把宽度设为 0。 | 第一组坐标及矩形判定与 CSC-01 一致。零宽节点仍返回局部点，矩形判定为 `false`。 |
| CSC-15 | 首次布局前、发布 A 后、切换 B 但未发布布局、B 发布后依次检查。用脚本暂存改变布局的宿主写入，同时重复调用两个 API，随后在下一次发布后复测。 | 无快照阶段 `null` / `false`，A/B 就绪后分别命中 CSC-01。当前回调的同版本读保持一致，新发布后反映已生效写入。QuickJS 与 Web 的返回形状、矩形布尔和失败值一致。 |

实现后的后台验收使用同一组固定数值。几何层覆盖 CSC-01 至 CSC-14，不需要窗口或 GPU。两套脚本调度跑同一 JS 输入和结果断言，另外覆盖 CSC-15。Web 需经实际 Web 脚本调度执行，可用无头浏览器或等价的 WASM 测试宿主。实现任务将实际测试入口和命令登记到自己的任务记录。
