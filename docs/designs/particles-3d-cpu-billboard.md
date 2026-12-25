# 3D CPU 粒子规格

参见 [Unity 能力路线图 §3.9 与 Phase 3C](unity-capability-roadmap.md)。原生 Editor 与 Player 支持点、实心球、盒发射，方向和锥形扩散、重力、世界与本地模拟空间、固定步速率与 Burst、生命周期颜色和尺寸、相机朝向四边形、深度遮挡、Alpha／Additive 以及 Scene 独立预览。形状和方向的分离参考 [Godot ParticleProcessMaterial](https://docs.godotengine.org/en/stable/classes/class_particleprocessmaterial.html)，空间和确定性参考 [Godot GPUParticles3D](https://docs.godotengine.org/en/stable/classes/class_gpuparticles3d.html) 与 [Unreal Niagara Emitter Settings](https://dev.epicgames.com/documentation/en-us/unreal-engine/emitter-settings-reference-for-niagara-effects-in-unreal-engine)。WebGPU Player 也会推进固定步模拟，向屏幕和相机渲染纹理提交广告牌。预热、拉伸、网格粒子、软粒子、光照与投影、碰撞、子发射、序列帧和 GPU Compute 尚未接入 3D 粒子。

## 1. 组件、资源与归档

新增 `ParticleSystem3D` 独立作者组件。复用 `me-vfx` 的时序、按请求种子采样、范围和曲线求值，复用现有资产源标识、依赖收集、Cook 与运行时加载接口。3D 组件、运行池、提取数据和绘制入口单独注册，已存在的 2D 类型和行为沿用原配置。参见 [2D 粒子 §1–2](particles-2d.md)。

| 字段 | 含义与初始值 |
| --- | --- |
| Enabled / Play on Awake / Loop | 初始均开启。Duration 默认 1 秒，范围 `[0.0001,300]` 秒。Seed 为固定 `u32`，默认 `1`，`0` 有效。 |
| Rate / Bursts | Rate 默认每秒 `10`，范围 `[0,65536]`。默认无 Burst，最多 32 行，每行时间在 `[0,Duration)`，数量 `1..65536`。同一步的 Burst 按作者表顺序执行。 |
| Shape | 默认 Point。Sphere 在实心球内按体积均匀采样，Box 在盒内均匀采样。半径和各轴半边长取发射器局部单位，范围 `[0,1024]`，面板首次切入时为 `0.5`。 |
| Direction / Spread Half Angle / Speed | 局部方向默认 `+Y`，必须有限且非零。扩散半角默认 0°，范围 `[0,180]`，180° 覆盖整球。速度默认 `[1,1]`，界限 `[0,1024]`，单位为模拟空间单位／秒。 |
| Simulation Space / Gravity | 默认 World。Local 让存量跟随发射器及其父级变换。重力默认 `[0,0,0]`，每轴范围 `[-1000,1000]`，单位为模拟空间单位／秒²。 |
| Lifetime / Start Size | 封闭作者范围，采样见 §2。寿命默认 `[1,1]` 秒，界限 `[0.0001,300]`。起始边长默认 `[0.25,0.25]` 世界单位，界限 `[0,16]`。 |
| Color / Size over Lifetime | 默认两端白色不透明、尺寸倍率 `1`。各 2–16 个键，时间严格递增，首尾为 `0`、`1`。线性 RGBA 各通道 `[0,1]`，倍率 `[0,4]`，线性插值。 |
| Texture / Blend / Max Alive | 默认无纹理、Alpha、`256`。支持 Alpha 与 Additive，发射器活粒子上限 `1..4096`。 |

纹理字段可选，引用现有 Sprite 资产／区域，沿用该区域的 UV、安全采样和导入过滤，广告牌保持正方形。未设置纹理时用白纹理。失效引用在编辑时保留并显示警告，用白纹理预览，生产 Cook 按既有必需资产规则报错并保留此前成功的输出。成对范围需 `min ≤ max`，所有数值须有限且在对应界限内。Inspector 无效编辑保留原值与撤销历史，归档非法作者数据提供实体与字段诊断。

场景写入使用 `MSCENE95`。`MSCENE51` 及更早版本没有 3D 粒子组件。`MSCENE52` 至 `MSCENE94` 保留原有 18 个字段的归档布局。读取这些版本和缺少新字段的旧 RON 时，补为点发射、零扩散、世界空间和零重力。新字段可独立覆盖和回退 Prefab。场景、撤销快照、Play／Stop 快照和生产 Cook 保存作者配置及资源引用。运行池、统计、相机基向量和 Scene 播放进度仅属于会话。

## 2. 固定步真值与预算

Editor Game、原生与 Web Player、独立预览调用同一 CPU 固定步核心。Game／Player 使用 `Stage::FixedUpdate` 的实际子步，使用当前会话 `Time.fixed_dt`，默认精确 `1.0_f64 / 60.0` 秒，沿用 2D 时钟的输入截断和子步上限规则。每个子步在脚本、物理写回及所需层级变换传播后提取发射位姿。渲染只读取已提交的最后一步。`F0` 为空池，首个 `F1` 执行发射窗口索引 `0`。

1. Duration 和抽样寿命按 `max(1, round(seconds/dt))` 转步，非负半值向上。Burst 量化到 `min(round(time/dt), duration_ticks−1)`。第 `Fn` 的窗口索引为 `n−1`，循环取模，非循环于 `duration_ticks` 个发射步后关闭发射并让存量自然耗尽。
2. 每步先让存量 `age_ticks += 1`，到 `age_ticks >= life_ticks` 回收。其余按 `p += v × dt + g × dt² / 2`、`v += g × dt` 更新。World 将局部出生点变到世界空间，变换主方向后归一化，在世界空间采样锥内方向。存量不随父级移动、旋转或缩放。Local 在局部空间采样并积分，使用最新世界矩阵变换中心，父级缩放也会影响世界位移。两种空间均按世界单位指定广告牌边长。非有限或无法得出发射方向的变换会清理发射器并诊断，恢复有效时按 Play on Awake 重新初始化。
3. 按持久场景层级先序分配容量。同一发射器先执行 Burst，再执行连续发射。连续相位每个发射步累加 `round(rate × dt × 2^32)`，整粒为本步请求，仅余数保留，余数跨循环。每次请求取得单调 `u64` 序号，含丢弃尾段。复用 [2D 粒子 §2 的 PCG32 哈希](particles-2d.md#2-固定步长与发射顺序)，槽 `0/1/2` 采样形状，槽 `3/4/5` 按 `min+(max−min)×u` 采样速度、寿命和起始边长，槽 `6/7` 在锥内按立体角均匀采样。修改形状或扩散不改变同一出生序号的速度标量、寿命和尺寸。新粒子出生时年龄为 `0`，该步可绘制，下一固定步开始移动。
4. 按 `u=age_ticks/life_ticks` 线性插值颜色及尺寸倍率，乘起始边长得到绘制边长。`u=1` 只作为键值端点，粒子在到达该步时回收。零 Alpha／边长仍计入存活，跳过绘制。动态更新如出现非有限状态，回收并单列 `invalid`。
5. 3D Game 会话上限 `16384` 活粒子，Scene 独立预览使用单发射器 `4096` 上限，两者各自循发射器上限分配。每相机实例上限等于对应会话上限。预算不足时丢弃当前尾段并批量推进序号与计数，无跨步补发，保持存量与 2D 预算。报告每发射器实际 `seed`、`fixed_step`、`requested/spawned/expired/invalid/dropped_capacity/alive` 及各相机 `submitted_quads`。在未重置的会话内 `requested=spawned+dropped_capacity` 且 `alive=spawned−expired−invalid`。视锥、零尺寸或零 Alpha 跳绘只影响相机提交数。

停用组件或任一祖先、移除组件、销毁实体或换场景时清除对应时钟和池。重新启用按 Play on Awake 初始化。在全局 Play 中修改作者配置时，于下一固定边界重建对应会话。全局 Stop 恢复进入 Play 前的作者快照。固定种子与相同的位姿输入序列给出相同的出生序号和计数，渲染帧率、相机运动和资产加载耗时均不参与随机抽样。

### 播放控制

在编辑器中进入 Play 后，单选已启用的 3D 发射器。Inspector 显示当前存活粒子数。单击 Restart 从头播放，单击 Stop 停止并清空粒子。暂停时可按 Step 执行下一个固定步查看结果。锁定 Inspector、锁定对象、多选或没有有效播放会话时不可操作。播放命令不改写场景，也不增加撤销记录。

Editor Game 与 Windows Player 支持 `ctx.playParticles3D(target?)` 和 `ctx.stopParticles3D(target?)`。省略目标时操作当前脚本实体。全局接口 `ME.playParticles3D(entity)` 和 `ME.stopParticles3D(entity)` 需要显式传入实体。关闭 Play on Awake 后，可在受击等事件中调用播放接口。每次播放清空旧粒子，从第一个发射窗口重新开始。停止会清空粒子并停止发射。两项操作均保留组件的作者配置。

成功回调中的命令在下一个固定步同步变换后、推进模拟前生效。启动回调也可排队，同一实体在该步前最后提交的命令生效。回调抛错会丢弃该次调用的命令。返回值 `Queued` 表示已排队，实际发射仍需目标有效、位姿可用且有剩余预算。`Unavailable` 表示没有可用的播放会话或回调，`TargetMissing` 表示目标没有 3D 发射器，`Inactive` 表示组件或所在层级未启用。

## 3. 3D 广告牌、深度与混合

对每台相机分别以正交归一的相机世界 Right／Up 为广告牌边轴，顶点为 `center ± Right·size/2 ± Up·size/2`，UV 随相机维持正向。透视与正交相机共用此构造。使用标准视投影裁切，允许近裁面与四边形相交。相机转动只影响该相机的四边形朝向与排序，粒子中心和模拟统计保持一致。

在 3D HDR 颜色中绘制无光照实例，读取已有不透明／Alpha Cutout 深度，使用与当前 3D 深度约定一致的近侧比较并允许等深，关闭深度写入。使用现有 3D 透明网格之后、后处理与 2D／Canvas 合成之前的固定层位。透明网格沿用当前管线顺序，粒子与透明网格的互相遮叠遵循该层位。3D 粒子内部对所有发射器、纹理和混合模式统一排序，按相机空间的正向中心深度从远到近，同深度按持久场景层级先序、出生序号升序。只有排序后相邻且纹理、采样和混合相同的实例允许合批。空输入沿用原 3D 帧路径，不注册粒子绘制事件。

取线性直通颜色 `Cs` 为纹理 RGB 与生命周期 RGB 的积，`As` 为两者 Alpha 的积。Alpha 写入 `RGB = Cs×As + Cd×(1−As)`，`A = As + Ad×(1−As)`。Additive 写入 `RGB = Cs×As + Cd`，保留 `Ad`。纹理按既有 sRGB 规则解码。两模式共用深度测试且均不写深度，混合发生在色调映射前。离屏验收须隔离曝光、后处理与 MSAA 对取样的影响，按可复算的线性值或明确的输出转换比对。

## 4. Editor 作者操作与独立预览

- Inspector 的 Add Component 提供 **Particle System 3D**。字段按 Main、Emission、Over Lifetime、Renderer 分组，纹理使用现有资产选择器。Burst 增删、渐变／曲线编辑、组件添加与删除均进入正式事务，拖动手势合并为一次撤销。保存重开恢复全部作者值，带有未解决的验证错误时保留可定位提示。
- Edit 下选中带 3D 发射器的实体，Scene 右下使用现有粒子播控的视觉与输入模式。Play 从空态启动或从暂停恢复，Pause 冻结，Step 只走一个固定步并保持暂停，Restart 重置为 `F0` 并保留当前播放／暂停状态，Stop 清池回空态。显示固定步／时间、Alive、Dropped，并提供可定位的诊断。窄栏允许控件和状态行换行，确保按钮、数值和可操作命中区完整。
- Scrub 把目标时间量化为 `round(seconds/dt)`，从 `F0` 使用当前作者位姿和相同种子重放，最多 `18000` 步，分段重放且只发布最新已完成请求。Scrub 请求完成后暂停。修改发射器或父级位姿及撤销或重做该变换时，保留播放进度和存量，取消尚未完成的请求。暂停时 Local 中心也随变换更新。移动后再次跳转至当前帧会用当前静态位姿重算。变更发射设置、切换检查对象或开关全局 Play 时清除预览与待发布请求。Scene 相机移动不停播。Edit 期间仅 Scene 能读到预览，Game／Player 使用自身的会话。单实体同时有 2D 与 3D 发射器时由 Inspector 明确选择预览对象，Scene 同时只提供一份独立预览播控。

## 5. 共用验收与冻结候选

实现提供可提交的固定夹具、正式作者入口以及无头验证入口。Editor 使用 `--nographics --verify-particles-3d <out>`，覆盖作者操作、Scene 与 Game。Player 沿用 `--headless-capture`、`--frames N`，提供可与 Editor 对账的粒子状态报告 `--particles-3d-report <json>`。命令与证据须记录实际参数、退出码、固定步、候选和资源输入指纹、GPU／驱动／目标格式，以及数值或图像比较结果。下表定义验收条件。实测范围见[批次测试台账](../testing-batches.md)。

| 用例 | 判据 |
| --- | --- |
| P3D-01 固定步 | 主夹具 Seed 7，`dt=1/60`，Duration 4 步、非循环、寿命 3 步、Rate 30、Burst 在窗口索引 0 请求 2 和索引 2 请求 1、上限 2。累计 `(requested,spawned,expired,dropped,alive)` 在 F0、F1、F2、F3、F4、F7 分别为 `(0,0,0,0,0)`、`(2,2,0,0,2)`、`(3,2,0,1,2)`、`(4,2,0,2,2)`、`(5,3,2,2,1)`、`(5,3,3,2,0)`，出生序号 `0,1,4`。两端逐步完全一致。另测每轮 1 步、15/s 且循环，首次连续出生在 F4。 |
| P3D-02 模拟空间与生命周期 | 使用非退化范围与种子在两端对账，验证父级移动、旋转、缩放后 World 旧粒子延续原轨迹、新粒子采用新出生位姿。Local 旧粒子跟随父级，重力作用在局部坐标。相同随机序号下检查点、实心球和盒的出生范围与锥形扩散角。比较至少三个年龄样点的世界中心、颜色和边长，绝对误差 `≤1e−5`。 F0 空池，零 Alpha／尺寸时提交数为 0 且仍记存活。 |
| P3D-03 广告牌、遮挡与混合 | 在相同固定步用透视、正交和绕看向轴旋转 90° 的相机验证轴朝向及非对称纹理 UV，中心与计数保持一致。用前／后及半遮挡像素证明使用不透明深度，验证两模式均无深度写入。红绿相叠夹具覆盖远近翻转、等深稳定顺序、跨纹理与跨模式连续排序及透明网格层位。用深度可见的内部像素核对 §3 公式，RGBA8 各通道误差 `≤2/255`，同适配器双端各探针也按此容差。 |
| P3D-04 作者与预览 | 从 Add Component 建立和编辑，完成撤销／重做、保存并重开、生产 Cook 与 Play／Stop 恢复，核对全部字段和纹理引用。用离屏输入验证播控、Pause／Step／重复 Scrub、取消旧请求、宽／窄栏、2D／3D 预览选择，以及 Scene 与 Game 池隔离。覆盖选中对象变更和关闭全局 Play 后预览复位。 |
| WebGPU 渲染纹理 | `python scripts/verify-webgpu-particles-3d.py --binary-dir target/debug` 通过相机渲染纹理和 Canvas Image 检查 F0、F1、F3。核对非对称切片、右移 32 像素、静态粒子、不透明遮挡和截图前后固定步计数。默认 AgX Punchy 输出彩色 RGB 每通道误差最多 2，黑底和 Alpha 精确相等。 |
| P3D-05 预算与兼容 | 用可注入小预算断言两发射器争抢、死亡先回收、尾部序号及 2D 预算隔离，再用正式上限核对压力帧 `alive/submitted_quads` 不越界；旧 RON／二进制加载结果比对 §1。 |
| P3D-06 空路径 | 同适配器、同场景、同配置、同步编号对比功能合入前见证与候选。无 3D 发射器时，既有 2D 粒子计数／排序、代表 2D 粒子与 3D 基准图 RGBA8 逐像素一致，帧绘制事件无新增粒子段。记录基线提交、场景与预期证据来源。 |

QA 从纳入实际实现的同一集成提交（或默认三个特性的同批集成提交）冻结一份原生 Release Editor／Player 和用于 Cook 的 CLI 到 `tmp/shared-release-candidates/<shortSha>/`。记录完整提交、二进制 SHA-256、构建参数和适配器。同批检查和视觉走查均复用此候选及既有有效证据。同一候选仅构建一次，程序定向检查使用受管共享增量缓存。QA 通过离屏／无窗口入口执行，原始报告与画面写入 `tmp/docs-artifacts/`，精简结论合并到 `docs/testing-batches.md` 和 `docs/implemented-capabilities.md`。功能合入前的像素见证优先复用已冻结基线及其有效证据。
