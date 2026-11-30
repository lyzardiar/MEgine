# 相机渲染纹理与 Canvas 显示规格

- **任务编号**：`task_2a30922d`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C／3B（多相机离屏渲染与 UI 复合显示闭环）
- **源码与门禁基线**：`crates/me-asset/src/{lib.rs, meta.rs, sprite_index.rs}` · `crates/me-gpu/src/{resources.rs, ordered_quad.rs, ordered_quad.wgsl}` · `crates/me-render/src/{extract.rs, frame_camera.rs, frame_2d.rs, pixel_perfect.rs, frame_debugger.rs, pbr_pipeline/urp.rs}` · `crates/me-ui/src/rect_layout.rs` · `crates/me-scene/src/{canvas.rs, format.rs, canvas_transaction.rs}` · `crates/me-ui-bridge/src/{canvas.rs, canvas_draw.rs}` · `crates/me-script/src/{runtime_api.rs, sdk_behavior.d.ts}` · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **前置规格**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [frame-debugger.md](frame-debugger.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md) · [project-scene-list.md](project-scene-list.md) · [webgpu-player-build.md](webgpu-player-build.md) · [android-player-build.md](android-player-build.md)

---

## 1. 范围、模块切分与命名渲染纹理／相机身份契约

### 1.1 范围、非目标与架构门禁边界

本规格基于引擎既有 2D／3D 相机管线、`BindlessTextureTable` 与三模式 `UiCanvas` 渲染底座，定义**命名渲染纹理资产（`*.rendertexture.ron`）**、**辅助输出相机绑定（`CameraTargetTexture`）**、**`UiImage` 离屏纹理采样**、帧内生产消费拓扑、主副镜头十维隔离、动态调整尺寸（Resize）、无效目标处理、WGPU 零冲突反馈环截断、GPU 资源池生命周期、历史归档兼容及双端双分辨率像素夹具。多目标 MRT、CubeMap 渲染纹理、MSAA 离屏解析及并发多台活动离屏生产者（首版固定上限为 `1` 台获胜活动辅助相机，但拓扑与环检测算法原生兼容后续多生产者扩展）不在首版范围。

`crates/me-render/src/textures.rs` 当前已达 870 行（超 600 行软上限），**严禁**向其追加代码。所有新增与修改模块必须遵守 `python scripts/check-arch.py` 约束（单文件 `<= 600` 行，无环依赖，`me-asset`／`me-gpu` 零 ECS 依赖，热路径与 `me-script` 零 `serde_json`）：

| Crate / 脚本 | 新增或修改模块 | 行数预算 | 核心职责边界 |
| :--- | :--- | :---: | :--- |
| `me-asset` | 新增 `src/render_texture.rs`；修改 `src/{meta.rs, lib.rs}` | 新文件 `<= 280` 行 | 新增 `ImporterKind::RenderTexture`、`RenderTextureAsset`（`schema_version: 1`）、两阶段校验与 `RenderTextureAssetIndex`。 |
| `me-gpu` | 新增 `src/bindless_slots.rs`；微调 `src/resources.rs` | 新文件 `<= 220` 行 | 为 `BindlessTextureTable` 提供 `register_external`、`replace_external` 与 `release_slot`（`free_slots: BTreeSet<u16>` 复用）。 |
| `me-render` | 新增 `src/{render_texture.rs, render_texture_pool.rs, frame_debugger/aux_camera.rs}`；微调 `src/extract.rs` | 各新文件 `<= 280` 行 | 定义 `CameraTargetTexture`、主副相机原型隔离、物理双纹理池、同帧 Resize、`aux_lightmap`／`aux_bloom_pyramid` 隔离及 Frame Debugger 采集。 |
| `me-scene` / `me-ui-bridge` | 新增 `me-scene/src/render_texture_binding.rs`、`format/legacy/v{N}.rs`；修改 `canvas.rs`、`me-ui-bridge/src/{canvas.rs, canvas_draw.rs}` | 新文件 `<= 220` 行 | 持久化 `EntityRecord.camera_target_texture` 与 `UiImage.{render_texture_guid, render_texture_path}`，执行 `N -> N+1` 升版、离屏画布过滤与回边纯黑截断。 |
| `me-script` / `me-editor` / `me-cli` | 新增 `me-script/src/render_texture.rs`、`me-editor/src/{render_texture_ui.rs, render_texture_actions.rs}`、`me-cli/src/render_texture_pkg.rs`；修改 `scripts/check-frost-asset-meta.py` | 各新文件 `<= 320` 行 | 暴露零 `serde_json` 的 `resizeRenderTexture`／`getRenderTextureSize`、编辑器创建与 Inspector 绑定、三端构建闭包预检及 `.meta` 提交门禁。 |

### 1.2 命名渲染纹理资产（`*.rendertexture.ron`）与双通道身份解析

1. **源文件与侧车结构**：
   - 文件位于工程目录内，后缀固定为 `.rendertexture.ron`（拒绝符号链接、重解析点及 `> 64 KiB` 文件），配对 `schema_version: 2, importer: RenderTexture` 的 `.rendertexture.ron.meta` 侧车（`check-frost-asset-meta.py` 注册 `'render-texture': 'RenderTexture'` 强制成对校验）。
   - 描述符仅存元数据，不存静态纹素字节：
   ```rust
   pub const RENDER_TEXTURE_SCHEMA_VERSION: u32 = 1;
   pub const DEFAULT_RENDER_TEXTURE_DIM: u32 = 256;
   pub const MIN_RENDER_TEXTURE_DIM: u32 = 1;
   pub const MAX_RENDER_TEXTURE_DIM: u32 = 4096;
   pub const RECOMMENDED_RENDER_TEXTURE_DIM: u32 = 2048;
   pub const MAX_RENDER_TEXTURE_NAME_LEN: usize = 128;

   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(deny_unknown_fields)]
   pub struct RenderTextureAsset {
       pub schema_version: u32,                // 固定为 1，预检不符报 UnsupportedRenderTextureVersion
       pub name: String,                       // trim() 后非空、<=128 字节、无控制字符、全工程大小写敏感唯一
       pub width: u32,                         // 有限整数 1..=4096，越界报 InvalidRenderTextureSize
       pub height: u32,                        // 有限整数 1..=4096，越界报 InvalidRenderTextureSize
       #[serde(default)]
       pub filter_mode: SpriteFilterMode,      // Linear (默认) | Nearest
       #[serde(default = "default_true")]
       pub has_depth: bool,                    // true (默认) | false
   }
   ```
2. **组件侧双通道解析优先级（P0–P5）**：
   全零 `AssetGuid` 归一化为 `None`。当 `guid == None && path.trim().is_empty()` 时为 `Unbound`；否则 `RenderTextureAssetIndex::resolve(guid, path)` 严格按序短路裁决：
   - **P0（越界路径拦截）**：`path` 含盘符、前导 `/`、`..`、隐藏段、非 `.rendertexture.ron` 后缀或未通过 `contained_file` 时立即拒绝（`OutOfBoundsRenderTexturePath`）；
   - **P1（GUID 唯一命中）**：`by_guid[g]` 唯一命中合法资产时直接采用（重命名／移目录不置脏场景，下次显式保存刷新 `path`；若该资产自身损坏直转 P5，严禁按旧路径误绑他物）；
   - **P2（重复 GUID 阻断）**：`by_guid[g]` 命中 `>= 2` 条路径时拒绝盲猜，报 `DuplicateGuid`；
   - **P3（纯路径首次绑定）**：`guid == None` 且规范化 `path` 命中合法 `RenderTexture` 资产时采用并内存回填 `guid`（非 `RenderTexture` 导入器转 P5）；
   - **P4（GUID 与路径身份冲突）**：`guid == Some(expected)` 未命中但 `path` 处存在异 GUID 资产时，严格报 `IdentityConflict` 阻断；
   - **P5（缺失／损坏／重名冲突）**：返回对应 `AssetError`，转入 §2.3 `S1: InvalidTarget`。
3. **脚本侧标识解析（N1–N3）**：`resizeRenderTexture`／`getRenderTextureSize` 支持传入：① `ScriptAssetRef { guid, path }`（走 P0–P5）；② 实体 `EntityId`（解析该实体 `CameraTargetTexture` 或 `UiImage` 当前绑定的 RT）；③ 字符串（依次尝试非零 UUID $\to$ `"assets/..."` 或 `"*.rendertexture.ron"` 路径 $\to$ 工程唯一逻辑名称 `by_name[trimmed]`）。

### 1.3 尺寸钳制、GPU 格式、零翻转 UV 与双纹理显存预算

1. **尺寸上限与设备向下钳制**：请求尺寸 `(w_req, h_req)` 硬性限制在正整数闭区间 **`1..=4096`**（支持任意非 2 次幂矩形；`0`、负数、小数、`NaN/Inf` 或 `>= 4097` 一律拒绝报 `InvalidRenderTextureSize`）。设当前 `GpuDevice` 二维纹理上限为 $L_{\text{dev}} = \max(\text{max\_texture\_dimension\_2d}, 1)$，实际分配有效尺寸为：
   $$w_{\text{eff}} = \min(w_{\text{req}},\; L_{\text{dev}}), \qquad h_{\text{eff}} = \min(h_{\text{req}},\; L_{\text{dev}})$$
   发生向下钳制时保持磁盘 `.rendertexture.ron` 不变，输出单次去重 `WARN RenderTextureClampedToDeviceLimit`，且下游辅助相机宽高比、`PixelPerfectCamera2D` 与 `UiImage.preserve_aspect` 统一以 **`[w_eff, h_eff]`** 为唯一几何真值。
2. **颜色格式、线性光混合与正立 UV 直通**：
   - 颜色纹理格式锁定为 **`wgpu::TextureFormat::Rgba8UnormSrgb`**（`mip_level_count = 1, sample_count = 1`）。写端 `needs_srgb_encoding` 为 `false`，清屏色、3D URP 色调映射与 2D `OrderedQuad` 在线性光空间混合后由硬件 ROP 编码写入 sRGB；读端 `ordered_quad.wgsl`（`SPRITE`）由硬件纹理单元自动解码回线性光，彻底消除半透明二次 Gamma 暗化或泛白灰边。
   - WGPU 帧缓冲与纹理采样原点均位于左上角 `(0, 0)`，`RenderTexturePool` 注册 `SpriteTexture { texture: slot, texture_size: [w_eff, h_eff], rect_px: [0, 0, w_eff, h_eff], filter, .. }`，`uv_rect` 恒为 **`[0.0, 0.0, 1.0, 1.0]`**（**`flip_y == false`**，仅暴露 `slice_id = 0`）。`Linear` 启用纹素中心内缩钳制，`Nearest` 走精确整数纹素 `textureLoad`。
3. **可选 `Depth32Float` 与物理双纹理显存公式**：
   - `has_depth == true`（默认）：分配同尺寸 `Depth32Float`（`RENDER_ATTACHMENT | TEXTURE_BINDING`），支持完整 3D PBR + 2D 混合管线；
   - `has_depth == false`：零深度分配，支持纯 2D 世界管线（若开启 `Skybox` 或存在可见 3D `MeshRenderer`，跳过 3D URP 改用 `clear_color` 清屏绘制 2D 并记单次去重 `WARN`）。
   - 采用 §2.4 物理双颜色纹理分离（`attachment_tex` + `sampled_tex`）后，单实例持久显存精确为：
     $$\text{VRAM}_{\text{bytes}}(w_{\text{eff}}, h_{\text{eff}}, \text{has\_depth}) = 4 \cdot w_{\text{eff}} \cdot h_{\text{eff}} \cdot \big(2 + [\text{has\_depth}]\big)$$
     单张推荐尺寸 `<= 2048×2048`（含深度 `48 MiB`）；全局池硬上限桌面端为 **`256 MiB`**、WebGPU／Android 为 **`128 MiB`**、最大驻留实例数为 **`64`**（超限拒绝分配并报 `RenderTextureVramBudgetExceeded`）。

### 1.4 相机身份原型级绝对隔离契约

在 `me-render` 定义组件 `CameraTargetTexture { pub target_guid: Option<AssetGuid>, pub target_path: String }`。实体是否挂载 `CameraTargetTexture` 构成主屏相机与辅助输出相机的**唯一原型分界线**：
- 全库所有主屏相机查询（`extract.rs::extract_scene_system`、`FrozenShell::new` 等）统一施加 **`Without<CameraTargetTexture>`** 过滤：即便场景无任何主屏相机、或辅助相机的目标纹理为 `Unbound`／缺失／竞争落选，**辅助相机也严禁回退抢占 `ExtractedScene.active_camera`**。
- 主屏 `UiCanvas`（`ScreenSpaceCamera`）若手动绑定辅助相机实体，确定性返回 `CanvasIssue::CameraNotPresented`。

---

## 2. 生产消费拓扑顺序、主副镜头隔离、无效目标与反馈环截断

### 2.1 多辅助相机竞争裁决与阶段 1 $\to$ 阶段 2 拓扑顺序

1. **多辅助相机全序竞争裁决（`MAX_ACTIVE_OFFSCREEN_PRODUCERS = 1`）**：
   每帧仿真步进（物理、脚本、动画、粒子）完成后，调度器筛选满足 `cam.active && hierarchy.is_active(entity)`、挂载 `CameraTargetTexture` 且目标解析命中合法驻留 `RenderTexture` 的候选相机，按全序键 **`(HierarchyOrder(entity), entity.to_bits())`** 严格升序排序：
   - 首项 `candidates[0]` 当选本帧唯一**活动离屏生产者（`C_aux`）**；
   - 其余落选候选 `candidates[1..]` 跳过离屏 Pass，按目标关系输出单次去重 `WARN`：与获胜者同目标报 `DuplicateRenderTextureProducer`；异目标报 `AuxiliaryCameraLimitExceeded`（该未获生产的目标纹理归入 `IdleCleared` 透明黑态）；冲突解除后自动重武装告警键。
2. **帧内两阶段串行提交**：
   - **阶段 1（离屏生产）**：先对新分配或刚失去生产者的有效 RT 执行单次透明黑 `[0, 0, 0, 0]` 清屏同步；随后执行获胜 `C_aux` 的离屏渲染至 `attachment_tex`，并在阶段 1 末尾通过 `copy_texture_to_texture` 发布至 `sampled_tex`。
   - **阶段 2（主画面呈现）**：主相机合成世界与三模式主 Canvas，消费端 `UiImage` 直接采样当帧刚发布的 `sampled_tex`（`me-player --headless-capture` 首帧零延迟；`me-editor` 同帧绘制 `Scene` 与 `Game` 多视口时，阶段 1 **仅执行 1 次**并由双视口共享 `sampled_tex`）。

### 2.2 主镜头与辅助画面十维严格隔离矩阵

| 隔离维度 | 阶段 1：辅助相机离屏画面（`RenderTexture`） | 阶段 2：主镜头呈现画面（Swapchain / Headless / GameView） |
| :--- | :--- | :--- |
| **1. 视口尺寸** | 强制铺满 `[0, 0, w_eff, h_eff]`，免疫宿主窗口缩放与 DPI。 | 宿主客户区、`--width/--height` 或 `Game` 槽像素 `[main_w, main_h]`。 |
| **2. 像素格式** | 固定 `Rgba8UnormSrgb`（`PostResolve` 按目标格式选管线）。 | Swapchain 格式（如 `Bgra8UnormSrgb`）或离屏 `Rgba8UnormSrgb`。 |
| **3. 清屏与 Alpha** | 独立读取 `C_aux` 的 `clear_flags` 与直通 Alpha `clear_color`（支持 `a=0` 透明底立绘）。 | 独立读取 `C_main` 的 `clear_flags` 与 `clear_color`。 |
| **4. 视锥与宽高比** | 独立构造 `FrameCamera`，宽高比固定取 `w_eff / h_eff`。 | 使用 `C_main` 位姿与 `main_w / main_h` 宽高比。 |
| **5. 像素完美相机** | 若 `C_aux` 挂载，按 `[w_eff, h_eff]` 独立求解整数倍率与留边。 | 若 `C_main` 挂载，按 `[main_w, main_h]` 独立求解。 |
| **6. 2D 光照贴图** | 独占缓存槽 **`Frame2d.aux_lightmap`**，避免跨分辨率反复重建纹理。 | 分别使用 `game_lightmap` 与 `scene_lightmap`。 |
| **7. 3D 深度与泛光** | 独占 `[w_eff, h_eff]` 深度附件与 **`aux_bloom_pyramid`** 缓存槽。 | 使用主视口深度附件与主画面 `bloom_pyramid`。 |
| **8. Canvas 路由与静默** | **仅渲染**可见 `WorldSpace` 画布（`Unassigned` 或绑 `C_aux`）及显式绑 `Entity(C_aux)` 的 `ScreenSpaceCamera` 画布；**严禁进入任何 `ScreenSpaceOverlay` 或主相机专属画布**（零误报 `CameraNotPresented`）。 | 渲染 `WorldSpace`（`Unassigned` 或绑 `C_main`）、绑 `Entity(C_main)` 的 `ScreenSpaceCamera` 及全部活动 `ScreenSpaceOverlay` 画布（静默豁免已由活动 `C_aux` 出图的专属画布）。 |
| **9. 指针与焦点输入** | **纯只读绘制，零输入路由**（不参与 `hit_test`、捕获或焦点分配）。 | 宿主指针、滚轮与导航事件仅路由至主画面 `CanvasRuntime`。 |
| **10. Editor 覆盖层** | **绝对纯净游戏画面**：严禁运行 `EditorOverlayRenderer`、网格、选框、Gizmo 或 `hidden_entities`。 | 阶段 2 末尾按视口开关叠加网格、线框与变换 Gizmo。 |

### 2.3 五态运行状态机与双端行为真值表

| 状态 | 触发谓词 | 阶段 1 行为 | 阶段 2 `UiImage` 行为 | Editor 诊断／表现 | Player 诊断／退出码 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`S0: Unbound`** | 未绑定 RT 引用 | 不创建离屏任务 | 普通 `Sprite` 或 `Solid` | 零告警 | 正常退出 `0` |
| **`S1: InvalidTarget`** | 缺失文件／侧车、损坏、非 `RenderTexture`、重名／重复 GUID、越界路径或尺寸不在 `1..=4096` | 跳过阶段 1；不分配纹理；`C_aux` 不回退为主相机 | Editor 输出 `MissingSprite` 洋红棋盘格 | 单次去重 `WARN MissingRenderTexture`；修复或重绑后下帧恢复 | **`Presentation::new` 启动预检硬阻断**，不产出 PNG，**`exit_code != 0`** |
| **`S2: IdleCleared`** | RT 合法有效，但当前无活动获胜生产者（未绑相机、相机停用／销毁／解绑或超额落选） | 首次分配当帧及**失活边沿当帧**执行 1 次清屏写入**透明黑 `[0, 0, 0, 0]`** 并发布至 `sampled_tex`；后续空闲帧零 GPU 开销 | 采样 `sampled_tex` 得精确 `[0, 0, 0, 0]`（透出底层背景，零显存垃圾、非洋红） | 静默（超额落选仅记 1 次 `AuxiliaryCameraLimitExceeded`） | 合法状态正常渲染，退出码 `0`；相机重启用后**同帧立即恢复实时画面** |
| **`S3: LiveProduced`** | RT 有效 + 活动获胜 `C_aux` + 无环路 | 渲染至 `attachment_tex` 并拷贝发布至 `sampled_tex` | 采样当帧最新 `sampled_tex` 实时画面 | 零告警 | 首帧即得完整画面，退出码 `0` |
| **`S4: CycleTruncated`** | 阶段 1 受 `C_aux` 渲染且落入 `C_aux` 可见裁剪域的从属 Canvas 内，活动 `UiImage` 采样 `ActiveWriteStack` 中的 RT | **仅在阶段 1 将成环 `UiImage` 切断纹理绑定，替换为不透明纯黑实色块 `[0, 0, 0, 1] * effective_alpha`**，其余图元照常渲染并发布 | 阶段 2 `ActiveWriteStack` 已空，主画面与主镜头下的同一 `WorldSpace` 画布正常采样已完成的 `sampled_tex`（内层子屏呈纯黑块） | 单次去重 `WARN RenderTextureFeedbackLoop`；零 WGPU 验证错误；解环下帧自动恢复 | 同左截断为纯黑 `[0, 0, 0, 1]` 并记单次 `WARN`，安全退出 `0` |

### 2.4 WGPU 双层零冲突反馈环截断架构

1. **物理层（写附件与只读采样槽双纹理分离）**：
   在支持 Bindless `TextureViewArray`（每页 128 槽整页绑定）的后端，若同一 `wgpu::Texture` 既作 `RENDER_ATTACHMENT` 又驻留在某纹理页 `P`，阶段 1 绘制同页任意普通 `SpriteRenderer` 即会触发 `wgpu-core` `ResourceUsageCompatibilityError` 崩溃。因此每个驻留条目物理分离为两张同尺寸 `Rgba8UnormSrgb` 纹理：
   - **`attachment_tex`**（`RENDER_ATTACHMENT | COPY_SRC`）：仅作阶段 1 颜色附件，**绝不进入 `BindlessTextureTable`**；
   - **`sampled_tex`**（`TEXTURE_BINDING | COPY_DST`）：独占注册入 `BindlessTextureTable` 槽位 `slot: u16`，**绝不作颜色附件**；
   - 阶段 1 最后一个渲染 Pass 结束后执行 `encoder.copy_texture_to_texture(attachment_tex, sampled_tex, size)` 发布。
2. **逻辑层（`ActiveWriteStack` 有向回边检测与视锥门控告警）**：
   物理分离后仍须阻断阶段 1 读取上一帧旧 `sampled_tex` 造成跨帧无限镜廊残影。调度器维护递归写栈 `active_write_stack: Vec<(Entity, AssetGuid)>`（原生支持直接自环 $RT_A \to RT_A$ 及多生产者扩展下的间接环 $RT_A \to RT_B \to RT_A$）：阶段 1 离屏 `CanvasFrame` 中凡命中 `active_write_stack` 的 `UiImage` 一律替换为纯黑 `Solid([0, 0, 0, 1])`；**仅当该替换图元实际通过局部裁剪链与 `C_aux` 视锥裁剪（`ProjectedQuad::new` 返回 `Some`）时**，才记录去重键 `(camera, writing_rt, ui_image_entity, sampled_rt)` 并输出 `1` 次 `WARN RenderTextureFeedbackLoop`（视锥外其他房间的公共 `WorldSpace` 监控屏零误报；环路解除后立即清除该键锁存以备后续重报）。

---

## 3. 动态 Resize、`RenderTexturePool` 生命周期与持久化／Play-Stop 契约

### 3.1 动态调整尺寸（Resize）与同帧五阶段同步公式

1. **双触发源与脚本 API**：
   - 编辑态修改 `.rendertexture.ron`（点击 `[Apply]` 或磁盘热重载）立即更新作者尺寸与驻留实例；
   - Play 期脚本通过 `ctx.resizeRenderTexture(rt, width, height)` / `ME.resizeRenderTexture(rt, width, height)`（及只读查询 `getRenderTextureSize(rt?) -> [w_eff, h_eff] | null`）提交运行期覆写（同帧同 GUID 多次请求按最后写入胜出；目标 `[w_eff, h_eff]` 未变时 `NoOp` 短路）。非有限整数或越出 `1..=4096` 立即抛 `RangeError("InvalidRenderTextureSize")` 并随当前回调原子回滚暂存写入。
2. **同帧 S1 $\to$ S5 零滞后同步管线**：
   - **S1**：脚本阶段或编辑应用提交 `pending_resizes`；
   - **S2**：渲染起点重建新尺寸 `attachment_tex`、`sampled_tex` 与可选 `Depth32Float`，调用 `BindlessTextureTable::replace_external(slot, new_sampled_tex, new_sampled_view)` **保原 `slot` 就地替换**（不增长槽位），旋转 Frame Debugger 资源令牌，递增 `sprite_binding_generation` 并更新 `Frame2d::sprites[(guid, 0)]` 尺寸为 `[w_eff, h_eff]`；
   - **S3**：辅助相机同帧以新宽高比 $r = \max(w_{\text{eff}} / h_{\text{eff}}, 0.05)$ 重算投影（透视 $P_{11} = \cot(\theta_y / 2), P_{00} = P_{11} / r$；正交 $h_w = h_h \cdot r, P_{00} = 1/h_w, P_{11} = 1/h_h$；`PixelPerfectCamera2D` 按 $\text{scale} = \max(\min(\lfloor w_{\text{eff}}/\text{rw}\rfloor, \lfloor h_{\text{eff}}/\text{rh}\rfloor), 1)$ 与 `div_euclid(2)` 偏移同帧重算整数倍率或居中裁剪）并完成阶段 1 出图；
   - **S4**：`CanvasRuntime::draw_commands` 对开启 `preserve_aspect == true`（`Simple` 模式）的消费端 `UiImage` 按 $s = \min(W_{\text{rect}}/w_{\text{eff}}, H_{\text{rect}}/h_{\text{eff}})$ 同帧重算居中内接矩形（`pixel_perfect == true` 时衔接 `snap_rect` 取整）；
   - **S5**：主屏阶段 2 合成提交，全程零黑帧闪烁、零一帧几何滞后。

### 3.2 按需分配、槽位回收、Android 挂起重建与 Frame Debugger 命名

1. **零空闲预占与引用归零回收**：资产扫描期占用 **`0 B` 显存与 `0` 个槽位**。仅当某帧存在活动生产者或可见消费者（$R_{\text{active}}(F) = R_{\text{producer}} \cup R_{\text{consumer}}$）时按需分配；一旦 `guid ∉ R_active(F)`、资产被删或场景切换阶段二淘汰，立即销毁颜色／深度纹理并调用 `release_slot(slot)` 将槽位归还 `free_slots: BTreeSet<u16>`（槽位指向 `1×1` 白占位图释放底层显存）。
2. **Android `Suspended -> Resumed` 零驻留休眠**：`suspended()` 排空 GPU 队列后销毁全部驻留 RT 颜色／深度纹理使后台显存降为 `0 B`，保留 `slot` 与当前 `requested_size`（含运行期缩放）；`resumed()` 在恢复首帧前按保留的 `requested_size` 重建纹理、`replace_external(slot)` 就地重绑并先跑完阶段 1 `AuxCameraPass`，确保返回前台首帧无黑块且缩放尺寸不丢失。
3. **Frame Debugger 可观测命名**：离屏提交标签固定为 `"me-render-offscreen-rt:<rt_name>"`，Pass 标签冠以 **`"AuxCameraPass:<rt_name>"`**（排在主视口 Pass 之前），颜色／深度附件登记为 `"RT:<rt_name>"`（`Rgba8UnormSrgb`）与 `"RT:<rt_name>:Depth"`（`Depth32Float`），读写边记录 `"RT:<rt_name> [slot #<slot>]"`，支持逐步截断预览。

### 3.3 持久化字段、参数化升版、三端打包与编辑器 Play／Stop 隔离

1. **`EntityRecord` 与 `UiImage` 持久化及双通道仲裁**：
   - `EntityRecord` 末尾追加 `#[serde(default, skip_serializing_if = "Option::is_none")] pub camera_target_texture: Option<CameraTargetTexture>;`（主屏相机为 `None`，`.mscene.ron` **0 新增行**）。
   - `UiImage` 追加 `#[serde(default, skip_serializing_if = "Option::is_none")] pub render_texture_guid: Option<AssetGuid>` 与 `#[serde(default, skip_serializing_if = "String::is_empty")] pub render_texture_path: String`（未绑 RT 的普通 `UiImage` **0 新增行**）。
   - **双绑定无损保留规则**：当 `UiImage.has_render_texture() == true` 时，`render_texture` 通道严格优先（有效时采样离屏槽位，缺失时显示 `MissingSprite` 绝不静默回退掩盖故障），同时磁盘与内存**完整保留底层 `sprite_guid / sprite_path / sprite_slice_id / draw_mode` 不清空**；将 `Render Texture` 清除为 `None` 的同帧立即 100% 恢复原 Sprite 切片与九宫格外观。
2. **参数化归档升版（`N -> N + 1`）与 `me-cli cook / build`**：
   - 设合入时刻主干 `SCENE_SCHEMA_VERSION = N`（当前基线 `18` / `MSCENE18`），新增 `legacy/v{N}.rs` 冻结历史二进制布局并将版本号升至 `N + 1`（`MSCENE{N+1:02}`），`v2..=v{N}` 旧归档无损加载零回归。
   - `me-cli cook` 仅校验 `.rendertexture.ron` 元数据合法性与全局唯一性，**严禁生成静态 `.mcook` 纹素包**；`me-cli build` 提取启用场景依赖闭包（剔除未引用死资产；缺失或损坏时以退出码 `3` 硬阻断），将 `.rendertexture.ron(.meta)` 原样打入 Windows、WebGPU（登记 `mengine-web-manifest.json` `blake3`）与 Android APK（登记 `assets/mengine/asset-index.ron`）。
3. **编辑器入口、Undo、Prefab 覆盖键与 `Play / Stop` 双层隔离**：
   - 新增 `Assets > Create > Rendering > Render Texture`（`AssetCreate_RenderTexture`，默认 `256×256, Linear, has_depth: true`）、资产 Inspector、`Camera` `"Target Texture"`（`CamTargetTexPickBtn`）与 `UI Image` `"Render Texture"`（`UiImgRtPickBtn`，适配 `200 px` 窄栏），全部走 `CanvasComponentEdit` 单笔撤销事务；注册正交 `PrefabFieldId`：`"camera_target_texture"`、`"camera_target_texture.target"` 与 `"ui_image.render_texture"`（与 `"ui_image.sprite"` 独立互不污染）。
   - **`Play / Stop` 隔离**：Play 期 `resizeRenderTexture` 仅写运行态 `play_overrides`（磁盘 `.rendertexture.ron`、`TransactionLog` 与 `scene_dirty` 零改动）；执行 `Stop` 同帧清空 `play_overrides`、释放运行期新增槽位并将缩放过的驻留实例原位重建回磁盘作者尺寸（`slot` 不变，零槽位泄漏，`scene_dirty` 精确还原为 `pre_play_dirty`）。

---

## 4. 双端双分辨率验收夹具、精确像素真值表与后台验证规程

### 4.1 原创确定性夹具集（`assets/camera-render-texture/`）

夹具全部由纯代码生成并配备 `schema_version: 2` `.meta` 侧车（通过 `npm run check:asset-meta`）：
- **渲染纹理**：① `MiniMap256.rendertexture.ron`（`name: "MiniMap256", width: 256, height: 256, filter_mode: Nearest, has_depth: false`）；② `Mirror128.rendertexture.ron`（`name: "Mirror128", width: 128, height: 128, filter_mode: Linear, has_depth: true`）。
- **纯色 `16×16` Sprite（`PPU = 16.0, Nearest`）**：`MainRed.png` `(220, 40, 40, 255)`、`RemoteYellow.png` `(250, 210, 20, 255)`、`EastCoral.png` `(240, 110, 30, 255)`。
- **Play 期缩放组件脚本 `Scripts/ResizeMiniMap512x256.js`**：
  ```javascript
  export default {
    onStart(ctx) {
      ctx.resizeRenderTexture("MiniMap256", 512, 256);
    },
  };
  ```

### 4.2 场景 1（`IsolationAndResize.mscene.ron`）双向隔离与 Resize 像素真值

- **世界与 UI 布局**：`MainCam` `(0, 0, 10)`（正交 `size = 3.6`，深蓝清屏 `(15, 25, 45)`，视锥内含 `(-3, 0)` 的 `MainWorldRed`）；远端 `AuxCam` `(100, 0, 10)`（正交 `size = 4.0`，深绿清屏 `(10, 60, 30)`，绑定 `MiniMap256`，中心 `(100, 0)` 含 `3×3` `RemoteTarget` 亮黄，右侧 `(106, 0)` 含 `2×4` `RemoteEastMarker` 珊瑚橙——`256×256` `1:1` 视锥 `X ∈ [96, 104]` 时位于视锥外，`512×256` `2:1` 视锥 `X ∈ [92, 108]` 时进入右侧 `UV=(0.875, 0.50)`）；主屏 `ScreenSpaceOverlay`（`ConstantPixelSize = 1.0, pixel_perfect = true`）左上角放置防污染探针 `HudMagenta` `[20, 20, 80, 80]` `(255, 0, 255)` 与 `HudCyan` `[100, 20, 80, 80]` `(0, 255, 255)`，右上角 `(-20, -20)` 放置 `200×200` 的 `UiImage_MiniMap`（`1280×720` 外框 `[1060, 20, 200, 200]`，`1024×768` 外框 `[804, 20, 200, 200]`）。

| 探针 | 位置与验证语义 | `1280×720` `(x, y)` | `1024×768` `(x, y)` | `S1-A`（初始 `256×256`）RGB | `S1-B`（`512×256` + `preserve_aspect`）RGB |
| :---: | :--- | :---: | :---: | :---: | :---: |
| **P1-01** | 主屏中心（无远端黄精灵，`AuxCam` 未抢主屏） | `(640, 360)` | `(512, 384)` | `(15, 25, 45) ± 1` | `(15, 25, 45) ± 1` |
| **P1-02** | 主屏左侧 `MainWorldRed` | `(340, 360)` | `(192, 384)` | `(220, 40, 40) ± 1` | `(220, 40, 40) ± 1` |
| **P1-03/04** | 主画布左上 `HudMagenta` / `HudCyan` | `(60, 60)` / `(140, 60)` | `(60, 60)` / `(140, 60)` | `(255, 0, 255)` / `(0, 255, 255)` `± 1` | `(255, 0, 255)` / `(0, 255, 255)` `± 1` |
| **P1-05** | 小地图中心 `UV=(0.5, 0.5)`（`RemoteTarget`） | `(1160, 120)` | `(904, 120)` | `(250, 210, 20) ± 2` | `(250, 210, 20) ± 2` |
| **P1-06** | 小地图左上 `dx=+30, dy=+30`（防 HUD 污染／上信箱带） | `(1090, 50)` | `(834, 50)` | `(10, 60, 30) ± 2` | **`(15, 25, 45) ± 1`**（上信箱留白 `y∈[20,70)`） |
| **P1-07** | 小地图右下 `dx=+184, dy=+184`（深绿底／下信箱带） | `(1244, 204)` | `(988, 204)` | `(10, 60, 30) ± 2` | **`(15, 25, 45) ± 1`**（下信箱留白 `y∈[170,220)`） |
| **P1-10** | 内接 `2:1` 框左上 `dx=+16, dy=+60`（深绿底零污染） | `(1076, 80)` | `(820, 80)` | `(10, 60, 30) ± 2` | `(10, 60, 30) ± 2` |
| **P1-11** | 扩宽视锥右侧 `dx=+175, dy=+100`（`UV=(0.875, 0.5)`） | `(1235, 120)` | `(979, 120)` | `(10, 60, 30) ± 2` | **`(240, 110, 30) ± 2`**（命中 `RemoteEastMarker`） |

**全区域零污染与 Stop 恢复硬判据**：扫描小地图全部 `200×200 = 40,000` 个像素，主 HUD 品红／青色及主世界红色像素数恒等于 **`0`**；Editor 执行 `Stop` 后首帧立即 100% 恢复 `S1-A` 真值且 `scene_dirty == false`。

### 4.3 场景 2（`FeedbackLoopAndRecovery.mscene.ron`）反馈环与失效恢复真值

远端 `AuxCam` `(100, 0, 10)` 绑定 `Mirror128`，视锥内同时包含中心 `(100, 0)` 的亮黄 `RemoteTarget` 与右侧 `(102.5, 0)` 绑定 `Entity(AuxCam)` 的 `WorldSpace` 画布 `RemoteWorldCanvas`（内含全幅白底 `UiImage_Self`），主屏右上角 `200×200` `UiImage_Monitor` 显示 `Mirror128`：

| 探针／指标 | `1280×720` / `1024×768` | `S2-1` 自环截断（`UiImage_Self` 绑 `Mirror128`） | `S2-2` 移除自环引用 | `S2-3` 停用 `AuxCam` | `S2-4` 重启 `AuxCam` | `S2-5` 改绑缺失 `MissingRT` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **P2-03** 监控框中心 | `(1160,120)` / `(904,120)` | `(250, 210, 20) ± 2` | `(250, 210, 20) ± 2` | **`(15, 25, 45) ± 1`**（透明黑透蓝底） | `(250, 210, 20) ± 2` | Editor: 偶格 `(237, 5, 238) ± 2`<br/>Player: 不渲染 |
| **P2-05** 子画布投影中心 `dx=+162, dy=+100` | `(1222,120)` / `(966,120)` | **`(0, 0, 0) ± 1`**（回边纯黑截断块） | **`(255, 255, 255) ± 2`**（恢复白块） | **`(15, 25, 45) ± 1`** | `(255, 255, 255) ± 2` | Editor: 偶格 `(237, 5, 238) ± 2`<br/>Player: 不渲染 |
| **P2-06/07** 缺图边框 `(+20,+3)`／奇格 `(+112,+87)` | 见外框偏移 | 深绿 / 亮黄 | 深绿 / 亮黄 | 主屏蓝底 | 深绿 / 亮黄 | Editor: 边框 **`(255,0,255) ± 1`**、奇格 **`(56,5,58) ± 2`** |
| **WGPU Validation Error** | — | **`0`** | **`0`** | **`0`** | **`0`** | **`0`** |
| **诊断计数与退出码** | — | 跑 5 帧共 **`1` 条** `RenderTextureFeedbackLoop`，退出 `0` | `0` 条（重武装去重锁），退出 `0` | `0` 条，退出 `0` | `0` 条，退出 `0` | Editor: **`1` 条** `MissingRenderTexture` 退出 `0`；Player: **`exit_code != 0`** 且无 PNG |

### 4.4 双端全画幅等价判据与零残留验证规程

1. **双端无窗口验证与 12 对全画幅等价阈值**：`me-editor --nographics --verify-camera-render-texture <out_dir>`（全程包裹 `wgpu::ErrorFilter::Validation` 作用域断言 `0` 验证错误，并校验 Frame Debugger `"AuxCameraPass:MiniMap256"` 排于主视口 Pass 之前）与独立进程 `me-player --headless-capture` 在 `6` 个合法状态（`S1-A, S1-B, S2-1..S2-4`）× `2` 档分辨率（`1280×720, 1024×768`）产出的 12 对图像，必须同时满足 **`MAE_RGB <= 0.50`** 与 **`MaxChannelDiff <= 2`**；`S2-5` 负向用例验证 `me-player` 非零退出且不产出 PNG。
2. **临时缓存强制自清理**：批次验证脚本在唯一临时沙盒目录 `tmp/docs-artifacts/testing-batches/camera-render-texture/run-<guid>/` 内执行，并在 PowerShell `try ... finally` 块中强制终止残留进程、递归删除全部临时工程副本、烘焙缓存与数 MB 离屏抓图，确保 `docs/` 零污染、磁盘零 GB 残留。
