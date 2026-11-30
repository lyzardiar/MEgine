# 3D 聚光灯双端测量夹具

项目清单为 `meproject.ron`，启动场景为 `scenes/Main.mscene.ron`。量测相机正交半高 4.5 m，地面世界坐标 `(x, 0, z)` 在 640×360 时映射到 `(320 + 40x, 180 + 40z)`。场景定义 20×20 m 漫反射地面、向下的 HeroSpot 和默认关闭的 ShadowBox。Editor 复制项目到运行目录，由同一场景文档生成测试状态，Player 用各状态的真实场景文件运行。

## 固定候选验收

在集成候选的干净工作树运行。需要 Python 3.11+、Pillow、已编译的 Editor 与 Player。可传入 `--build-id` 核验二进制内嵌构建标识。

```powershell
$candidate = git rev-parse HEAD
$proof = "tmp/docs-artifacts/testing-batches/spot-light-3d/$([guid]::NewGuid().ToString('N'))"
python scripts/verify-spot-light-3d.py --candidate $candidate `
  --editor G:/path/to/me-editor.exe --player G:/path/to/me-player.exe --output $proof
```

Editor 单端入口为 `me-editor --nographics --verify-spot-light-3d <运行目录>`。运行目录位于 `tmp/docs-artifacts/`。驱动保存固定二进制 SHA-256、内嵌版本与构建标识、候选提交、命令、复验场景、探针 RGB 和帧差分统计。原始日志、帧调试报告和 PNG 均在本次运行目录。

## 判据

- 基准点取 `x = 0.0 / 0.8 / 1.65 / 2.8 m`。亮度严格递减，轴心 ≥120，过渡点为锥内点的 20%–70%，锥外 RGB 各通道 ≤1。锥内两点与等强 Point 各通道差 ≤1，Point 在锥外对照点亮度 >40。
- 绕 Z 轴 35° 后，原锥外点亮度 ≥80，负侧 `x = -1.2 m` 各通道 ≤1。高度 2.5、4、7 m 的轴心亮度严格递减且最远 >10。射程 3.5 m、负射程、退化轴或禁用后的轴心各通道 ≤1。等角硬边检查 `x = 2.2 / 2.42 m`，非均匀正缩放检查原始探针。
- 透视阴影使落点亮度降到未遮挡值的 10% 以下，关闭投影后逐通道恢复到差 ≤1。160° 仍获配 1 槽。170° 继续点亮且分配 0 槽，重复渲染时每个实体仅产生 1 条 `SpotShadowAngleLimitExceeded`。禁用父节点复验 Spot、Point 和 Directional。
- 两端普通状态的采样 RGB 各通道最大差 ≤1。基准和旋转另在 640×360、1280×720 核对全帧 RGBA 各通道最大差 ≤1。
- Editor 走真实菜单与 Inspector 输入，检查角度联动同事务、Range、Undo/Redo、9 个字段的 RON/BIN 与侧车字节、Play/Stop 恢复、Scene 光锥与 Game 隔离。Inspector 布局检查为 1600×900、1024×720 和 880×640，最窄栏宽 200 px。

## 旧场景与候选接线

- `scenes/LegacySpotNamedPointV19.mscene.bin` 由提交 `dc9a434` 的 MSCENE19 写入器冻结。历史菜单实体 `SpotLight_0` 具有旧冷色点光、强度 18 和射程 18。原始归档 SHA-256 为 `624d49a56f153b59a8cf0d16f747c2e23503c24d3fe20bc098460bfafba928c0`。当前候选应解码为 Point，保留全向直接光和局部阴影槽。
- PBR 回归走 `assets/pbr-showcase/scenes/Main.mscene` 原始 3D 资产及真实项目加载路径。两端检查可渲染内容和亮度变化。
- 集成候选的 3D 直接光应遵守无方向光场景语义。Player 原生场景加载需要与 Editor 的暗室环境一致，环境光和 IBL 为 0，Bloom、SSAO 和 Fog 关闭，曝光为 0。基线 Player 的原生 RON/BIN 分支目前用默认环境，驱动会将其造成的光度或像素差异判为失败。
- Play 夹具通过真实组件生命周期注册 `assets/PlayProbe.js`，调用 `ctx.setSpotLight(entity, { innerAngleDeg, outerAngleDeg, color })` 和 `ctx.setTransform`。验收检查实际灯光和变换数据，错误的脚本接口会使 Play/Stop 工况失败。
