# 静态网格 LODGroup 计数夹具

规格见 [静态网格 LODGroup §4](../../docs/designs/static-mesh-lod-group.md#4-可执行双端真值)。两端使用同一份 `camera-script.json` 和 `assets/meshes/CubeLOD*.glb`。三个 GLB 来自同一个边长为 1 的立方体，按每面 5×2、2×2、1×1 网格剖分，分别包含 360、144、36 个显式索引。所有顶点均在直径 2 的参考球内。模型使用原有静态 GLB 导入路径和 GUID sidecar，索引指纹按导入顺序的每个小端 `u32` 计算 SHA-256。

## 回放输入

- 用夹具目录作为模型路径根。按 `group` 建立一个组及三个本地单位变换子实体，每级一个 Renderer，使用对应 GLB、稳定 ID、不透明材质及 `On` 投影模式。只启用 `main_light` 指定的主光，按给定方向的单位向量设置光照方向并使用固定 CSM。LD-04 加入脚本指定的不投影接收体。
- 按每例 `columns` 将每行解码为视图输入和预期值。每个 `frames` 元素为一个仿真帧，内部各行按给定顺序处理。LD-01 的 Editor 同一帧绘制两视图，再用反序复跑；Player 分别按两个目标的相机描述回放。各帧未指定的字段取默认值，正交前向移动的两帧连续执行。
- 相机位置为 `[0, 0, depth]`，前向为 −Z，上为 +Y。透视直接以给定 `perspective_pyy` 建立投影，正交用 `half_height`，两种投影都取当帧视口宽高。精确阈值点要求覆盖率和级别精确命中，其他点覆盖率容差为 `coverage_tolerance`。零面积帧的覆盖率与级别均为 `null`，两 Pass 均为 0。
- `level` 为预期生效级。LD-04 的窄目标仍选 LOD1，Forward 为 0，主光仍应使用 LOD1。阴影计数按发生该组提交的主光 Pass 分别对账；真实报告须明确各级联的提交，接收体和其他非组 Draw 不计入表中。

`python scripts/generate-static-mesh-lod.py` 核对 GLB、sidecar、索引指纹、相机覆盖率与计数真值。它按规格计算输入预期，实际宿主的 DrawIndexed、CSM 和冻结回放由 Release 验收取证。旧档沿用 [MSCENE41 独立对照](../static-mesh-lod-group-history/README.md)。
