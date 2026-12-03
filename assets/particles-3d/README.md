# 3D CPU 粒子双端夹具

以 `assets/particles-3d` 为项目根目录。场景位于项目的 `assets/scenes/`，使用相同 RON 源和持久实体 ID，Cook 后按相同文件名选择 `.mscene.bin`。项目默认打开 `FixedStep`。每次从全新 Play 会话起步，F0 是初始化后的空池，F1 是首个固定子步。规格见 [3D CPU 粒子 §2–3、§5](../../docs/designs/particles-3d-cpu-billboard.md)。[contract.json](contract.json) 记录预期值与列名。

| 用例 | 场景 | 稳定 ID | 固定步 |
| --- | --- | --- | --- |
| P3D-01 | `FixedStep` | 相机 1000，主计数 1010，跨轮余数 1020 | F0–F8 |
| P3D-02 | `WorldSpace` | 相机 2000，父级 2010，子发射器 2011，零 Alpha 2020，零边长 2030 | F0–F7 |
| P3D-03 | `BillboardPerspective`、`BillboardOrthographic`、`BillboardRoll` | 各场景相机 3000，远粒子 3010，近粒子 3011 | F2 |
| P3D-03 | `DepthBlend` | 相机 4000，遮挡 4010–4041，层序 4050–4102，透明网格 4110 与粒子 4111，同发射器序号 4120 | F0、F2 |

## 固定步与世界空间

- 两端使用 `dt=1/60` 秒。1010 以 Seed 7、步长为 4 的非循环窗口请求，F1 Burst 2、F3 Burst 1，连续速率 30/s，寿命 3 步，容量 2。F2 和 F3 丢弃序号 2、3，F4 先回收序号 0、1，再出生序号 4，F7 回收序号 4。1020 每轮只有一步，15/s 每步增加 `2^30`，四轮后余数归整，F4、F8 各出生一粒。
- 2011 在 F2、F4 各出生一粒。子实体局部原点为 `(0.5,−0.5,0.5)`，局部方向为 `(0.6,0.8,0)`。父级初始为单位位姿。脚本在第四次 `onFixedUpdate` 设置平移 `(−1,1,0.25)`、绕 +Z 转 90°，缩放 `(2,3,0.5)`。新粒子原点为 `(0.5,2,0.5)`，方向为 `(−2,1,0)/√5`。旧粒子继续沿出生方向运动。
- Seed 17 的 PCG 槽 3、4、5 分别插值速度 `[3,9]`、寿命 `[5/60,0.2]`、起始边长 `[0.25,0.75]`。量化后寿命分别为 8、10 步。中心为出生原点加上单位方向 × 速度 × 年龄步数 / 60。颜色与边长倍率按年龄／寿命插值场景内三键，边长再乘起始边长。逐序号比较表中四个年龄样点，绝对误差上限 `1e-5`。F4 同帧检查旧粒子年龄 2 与新粒子年龄 0。
- 2020 和 2030 在 F1–F5 各存活一粒，F6 均回收。F1 只有两个零值粒子存活，相机提交数应为 0。F2–F7 对照普通粒子的提交数，验证两个零值发射器持续跳绘。

## 像素和深度

- 共用 Game 渲染目标为 384×256，左上原点，零基整数像素坐标，采样中心加 0.5。相机位于 `(0,0,8)`，朝 −Z，近／远裁面为 0.1／32。正交半高 4，世界单位对应 32 像素。透视垂直 FOV 为 `2 atan(0.5)`，深度为 `d` 时像素比例为 `256/d`。Roll 场景的相机绕 +Z 旋转 90°，其 Right 与 Up 分别为 +Y、−X。3010 的世界中心为 `(1,0.5,0)`、边长 2，3011 为 `(−2,0,4)`、边长 1。三场景 F2 均应存活并提交 2 粒，世界中心和计数一致。近粒子在透视下比正交宽一倍。
- `Quadrants.png` 尺寸 32×16，取切片 #1 的 `(8,0,16,16)`。四象限顺序为左上红、右上绿、左下蓝、右下黄，切片外保留品红边带。三种相机均用屏幕四象限内部点核对 UV 朝向和切片。取样使用 Nearest 和 sRGB。三个附加探针检查近粒子的投影覆盖差异和 Roll 后粒子之外的背景。
- `DepthBlend` 的正交相机内，深度为 `8−z`，z 越大越近。表中层序是每个探针实际可见的写入顺序，透明网格包括在内。F2 应存活／提交 20 粒，提交数包含被深度挡住的四边形。上排验证全遮挡、前景与等深、Alpha 和 Additive 各自的半遮挡。4021 的单位方盒按 z 缩放 0.25，朝相机的表面位于 z=2，正好与 4022 共面。中排验证不同纹理的红绿远近翻转、等深层级顺序和跨混合模式排序。4071 的同级索引 14 小于 4070 的 15，用逆序 ID 区分层级排序与 ID 排序。下排验证 Alpha 后叠 Additive、同纹理 Additive 被 Alpha 隔开的三层、透明网格层位，以及 4120 内 F1 红色存量先于 F2 绿色新生。4110 更靠近相机，混合时先写入蓝色，再由 4111 红色粒子覆盖。
- `DepthBlend` 采用 Skybox 清屏，在后处理前将 `hdr_color` 清为 `(0,0,0.125,0.25)`。不透明色为 `(0,0,0.5,1)`。透明网格用 Unlit `(0,0,0.75,0.5)`。红纹理 RGBA8 为 `(255,0,0,255)`，绿纹理为 `(0,188,0,128)`。纹理按 sRGB 解码 RGB 后乘曲线 RGB，Alpha 保持线性并乘曲线 Alpha。绿纹理粒子的有效 Alpha 为 `(128/255)×0.5`。同发射器探针的红绿来自白纹理和颜色曲线，二者 Alpha 均为 0.5。
- 按规格逐层迭代，Alpha 为 `Cs×As + Cd×(1−As)`、`As + Ad×(1−As)`，Additive 为 `Cs×As + Cd`、`Ad`。例如右上半遮挡区外侧 `(352,48)` 在 F2 为 `(0,32,32,64)` 线性 RGBA8，Alpha 与 F0 清屏一致。取样点避开轮廓和象限分界。在无遮挡 Alpha 点 `(128,48)` 和 Additive 点 `(352,48)` 对比 F0／F2 的 `main_depth`，每个值保持一致。帧事件同时核对两个管线的深度写入关闭，以及透明网格 → 粒子 → 后处理的执行顺序。
- P3D-03 读取粒子阶段结束时的 `hdr_color`（RGBA16Float），读取前关 MSAA（sample count 1），固定渲染比例 1 和读回曝光 0 EV。取色点位于曝光、色调映射、SSAO 合成、Bloom、FXAA 及 2D／Canvas 合成之前，因而隔离这些输出变换。各通道 clamp 到 `[0,1]` 后量化为线性 RGBA8，采用 `floor(v×255+0.5)`。与表中预期、同适配器双端同探针均允许每通道最多 2 LSB。画面 PNG 随原始报告留存，取证报告另外保存线性附件读数与深度。

## Cook 和批次取证

用共享候选运行 Cook。下列 PowerShell 变量 `$cli`、`$player` 和 `$editor` 指向同一冻结候选的可执行文件。将项目副本及产物放进当前验收目录。

```powershell
$proof = 'tmp/docs-artifacts/subtask_d2396a5b'
New-Item -ItemType Directory -Path $proof -Force | Out-Null
Copy-Item -LiteralPath assets/particles-3d -Destination "$proof/qa-source" -Recurse
crew-build -- $cli cook "$proof/qa-source" --clean
crew-build -- $cli build "$proof/qa-source" --target windows --out "$proof/qa-package"
& $editor --nographics --project "$proof/qa-source" --verify-particles-3d "$proof/editor"
& $player --project "$proof/qa-package" --scene assets/scenes/DepthBlend.mscene.bin --width 384 --height 256 --frames 2 --headless-capture "$proof/player-depthblend-f2.png" --particles-3d-report "$proof/player-depthblend-f2.json"
```

Player 示例为 DepthBlend F2，依表替换场景和步号。冻结回执记录完整提交、二进制及输入 SHA-256、实际参数、固定步、适配器／驱动、目标格式和退出码。用帧调试或候选验收入口导出线性附件与事件，按 `scripts/verify-particles-3d-audit.py` 的输入格式整理双端实测。

P3D-06 复用功能前基线 `a5086ad4a96576643dbb2a26ce3b2b9d8c6d12e3` 中的 [2D Main](../particles-2d/scenes/Main.mscene.ron)、[2D Blend](../particles-2d/scenes/Blend.mscene.ron) 与 [3D Physics Events Layers Main](../physics-3d-events-layers/scenes/Main.mscene.ron)。场景 blob、尺寸和同步编号见 `baseline_cases`。待补功能前和候选双端二进制指纹、同适配器和配置下的 RGBA8 原始图、2D 计数和排序、以及相同的帧事件与零 3D 粒子段证据。逐场景逐步对比各端的基线与候选，像素要求零字节差异。既有见证状态见 [独立对账记录](../../docs/test-records/task_bfe7130d.md)。
