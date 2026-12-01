# 3D 关节四工位夹具

依据 [3D 关节技术规格 §4.1～4.3](../../docs/designs/physics-3d-joints.md)。两份 RON 使用联合 MSCENE28 对应的作者格式，包含 `fixed_joint_3d`／`hinge_joint_3d`。

- `scenes/Main.mscene.ron` 含固定悬挂、父级非均匀缩放上的恒速马达、重力限位、禁用及支点删除四个工位。D 的两个支点是显式固定刚体，传感器 `44` 是独立碰撞体。
- `scenes/BrokenRef.mscene.ron` 从相同初态出发，其中固定关节 `41 → 40` 禁用，支点 `42` 缺失，铰链 `43` 保存 `Missing(42)`。两场景配对侧车采用规格 GUID 和 `Scene` 导入器。
- `replay.json` 为双端的共享输入。步号表示已经完成的固定步数。主线采 F0／F30／F60／F120。失效分支在 F30 末按给定顺序休眠、禁用、销毁，F31 检查总数 **3**、两个旧关节句柄消失、绑定降级和下落速度。F60 统计 F31～F60 内传感器 `44` 对 `41`、`43` 各一次进入，F90 检查两箱体在地板 `45` 上落稳。上限位分支在 F0 给工位 C 启用 `+120°/s` 马达。
- `capture` 节保存表 4-2 的 14 个世界锚点、两组像素坐标、五种状态和色度谓词。`pixels` 的顺序与 `sizes` 一致，`expect` 的顺序与 `states` 一致。`background` 指对应谓词命中为零，`skip` 指表中的过渡免检。

## 后台复现

从固定候选的仓库根目录运行。捕获脚本接收已构建的 Editor／Player，先执行 Editor 八项验证入口，再从验证工程按共享矩阵生成 10 张 Player 离屏图。候选指纹、日志与 PNG 写入 `tmp/docs-artifacts/testing-batches/physics-3d-joints/<run>/`。

```powershell
python -B assets/physics-3d-joints/verify_static.py
pwsh -NoProfile -File assets/physics-3d-joints/capture.ps1 -Plan
crew-build -- pwsh -NoProfile -File assets/physics-3d-joints/capture.ps1 -Editor ./target/release/me-editor.exe -Player ./target/release/me-player.exe
```

`-Plan` 展开命令矩阵。Editor 使用 `--nographics --verify-physics-3d-joints <回执目录> --physics-3d-joints-capture`，Player 使用 `--headless-capture`。Editor 已写出回执但门禁失败时，脚本继续收集 Player 帧，随后报告失败。

## 几何复核

- **F0 锚点**。五对关节锚点均重合。B 的父级缩放使支点 `21` 位于 `(-3.5, 2.9, 0)`，并把 `[0.25, 0, 0]` 放大到 `[0.5, 0, 0]`，两侧世界锚点同为 `(-3.0, 2.9, 0)`。
- **投影坐标**。按相机四元数变换到相机空间，以 `f = H / (2 tan(25°))` 求焦距，将点投到 `(W/2 + f x/(-z), H/2 - f y/(-z))`。28 组坐标四舍五入后均与规格一致，最大分量误差为 **0.490 px**。
- **夹具色度**。原 PBR 受光与色调映射压低了目标颜色的通道差，例如 F0 红箱中心为 `(212,145,146,255)`。五个目标网格改用 Unlit 纯色，仍走普通 Game／Player 的后处理路径。支点、载体与地板保留原材质。
- **工位 A 背景几何**。用相机投影下的 25 条像素中心射线与载荷方盒求交来定点。F0 和 F120 改采各自外侧，要求其余帧 0 条射线相交。F30 和 F60 两个中段点分别在重叠区域的上部和中部，两种分辨率均应在 F30、F60 及 BrokenRef F60 命中，其他帧要求背景。位移与偏航由表 4-1 的数值回放独立断言。
- **工位 B 背景几何**。原前向点的 5×5 邻域右侧在 F60 扫到转子边缘，两种分辨率均误中 10 像素。前向点沿 X 左移 0.06 m，两种分辨率复算均为 F30 25/25，相邻姿态及 BrokenRef F60 0/25。
- **工位 D 入区时点**。箱体半高 `0.4 m`，传感器顶面 `1.1 m`。由 `y = 2.0 m` 从 F30 末释放，箱体中心降至 `1.5 m` 开始相交，简化的连续及半隐式自由落体估算落在 **F49～F50**。按 F60 累计事件验收。BrokenRef 从 F0 开始自由下落。
- **工位 D 地板和传感器重叠**。地板顶面 `0.0 m`，落稳箱体顶面 `0.8 m`，传感器底面 `0.7 m`，垂直交叠 **0.1 m**。沿竖直方向完全退出需要箱体中心 `y < 0.3 m`。F90 的数值真值保留为落稳高度 **0.40 ± 0.02 m**，传感器完全穿出需另行确认规格。

规格像素坐标、颜色谓词和定量真值均保存在共享输入中。静态门禁覆盖资产、关节配置、引用、剧本和投影输入。接入运行时后的句柄、事件、姿态以及离屏色度对账留在候选验证批次。
