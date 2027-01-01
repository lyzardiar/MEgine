# MEngine v2 对标 Unity 6 全能力盘点与分期实施路线图

- **任务编号**：`task_39487497`
- **功能完整性基线**　`rewrite/v2@ec5653cd`。第 1–5 节是 `93dc3b4` 的历史盘点，保留原验收条件和架构约束。
- **关联首期规格**：[canvas-2d-mvp.md](canvas-2d-mvp.md)
- **验证台账基线**：[testing-batches.md](../testing-batches.md)
- **已实现能力盘点**：[implemented-capabilities.md](../implemented-capabilities.md)，含固定基线、可达入口及验收状态
- **架构门禁脚本**：[check-arch.py](../../scripts/check-arch.py)

## 功能完整性清单

第 53–70 批已接入 Hi-Z、景深、相机运动模糊、贴花、静态光照贴图、局部探针、3D GPU 粒子、多对象 Timeline 预览和地形高度编辑等能力。当前平台和资产限制见[能力表](../implemented-capabilities.md)，实测范围见[批次台账](../testing-batches.md#production)。以下只跟踪后续缺口。

### A 批 · 补齐常用功能

本批由 `hub_32826711_ca` 跟踪。状态按[定向验证记录](../testing-batches.md#completeness-a)填写。场景格式升至 `v103`，旧场景通过编辑器导入层升级。设备、浏览器、完整视觉与性能验收单独记录。

| 编号 | 功能与验收范围 | 状态 |
|---|---|---|
| A1 | 时间缩放、暂停和脚本访问 | 固定步暂停和恢复通过 |
| A2 | 一次与循环定时器、协程、等待与取消 | 原生与 JS 定时、取消和回滚通过 |
| A3 | 刚体力与冲量、速度、重力、2D 查询和碰撞／触发回调 | 刚体联动、事件顺序、非法写入回滚与 Android 宿主首帧射线通过 |
| A4 | 鼠标、触点、手势、手柄轴、动作绑定和震动 | 脚本和动作测试通过，设备待测 |
| A5 | 静摩擦与材质合成 | 接触求解、材质覆盖与撤销通过 |
| A6 | Canvas SafeArea 和 Tooltip 的编辑、归档与运行 | 布局、悬停、归档、预览参数和 Web 安全区交叠计算通过，设备与浏览器待测 |
| A7 | Mixer 高通、带通、均衡器、侧链闪避 | 原生处理、Web 滤波参数、Windows v1–v6 打包和跨端预检通过。侧链仅原生，听感待测 |
| A8 | Android 应用私有存档，重建脚本会话后恢复键值和槽位 | 宿主重建通过，设备冷启动待测 |
| A9 | Android 权限清单与运行时请求 | 清单生成与脚本授权请求通过，系统弹框待测 |
| A10 | 帧率和垂直同步的项目配置与脚本接口 | 桌面和 Android 配置与脚本通过，帧率待测 |
| A11 | 文件日志、轮转与导出 | UTF-8、轮转和导出通过，设备待测 |
| A12 | Web 目录包与单文件包可按需锁定方向 | 两种包的模拟宿主测试通过，浏览器待测 |
| A13 | Android 中文字体发现与字形检查 | 宿主字形与替代字体测试通过，厂商 ROM 待测 |
| A14 | Project 全部重导入、标签、类型与标签组合筛选 | 组合查询、标签持久化、重导入和 GUID 保护通过 |
| A15 | Console 正则和来源筛选、Player 日志与导出 | 筛选导出、文件跟读与 ADB 解析通过，设备连读待测 |
| A16 | Scene 多选旋转和缩放、吸附配置、顶点吸附与脚本 Gizmo | 多选变换与撤销、吸附和脚本绘制命令通过 |
| A17 | Tile Palette 填充、旋转翻转、多格印章和随机笔刷 | 跨块填充、取样变换、随机笔刷和撤销通过 |
| A18 | 停止 Play 时可选择保留编辑 | 可保留的属性、临时组件过滤与单次撤销通过 |
| A19 | 全局快捷键管理与统一搜索 | 重绑、按键冲突处理、跨来源搜索与跳转通过 |
| A20 | 3D 灯光与贴花的接收层掩码 | 灯光过滤、阴影和着色器通过，设备画质待测 |
| A21 | 等距和六边形 Tilemap 分块缓存与交错排序 | 跨块排序、两种网格的离屏绘制与缓存复用通过 |
| A22 | 人群避让优先级与邻居、预测参数 | 避让、脚本提交与回滚通过 |

### B 批 · 编辑器与通用运行时优先

`hub_32826711_editor_runtime` 以 `rewrite/v2@a01bf891` 及 A 批工作区为基础。优先补齐桌面编辑、Play 和独立 Player 的同一工作流。验收按[能力边界](../implemented-capabilities.md#editor-runtime-b)与[定向验证](../testing-batches.md#editor-runtime-b)分别记录。Web、Android、iOS、模拟器和真机另排。

| 分组 | 已接入的桌面能力 | 仍需补齐 |
|---|---|---|
| B3 工程设置 | Player 窗口、分辨率、帧率、垂直同步、应用标识、版本、图标，以及 **Splash 启动图配置**（`ProjectPlayerSettings.splash` 开关、Logo GUID、背景色、持续与淡出时长，桌面 Player 窗口态呈现并支持跳过、CLI 打包校验）。2D 与 3D 独立的 32 层碰撞矩阵。按脚本 GUID 设置工程默认执行顺序并支持 **6 阶段生命周期独立排序**（`Awake`/`OnEnable`/`Start`/`FixedUpdate`/`Update`/`LateUpdate`，组件非零优先级仍可覆盖）。多档画质配置（`ProjectSettings/QualitySettings.ron`）支持编辑器编辑／保存、**按平台画质覆盖**（`Desktop`/`Web`/`Android`/`iOS`）与 `TransparencyMode`（`SortedAlpha`/`WeightedBlendedOit`）、桌面 Player 启动按平台解析应用、Windows 打包校验与脚本 `ctx.quality` 运行时切换。 | 无（B 批桌面项已全齐）。 |
| B3 资产管线 | 纹理 Inspector、颜色空间、法线、尺寸、Mip、桌面压缩或 RGBA8、RawImage 采样，以及通用采样器 Wrap U/V（Repeat／Clamp／Mirror）与各向异性过滤（Auto／1x–16x）元数据与 `me-gpu` 采样器缓存。**网格平台压缩**（`.meta` `MeshImportSettings` 的 `Off`/`Low`/`Medium`/`High` 及 Desktop/Web/Android/iOS 平台覆盖、纯 Rust `MEQM01` 12–18 B/顶点量化编码＋切线手性位集＋`u16` 索引、`me-cli cook` 含外部 `.bin` `.gltf` 与 Web `MECOOK2R` 透传、Model Import Inspector 实时保存且保留 GUID）。自动切片、**多轮廓与手工 Polygon Collider2D 编辑**（Alpha 自动提取支持多连通岛屿、对角像素分离与 RDP 简化至 `≤64` 顶点并自动归并 `Polygon`/`MultiPolygon`，Scene 与 Inspector 支持多路径切换、增删路径与手工逐点删除／插点／拖拽撤销）。`.mepackage` 预览、导入与导出支持静态依赖，含脚本模块、Sprite 法线图与 Sprite Atlas 目录成员。 | 动态运行时拼接的资产引用需手动选入（属静态分析固有边界）。 |
| B3 Inspector 与历史 | 脚本字段分组（支持最多 3 级 `"/"` 嵌套分组折叠）、范围、提示、只读，以及 `PropertyDrawer` 元数据（`header`、`space`、`slider` + `step` 轨道拖拽与步进、`multiline` `Shift+Enter` 多行文本与 IME 预编辑、`options` 下拉选择与合法域校验）。多选可改共同脚本字段、渲染属性及部分粒子、贴花、LOD 与 Tilemap 参数。**跨资产统一批量历史与持久历史**：场景事务、单资产 F2 改名／移动（`ProjectMove`）、多文件批量改名／复制／删除（`ProjectBatch`）、材质保存（`MaterialEdit`）与 `.meta` 网格导入修改（`AssetMetaEdit`）统一汇聚至同一 `TransactionLog` 时间轴（含 Undo History 分类徽章、外部磁盘篡改拦截与复制撤销确认）；支持按场景将有界历史（最多 64 条 / 2 MiB，BLAKE3 路径哈希＋防穿越／符号链接校验）原子持久化至 `Library/EditorHistory/` 并在重开场景时按需恢复。嵌套 Prefab 预览与整实例 Apply。 | 深层独立 struct 场景值类型归入 C 批扩展。 |
| B3 动画与材质 | 2D、3D 曲线逐轴编辑与裁剪显示。3D 位移和缩放支持逐键插值、入出切线与可视手柄，支持框选、成组平移、删除与撤销。2D 曲线支持逐键插值（Inherit／Smooth／Linear／Constant）、单位/秒 Hermite 入出切线、展开曲线行与可视切线手柄拖拽、`MEBIN02` 兼容回读 `MEBIN01`；动画剪辑新增覆盖 10 大组件（Transform、RectTransform、MeshRenderer、Point/Directional/SpotLight、Light2D、Camera3D、AudioSource、PostProcessVolume3D）的 24 项通用属性曲线（含 `+ Track` 分类子菜单、隔离预览、跨帧／BlendTree 混合与无损基线恢复）。材质图增加 UV 变换、标量运算、噪声、Fresnel、渲染状态配置（`BlendMode`、`CullMode`、`DepthWrite`、`AlphaCutoff`）与前向管线变体／遮挡联动，以及 `v3` `CustomFunction` 自定义 WGSL 节点和独立 `.mgraph.ron` `SubGraph` 子图资产。 | 无（B 批桌面项已全齐；Blend Shape、Humanoid 重定向与可保存多轨 Timeline 归入 C 批）。 |
| B3 生产工具 | 导航区域编辑和成本、多 Agent 导航类型（`ProjectSettings/NavigationSettings.ron` + `NavMeshAgentType` 按类型独立多 Surface 共存、烘焙、动态切割与脚本 `agentTypeId` 寻路）、String Table CSV、XLIFF 1.2 纯文本与 CLDR 基数复数形式、`.locassets.ron` 本地化资产表、Profiler 工作线程时间轴、QuickJS 内存指标与 **Player 远程 Profiler 采样**（`me-base` `rkyv` 二进制帧协议 + `me-player --profiler-listen <addr>` 非阻塞服务端 + Editor Profiler 可编辑目标地址、实时挂接／冻结检视与断线自动回退本地）、Mixer 总线改派、效果排序与 v8 推子前后并行 Send/Return 路由。 | 无（B 批桌面项已全齐）。 |
| B2 脚本与场景 | 实体创建、克隆、挂接、**18 类受控组件增删与 `hasComponent` 查询**（含 `cloneEntity` 继承与祖先待销毁解析、Wasm 只读对等）、按标签查询、常用原生组件封装、**原生非阻塞 HTTP／HTTPS 与 WebSocket 客户端（`MENet.http`／`MENet.websocket`）**（复用已锁 `ureq 3` + `rustls` + RFC 6455，主线程零阻塞、调试只读／热重载／`editor-extensions` 沙箱隔离）。多场景叠加，可按唯一名称或路径卸载。 | 无（B 批桌面项已全齐）。 |
| B2 音频 | 3D Voice、音高、淡变、定位、DSP 参数、多普勒、单射线遮挡与 3D `AudioReverbZone` 混响区（多预设、内外半径衰减与优先级混合）。原生支持 MP3、FLAC 和 ADTS AAC-LC。 | 更多容器与编码组合、设备听感。 |
| B2 运动与界面 | 2D／3D 固定、铰链、Distance、Spring、Prismatic 与 6-DOF `ConfigurableJoint3D`（逐轴 Locked／Limited／Free、线性／角度限位、双轴正交局部坐标系、PD 弹簧驱动、阻尼柔度、反应力／力矩遥测及 `break_force`/`break_torque` 断裂与恢复），完整 2D／3D 扩展关节脚本读写接口（含场景归属与跨世界校验）、场景 `v107`（`MSCEN107`）归档与 `v106` 历史冻结、事务撤销、Prefab 覆盖、Hierarchy 搜索、Inspector 与 Scene Gizmo；3D 动画子状态机（`SubStateMachine3D`，支持多层嵌套组、祖先作用域 `AnyState`、`GroupEntry`、`ViaExit`、跨层延迟触发器、基础层与 `layers_3d` 独立编辑及 `getAnimatorState3D` 路径查询）；3D 持久化多骨约束栈（`TwoBoneIk`、`Aim`、`Parent`、`Rotation`、`Position`）与基于 3D 物理射线的脚部接地 IK（骨盆下沉、斜坡法线贴合、倾角限幅、时间平滑、世界空间射线与 Play 态命中 Gizmo 及 `setFootIkWeight3D`/`setRigConstraintWeight3D`）；四种布局的 Tilemap 寻路、3D 导航区域掩码和代价、2D 自由笛卡尔混合树。富文本支持下划线、删除线、词距和段距；新增纯 Rust **MTSDF 高清字体渲染**（`ttf-parser` 轮廓抽取 + Chlumský RGB 边染色与 A 通道真 SDF、字号无关字形缓存、可变字体 `wght` 轴、单 Pass 描边／软阴影 `QuadMaterial::SDF_GLYPH` 跳过离屏 `EffectHost`、Overlay／ScreenSpaceCamera／3D `WorldSpace` 投影清晰文字、`UiText.render_mode`/`sdf_dilation`/`sdf_softness` 与 `UiShadow.softness` 持久化及 Font Importer SDF 参数）。 | 无（B 批桌面项已全齐）。 |
| B1 跨平台与交付 | 桌面 Player 与 Editor 支持**多 2D GPU 粒子发射器并发模拟**（`ParticleSimulationBackend2D::{Cpu, Auto, Gpu}` 持久化、共享 `ParticleGpuSession` 最多 256 路发射器、单发射器容量升至 16,384、支持非序列帧单贴图 Unlit 精灵、层级序合批与逐发射器 CPU 隔离回退；Player 支持 `--particle-2d-gpu auto`、多参数或逗号分隔 ID 列表）与按平台画质覆盖。 | Web、Android 的切场、预读、本地化与手柄，Web 动态 Prefab、对象池、Ogg 流式、Voice 和侧链，Android AAB、iOS 与真机回归后排。崩溃诊断另排。 |
| B4 渲染 | 沿用前期已验收的画面能力；新增 `ColorGradingSettings`、`VignetteSettings`、`PostProcessVolume3D`（`v105`）、`LOD Cross-Fade` 4×4 Bayer 抖动过渡；场景 `v108` 新增多通道 3D 贴花、实时反射探针、2D 四光型与几何软阴影；场景 `v109`（`MSCEN109`）补齐 B4 全部桌面收尾能力：**程序化物理天空大气散射**（Rayleigh + Henyey-Greenstein Mie + 太阳盘 + 地景渐变）、**`WaterSurface3D` 基础水面**（Gerstner 顶点波纹、Beer-Lambert 深度吸收、深度防渗色折射、海岸泡沫、Fresnel 反射与太阳 GGX 高光，GLES 硬件只读深度测试）、**`FoliageSway3D` 与 `InstancedFoliage3D` 植被风动**（前向与阴影通道同步顶点摆动，最多 4,096 实例化叶片／植株并自动失效阴影缓存）、**半透明质量升级**（相机深度后向前确定性排序＋可选 McGuire-Bavoil `WeightedBlendedOit` 双目标无关透明，兼容自定义着色器与 MSAA 4x 自动降采样匹配）、**DoF 与相机运动模糊提质**（半分辨率 5×5 近景 CoC 膨胀＋FOV 光学缩放＋近远分离 Karis 抗闪烁；运动模糊 McGuire 软深度加权＋IGN 抖动消重影）、**自定义 Render Pass 注入点**（`CustomRenderPassRegistry` 覆盖 `BeforeOpaque`／`AfterOpaque`／`BeforeTransparent`／`AfterTransparent`／`BeforePostProcess`／`AfterPostProcess` 六锚点，调试视图与探针捕获自动隔离），以及 **`SpriteShape2D` 路径复核闭环**（开放轮廓 `is_closed: false` 支持 2–64 点、`Square`/`Bevel` 端帽与自动同步 `Edge`/`Polygon` 物理碰撞体）。 | 无（B 批桌面渲染项已全齐；分簇光照、TAA/超分、SSR/体积雾与高级 PBR 归入 C 批）。 |

### C 批 · 大型子系统

- **内容生产**　C 批内容生产已全线收官。已落地 **Wave 10（`v111`）**：**OBJ（含 MTL）与 FBX（二进制 7100–7700 + ASCII）原生导入**（复用已锁 `flate2` 零新增外部依赖，支持多材质分组、`.mtl` 路径防穿越、骨架 Cluster 逆绑定矩阵与动画曲线，打通 `MEQM01` 压缩、Editor 拖拽／预览／Inspector 与 `me-cli cook`）、**Blend Shape 形态键动画**（glTF `morph_targets`/`MorphTargetWeights` 解析、`MorphWeightTrack`/`MorphTargets3D`、`GpuDrawObject` 顶点存储缓冲前向与阴影同步变形、GLES 3.1 兼容与 Inspector 滑块撤销）、**Humanoid 骨骼重定向**（22 骨标准 `HumanoidBone`/`HumanoidAvatar::auto_map`、模型空间增量旋转与骨盆高度比缩放、`retarget_pose`/`retarget_clip`、`HumanoidAvatar3D` 组件与编辑器自动映射），以及**可保存多轨 `.mtimeline.ron` 资产与运行时 `TimelineDirector`**（`ImporterKind::Timeline`、`TimelineAsset` RON + `METMLN01` 二进制、七类轨道、脚本控制及 Editor／Player 同步回放）。已落地 **Wave 11（`v112`）**：**运行时 `Terrain3D`**（四叉树 Chunk LOD＋裙边防裂缝、视锥剔除与全地形阴影、4 层 Splat 纹理 PBR 混合、零存储缓冲 `R32Float` 高度图与 `Rgba8Unorm` 混合图实时就地更新、实时 3D 视口高度／Splat／植被笔刷与单步撤销、`rapier3d::HeightField` 自动同步碰撞体及 `sampleTerrainHeight`/`sampleTerrainNormal` 脚本接口），以及**通用 UV2 展开与多反弹间接光烘焙器**（纯 Rust 平面角度聚类 UV2 拆图＋无重叠正交投影＋天际线多片图集打包＋缝合顶点分裂、32 B 扁平三角形 BVH、直接光＋天空可见性＋N 次反弹半球间接 GI、`IndirectOnly`/`FullBaked` 双模式、3×3 边缘保持降噪与边缘膨胀、`MELM01` 侧车、`MegaBuffer` 独立 UV2 顶点流、`@binding(19)` `Rgba16Float` 光贴图数组、Lighting 面板后台烘焙／取消／跨场景世代隔离、`me-cli bake-lightmaps` 与独立 Player 自动装载）。
- **渲染**　3D 粒子扩展、WebGL2 与 GLES 对等。已落地 **Wave 9（`v110`）桌面商业级 3D 渲染管线**：分簇前向光照（Clustered Forward，上限升至 1,024 局部光、`16×9×24` 视锥网格、Compute 与 CPU 双后端回退）、TAA 与时间超分（Halton(2,3) 抖动＋未抖动深度重投影速度＋YCoCg 3×3 方差钳位＋5-tap Catmull-Rom＋Reinhard 防闪烁＋内部缩放 `<1.0` 升采样＋CAS 锐化）、屏幕空间反射 SSR（复用 `decal_receiver_layers` 八面体法线与 6+5 bit R/M、支持 MSAA 4x 零号样本解析、半分辨率步进＋5 步二分细化＋全分辨率双边 Fresnel 合成并无缝回退 IBL／探针）、阴影体积雾（半分辨率指数高度密度＋CSM 阴影采样＋Henyey-Greenstein 相位＋最多 24 路局部光散射＋双边升采样＋天空匹配散射与防双雾）、以及高级 PBR（`AdvancedPbr3D` Clearcoat 清漆／Subsurface 次表面散射／Anisotropy 各向异性，含材质资产、材质图 4 项新端口与场景 `v110` 契约）。
- **运行和工具**　C 批桌面运行和工具已全线收官。已落地 **Wave 12（`v113`）玩法 AI 与高级物理**：纯 Rust `me-ai` 行为树（扁平节点表、组合／装饰／条件／动作节点、黑板、`.mbt.ron` 资产索引与 CLI 预检打包）＋AI 感知系统（视觉锥、近身周视、物理射线 LOS、听觉衰减与记忆衰减、NavAgent3D 联动）、`me-physics` Raycast `Vehicle3D`（多轮悬架分离阻尼、Ackermann 转向、简化 Pacejka 轮胎力＋摩擦圆、同轴防倾杆与四轮视觉子节点同步）、纯 Rust XPBD `Cloth3D` 与 `SoftBody3D`（距离／弯曲／四面体有符号体积守恒、风力湍流、场景基本体与地形碰撞）、`me-render` 零泄漏按实体键控 `DynamicMesh3D` 通道（零新增着色器复用 PBR 前向与阴影管线），以及完整脚本 `StagedOp` 事务接口、Editor 创建／Inspector 实时试驾调试／3D Gizmo 与 `me-player` 同构运行。已落地 **Wave 13（`v114`）联机同步与工具生态收官**：纯 Rust `me-net` 权威联机框架（UDP／内存回环、`MENET001` `rkyv`＋BLAKE3 帧、连续时钟 SLERP 快照插值、预测缓冲与服务端权威回滚重放、可靠 RPC 恰好一次投递、CSPRNG 会话令牌重连与 `NetworkObject3D`/`NetworkTransform3D`）、编辑器扩展 API v2（兼容 v1、自定义 Dock 面板声明式 UI 树与动作回调、自定义可折叠 Inspector Drawer、`asset.postprocess` 导入钩子与受控 `project.read`/`project.write`）、Git 版本控制集成（非阻塞后台扫描、仓库子目录前缀与 `--literal-pathspecs`、Project `M`/`A`/`D`/`R`/`?`/`!` 状态角标与可停靠 Diff／暂存／提交面板），以及远程分包 DLC 管线（`me-platform` 线程安全热挂载 `Vfs`＋`MEPAK001`、`me-distribution` HMAC-SHA256 验签＋BLAKE3 HTTP `Range` 断点续传、`me-cli dlc pack/verify`、`me-player` 运行时验签挂载与脚本接口）。商业引擎桌面核心能力（A／B／C 批）全部合拢；后续仅余 Web／Android／iOS 真机回归、多端压测与可信代码签名分发排期。

## P3 TODO · 扩展、分发与历史规格

完成一项后，在[能力表](../implemented-capabilities.md)记录入口和边界，在[批次台账](../testing-batches.md)记录可复现的验收结果，再勾选此处。

- [x] **编辑器扩展**　`Window → Extensions...` 支持 API 1 本地脚本命令与会话授权。[批次 10](../testing-batches.md#production) 已验证安装、授权、启停、卸载、异常隔离与不兼容提示。
- [x] **Package Manager**　原生工程可用 `me-cli packages` 解析和锁定本地资产包、离线重建、更新及回滚。[批次 8](../testing-batches.md#production) 已验证干净克隆、版本冲突及 GUID 冲突。
- [ ] **Hub 在线安装与更新**　Windows x64 已验证 GitHub Releases 发现、签名与哈希核对、并存安装，见[批次 4](../testing-batches.md#production)。已登记工程可手动切换并回退一次，见[批次 17](../testing-batches.md#production)。尚未实现自动更新。实际工程跨版本兼容性和在线升级中断恢复待验。
- [ ] **Hub 案例模板**　2D 版 Cavern Lantern 已通过 Windows 离线新建、Editor 打开、回放通关及原生导出，保留来源声明与元数据，见[批次 12](../testing-batches.md#production)。TPS 和 Nature 待核对分发许可并完成同项验收。
- [ ] **受信任分发**　接入受信任的代码签名和时间戳服务，提供标准安装器。干净设备核验发布者、安装、升级、卸载及项目保留。私钥留在签名服务中。
- [ ] **既有 2D 和音频规格**　A6 接入 Canvas Tooltip 和 SafeArea 的编辑、归档与运行。设备旋转和导出画面待验。继续按规格复核 RawImage、SpriteShape2D 和 Audio Mixer Low-Pass。
- [x] **多层嵌套 Prefab**　普通 Prefab 支持最多 32 条嵌套边。[批次 15 和 37](../testing-batches.md#production) 记录嵌套与变体演进。B 批已接入嵌套覆盖的差异预览与整实例 Apply，适用边界见[能力表](../implemented-capabilities.md#editor-runtime-b)。
- [ ] **多轨 Timeline**　第 68 批已支持多对象同步预览、逐帧、循环与停止复位。可保存的多轨资产及运行时同步留在 C 批。
- [ ] **wgpu 补丁回收**　按 `third_party/wgpu*` 差异追踪上游修复，逐项移除已合并补丁。在同一设备复测渲染正确性、Profiler 时间戳和帧耗。

---

## 1. 总目标映射、架构红线与批次门禁基线

### 1.1 项目三大总目标拆解

本文档以 `rewrite/v2` 分支的实际源码、编辑器可达入口、`me-player` 可执行行为及 [testing-batches.md](../testing-batches.md) 验证记录为唯一事实基线，将对标 Unity 6 的建设任务收敛为三大工程目标：

1. **目标一（基于 Canvas 的全 2D 功能）**：交付完整的正交 2D 相机、`Sprite` 导入与九宫切片、`SpriteRenderer` 多层排序、`SpriteAtlas` 图集打包、`Tilemap` 瓦片地图、2D 序列帧/骨骼动画、2D 光照阴影、2D 物理编辑器闭环，以及对齐 Unity uGUI 的 `Canvas` + `RectTransform` + `CanvasScaler` + 交互事件系统。
2. **目标二（补全已实现但未闭环的功能）**：收敛只读 JSON `.mscene` 与缺字段 RON `.mscene.ron` 双轨场景格式；消除 `EntityRecord` 对运行时临时 ID 的依赖；补齐 `TransactionLog` 通用组件撤销、`Play/Stop` 全组件保留、`Game` 视口运行态键鼠路由、HiDPI 缩放、`me-player` 工程加载、3D GPU 骨骼蒙皮上传、真锥形聚光灯、物理碰撞回调与外部音频资产解码。
3. **目标三（补齐 Unity 6 具备而引擎缺失的核心模块）**：新建原生工程管理器 **Hub**、打通 **脚本挂载创作与断点调试器**、构建基于 `RenderGraph` 与硬件时间戳的 **Frame Debugger**，以及落地 **CPU/GPU 粒子系统（VFX）**。

### 1.2 不可违背的架构红线（`scripts/check-arch.py`）

任何新增模块或改造方案必须通过 `python scripts/check-arch.py` 的六项硬性检查：

1. **源码行数限制**：`crates/*/src/**/*.rs` 单文件超过 `600` 行触发软警告，超过 `1000` 行直接阻断提交。
2. **无环依赖图（Acyclic DAG）**：`crates/me-*` 之间禁止出现任何直接或传递循环依赖。
3. **物理零 ECS 隔离**：`me-base`、`me-jobs`、`me-platform`、`me-asset`、`me-gpu`、`me-ui` 六个底座 crate 禁止直接或传递依赖 `me-ecs` 或 `me-app`。ECS 与 `me-ui` 的交互必须落位在桥接层 `me-ui-bridge`。
4. **热路径零 JSON**：`me-base`、`me-jobs`、`me-ecs`、`me-app`、`me-gpu`、`me-render`、`me-ui`、`me-script` 禁止引入或引用 `serde_json`。
5. **内核纯净度**：`crates/me-*` 禁止出现历史遗留领域符号。
6. **单一 GPU 设备**：仅允许 `me-gpu` 调用 `wgpu::Instance::new`。

### 1.3 当前验证台账与门禁基线

截至 `rewrite/v2` 提交 `93dc3b4`，工作区共包含 19 个核心 crate、2 个外部插件（`me-plugin-sample`、`me-plugin-gltf-scene`）与 5 套 3D 示例资产包（`orca-suntemple`、`orca-bistro`、`pbr-showcase`、`pine-forest`、`abyssal-garden`）：

- **已通过基线**：M0–M10、v2 批次 1（M11/UNITY-01/02）、v2 批次 2（UNITY-03/04/05）、v2 批次 3（UNITY-07/08/09）及 `v2-batch-4` 的 `cargo test --locked --workspace`（46 通过 / 0 失败）已验证通过。
- **当前阻塞门禁（v2 批次 4 未关闭）**：
  1. `cargo clippy --locked --workspace --all-targets -- -D warnings` 退出码 `101`（`me-asset` 1 处、`me-render` 12 处、`me-editor` 1 处警告，首错位于 `crates/me-asset/src/cooker.rs:568:24`）。
  2. `crates/me-editor/src/gizmo_drag.rs:164,169` 在拖拽烘焙网格 Y 轴时将世界空间 Gizmo 原点写入局部坐标，导致 X/Z 跳变。
  3. Windows 活动桌面会话下的剩余菜单切换与视口交互补测待完成，且 v2 批次 5 候选队列已满 `3/3`（`V2-SAMPLES-04`、`V2-URP-05`、`深海花园`）。
- **调度准则**：依据 [AGENTS.md](../../AGENTS.md)，纯设计文档提交不占用功能批次计数；进入代码实现阶段前，须先在 **Phase 0** 关闭批次 4 遗留修复并完成批次 5 合并验证。

---

## 2. Unity 6 能力对标全景矩阵

| 序号 | 能力模块 | 归属总目标 | 当前状态 | 核心源码 / 可达入口 | 已有验收证据（`testing-batches.md`） | 计划分期 |
| --- | --- | --- | --- | --- | --- | --- |
| 01 | **Sprite（导入、切片与精灵渲染）** | 目标一 | 仅底层原语 | `crates/me-gpu/src/quad_batch.rs`（无贴图采样）；编辑器与 `me-render` 零入口 | M1 `QuadInstance` 20 万纯色矩形 `1.069ms`（`935.4 FPS`） | Phase 1 → Phase 2A |
| 02 | **2D 相机（正交投影与 Pixel-Perfect）** | 目标一 | 部分实现未接线 | `me-editor` Scene 工具栏 `2D` 按钮（`scene_camera.rs`）；ECS `Camera3D` 仅支持透视 | UNITY-02 / 批次 1 验证 3D 视口与相机线框；游戏态正交相机无证据 | Phase 1 → Phase 2A |
| 03 | **图集（SpriteAtlas 烘焙与绑定）** | 目标一 | 仅底层原语 | `me-gpu/src/glyph_atlas.rs`（`etagere` 字形打包）、`me-gpu/src/resources.rs`（`BindlessTextureTable`） | M1 4096 槽位 Bindless 验证通过；M7 `UiTextRenderer` 字形图集通过 | Phase 2A |
| 04 | **Tilemap（网格、瓦片画笔与合批）** | 目标一 | 完全缺失 | 无瓦片源码或入口（`me-ecs/src/space_grid.rs` 仅为 2D 邻域哈希表） | M0.1 `SpaceGrid2D` 10 万节点查询 `1.2256ms`；无视觉 Tilemap 证据 | Phase 2C |
| 05 | **动画与光照（2D 动画/2D 光照 + 3D 补全）** | 目标一 / 二 | 3D 主体可用，2D 完全缺失 | `crates/me-anim/`、`me-render/src/pbr_pipeline.rs`；编辑器 `Timeline` / `Animator` / `Lighting` 面板 | M4、UNITY-06/08/09（批次 3）、V2-ORCA-01~03、V2-URP-05；无 GPU 蒙皮上传与 2D 光照 | Phase 2D / Phase 3B |
| 06 | **Canvas 布局与事件（uGUI 对标）** | 目标一 | 底座就绪，游戏侧空壳 | `crates/me-ui/`（编辑器自举）、`crates/me-ui-bridge/src/lib.rs`（`GameUiBridgePlugin` 为空实现） | M2/M2.5 `me-ui` 零 ECS 布局与命中单测通过；M7–M11 编辑器 UI 实机通过 | Phase 1 → Phase 2B |
| 07 | **2D / 3D 物理（Rapier2D / Rapier3D）** | 目标一 / 二 | 3D 接通编辑器，2D 仅后台步进 | `crates/me-physics/src/{world3d,world2d}.rs`；编辑器 `Component > Physics 3D` | M4 3D 落地/射线 + 2D 重力单测通过；批次 3 Play/Stop 保留 3D 物理通过 | Phase 2C / Phase 3B |
| 08 | **脚本创作与调试（TS/JS 引擎桥）** | 目标二 / 三 | VM 与批处理就绪，无组件与调试器 | `crates/me-script/`、`me-ecs/src/script_bridge.rs`、`Assets > Create > JS Script` | M4/M6 QuickJS-NG 1 万实体紧凑 POD 批处理 `2.181ms`（`458.5 FPS`） | Phase 1（最小桥）→ Phase 3A |
| 09 | **粒子系统（CPU / GPU VFX）** | 目标三 | 完全缺失 | 仅 `me-gpu/src/quad_batch.rs` 预留矩形实例结构；无发射器、模拟或面板 | 无粒子功能验收记录 | Phase 3C |
| 10 | **Hub（工程与版本启动器）** | 目标三 | 完全缺失 | 仅 CLI `me-cli new <dir>`（`crates/me-cli/src/build_cmd.rs`）；无 GUI Hub | M5 `me-cli new` 命令行脚手架单测与构建通过 | Phase 4B |
| 11 | **Frame Debugger（逐绘制回放与检视）** | 目标三 | 完全缺失 | `me-gpu/src/graph.rs`（拓扑字段私有）、`profiler_panel.rs`（仅 CPU 帧冻结与比例估算） | UNITY-08 Profiler 64 帧冻结与调用树通过；无 GPU Timestamp 与逐 Draw 回放 | Phase 4A |
| 12 | **横切底座依赖（场景、撤销、输入、Player）** | 目标二 | 局部可用，存在断链 | `me-scene/`、`me-platform/`、`me-editor/src/scene_ops.rs`、`me-player/src/main.rs` | M1.5 事务回滚、M3 Play 快照 `1.484ms`；`me-player` 仅硬编码演示场景 | Phase 0 → Phase 1 |

---

## 3. 分模块现状、可达入口、验收证据与缺口盘点

### 3.1 Sprite（精灵资产导入、切片与 2D 渲染）

- **当前状态**：**仅底层原语**（无 `Sprite` 资产类型、无 `SpriteRenderer` 组件、无贴图采样着色器）。
- **源码与可达入口**：
  - `crates/me-gpu/src/quad_batch.rs:9-250`：定义 48 字节 `QuadInstance`（含 `pos`、`anchor`、`scale`、`radians`、`color`、`uv_rect`、`tex_index`、`flags`）与 `QuadBatchRenderer`。
  - `crates/me-asset/src/meta.rs:10-39`：`ImporterKind` 仅含 `Raw / TextureColor / TextureNormal / GltfMesh / Material / Scene / Shader / Audio`。
  - `crates/me-asset/src/cooker.rs:53,224-260`：声明 `CookedTextureFormat::Rgba8Srgb` 枚举值但未实现烘焙函数，所有彩色贴图均强制按 4×4 块补齐压缩为 BC7。
  - **编辑器与 Player 入口**：无 `GameObject > 2D Object > Sprite` 菜单，无 `Sprite Renderer` 检视器，无 Sprite Editor 切片窗口。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M1**：`cargo run --release -p me-gpu --example m1_gpu_verify` 实测 200,000 个纯色 `QuadInstance` @1440p 耗时 `1.069ms`（`935.4 FPS`），产物位于 `tmp/docs-artifacts/M1/`。
- **能力缺口（对标 Unity 6）**：
  1. `QuadBatchRenderer` 的 `QUAD_SHADER_WGSL`（`quad_batch.rs:79-82`）未绑定任何纹理与采样器，片元着色器直接输出纯色 `in.color`，且顶点着色器仅支持左上角屏幕像素投影，不支持相机 `view_proj` 世界矩阵；同帧多次调用 `render()` 会覆盖单一 `uniform_buf` 与 `instance_buf`。
  2. `me-asset` 缺少 `ImporterKind::Sprite` 及 `pixels_per_unit (PPU)`、`pivot`、九宫格 `border`、点采样 `FilterMode::Nearest`（像素风防糊）和多子图矩形表。
  3. `me-render` 缺少 `SpriteRenderer` ECS 组件、`SortingLayer` 层级表、`order_in_layer` 排序键、Z/层级确定性决胜规则及 `FlipX/FlipY`、`DrawMode::{Simple, Sliced, Tiled}`。
- **前置依赖与落位模块**：依赖 `me-gpu::BindlessTextureTable` 绑定升级与 Phase 0 场景 `AssetGuid` 持久化；落位于 `me-asset`（导入配置）、`me-gpu`（贴图批次渲染）、`me-render`（提取与排序 Pass）、`me-scene`（序列化）与 `me-editor`（创建菜单、检视器、Sprite Editor）。

---

### 3.2 2D 相机（正交投影、Pixel-Perfect 与视口裁切）

- **当前状态**：**部分实现未接线**（编辑器 Scene 视口具备正交浏览，但运行时 ECS `Camera3D` 与 Game/Player 视口仅支持透视投影）。
- **源码与可达入口**：
  - `crates/me-render/src/extract.rs:52-70,181-190,402-425`：`ExtractedCamera::from_pose_ortho` 已实现 DirectX 右手系正交矩阵，但 `Camera3D` 结构体仅有 `fov_y_degrees / near / far / clear_color / active`，`extract_scene_system` 永远调用 `perspective` 投影。
  - `crates/me-editor/src/viewport_tabs.rs:277` 与 `crates/me-editor/src/scene_camera.rs:16-41`：Scene 视口顶部工具栏提供 `2D` 切换按钮（`Scene2DBtn`），开启后编辑器相机沿 `-Z` 轴正交观察 `XY` 平面并禁用右键自由旋转。
  - `crates/me-editor/src/gizmo_drag.rs:46-51` & `crates/me-render/src/overlay.rs:62-210`：Scene 视口网格固定在 `Y = 0` 的 3D `XZ` 地面，且 Gizmo 屏幕恒定尺寸计算固定使用透视 `scene_cam_fov`。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **UNITY-02（v2 批次 1）**：独立 `Scene | Game` 双视口、`Game` 5 档宽高比信箱裁切（`Free / 16:9 / 16:10 / 4:3 / 9:16`）与透视相机视锥线框通过。
- **能力缺口（对标 Unity 6）**：
  1. ECS `Camera3D` 与 `SerializedCamera3D` 缺少 `projection: CameraProjection::{Perspective, Orthographic}`、`orthographic_size: f32`、`clear_flags: CameraClearFlags::{Skybox, SolidColor}` 与 `culling_mask: u32`。
  2. `extract_scene_system` 未过滤 `SceneActive(false)` 实体，失活相机或失活物体仍会被提取渲染。
  3. 正交纯 2D 场景缺少绕过 3D `SSAO` 与 `AgX Punchy` 色调映射的标准 sRGB 直通路径，直接复用 3D 后处理会导致 2D 原色偏色和平面伪影。
  4. Scene 视口切入 `2D` 模式时，背景网格未切换至 `XY` 平面，相机视锥线框未按正交矩形框绘制，且缺少 Pixel-Perfect 整数倍率缩放与 2D 虚拟相机（Cinemachine 2D 对标：死区跟随、边界碰撞约束）。
- **前置依赖与落位模块**：无外部阻塞，直接在 Phase 1 扩展 `me-render::Camera3D`、`me-scene::SerializedCamera3D`、`me-render::overlay`（XY 网格与正交视锥框）与 `me-editor` 相机检视面板；Phase 2A 增补 `PixelPerfectCamera2D`。

---

### 3.3 图集（SpriteAtlas 烘焙与运行时绑定）

- **当前状态**：**仅底层原语**（具备动态矩形装箱器与 GPU 无绑定纹理表，无面向项目的 `SpriteAtlas` 资产管线）。
- **源码与可达入口**：
  - `Cargo.toml:71` & `crates/me-gpu/src/glyph_atlas.rs:5-99`：已引入 `etagere = "0.3.0"`（`BucketedAtlasAllocator`），仅用于 `cosmic-text` 字形动态装箱。
  - `crates/me-gpu/src/resources.rs:125-340`：已实现 `BindlessTextureTable`（上限 `4096` 张异构 2D 纹理，槽位 0 为 1×1 白贴图回退，支持 RGBA8 与 BC7/BC5 上传），但当前未被 `me-render` 或 `QuadBatchRenderer` 绑定使用，且仅有 `Linear + Repeat` 采样器。
  - **编辑器与 CLI 入口**：无 `Assets > Create > 2D > Sprite Atlas` 菜单，`me-cli cook` 不处理图集资产。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M1**：RX 6800 XT 实测 `Bindless(4096)` 特性开启与 BC7 并发烘焙 `540.9 MB/s` 通过；**M7**：`GlyphAtlas` + `UiTextRenderer` 实机渲染通过。
- **能力缺口（对标 Unity 6）**：
  1. 缺少 `.spriteatlas.ron` 资产定义（目录/单图引用列表、Padding 像素挤出防边缘渗色、最大尺寸 `2048/4096`、sRGB/压缩格式、FilterMode）。
  2. `me-asset` 烘焙管线缺少离线 `etagere` 装箱合成器及 UV 重映射元数据（`SpriteGuid -> (AtlasGuid, uv_rect, rotated)`），运行时散图无法在加载期透明重定向至合批图集纹理。
  3. `BindlessTextureTable` 缺少 `Nearest + ClampToEdge` 采样器，九宫格与图集边缘在 `Repeat` 下会产生跨子图渗色。
- **前置依赖与落位模块**：依赖 Phase 1 的 `Sprite` 元数据与 `QuadBatchRenderer` `BindlessTextureTable` 绑定（Phase 1 先补齐 `LinearClamp` / `NearestClamp` 双采样器）；Phase 2A 在 `me-asset`、`me-cli cook` 与 `me-editor` 落地完整 `SpriteAtlas`。

---

### 3.4 Tilemap（Grid2D 网格、瓦片资产、分块合批与画笔面板）

- **当前状态**：**完全缺失**。
- **源码与可达入口**：
  - 全仓检索 `crates/` 与 `plugins/` 零 `Tilemap`、`TileAsset`、`RuleTile` 或 `TilePalette` 代码。
  - `crates/me-ecs/src/space_grid.rs:23-394` 中的 `SpaceGrid2D<T>` 与 `RingDiffuseTable` 为零分配 SoA 2D 空间哈希邻域加速结构，并非视觉瓦片地图。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M0.1**：`SpaceGrid2D` 100k 实体邻域查询 `1.2256ms` 通过；视觉与编辑器 Tilemap 无验收证据。
- **能力缺口（对标 Unity 6）**：
  1. **数据与渲染**：缺少 `Grid2D`（`Rectangular` / `Isometric` / `Hexagonal` 单元尺寸与坐标换算）、`Tilemap` 稀疏分块存储（如 `16×16` Chunk）、静态/动画 `TileAsset`、8 邻域自动拼接 `RuleTile` 以及按 Chunk 烘焙静态顶点缓冲避免逐格提交实例。
  2. **物理联动**：缺少将连通非空瓦片合并为轮廓边或凸多边形集合的 `TilemapCollider2D`（避免每格生成独立 Box 导致角色滑动卡边）。
  3. **编辑器工作流**：缺少可停靠 `Tile Palette` 窗口（画笔、矩形填充、吸管、橡皮擦、油漆桶及 Scene 视口网格高亮预览，全部操作写入 `TransactionLog` 支持 `Ctrl+Z`）。
- **前置依赖与落位模块**：依赖 Phase 1 `Sprite` 渲染底座、Phase 2A `SpriteAtlas`（保证整张 Tilemap 单次 DrawCall 合批）与 Phase 2C `PhysicsWorld2D` 序列化闭环；新建或扩展 `me-render`（Tilemap Chunk 渲染）、`me-physics`（`TilemapCollider2D`）与 `me-editor`（`tile_palette_panel.rs`）。

---

### 3.5 动画与光照（2D 动画/2D 光照 + 3D 蒙皮/聚光灯补全）

- **当前状态**：**3D 动画控制与 3D URP PBR 光照主体可用；3D GPU 蒙皮上传、真锥形聚光灯、2D 序列帧动画与 2D 光照缺失**。
- **源码与可达入口**：
  - **动画**：`crates/me-anim/src/{skeleton,clip,controller,lib}.rs` 实现骨骼层级、`TimelinePlayer`（位移/旋转/缩放三轨 + `Smooth/Linear/Stepped` 切线）、`AnimatorController` 状态机参数条件转移；编辑器提供可停靠 `Timeline`（`Ctrl+6`，含 `Auto-Key` 与 `Curves` 曲线画布）和 `Animator`（`Ctrl+9`）窗口。
  - **光照**：`crates/me-render/src/{pbr_pipeline,passes,pipeline_asset,post_fx}.rs` 实现 1 路 `4096` 平行光级联阴影、8 路 `1024` 点光源局部阴影数组、2K HDRI GGX IBL、全分辨率双边 SSAO、5 级 Dual-Kawase Bloom、AgX 色调映射与 CAS+FXAA；编辑器提供三页签 `Lighting` 窗口与 `Project Settings > Quality (URP)`。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M4**、**UNITY-06/08/09（批次 3）**：Timeline 自动 K 帧、Animator 转移、WGSL 雾效/曝光/IBL/SSAO/Bloom 像素断言全通；**V2-ORCA-01~03**、**V2-SAMPLES-04**、**V2-URP-05**、**深海花园**：最高 582.9 万面 PBR 场景实机渲染通过。
- **能力缺口（对标 Unity 6）**：
  1. **2D 动画缺口**：`TimelinePlayer` 与 `AnimatorClip` 仅能驱动 3D `LocalTransform`，无法录制或回放 `SpriteRenderer.sprite_guid` 序列帧轨道、`color/alpha` 渐变轨道、`RectTransform.anchored_position` 轨道，且无 2D Sprite Skinning 网格骨骼变形。
  2. **2D 光照缺口**：无 URP 2D Renderer 等效的 `Light2D`（Global / Point / Spot / Freeform 多边形光）、无 2D Sprite 法线贴图受光混合缓冲、无 `ShadowCaster2D` 2D 软硬遮挡阴影。
  3. **3D 已实现模块待补全缺口**：
     - `me-anim` 虽已在 CPU 计算 `SkinMatrices`（`skeleton.rs:94-108`），但 `me-render/src/extract.rs` 尚未提取骨骼矩阵上传至 `pbr_forward.wgsl` 执行顶点蒙皮。
     - 菜单 `GameObject > Light > Spot Light`（`crates/me-editor/src/scene_ops.rs:192`）实际生成的是 `PointLight`，缺少内外锥角衰减的真 `SpotLight` 组件与着色器分支。
- **前置依赖与落位模块**：2D 序列帧动画与 2D 光照依赖 Phase 1 `SpriteRenderer` 与 Phase 2A `SpriteAtlas`，规划于 **Phase 2D**；3D GPU 蒙皮与真 `SpotLight` 规划于 **Phase 3B**。

---

### 3.6 Canvas 布局与事件（对标 Unity uGUI）

- **当前状态**：**编辑器 UI 底座成熟，运行时游戏 Canvas 桥接层为空壳**。
- **源码与可达入口**：
  - `crates/me-ui/src/{tree,widgets,paint,text,dock}.rs`：物理零 ECS，基于 `taffy 0.16`（Flexbox）、`cosmic-text 0.19`（中英混排 + 4096 项排版缓存）、`SdfUiRenderer` 与 `UiTextRenderer` 完整驱动 `me-editor` 全部 11 个可停靠窗口。
  - `crates/me-ui-bridge/src/lib.rs:17-30,42-133`：定义占位组件 `GameUiCanvas { title, visible }` 与 `UiAutomationToolProvider`（只读 `ui.tree` / `ui.hit_test`），但 **`GameUiBridgePlugin::build` 函数体为空 `{}`**。
  - **编辑器与 Player 入口**：无 `GameObject > UI` 菜单，无 `RectTransform` 检视器，无 `RectTool`（`T`），`me-player` 未引入 `me-ui` 或 `me-ui-bridge`。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M2 / M2.5**：`me-ui` 零 ECS 依赖、嵌套布局、命中测试与 AccessKit 自动化快照单测通过；**M8–UNITY-09**：1440p 完整编辑器帧 `1.13ms–1.50ms`（`664–884 FPS`）。
- **能力缺口（对标 Unity 6）**：
  1. **缺少 `RectTransform` 与 `CanvasScaler`**：`me-ui::UiStyle` 仅支持固定像素宽高与左上角 `absolute_pos`，缺少归一化锚框 `anchor_min / anchor_max`、轴心 `pivot`、`anchored_position`、`size_delta` 及参考分辨率缩放器。
  2. **缺少贴图图像控件与单流保序绘制**：`me-ui::WidgetKind` 无 `Image` 控件；现有编辑器分两趟独立提交全部 `SdfRectInstance` 与全部 `TextQuadInstance`，若直接用于自由层级游戏 Canvas，会导致下层面板的文字穿透到上层遮罩面板之上。
  3. **命中测试与指针状态机不完整**：`UiTree::hit_test`（`tree.rs:286-328`）忽略 `clip_children` 裁剪框，无 `raycast_target: bool` 穿透开关（导致按钮内嵌 `Label` 抢走点击），且 `UiInputRouter::process`（`widgets.rs:78-85`）在鼠标按下瞬间即触发 `Clicked`，违背标准 GUI“同控件内按下并释放才触发点击、移出释放取消”规范。
  4. **缺少运行态输入接线与进阶控件**：`me-editor` Play 模式下未向游戏世界转发 `Game` 视口鼠标事件；Phase 2 还需补齐 `ScreenSpaceCamera / WorldSpace` Canvas、`ScrollRect`、`Mask`、`InputField`、`Slider / Toggle / Dropdown` 及自动布局组件组。
- **前置依赖与落位模块**：Phase 1 作为最高优先级核心任务，在保持 `me-ui` 物理零 ECS 的前提下，于 `me-ui` 增补纯数学 `RectTransform` 求解与指针状态机，在 `me-gpu` 实现贴图/圆角/字形统一保序批次渲染，在 `me-ui-bridge` 落地完整 ECS 组件与事件分发（详见 [canvas-2d-mvp.md](canvas-2d-mvp.md)）；Phase 2B 补齐多渲染模式与复合控件。

---

### 3.7 2D / 3D 物理（Rapier2D / Rapier3D 仿真与工具链）

- **当前状态**：**3D 物理已接入编辑器检视器与固定步长仿真；2D 物理仅有底层步进代码，无序列化、检视器与事件回调**。
- **源码与可达入口**：
  - `crates/me-physics/src/world3d.rs:1-302`（`rapier3d 0.36.1`）：实现 `RigidBody3D`、`Collider3D`（`Cuboid / Ball / CapsuleY`、`is_sensor`）、`PhysicsWorld3D::raycast` 及运动学推力同步；已接入 `me-editor` 的 `Component > Physics 3D` 菜单、Inspector 组件面板（`inspector_components.rs:20-83`）、`Project Settings` 重力设置与 `PlayModeRuntimeBackup`。
  - `crates/me-physics/src/world2d.rs:1-164`（`rapier2d 0.36.1`）：仅实现基础 `RigidBody2D`（缺 `angular_damping`）、`Collider2D`（仅 `Cuboid / Ball`，缺 `Capsule2D`、多边形、`is_sensor`）与 `step_physics_2d_system`。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M4**：3D 刚体落地与射线检测、2D 重力下落单测通过；**UNITY-09（批次 3）**：Play/Stop 保留 `RigidBody3D / Collider3D` 用例通过。
- **能力缺口（对标 Unity 6）**：
  1. **场景持久化缺失**：`me-scene/src/format.rs` 的 `EntityRecord` 未序列化 `RigidBody3D`、`Collider3D`、`RigidBody2D`、`Collider2D`，保存 `.mscene.ron` 会丢失全部物理组件；`PlayModeRuntimeBackup`（`tool_state.rs:270-311`）也遗漏了 2D 物理组件，导致 Play→Stop 后 2D 物理组件永久消失。
  2. **2D 物理编辑器与功能断层**：无 `Component > Physics 2D` 菜单、无 2D 物理检视器、无 Scene 视口绿线 2D 碰撞体线框 Gizmo、无 `PhysicsWorld2D::raycast`、无运动学刚体推进系统、无 `Capsule2D / Polygon2D / TilemapCollider2D` 与关节（`Joint2D / Joint3D`）。
  3. **生命周期与碰撞事件缺失**：ECS 实体 `despawn` 时未同步销毁 Rapier 内部的刚体与碰撞体句柄（造成幽灵碰撞体残留），且未向 ECS 或脚本暴露 `CollisionEnter / Exit`、`TriggerEnter / Exit` 事件流与 Layer 碰撞矩阵。
- **前置依赖与落位模块**：Phase 2C 补齐 2D 物理全套组件、序列化、碰撞体线框 Gizmo、射线与碰撞事件；Phase 3B 补齐 3D 碰撞事件、实体销毁清理、关节与 Layer 碰撞矩阵。

---

### 3.8 脚本创作与调试（QuickJS-NG、`ScriptComponent` 与断点调试器）

- **当前状态**：**高性能 VM、二进制 POD 桥、`.d.ts` 生成与文件热重载底座已就绪；缺少实体挂载、游戏宿主 API 与断点调试器**。
- **源码与可达入口**：
  - `crates/me-script/src/{vm,codegen,watcher,lib}.rs`：集成 `rquickjs 0.15.0`（128 MiB 内存上限），支持 `generate_sdk_dts(&TypeRegistry)` 输出 TypeScript 声明与 `ScriptWatcher` 文件修改热重载。
  - `crates/me-ecs/src/script_bridge.rs:14-130`：基于 `PodRing` 二进制缓冲提供全量 `LocalTransform` 打包与紧凑 28B 位置写回命令（零 `serde_json` 开销）。
  - **编辑器与 CLI 入口**：`me-cli new <dir>` 生成 `scripts/main.js` 与 `scripts/sdk/mengine.d.ts`；编辑器 `Assets > Create > JS Script (.js)` 可新建模板并在 Inspector 只读预览前 14 行源码（`inspector_components.rs:270-291`）。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M4 / M6**：`cargo run --release -p me-script --example m4_script_bench` 实测 10,000 实体 QuickJS-NG 紧凑位置批处理 `2.181ms`（`458.5 FPS`），单测全通。
- **能力缺口（对标 Unity 6 MonoBehaviour + IDE Debugger）**：
  1. **无法挂载与配置脚本组件**：全仓无 `ScriptComponent`，无法将脚本绑定到指定实体、无法在 `.mscene.ron` 保存脚本引用及序列化导出属性（`@serializable` 数字/字符串/实体引用暴露至 Inspector），且 `me-editor` 与 `me-player` 中 `ScriptHost.enabled` 默认均为 `false`，未自动加载工程脚本。
  2. **缺少 Gameplay 与 UI 宿主 API**：脚本仅能批量读写 `LocalTransform`，无法监听 `UiButton.onClick`、修改 `UiText` / `SpriteRenderer`、读取 `InputState`、增删实体、发起物理射线或输出日志到编辑器 `Console` 面板（含点击报错行跳转外部 IDE）。
  3. **缺少创作编译与断点调试器**：缺少内置 `esbuild/swc` 级轻量 TypeScript 即时转译 + SourceMap 映射，且无 QuickJS 调试协议桥接（VS Code Debug Adapter Protocol 断点、单步 Step Over/Into、调用栈与局部变量实时检视）。
- **前置依赖与落位模块**：Phase 1 先在 `me-ui-bridge` 与 `me-script` 打通最小 UI 事件回调与 `Console` 日志输出；Phase 3A 完整交付 `ScriptComponent`、Inspector 属性绑定、全量 Gameplay API、TS SourceMap 与 DAP 断点调试器。

---

### 3.9 粒子系统（CPU / GPU VFX 模拟与编辑器预览）

- **当前状态**：**完全缺失**。
- **源码与可达入口**：
  - 全仓零发射器、零粒子模拟系统、零编辑器面板；仅有 `crates/me-gpu/src/quad_batch.rs` 文档注释提及可用于粒子渲染，尚未绑定纹理或混合模式切换。
- **已有验收证据**：无粒子系统验收证据。
- **能力缺口（对标 Unity 6 Shuriken Particle System & VFX Graph 轻量级）**：
  1. **模拟与发射模块**：缺少 `ParticleSystem` 组件及模块化参数（`Main` 持续时间/循环/预热/本地或世界坐标空间、`Emission` 速率与 Burst 爆发、`Shape` 球/锥/盒/圆环2D、`Velocity over Lifetime`、`Size over Lifetime`、`Color over Lifetime` 渐变色带、`Texture Sheet Animation` 序列帧翻转）。
  2. **双后端渲染管线**：缺少支持 `AlphaBlend` 与 `Additive`（发光叠加）混合模式的 2D/3D 广告牌（Billboard / Stretched Billboard）批次通道、3D Mesh 粒子实例化通道，以及面向十万级粒子的 WGPU Compute Shader 模拟缓冲。
  3. **编辑器预览体验**：选中带 `ParticleSystem` 实体时，Scene 视口右下角缺少无需进入全局 Play 模式即可独立 `Play / Pause / Restart / Scrub` 的粒子实时预览悬浮窗。
- **前置依赖与落位模块**：依赖 Phase 1 升级后的纹理化 `QuadBatchRenderer` 与曲线求值库（可复用 `me-anim` 的 Hermite/Linear 曲线插值结构）；新建 `crates/me-vfx`（或合入 `me-render` 子模块）并在 **Phase 3C** 落地。

---

### 3.10 Hub（原生工程管理器、模板与版本治理）

- **当前状态**：**完全缺失**。
- **源码与可达入口**：
  - 无 GUI Hub crate 或窗口；唯一工程初始化入口为命令行 `me-cli new <dir>`（`crates/me-cli/src/build_cmd.rs:35-139`），生成 `meproject.ron`（`name / engine_version / startup_scene / script_entry`）。
  - `me-editor` 启动时固定扫描当前工作目录，不支持命令行 `--project <dir>` 切换工程根目录。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M5**：`me-cli new` 创建工程与构建清单测试通过。
- **能力缺口（对标 Unity Hub）**：
  1. **工程生命周期管理**：缺少持久化最近工程列表（`~/.mengine/hub_projects.ron`）、导入已有工程目录、搜索排序、缺失目录告警、显示工程最后修改时间与目标引擎版本。
  2. **多模板向导**：`me-cli new` 仅有一套硬编码 3D 方块模板；缺少可视化新建向导（`2D Canvas Starter`、`2D Pixel Platformer`、`3D URP Showcase`、`Empty Project`）。
  3. **编辑器启动参数与缓存治理**：`me-editor` 与 `me-player` 缺少 `--project <path>` 与 `--scene <rel_path>` 启动参数；缺少在 Hub 一键清理指定工程 `Library/Cache`、查看引擎安装版本及管理后台 MCP Agent 服务端口的能力。
- **前置依赖与落位模块**：依赖 Phase 0/1 打通 `me-editor` / `me-player` 的 `--project` 与 `meproject.ron` 加载链路，以及 Phase 1–3 沉淀的 2D/3D 标准模板；在 **Phase 4B** 新增二进制 `crates/me-hub`（直接复用物理零 ECS 的 `me-ui` + `me-gpu`，无需引入 WebView）。

---

### 3.11 Frame Debugger（RenderGraph 拓扑检视与逐绘制回放）

- **当前状态**：**完全缺失**。
- **源码与可达入口**：
  - `crates/me-gpu/src/graph.rs:118-389`：`RenderGraph` 已实现环路检测、反向可达性死 Pass 剔除、拓扑排序与瞬态纹理池物理槽位复用，但 `resources`、`passes`、`outputs` 字段全部私有，`CompiledGraph` 仅暴露索引数字，未插入任何 WGPU 调试标记或硬件 GPU 时间戳查询。
  - `crates/me-editor/src/profiler_panel.rs` 与 `crates/me-editor/src/tool_state.rs:62-75`：提供 CPU 64 帧冻结柱状图，但其子通道耗时（如 `shadow_ms = render * 0.24`、`pbr_ms = render * 0.48`）为基于总 CPU 耗时的固定经验比例估算，并非真实 GPU 硬件计时。
  - `crates/me-render/src/extract.rs:9-18`：仅支持整视口 `DebugViewMode`（`Lit / Albedo / Normal / Depth / Wireframe / Overdraw / ShadedWireframe`）切换。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M1**：`RenderGraph` 死节点剔除与瞬态池复用单测通过；**UNITY-08（批次 3）**：Profiler 单帧冻结交互通过。
- **能力缺口（对标 Unity 6 Frame Debugger & Render Graph Viewer）**：
  1. **GPU 可观测性底座**：`me-gpu::Device` 虽已探测 `Features::TIMESTAMP_QUERY`（`device.rs:112`），但未创建 `QuerySet` 写入每个 RenderPass 的 `timestamp_writes`，也未调用 `encoder.push_debug_group` / `pass.insert_debug_marker`（导致 RenderDoc / PIX 抓帧时所有 Pass 无层级命名）。
  2. **逐事件截断回放（Event Scrubbing）**：缺少录制单帧内所有 Pass 及 Pass 内部每一条 DrawCall（Mesh / Sprite Batch / UI Batch / PostFX Blit），并支持拖动滑条在任意第 `K` 次 DrawCall 处截断提交、将当时目标 RT 拷贝至独立预览纹理的能力。
  3. **检视面板（`Frame Debugger` 可停靠窗口）**：缺少左侧层级树（按 Pass 分组列出 DrawCall、顶点数/实例数与真实硬件 GPU 微秒耗时）、中间目标 RT 检视画布（支持 `R/G/B/A` 单通道过滤、曝光缩放、深度线性化、Mip 切换与前后帧 Diff）以及右侧渲染状态卡（Bound Pipeline、Blend/Depth 状态、Scissor/Viewport、纹理绑定槽位与关键 Uniform 数值）。
- **前置依赖与落位模块**：应在 Phase 1–3 所有核心 2D、Canvas、粒子渲染通道定型后统一接入，避免重复返工；在 **Phase 4A** 扩展 `me-gpu::RenderGraph` 调试钩子并在 `me-editor` 新增第 12 类可停靠窗口 `frame_debugger_panel.rs`。

---

### 3.12 横切底座依赖（场景格式统一、反射撤销、平台输入/HiDPI 与 `me-player`）

- **当前状态**：**局部可用，存在阻碍 2D 与工程化落地的四处关键断链**。
- **源码与可达入口**：
  - **场景双轨分裂**：`crates/me-editor/src/asset_import.rs:43-158` 只读解析 5 套内置示例使用的 JSON `.mscene`；`crates/me-scene/src/format.rs:126-414` 读写 RON `.mscene.ron` / 二进制 `.mscene.bin`，但 `EditorState::save_current_scene`（`scene_ops.rs:540-553`）硬编码写入 `tmp/docs-artifacts/editor_saved.mscene.ron`，且 `SerializedMeshRenderer` 存储易失的运行时 `mesh_id: u32` 与纹理数组层号。
  - **事务撤销局限**：`crates/me-scene/src/transaction.rs:26-88` 的 `SceneOp` 仅硬编码 6 种操作（`Spawn / Despawn / SetName / SetTransform / SetParent / SetMeshColor`），`RespawnRemoved` 会丢失灯光、激活态与扩展组件。
  - **平台输入与 HiDPI**：`crates/me-platform/src/input.rs:45-143` 的 `just_released_mouse` 为私有字段且无公开查询方法，`KeyCode::from_winit` 仅映射 24 个按键；`me-editor` 与 `me-player` 均忽略 `ScaleFactorChanged` 高分屏缩放系数，且 `me-editor` Play 态未将 `Game` 视口键鼠输入路由至 ECS `InputState`。
  - **Player 脱节**：`crates/me-player/src/main.rs:19-224` 仅硬编码渲染 3D 几何演示场景，未依赖 `me-scene / me-asset / me-platform / me-ui / me-ui-bridge / me-script / me-physics`，导致 `me-cli build` 导出的独立目录无法运行真实项目场景。
- **已有验收证据**：
  - [testing-batches.md](../testing-batches.md) **M1.5** `TransactionLog` 原子回滚通过；**M3 / 批次 3** 10k 实体 Play 快照 `1.484ms` 与 3D 组件备份恢复通过；**M5 / M6** `me-cli build` 打包骨架通过。
- **前置依赖与落位模块**：此四项是后续所有运行时与编辑器特性的共性底座，必须在 **Phase 0** 与 **Phase 1** 优先闭环。

---

## 4. 分期实施顺序与依赖拓扑

### 4.1 跨模块依赖有向图

```mermaid
flowchart TD
    P0["Phase 0：门禁清零与底座收敛<br/>Clippy/Gizmo修复 · SceneAsset v3(AssetGuid) · Input释放/HiDPI · Player场景加载"]

    subgraph PH1["Phase 1：首个 Canvas 2D MVP 闭环 (canvas-2d-mvp.md)"]
        C2D_CAM["正交相机与 2D 视口网格<br/>CameraProjection::Orthographic · XY Grid"]
        C2D_SPR["Sprite 导入与排序渲染<br/>QuadBatch+Bindless · SortingLayer/Order"]
        C2D_UI["ScreenSpaceOverlay Canvas<br/>RectTransform · CanvasScaler · Image/Text/Button · 单流合批"]
        C2D_ED["编辑器 2D/UI 菜单与 RectTool<br/>原地保存 · Play/Stop还原 · Player可交互运行"]
        C2D_CAM --> C2D_SPR
        C2D_SPR --> C2D_UI
        C2D_UI --> C2D_ED
    end

    subgraph PH2["Phase 2：全 2D 生产管线"]
        P2A["2A 图集与像素相机<br/>SpriteAtlas(etagere+mcook) · SpriteEditor九宫切片 · PixelPerfect"]
        P2B["2B Canvas 进阶与多模式<br/>Camera/World Canvas · ScrollRect/Mask/InputField/LayoutGroup"]
        P2C["2C Tilemap 与 2D 物理闭环<br/>Grid2D · TilePalette · TilemapCollider2D · Rapier2D检视/射线/事件"]
        P2D["2D 序列帧/骨骼动画与 2D 光照<br/>Sprite帧轨道 · 2D Skinning · Light2D/ShadowCaster2D"]
        P2A --> P2C
        P2A --> P2D
    end

    subgraph PH3["Phase 3：脚本创作调试、3D 补全与粒子系统"]
        P3A["3A 脚本组件与断点调试器<br/>ScriptComponent · Inspector属性 · Gameplay/UI API · TS+DAP调试"]
        P3B["3B 3D 蒙皮/聚光灯/物理事件/音频<br/>GPU骨骼矩阵上传 · 真SpotLight · 碰撞回调 · WAV/OGG流式加载"]
        P3C["3C CPU/GPU 粒子系统 (VFX)<br/>生命周期曲线模块 · Alpha/Additive Billboard · Compute粒子 · 视口预览窗"]
    end

    subgraph PH4["Phase 4：Frame Debugger、Hub 与全平台发布"]
        P4A["4A Frame Debugger 与 GPU 计时<br/>RenderGraph公开拓扑 · TimestampQuery · 逐DrawCall回放与RT检视"]
        P4B["4B 原生 MEngine Hub (me-hub)<br/>工程管理 · 2D/3D模板向导 · 缓存清理 · 版本与MCP控制台"]
        P4C["4C 构建管线真闭环<br/>Editor Build联动me-cli · WebGPU wasm编译 · Android APK构建"]
    end

    P0 --> C2D_CAM
    P0 --> C2D_SPR
    C2D_ED --> P2A
    C2D_ED --> P2B
    C2D_ED --> P3A
    C2D_SPR --> P3C
    P0 --> P3B
    P2D --> P4A
    P3C --> P4A
    P3A --> P4B
    P3A --> P4C
```

### 4.2 分期交付清单与准出标准

#### Phase 0：门禁清零与横切底座收敛（前置解锁期）
1. **关闭批次 4 遗留项并结算批次 5**：清零全工作区 14 条严格 Clippy 告警，修复 `gizmo_drag.rs` 烘焙网格局部坐标平移跳变，完成批次 4 与批次 5 桌面合并验收。
2. **场景格式 v3 与原地保存**：升级 `me-scene::SceneAsset` 至 `schema_version = 3`，所有资产引用改存持久化 `AssetGuid` + 相对虚拟路径，所有新增组件字段使用 `#[serde(default)]` 兼容读取既有 `.mscene.ron` 与 5 套只读 JSON `.mscene`；修复 `Ctrl+S` 原地保存至当前工程资产路径并配对 `.meta`。
3. **输入与 `me-player` 工程加载**：为 `me-platform::InputState` 公开 `is_mouse_just_released` / `is_key_just_released`、补齐完整键位映射与窗口 `scale_factor` 跟踪；为 `me-editor`（Play 态 `Game` 视口）与 `me-player` 接入 `InputState` 及 `--project` / `--scene` 启动参数。
- **准出标准**：`check-arch.py` 0 错、`cargo clippy --workspace --all-targets -- -D warnings` 0 警、`me-player --scene <path>` 可无损加载并运行 `.mscene.ron` 场景。

#### Phase 1：首个 Canvas 2D MVP 闭环（核心攻坚期，规格见 `canvas-2d-mvp.md`）
1. **正交相机与 2D 视口**：扩展 `Camera3D` 支持 `Orthographic` 投影与 `orthographic_size`，纯 2D 正交路径旁路 3D SSAO/AgX 保持标准 sRGB 色彩；Scene `2D` 模式切换至 `XY` 平面网格与正交相机框。
2. **Sprite 导入与多层排序**：`me-asset` 支持 `Sprite` 元数据（`PPU`、`pivot`、`filter_mode`）与未压缩 `Rgba8Srgb` 烘焙；`me-gpu::QuadBatchRenderer` 绑定 `BindlessTextureTable`（Linear/Nearest 双采样器）与世界矩阵投影；`me-render` 实现 `SpriteRenderer` 按 `(SortingLayer, order_in_layer, world_z, hierarchy_order)` 四元组稳定排序绘制。
3. **ScreenSpaceOverlay Canvas 与交互闭环**：`me-ui` 落地纯数学 `RectTransform` 求解、`CanvasScaler` 与标准按下-释放指针状态机；`me-gpu` 提供圆角矩形、贴图 Sprite 与字形同流保序批次渲染；`me-ui-bridge` 落地 `UiCanvas`、`RectTransform`、`UiImage`、`UiText`、`UiButton`；编辑器补齐 `2D Object` / `UI` 创建菜单、Inspector 面板与 `RectTool`（`T`）。
- **准出标准**：完整通过 [canvas-2d-mvp.md](canvas-2d-mvp.md) 第 7 章定义的编辑器、Play/Stop、`me-player` 与旧 3D 场景兼容验收。

#### Phase 2：全 2D 生产管线（目标一全面达成）
- **2A 图集与像素相机**：落地 `.spriteatlas.ron` 离线 `etagere` 烘焙与运行时透明 UV 重定向、Sprite Editor 多子图/九宫格可视化切片器、`DrawMode::{Sliced, Tiled}` 及 `PixelPerfectCamera2D`。
- **2B Canvas 进阶能力**：补齐 `ScreenSpaceCamera` 与 `WorldSpace` Canvas、支持 UI 节点 2D 旋转变换与逆矩阵射线命中、新增 `ScrollRect`、`Mask / RectMask2D`、`InputField`（接入 `me-platform` 中文 IME）、`Toggle / Slider / Dropdown` 与 `Horizontal / Vertical / GridLayoutGroup`。
- **2C Tilemap 与 2D 物理闭环**：交付 `Grid2D` + 分块合批 `Tilemap` + `RuleTile` + 可停靠 `Tile Palette` 窗口；补齐 `RigidBody2D / Collider2D`（含 `Capsule2D`、多边形、`TilemapCollider2D`、`is_sensor`）的场景序列化、Inspector、绿线 Gizmo、`PhysicsWorld2D::raycast` 与碰撞事件。
- **2D 动画与光照**：扩展 `TimelinePlayer` / `AnimatorController` 支持 Sprite 序列帧与 UI/材质属性轨道、2D 骨骼网格蒙皮，以及 `Light2D` + `ShadowCaster2D` 2D 光照通道。
- **准出标准**：构建一个包含 Tilemap 关卡、Sprite 图集角色动画、2D 物理跳跃碰撞、2D 局部点光与完整 Canvas 背包/设置界面的横版可玩样例，在编辑器与 `me-player` 达到 1440p ≥ 240 FPS。

#### Phase 3：脚本创作调试、3D 补全与粒子系统（目标二、三运行时突破）
- **3A 脚本创作与断点调试**：落地 `ScriptComponent` 序列化与 Inspector `@serializable` 字段绑定、完整生命周期与 UI/物理/场景/音频宿主 API、内置 TS 即时转译 + SourceMap，以及基于 QuickJS 调试协议的 VS Code DAP 断点单步调试器与 `TransactionLog` 反射化属性撤销。
- **3B 3D 能力与音频收尾**：打通 `SkinMatrices` 上传 `pbr_forward.wgsl` 硬件骨骼蒙皮、真锥形 `SpotLight`、2D/3D 物理实体销毁自动回收与 Layer 碰撞矩阵、`.wav / .ogg` 音频流式导入与循环混音总线。
- **3C CPU/GPU 粒子系统**：交付模块化 `ParticleSystem`（发射、形状、生命周期速度/尺寸/颜色渐变、序列帧与碰撞）、CPU 批次与 WGPU Compute Shader 双后端模拟、Scene 视口嵌入式粒子播控预览窗。
- **准出标准**：脚本断点命中与变量检视延迟 `< 50ms`；GPU Compute 粒子 100,000 活动粒子 @1440p 耗时 `< 1.0ms`；骨骼动画角色与粒子特效在 Play/Stop 及 `me-player` 中表现一致。

#### Phase 4：Frame Debugger、原生 Hub 与全平台构建收官（目标三工具链闭环）
- **4A Frame Debugger**：公开 `me-gpu::RenderGraph` Pass 拓扑与资源生命周期，接入 WGPU Debug Group 与硬件 `TimestampQuery`（同步替换 `Profiler` 经验估算值），交付可停靠 `Frame Debugger` 窗口支持逐 DrawCall 截断回放、RT 多通道/深度检视与管线 Uniform 检视。
- **4B 原生 MEngine Hub（`crates/me-hub`）**：基于 `me-ui` + `me-gpu` 交付独立桌面启动器，支持工程列表、4 套 2D/3D 模板创建、`Library/Cache` 管理与一键启动指定工程的 `me-editor`。
- **4C 跨端构建真闭环**：打通编辑器 `Build Settings > Build Player` 调用 `me-cli build`，补齐 `wasm32-unknown-unknown` WebGPU 真产物编译与 Android NDK/Gradle APK 实机产物生成。
- **准出标准**：通过 Hub 创建 2D/3D 模板工程 → 进入 `me-editor` 编辑并用 `Frame Debugger` 逐 DrawCall 核验管线 → 一键导出 Windows / WebGPU 可直接运行产物。

---

## 5. 批次推进纪律与风险控制

1. **严格遵守 3 任务批次制**：每个分期拆解为独立可编译、单文件 `< 600` 行的原子任务（如 Phase 1 拆分为：`P1-1 正交相机与 Sprite 排序渲染`、`P1-2 Canvas 布局/单流合批与按钮事件`、`P1-3 编辑器 2D/UI 工具链、Player 接入与 MVP 样例` 恰好 3 个任务组成一个完整测试批次），每任务登记 [testing-batches.md](../testing-batches.md)，满 3 项执行一次全工作区合并验证。
2. **零 ECS 污染守卫**：所有布局数学（`RectTransform`、`CanvasScaler`）、图集装箱（`etagere`）与批次渲染器（`QuadBatchRenderer`、`RenderGraph` 调试钩子）均下沉至无 ECS 底座 crate 并附带独立单元测试，由 `me-ui-bridge` 与 `me-render` 单向消费。
3. **3D 画质与性能零退化门禁**：所有新增 2D/UI/粒子 Pass 在无对应激活组件的旧 3D 场景中必须被 `RenderGraph` 自动剔除或零提交旁路，确保 `orca-bistro`、`orca-suntemple`、`pbr-showcase`、`pine-forest`、`abyssal-garden` 的渲染像素与帧耗时无退化。
