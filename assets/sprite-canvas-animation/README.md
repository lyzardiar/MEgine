# Sprite 序列帧与 Canvas 属性动画夹具

将本目录复制到临时项目的 `assets/sprite-canvas-animation/`。以 `320×180`、DPI 1、sRGB 目标和精确 `1/60 s` 固定子步运行。F0 是初始化采样，FN 完成 N 个子步。位置以 Canvas 逻辑单位、Y 轴向上表示，像素坐标以画面左上为原点。

## 场景和驱动

| `scenes/` 下的场景 | `Animations/` 下的驱动 | 固定观察点 |
| --- | --- | --- |
| `Loop.mscene.ron` | `Loop.anim2d.ron`，Loop | F0、F14、F15、F30、F45、F60、F75 |
| `Once.mscene.ron` | `Once.anim2d.ron`，Once | F60、F75 均保留末键 |
| `Animator.mscene.ron` | `Animation.controller.ron`，Idle → `Loop.anim2d.ron`，Alert → `Alert.anim2d.ron` | F29 仍为 Idle，F30 硬切到 Alert tick 0 |
| `MissingTarget.mscene.ron` | `Loop.anim2d.ron`，Slot 2 为 `Missing(9999)` | F15 的 Slot 1 出绿，场景中的 Panel 保留作者基准 |
| `Supplemental.mscene.ron` | `Supplemental.anim2d.ron` 和 `Conflict.anim2d.ron`，均为 Once | F0、F15、F30、F60 核对 ImageFrame、世界 Sprite 和文本属性、写冲突及透明命中 |

四个主场景中，播放器 `Animation` 的场景记录 ID 为 `2`。Slot 1 指向 `Sprite`（记录 ID `3`，世界中心 `(-3,1)`）。Slot 2 的有效目标是 `Overlay` 下的 `Panel`（记录 ID `11`，作者白色、透明度 1、位置 `(0,0)`）。面板为 `32×24`，使用中心锚点和 pivot，Overlay 为 `ConstantPixelSize=1`。相机位于 `(0,0,10)`，朝 `−Z`，正交半高 `4.5`，清屏黑色，世界 Sprite 取样点为 `(100,70)`。

## 源图和固定采样

`Textures/AnimationFrames.png` 是原创 `40×8` RGBA 图，五块均不透明，Nearest、PPU 8、sRGB、Multiple，`next_slice_id=24`。场景和 Clip 引用源图 GUID 和子图 ID，预览拾取器还可选择整图 `#0`。

| 子图 ID | 左上原点矩形 `(x,y,w,h)` | RGB |
| --- | --- | --- |
| 3 | `(0,0,8,8)` | `(255,0,0)` |
| 7 | `(8,0,8,8)` | `(0,255,0)` |
| 11 | `(16,0,8,8)` | `(0,0,255)` |
| 19 | `(24,0,8,8)` | `(255,255,0)` |
| 23 | `(32,0,8,8)` | `(255,0,255)` |

| 场景及帧 | tick / Sprite ID | Panel 线性 RGB / Alpha / 位置 | Panel 中心及预期 sRGB |
| --- | --- | --- | --- |
| Loop F0、F60 | 0 / 3 | `(1,0,0) / 0.25 / (0,0)` | `(160,90) → (137,0,0)` |
| Loop F14 | 14 / 3 | `(8/15,7/15,0) / 29/60 / (28,14)` | `(188,76) → (139,131,0)` |
| Loop F15、F75 | 15 / 7 | `(0.5,0.5,0) / 0.5 / (30,15)` | `(190,75) → (137,137,0)` |
| Loop F30 | 30 / 11 | `(0,1,0) / 0.75 / (60,30)` | `(220,60) → (0,225,0)` |
| Loop F45 | 45 / 19 | `(0,0.5,0.5) / 0.5 / (90,45)` | `(250,45) → (0,137,137)` |
| Once F60、F75 | 60 / 23 | `(0,0,1) / 0.25 / (120,60)` | `(280,30) → (0,0,137)` |
| Animator F29 | Idle 29 / 7 | `(1/30,29/30,0) / 11/15 / (58,29)` | `(218,61) → (43,219,0)` |
| Animator F30 | Alert 0 / 19 | `(1,1,1) / 1 / (0,0)` | `(160,90) → (255,255,255)` |
| MissingTarget F15 | 15 / 7 | `(1,1,1) / 1 / (0,0)` | `(160,90) → (255,255,255)` |

属性容差 `1e-5`，内部像素每通道容差 `±1`。Animator 的转移只有 Exit Time `0.5`，保留旧字段 `duration=0.25` 供硬切断言，Alert 只写 Slot 1。MissingTarget 在连续故障期间每个失效轨各记一次诊断。Loop F15 时点击 `(190,75)` 会切换 `ClickMarker`，取样点是 `(22,18)`，原中心 `(160,90)` 应无命中。按钮三种交互着色均为白色。

Supplemental 场景中，两个播放器的 Slot 3 都指向 `Label`（记录 ID `13`）。`Animation` 的记录 ID 为 `5`、同级索引为 `2`，`Challenger` 的记录 ID 为 `4`、同级索引为 `3`。按层级先序，`Animation` 赢得 `TextRgb`。`Challenger` 的品红写入产生冲突诊断，其 `ImageOpacity` 轨继续生效。

| 帧 | Panel 子图 / Alpha | Label RGB / Alpha | Sprite RGB / Alpha |
| --- | --- | --- | --- |
| F0 | `3 / 1` | `(1,0,0) / 1` | `(1,1,1) / 1` |
| F15 | `7 / 0.5` | `(0.5,0.5,0) / 0.75` | `(0.75,1,1) / 0.75` |
| F30 | `11 / 0` | `(0,1,0) / 0.5` | `(0.5,1,1) / 0.5` |
| F60 | `23 / 1` | `(0,0,1) / 0` | `(1,1,1) / 1` |

Supplemental 的 Panel 中心一直为 `(160,90)`。F30 该点呈黑色，点击仍应切换 `ClickMarker`。

## 重烘焙与故障输入

- `Animation.spriteatlas.ron` 的页上限为 `2048`，初始 `padding_px: 2`。目录条目收录 `Textures/` 下这五个显式切片。
- 临时副本先执行 `me-cli cook <project>` 并记录实际图集页、代际和内容矩形。只在副本改 `padding_px: 8` 后再 cook，检查代际与至少一个内容矩形变化、同一源键仍命中图集页。重取 Loop F15、F30、F60，核对上表值及 `Animations/Loop.anim2d.ron`、`scenes/Loop.mscene.ron` 的 SHA-256。
- 另建隔离副本移除已发布页，保留源图和侧车，检查原图回退且采样值不变。再用独立副本从 `Textures/AnimationFrames.png.meta` 删除 ID `7` 一行，保留 GUID、Clip、其余切片与 ID 高水位。此时 Editor 到 F15 应诊断并显示占位，Player 只请求 F0 也应在预检时非零退出。

## 历史动画

- `Legacy/Frozen.timeline.ron` 冻结了 `b128440` 的 `TimelinePlayer` 导出格式。在线性轨的 1 秒处采样，Position 为 `(1,2,3)`、Rotation 为绕 +Y 90°、Scale 为 `(2,2,2)`。
- `Legacy/HeroLocomotion.controller.ron` 冻结了 `b128440` 的旧 Animator 控制器。初始 Idle，设置 `Speed=0.2` 后转 Walk，触发 `Jump` 后转 Jump 并消耗触发器。
- 使用 Project 双击分别挂接旧文件，验证旧动画的导出往返及 Play／Stop 恢复。旧 Canvas 用 `assets/canvas-2d-mvp/` 的既有夹具。
