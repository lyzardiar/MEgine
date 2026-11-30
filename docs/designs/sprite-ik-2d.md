# 2D Sprite 骨骼双骨 IK（`SpriteIk2D`）规格

- **任务编号**：`task_cfa4063e`（供下游 2D IK 编辑器界面与视觉交互设计任务直接接续）
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（2D 骨骼蒙皮动画后置反向动力学约束闭环）
- **前置规格**：[sprite-skinning-2d.md](sprite-skinning-2d.md) · [sprite-skinning-2d-ue.md](sprite-skinning-2d-ue.md) · [animator-blend-2d.md](animator-blend-2d.md) · [sprite-canvas-animation.md](sprite-canvas-animation.md) · [sprite-sorting-group.md](sprite-sorting-group.md)
- **源码与门禁基线**：`crates/me-app/src/lib.rs` · `crates/me-anim/src/{lib.rs, skeleton.rs}` · `crates/me-render/src/{lib.rs, sprite_pass.rs}` · `crates/me-scene/src/{format.rs, format/binary.rs, transaction.rs, removed_entity.rs, animation_2d/runtime.rs}` · `crates/me-player/src/args.rs` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 模块职责、架构边界与双骨 IK 组件模型

### 1.1 架构门禁与既有管线复用契约

本特性严格遵守 [check-arch.py](../../scripts/check-arch.py) 静态门禁：
1. **物理零 ECS 隔离**：`me-base`、`me-asset`、`me-gpu`、`me-ui`、`me-project`、`me-hub` 保持零 `me-ecs` 与零 `me-app` 依赖。
2. **单向无环依赖与零 `serde_json`**：保持 `me-base -> me-anim -> me-render -> me-scene -> me-editor / me-player` 单向 DAG，热路径包零 `serde_json`，不新增第三方 crate。
3. **单文件行数上限**：当前主线 `crates/me-scene/src/format.rs`（`728` 行，`SCENE_SCHEMA_VERSION = 16`）、`transaction.rs`（`793` 行）与 `crates/me-editor/src/scene_ops.rs`（`784` 行）已超 `600` 行软上限；所有新增 IK 代码必须拆入独立子模块（每个新增文件 `<= 500` 行，`crates/me-anim/src/ik2d.rs <= 400` 行），禁止向超限大文件堆叠实现。

```mermaid
flowchart LR
    Base["me-base\nMat4 / Vec2 / Vec3 / Quat"]
    Anim["me-anim\nskeleton.rs + skin2d.rs\n+ ik2d.rs (纯数学 <= 400 行)"]
    Render["me-render\nSpriteRenderer + SpriteSkin2D\n+ SpriteIk2D (PostUpdate 求解)"]
    Scene["me-scene\nformat/sprite_ik.rs 归档\n+ sprite_ik_transaction.rs"]
    Hosts["me-editor & me-player\n共用固定子步 / PostUpdate 求值\n+ 去重诊断 / 离屏校验"]

    Base --> Anim
    Base --> Render
    Anim --> Render
    Anim --> Scene
    Render --> Scene
    Anim --> Hosts
    Render --> Hosts
    Scene --> Hosts
```

| Crate | 新增或扩展模块路径 | 行数上限 | 核心职责与依赖边界 |
| --- | --- | --- | --- |
| `me-anim` | `crates/me-anim/src/ik2d.rs`（新）及 `lib.rs` 导出 | `<= 400` 行 | 纯数学无 IO、无 ECS、无渲染依赖：实现任意绑定朝向 2D 双骨闭式求解器、可达／超距／内圈／根重合／零长退化分支、`wrap_180` 最短弧插值及镜像手性计算。 |
| `me-render` | `crates/me-render/src/sprite_ik.rs`（新）及 `sprite_skin.rs` 接线 | `<= 450` 行 | 定义 `SpriteIk2D`、`TwoBoneIkChain2D`、`RuntimeIkTargetBinding`、`SerializedIkTargetBinding` 与 `IkFault2D`；在 `Stage::PostUpdate` 传播变换后执行局部逆映射、多链串行求解与即时子树 FK 刷新，输出 `FinalPose2D` 交由 `SkinMatrices::evaluate` 与 CPU LBS 生成变形三角形。 |
| `me-scene` | `crates/me-scene/src/format/sprite_ik.rs`（新）· `crates/me-scene/src/sprite_ik_transaction.rs`（新）· `format/legacy/v{N}.rs` | 各 `<= 320` 行 | 按需捕获与恢复 `EntityRecord.sprite_ik_2d`；维护 `stable_id <-> Entity` 目标引用双向解析、删除目标标记 `Missing(id)` 与 `Ctrl+Z` 重连、复制粘贴／Prefab 重映射及 `Play / Stop` 快照还原。 |
| `me-editor` / `me-player` | `crates/me-editor/src/{inspector_ik2d.rs, scene_ik2d_overlay.rs, headless_ik_2d.rs}`（新）· `me-player` | 各 `<= 500` 行 | 双端共用同一 `AnimationPlugin2D` + `solve_sprite_ik_2d_system` 管线；Editor 提供组件检视、Scene 2D 视口专属辅助线、实时拖拽预览与 `--nographics --verify-sprite-ik-2d <out>`；Player 执行确定性固定步离屏出图。 |

### 1.2 `SpriteIk2D`、`TwoBoneIkChain2D` 与配套枚举契约

`SpriteIk2D` 挂载于含 `SpriteSkin2D` 与 `SpriteRenderer` 的同一实体（声明 `#[require(LocalTransform, WorldTransform)]`），单实体最大链数常量为 `pub const MAX_IK_SOLVERS_PER_SKIN: usize = 16;`：

| 结构与字段名 | 类型 | 默认值 | 校验、净化与运行时语义 |
| --- | --- | --- | --- |
| `SpriteIk2D.enabled` | `bool` | `true` | 组件总开关。`false` 时跳过全部链求解，`FinalPose2D == AnimatedPose2D`（`0 ULP` 零浮点扰动）。 |
| `SpriteIk2D.weight` | `f32` | `1.0` | 管理器全局权重 $w_{\text{mgr}}$。非有限值（`NaN / ±Inf`）运行时回退为 `1.0` 并记去重告警；有限值执行 `clamp(0.0, 1.0)`。 |
| `SpriteIk2D.next_solver_id` | `u32` | `1` | 下一条链的稳定分配 ID，严格大于现有全部 `chain.id` 且单调不回收（`0` 为无效哨兵）。加载若 `<= max_id` 自动修正为 `max_id.saturating_add(1)`。 |
| `SpriteIk2D.solvers` | `Vec<TwoBoneIkChain2D>` | `Vec::new()` | 有序双骨链列表（上限 `16` 条，超限手写文件仅执行前 `16` 条并告警）；切片下标 `0..N` 即串行求值顺序。 |
| `chain.id` | `u32` | `next_solver_id` 分配 | 组件内唯一非零稳定标识，重命名、启停、调序或删改其他链均保持不变。 |
| `chain.name` | `String` | `"IK Chain {id}"` | Inspector 与诊断显示名，严禁作为运行时绑定键。 |
| `chain.enabled` | `bool` | `true` | 单链启用开关。`false` 时跳过本链且不参与重叠关节冲突检测。 |
| `chain.root_joint_id` | `u32` | `0`（未绑定） | 上臂（首节骨）关节稳定 ID，须非零且存在于当前 `SpriteRig2D.joints`。 |
| `chain.mid_joint_id` | `u32` | `0`（未绑定） | 前臂（次节骨／肘膝）关节稳定 ID，须存在于当前骨架且严格满足直系父子 `parent_id(mid) == Some(root)`。 |
| `chain.effector` | `IkEffector2D` | `LocalOffset { offset: [1.0, 0.0] }` | 末端效应器 $P_2$ 定义：`Joint { tip_joint_id: u32 }`（要求 `tip_joint_id != 0` 且 `parent_id(tip) == Some(mid)`）或 `LocalOffset { offset: [f32; 2] }`（`mid` 局部坐标系二维偏移，直接兼容无第 3 关节的旧双关节骨架 `TwoJointArm`）。 |
| `chain.target` | `RuntimeIkTargetBinding` | `Unassigned` | 运行态目标引用：`Unassigned` \| `Entity { entity: Entity, stable_id: u64 }` \| `Missing(u64)`（持久化映射为 `SerializedIkTargetBinding::{Unassigned, Entity(u64), Missing(u64)}`）。 |
| `chain.bend_direction` | `BendDirection2D` | `CounterClockwise` | 解剖弯折侧：`CounterClockwise`（$s = +1.0$，前臂相对上臂逆时针偏转）\| `Clockwise`（$s = -1.0$，顺时针偏转）。 |
| `chain.mirror_mode` | `IkMirrorMode` | `PreserveAnatomy` | 镜像奇偶策略：`PreserveAnatomy`（固定 Rig 空间符号 $s_{\text{eff}} = s$，角色翻转转身不反关节）\| `WorldChirality`（乘空间手性符号 $s_{\text{eff}} = \sigma \cdot s$，锁定世界平面逆／顺时针旋向）。 |
| `chain.constrain_effector_rotation` | `bool` | `false` | 末端关节朝向对齐开关。仅当 `effector == Joint { tip_joint_id }` 时生效，使 `tip_joint` 世界 $+X$ 朝向对齐 `target` 世界 $+X$ 朝向。 |
| `chain.weight` | `f32` | `1.0` | 单链局部权重 $w_{\text{chain}}$（净化同全局 `weight`），有效权重 $w_{\text{eff}} = w_{\text{mgr}} \times w_{\text{chain}} \in [0.0, 1.0]$。 |

---

## 2. Rig 空间逆映射、镜像奇偶、可达／超距／零长闭式求解与权重混合

### 2.1 坐标空间逆映射与奇异矩阵门禁

对齐 [sprite-skinning-2d.md](sprite-skinning-2d.md) §3.3 正向 LBS 管线，设 `SpriteRenderer` 翻转因子为 $f_x = \text{flip\_x} ? -1.0 : +1.0$、$f_y = \text{flip\_y} ? -1.0 : +1.0$，翻转矩阵 $F_{\text{flip}} = \operatorname{diag}(f_x, f_y, 1, 1)$，蒙皮宿主实体的 `WorldTransform::to_mat4()` 为列主序矩阵 $M_{\text{entity}}$，则 Rig 空间（$z = 0$）到世界 XY 平面的复合仿射变换为：

$$X_{\text{world}} = A_{2\times 2} X_{\text{rig}} + \vec{b}_2, \qquad A_{2\times 2} = \begin{bmatrix} f_x m_{00} & f_y m_{01} \\ f_x m_{10} & f_y m_{11} \end{bmatrix}, \qquad \vec{b}_2 = \begin{bmatrix} m_{03} \\ m_{13} \end{bmatrix}$$

1. **奇异性与有限性门禁（`IK_SINGULAR_DET_EPS = 1e-8`）**：
   计算 $\Delta_A = \det(A_{2\times 2}) = f_x f_y (m_{00}m_{11} - m_{01}m_{10})$。若 $A_{2\times 2}$、$\vec{b}_2$ 或目标世界二维位置 $T_{\text{world}} = [T_{wx}, T_{wy}]^T$ 含非有限数，或 $|\Delta_A| < 10^{-8}$（如宿主某轴缩放为 `0` 或绕 X/Y 侧翻 $90^\circ$），记录单次去重诊断 `IkFault2D::DegenerateTransform`，当帧跳过求解并保留 `AnimatedPose2D`。
2. **闭式局部逆映射（$|\Delta_A| \ge 10^{-8}$）**：
   $$T_{\text{rig}} = A_{2\times 2}^{-1}(T_{\text{world}} - \vec{b}_2) = \frac{1}{\Delta_A}\begin{bmatrix} a_{11}(T_{wx} - m_{03}) - a_{01}(T_{wy} - m_{13}) \\ -a_{10}(T_{wx} - m_{03}) + a_{00}(T_{wy} - m_{13}) \end{bmatrix}$$
   因父级旋转、非均匀缩放、负缩放与 `flip_x / flip_y` 全部集中在外层线性仿射层 $A_{2\times 2}$，当 $T_{\text{rig}}$ 位于可达区间且 $w_{\text{eff}} = 1.0$ 时，经 CPU LBS 变换回世界空间的末端坐标满足 $A_{2\times 2} P_2^{\text{ik}} + \vec{b}_2 = A_{2\times 2} A_{2\times 2}^{-1}(T_{\text{world}} - \vec{b}_2) + \vec{b}_2 \equiv T_{\text{world}}$（跨 $Z$ 层目标亦天然免疫深度差）。
3. **镜像手性符号与有效弯折符号**：
   令空间手性符号 $\sigma = \operatorname{sgn}(\Delta_A) \in \{+1.0, -1.0\}$（单轴 `flip_x` 或单轴 `scale.x = -1` 为奇数次反射 $\sigma = -1.0$；两者同时开启则偶次抵消 $\sigma = +1.0$）。有效弯折符号为：
   $$s_{\text{eff}} = \begin{cases} s, & \text{mirror\_mode} = \text{PreserveAnatomy} \\ \sigma \cdot s, & \text{mirror\_mode} = \text{WorldChirality} \end{cases}$$

### 2.2 任意绑定朝向双骨闭式求解与退化边界

禁止假设骨骼沿局部 `+X` 轴水平绑定。设退化骨长阈值常量为 $\varepsilon = \text{IK\_BONE\_EPS} = 10^{-5}$，由当前 `working_pose` 的 Rig 模型矩阵提取根关节 $P_0$、中关节 $P_1^{\text{fk}}$ 与末端点 $P_2^{\text{fk}}$，令：
$$\vec{u}_1^{\text{fk}} = P_1^{\text{fk}} - P_0 \;(L_1 = \|\vec{u}_1^{\text{fk}}\|), \qquad \vec{u}_2^{\text{fk}} = P_2^{\text{fk}} - P_1^{\text{fk}} \;(L_2 = \|\vec{u}_2^{\text{fk}}\|), \qquad \vec{d} = T_{\text{rig}} - P_0 \;(D = \|\vec{d}\|)$$

定义消除 $180^\circ$ 共线反向 `-0.0` 符号抖动的有向夹角函数（二维叉积 $\vec{a}\times\vec{b} = a_x b_y - a_y b_x$）：
$$\operatorname{signed\_angle}(\vec{a}, \vec{b}, L_a, L_b, s_{\text{eff}}) = \begin{cases} s_{\text{eff}} \cdot \pi, & (\vec{a}\cdot\vec{b} < 0) \land (|\vec{a}\times\vec{b}| \le 10^{-7} L_a L_b) \\ \operatorname{atan2}(\vec{a}\times\vec{b},\; \vec{a}\cdot\vec{b}), & \text{其他} \end{cases}$$

求解器按以下互斥且完备的五分支顺序计算目标向量 $(\vec{u}_1^{\text{ik}}, \vec{u}_2^{\text{ik}})$：

1. **分支 A · 零长度骨退化保护（$L_1 < \varepsilon \lor L_2 < \varepsilon$）**：
   任意一段骨长退化近零时，严禁执行除以 $2 L_1 D$ 或 $2 L_1 L_2$，记录单次去重诊断 **`IkFault2D::ZeroLengthBone`**，直接跳过该链位置求解并完整保留当前 `working_pose`（$\Delta\theta_{\text{root}} = 0^\circ,\; \Delta\theta_{\text{mid}} = 0^\circ$，输出 100% 有限）。
2. **分支 B · 目标与根关节重合（$L_1 \ge \varepsilon \land L_2 \ge \varepsilon \land D < \varepsilon$）**：
   禁止除以 $D$ 或调用 `atan2(0, 0)`；取稳定 FK 上臂单位轴 $\hat{r}_{\text{fk}} = \vec{u}_1^{\text{fk}} / L_1$，保持上臂不动（$\vec{u}_1^{\text{ik}} = \vec{u}_1^{\text{fk}}$），前臂沿 $-\hat{r}_{\text{fk}}$ 反向折叠（$\vec{u}_2^{\text{ik}} = -L_2 \hat{r}_{\text{fk}}$），使末端落于距根最近点 $|L_1 - L_2|\hat{r}_{\text{fk}}$（等长骨且初始共线时给出 $\Delta\theta_{\text{root}} = 0^\circ,\; \Delta\theta_{\text{mid}} = s_{\text{eff}} \cdot 180^\circ$）。
3. **分支 C · 超距不可达共线直伸（$D \ge L_1 + L_2$）**：
   令 $\hat{d} = \vec{d} / D$，两骨沿 $+\hat{d}$ 共线伸直且骨长绝不拉伸：$\vec{u}_1^{\text{ik}} = L_1 \hat{d}$，$\vec{u}_2^{\text{ik}} = L_2 \hat{d}$，$P_2^{\text{ik}} = P_0 + (L_1 + L_2)\hat{d}$。
4. **分支 D · 内圈死区不可达反向折叠（$\varepsilon \le D \le |L_1 - L_2|$）**：
   令 $\hat{d} = \vec{d} / D$，长短骨符号 $\tau = (L_1 \ge L_2) ? +1.0 : -1.0$，沿目标射线反向对折：$\vec{u}_1^{\text{ik}} = \tau L_1 \hat{d}$，$\vec{u}_2^{\text{ik}} = -\tau L_2 \hat{d}$，$P_2^{\text{ik}} = P_0 + |L_1 - L_2|\hat{d}$（与分支 E 在 $D \to |L_1 - L_2|^+$ 处保持 $C^0$ 连续）。
5. **分支 E · 严格可达开区间余弦定理闭式解（$|L_1 - L_2| < D < L_1 + L_2$）**：
   令 $\hat{d} = (d_x, d_y) = \vec{d}/D$，逆时针法向 $\hat{n} = (-d_y, d_x)$：
   $$\cos\alpha = \operatorname{clamp}\!\left(\frac{L_1^2 + D^2 - L_2^2}{2 L_1 D},\; -1.0,\; 1.0\right), \qquad \sin\alpha = \sqrt{\max(0.0,\; 1.0 - \cos^2\alpha)}$$
   $$\vec{u}_1^{\text{ik}} = L_1\big(\cos\alpha \cdot \hat{d} - s_{\text{eff}}\sin\alpha \cdot \hat{n}\big), \qquad P_1^{\text{ik}} = P_0 + \vec{u}_1^{\text{ik}}, \qquad \vec{u}_2^{\text{ik}} = T_{\text{rig}} - P_1^{\text{ik}}$$

对分支 B～E 求得的 $(\vec{u}_1^{\text{ik}}, \vec{u}_2^{\text{ik}})$，记父矩阵与根矩阵内部手性符号为 $\chi_p, \chi_{\text{root}} \in \{+1, -1\}$（标准正缩放骨架均为 $+1$），递推求得局部增量角：
$$\Delta\alpha_1 = \operatorname{signed\_angle}(\vec{u}_1^{\text{fk}}, \vec{u}_1^{\text{ik}}, L_1, L_1, s_{\text{eff}}), \quad \vec{u}_2' = R(\Delta\alpha_1)\vec{u}_2^{\text{fk}}, \quad \Delta\alpha_2 = \operatorname{signed\_angle}(\vec{u}_2', \vec{u}_2^{\text{ik}}, L_2, L_2, s_{\text{eff}})$$
$$\Delta\theta_{\text{root}} = \frac{180}{\pi}(\chi_p \Delta\alpha_1), \qquad \Delta\theta_{\text{mid}} = \frac{180}{\pi}(\chi_{\text{root}} \Delta\alpha_2)$$

### 2.3 作用权重短路、最短弧混合与求解器单测真值表

1. **零权快速短路**：当 $w_{\text{eff}} == 0.0$ 时直接返回，不改写 `rotation_deg`，保证逐比特 `0 ULP` 等价。
2. **保正半闭区间 `wrap_180` 最短弧混合（$0.0 < w_{\text{eff}} \le 1.0$）**：
   定义 $\operatorname{wrap\_180}(\delta) \in (-180.0^\circ, +180.0^\circ]$（当 $\delta > 0$ 且欧氏取模落在 $-180^\circ$ 时保留 $+180.0^\circ$）：
   $$\Delta\theta_j^{\text{short}} = \operatorname{wrap\_180}(\theta_j^{\text{ik}} - \theta_j^{\text{fk}}), \qquad \theta_j^{\text{out}} = \operatorname{wrap\_180}\!\big(\theta_j^{\text{fk}} + w_{\text{eff}} \cdot \Delta\theta_j^{\text{short}}\big)$$
   混合仅修改局部 `rotation_deg`，严禁对笛卡尔关节位置做线性插值，保证任意权重下骨长恒为 $(L_1, L_2)$ 零缩水。

| 单测编号 | FK 输入配置 | 目标与链参数 | 命中分支 | 输出 `(θ_root, θ_mid)` | 关键几何与诊断断言 |
| --- | --- | --- | --- | --- | --- |
| `IK-T01 / T02` | `TwoJointArm` `(0°, 0°)` | $T=(1,1)$，`CCW` / `CW`，$w=1$ | 分支 E 可达 | `CCW:(0°, +90°)` · `CW:(+90°, -90°)` | $P_{2,\text{world}} = (1, 1)$ |
| `IK-T03 / T04` | `TwoJointArm` + `flip_x=true`（$\sigma=-1$） | $T_{\text{world}}=(-1,1)$，`CCW`，`PreserveAnatomy` / `WorldChirality` | 分支 E + 镜像 | `Preserve:(0°, +90°)` · `World:(+90°, -90°)` | `Preserve` $P_{1,\text{world}}=(-1,0)$；`World` $P_{1,\text{world}}=(0,1)$ |
| `IK-T05` | `TwoJointArm`（$L_1=L_2=1$） | $T_{\text{rig}}=(3,4)$（$D=5 \ge 2$） | 分支 C 超距 | `(+53.1301°, 0.0000°)` | $P_1=(0.6,0.8), P_2=(1.2,1.6)$ |
| `IK-T06 / T07` | `(L1=2,L2=1)` / `(L1=1,L2=2)` | $T_{\text{rig}}=(0.5,0)$（$D=0.5 \le 1$），`CCW` | 分支 D 内圈 | `T06:(0°, +180°)` · `T07:(+180°, +180°)` | 末端均落在最近点 `(+1.0, 0.0)` |
| `IK-T08` | `TwoJointArm` `(0°, 0°)` | $T_{\text{rig}}=(0,0)$（$D=0$），`CCW` | 分支 B 根重合 | `(0.0000°, +180.0000°)` | $P_1=(1,0), P_2=(0,0)$，无 `NaN` |
| `IK-T09..T11` | 双零长 / $L_1=0,L_2=1$ / $L_1=1,L_2=0$，FK `(+15°, -25°)` | $T_{\text{rig}}=(0,2)$，$w=1$ | 分支 A 零长保护 | 原样保留 `(+15.0000°, -25.0000°)` | 产出 1 条去重 `ZeroLengthBone`，无除零 |
| `IK-T12` | 竖直 `-Y` 绑定：$P_1=(0,-1), P_2=(0,-2)$ | $T_{\text{rig}}=(1,-1)$，`CCW` | 分支 E 非水平绑定 | `(0.0000°, +90.0000°)` | $P_1=(0,-1), P_2=(1,-1)$ |
| `IK-T13 / T14` | `TwoJointArm`，跨缝 `+170° -> -170°` 或 $w=0$ | $w_{\text{eff}}=0.5$ / $w_{\text{eff}}=0.0$ | 最短弧 / 零权短路 | 跨缝 `+180.0000°`；零权 `0 ULP` 保真 | 骨长恒为 `1.0000` |
| `IK-T15` | 宿主 `scale=(0,1,1)`（$|\Delta_A|=0$） | $T_{\text{world}}=(1,1)$ | 奇异矩阵拦截 | 原样保留 FK 角 | 产出 1 条去重 `DegenerateTransform` |

---

## 3. 动画后求解时序、多链级联、末端旋转约束与双端会话契约

### 3.1 全帧五步确定性调度与非累积姿态隔离

```mermaid
sequenceDiagram
    autonumber
    participant App as App 帧调度器
    participant Anim as AnimationPlugin2D
    participant Sim as ScriptUpdate 与 Physics
    participant Tf as propagate_transforms_system
    participant Ik as solve_sprite_ik_2d_system
    participant Render as Stage::RenderExtract

    App->>Anim: Step 1 (FixedUpdate / Animation): 从只读 bind_pose 采样单轨或混合过渡生成 AnimatedPose2D
    App->>Sim: Step 2 (ScriptUpdate / Physics): 脚本或物理更新 IK target 的 LocalTransform 与 SpriteIk2D 参数
    App->>Tf: Step 3 (PostUpdate 前序): 传播层级变换，就绪宿主与全部 target 的当帧 WorldTransform
    App->>Ik: Step 4 (PostUpdate 后序 .after(propagate_transforms)): 从 AnimatedPose2D 非累积求解生成 FinalPose2D
    App->>Render: Step 5 (RenderExtract): 基于 FinalPose2D 执行 SkinMatrices::evaluate、CPU LBS 与保序提交
```

- **三层物理隔离律**：`bind_pose`（资产层只读）$\to$ `AnimatedPose2D`（动画层每帧采样覆写）$\to$ `FinalPose2D`（合成层每帧在 Step 4 入口先执行 `working_pose.clone_from(&animated_pose)` 再按链覆写局部 `rotation_deg`，严禁跨帧读取上一帧 `FinalPose2D`）。任何时刻禁用链、清零权重或移除 `target`，下一帧（Editor 编辑态为当帧）零残差精确退回 `AnimatedPose2D`。

### 3.2 多链升序串行求解、64 位掩码即时 FK 刷新与重叠告警

1. **串行顺序与受控关节集**：`SpriteIk2D.solvers` 严格按下标 `k = 0..N` 串行执行。链 $k$ 的写入关节集为 $\mathcal{W}(k) = \{\text{root}_k, \text{mid}_k\}$（若 `effector == Joint { tip_k } && constrain_effector_rotation` 则并入 $\text{tip}_k$）。
2. **父子链耦合即时局部 FK 刷新**：由于骨架关节数 $J \le 64$ 且满足拓扑序 `parent_idx < i`，单条链写回关节角后，以栈上 `dirty_mask: u64` 标记受改关节并从最小受改拓扑下标 $i_{\min}..J$ 单趟刷新受影响子树的模型矩阵 $M_{\text{model}}[i]$（无关旁支零重算），使挂接在前序链下游的子链 $k+1$ 在同一帧立即读取到精确父矩阵，单帧一次收敛零滞后。
3. **重叠关节冲突去重诊断（`IkFault2D::OverlappingJointChain`）**：用定长栈数组 `owner_chain: [Option<usize>; 64]` 检测多条启用链写入同一关节 $j$；发现冲突时不中断求解（后序链基于当前 `working_pose` 按自身 $w_{\text{eff}, k}$ 最短弧混合覆盖），并按 `(entity_stable_id, rig_guid, OverlappingJointChain, joint_id)` 输出 1 条单次去重 `WARN`。

### 3.3 末端关节旋转约束（`constrain_effector_rotation`）与渲染兼容

1. **链内四步铁律**：当 `effector == IkEffector2D::Joint { tip_joint_id }` 且 `constrain_effector_rotation == true` 时，必须按 **① 求解写回 `root/mid` $\to$ ② 刷新至 `parent(tip)` 模型矩阵 $M_{\text{model}}[p]$ $\to$ ③ 求解写回 `tip` 局部旋转角 $\to$ ④ 刷新 `tip` 下游子树矩阵** 执行，严禁在刷新 `mid` 矩阵前计算 `tip` 角度。
2. **伴随矩阵通用朝向对齐闭式解（含镜像与非均匀缩放）**：
   取 `target` 世界矩阵第 0 列 XY 投影 $\mathbf{d}_{\text{target}} = [W_{\text{target},00},\; W_{\text{target},10}]^T$（若 $\|\mathbf{d}_{\text{target}}\|_2^2 < 10^{-12}$ 或非有限则保持 `tip` 原角不变）。设 `tip` 父空间世界矩阵 $W_{\text{parent}} = M_{\text{entity}} \cdot F_{\text{flip}} \cdot M_{\text{model}}[p]$ 左上 $2\times 2$ 块为 $P$（行列式 $\Delta_P$），`tip` 局部 X 缩放为 $s_{x,e}$（若 $|\Delta_P| < 10^{-8}$ 或 $|s_{x,e}| < 10^{-6}$ 则跳过），总镜像奇偶符号 $\chi_{\text{eff}} = \operatorname{sgn}(\Delta_P)\operatorname{sgn}(s_{x,e})$，则：
   $$\begin{bmatrix}\tilde{q}_x \\ \tilde{q}_y\end{bmatrix} = \chi_{\text{eff}}\begin{bmatrix}P_{11}d_x - P_{01}d_y \\ -P_{10}d_x + P_{00}d_y\end{bmatrix}, \qquad r_{e,\text{solved}} = \frac{180}{\pi}\operatorname{atan2}(\tilde{q}_y,\; \tilde{q}_x)$$
   随后按 §2.3 `wrap_180` 与 $w_{\text{eff}}$ 最短弧混合写入 `working_pose[e].rotation_deg`。若 `effector == LocalOffset` 时误开启 `constrain_effector_rotation`，忽略旋转覆盖并输出 1 条去重提示 `IkFault2D::EffectorRotationIgnoredForLocalOffset`。
3. **渲染与双端会话兼容**：
   - `SpriteIk2D` 完全复用 `OrderedPrimitive::Triangles`，继承同实体 `SpriteRenderer` 及祖先 `SortingGroup` 排序路径、`Light2D` 受光层、`PixelPerfectCamera2D` 离屏参考 RT 整数倍放大与 `SpriteAtlas` 重烘焙／缺页散图回退；Scene 2D 辅助线仅绘制于 `view_id: 0` Overlay，严禁污染 Game 视口与 `me-player`。
   - **Editor 编辑态与 `Play / Pause / Step / Stop` 六要素恢复**：编辑态拖拽 `target` 通过 `tick_edit_only()` 同帧零延迟变形，仅记场景 `TransactionLog` 不污染 `*.anim2d.ron` 或 `*.spriterig.ron`；`Pause` 零漂移冻结；`Step` 推进单步 `1/60 s`；`Stop` 彻底销毁运行态瞬态缓存，100% 恢复 **① 作者态 `SpriteIk2D` 与 `bind_pose`、② `target` 与宿主变换、③ 选中对象、④ 三域独立撤销栈、⑤ 三域脏标（`scene_dirty / clip_dirty / rig_dirty`）、⑥ Clip 草稿与挂起的 `PreviewSession2D` 预览刻度**。

---

## 4. 目标引用生命周期、失效姿态回退与归档迁移兼容

### 4.1 稳定目标引用状态机与删除撤销重连

对齐 `crates/me-scene/src/animation_2d/binding.rs` 双层绑定模型：
- **每帧安全解析**：`RuntimeIkTargetBinding::resolve_target(world)` 仅在变体为 `Entity { entity, .. }` 且代际校验 `world.get::<WorldTransform>(entity).is_some()` 且 `SceneHierarchy::is_active(entity)` 为真时返回有效目标。
- **删除与 `Ctrl+Z` 重连闭环**：执行 `SceneOp::Despawn(E_old)` 时，`RemovedEntity::remove` 扫描全场景 `SpriteIk2D` 调用 `mark_removed(E_old)` 将命中链原地翻转为 `Missing(S)`（$S$ 为目标 `SceneRecordId`），当帧退回 `AnimatedPose2D` 并输出单次去重 `IkFault2D::TargetMissing`；按 `Ctrl+Z` 回放 `RespawnRemoved` 时，新代际实体 $E_{\text{new}}$ 恢复 `SceneRecordId(S)`，凭保存的 `(host, chain_slot, S)` 自动重连为 `Entity { entity: E_new, stable_id: S }`，清除诊断并当帧恢复 IK。
- **复制粘贴与 Prefab 实例化重映射**：内部目标（`id ∈ id_map`）重映射至新副本内部目标实体；外部目标（`id ∉ id_map`）在同场景存活时保持外部引用，跨资产缺失时安全降级为 `Missing(id)`（严禁盲调 `Entity::from_bits`）。

### 4.2 异常失效双端行为矩阵与分层边界

| 异常／状态场景 | 触发条件 | 去重诊断码（`IkFault2D`） | Editor 与 Player 双端一致行为 |
| --- | --- | --- | --- |
| `TargetUnassigned` | `target == Unassigned` | 无（合法未指定） | 静默跳过该链，保持 `AnimatedPose2D`；Player 预检放行。 |
| `TargetInactive` | `target` 自身或祖先 `SceneActive(false)` | 无（正常显隐控制） | 当帧跳过该链退回 `AnimatedPose2D`；恢复激活当帧自动重连求解。 |
| `TargetMissing` | `Missing(id)` 或运行期 `despawn(target)` 使 `WorldTransform` 缺失 | `IkFault2D::TargetMissing` | 单次去重告警；当帧跳过该链退回 `AnimatedPose2D`，保留其余有效链与骨骼蒙皮动画继续运行，**Player 绝不中止进程**。 |
| `InvalidJointId` | `root / mid / tip` 为 `0` 或不在当前 `SpriteRig2D` 中 | `IkFault2D::InvalidJointId` | 单次去重告警；跳过该链保持 `AnimatedPose2D`，**Player 不中止进程**。 |
| `BrokenBoneChain` | `parent_id(mid) != Some(root)` 或 `parent_id(tip) != Some(mid)` | `IkFault2D::BrokenBoneChain` | 单次去重告警；跳过该链保持 `AnimatedPose2D`，**Player 不中止进程**。 |
| `ZeroLengthBone` | $L_1 < 10^{-5}$ 或 $L_2 < 10^{-5}$ | `IkFault2D::ZeroLengthBone` | 单次去重告警；跳过该链保持 `AnimatedPose2D`，零除零、零 `NaN`。 |
| `DegenerateTransform` | 宿主 $|\Delta_A| < 10^{-8}$ 或宿主／目标／偏移含 `NaN / ±Inf` | `IkFault2D::DegenerateTransform` | 单次去重告警；跳过求解保持有限 `AnimatedPose2D`。 |

- **上下游故障分层铁律**：仅当上游 `SpriteSkin2D.enabled == true` 且自身命中 `RigMissing / RigInvalid / InvalidWeights / SingularBindPose` 时，按 [sprite-skinning-2d.md](sprite-skinning-2d.md) §4.1 在 Editor 静态回退、在 Player 启动预检非零退出（同时旁路同实体 `SpriteIk2D` 避免刷出次生 `InvalidJointId`）；任何下游 `SpriteIk2D` 单链故障均仅退回 `AnimatedPose2D`，绝不退化为未蒙皮矩形，也绝不导致 Player 退出失败。

### 4.3 旧骨架零改动兼容与 `MSCENE` 归档迁移契约

1. **旧骨架字节零修改**：`*.spriterig.ron` 维持 `schema_version = 1` 不变；既有双关节骨架 `TwoJointArm.spriterig.ron` 直接通过 `IkEffector2D::LocalOffset { offset: [1.0, 0.0] }` 接入双骨 IK，无需补建第 3 关节。
2. **场景版本单调演进（当前工作区基线 `SCENE_SCHEMA_VERSION = 16`）**：
   - 在 `EntityRecord` 末尾新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub sprite_ik_2d: Option<SerializedSpriteIk2D>`（按需 `world.get` 捕获，不扩充 `SceneRecordData` 查询元组）。
   - 设合入主线前版本号为 `N`（当前主线 `N = 16`，`b"MSCENE16"`）：冻结 `crates/me-scene/src/format/legacy/v{N}.rs` 解码器并映射 `sprite_ik_2d: None`，将 `SCENE_SCHEMA_VERSION` 升至 `N + 1`、二进制魔数升至 `b"MSCENE{N+1}"`。历史无魔数 `v2`、`v2..=v{N}` RON 与 `MSCENE03..MSCENE{N}` 二进制只读加载均无损补 `None` 且不改写原文件、不置 `scene_dirty = true`。

---

## 5. 原创双骨 IK 夹具、K1～K5 双端真值表与无窗口验证规程

### 5.1 夹具目录清单与相机屏幕映射基线（`assets/sprite-ik-2d/`）

所有夹具资产均配齐 `schema_version: 2` `.meta` 侧车并通过 `npm run check:asset-meta`，同时保持既有 `assets/sprite-skinning-2d/` 字节零改动：
- **图集与精灵纹理**（侧车 `ImporterKind::SpriteAtlas` / `ImporterKind::Sprite`）：
  - `IkAtlas.spriteatlas.ron`（`padding_px = 2`）；
  - `Sprites/TwoJointArm.png`（`16×8` RGBA8 sRGB，`Nearest`，`PPU = 8`，`Multiple` `slice_id = 5` `"Arm"`，`pivot = [0.0, 0.5]`，左半 `8×8` 纯红 `(255,0,0,255)`，右半 `8×8` 纯青 `(0,255,255,255)`）；
  - `Sprites/ThreeJointLimb.png`（`24×8` RGBA8 sRGB，`Nearest`，`PPU = 8`，`Multiple` `slice_id = 1` `"Limb"`，`pivot = [0.0, 0.5]`，左 `8×8` 纯红 `Upper`、中 `8×8` 纯青 `Lower`、右 `8×8` 纯黄 `(255,255,0,255)` `Tip`）。
- **骨架资产**（侧车 `ImporterKind::SpriteRig2D`）：
  - `Rigs/TwoJointArm.spriterig.ron`：2 关节 `Root(1) @ (0,0)`、`Forearm(2, parent=1) @ (1,0)`，配 `LocalOffset([1.0, 0.0])`（$L_1=L_2=1.0$），6 顶点 `v0..v5` 与 [sprite-skinning-2d.md](sprite-skinning-2d.md) §2.5 完全同构；
  - `Rigs/ThreeJointLimb.spriterig.ron`：3 关节 `Upper(1) @ (0,0)`、`Lower(2, parent=1) @ (1,0)`、`Tip(3, parent=2) @ (1,0)`，配 `Joint { tip_joint_id: 3 }`（$L_1=L_2=1.0$），8 顶点 `v0..v7`（`pos_px = (0,0),(8,0),(16,0),(0,8),(8,8),(16,8),(24,0),(24,8)`，接缝 `x=8` 权重 `(1:0.5, 2:0.5)`，接缝 `x=16` 权重 `(2:0.5, 3:0.5)`，右端 `x=24` 权重 `(3:1.0)`，`indices = [0,3,4, 0,4,1, 1,4,5, 1,5,2, 2,5,7, 2,7,6]`）；
  - `Rigs/UnequalLimb.spriterig.ron`：2 关节 `Root(1) @ (0,0)`、`Forearm(2, parent=1) @ (1.2, 0)`，配 `LocalOffset([0.6, 0.0])`（$L_1=1.2, L_2=0.6$，内圈不可达半径 $|L_1-L_2|=0.6$，绑定顶点 `x = 0.0, 1.2, 1.8`）。
- **动画剪辑**（侧车 `ImporterKind::Animation2DClip`）：
  - `Animations/ArmBend.anim2d.ron`：60 ticks Loop，`Root = 0°`，`Forearm` 线性关键帧 `0 -> 0° / 30 -> +90° / 60 -> 0°`；
  - `Animations/TargetStepK2.anim2d.ron`：60 ticks Once（`Stepped`），驱动 `IkTarget` 位置 `F0=(0, 3.0)`、`F15=(3.0, 0)`、`F30=(0.2, 0)`。
- **独立验证场景 `scenes/*.mscene.ron`**（侧车 `ImporterKind::Scene`）：`K1_ReachCcw`、`K1_ReachCw`、`K1_ThreeJointFree`、`K1_ThreeJointConstrained`、`K2_OverReach`、`K2_InnerFold`、`K3_Weight00`、`K3_Weight05`、`K3_Weight10`、`K4_MirrorFlipX`、`K4_MirrorNegScaleX`、`K5_TargetLifecycle`、`K5_TargetMissing`。
- **画幅与正交相机映射**（对齐 `sprite-skinning-2d.md` §6.1）：画幅固定 `320 × 180` RGBA8 sRGB，纯黑清屏 `(0,0,0,255)`，正交相机位于 `(0, 0, 10)`，`orthographic_size = 4.5`（$1\text{ unit} = 20.0\text{ px}$，屏幕映射 $x_s = 160.0 + 20.0 x,\; y_s = 90.0 - 20.0 y$），固定步长 `fixed_dt = 1/60 s`。

### 5.2 案例 K1～K5 双端骨点与蒙皮顶点精确真值表（角度／世界坐标容差 `1e-4`）

#### 1) 案例 K1：可达求解、弯折方向切换与三关节末端旋转约束（`Target = (1.0, 1.0, rot = 0°)`）

| 节点 / 顶点 | 权重 | `K1_ReachCcw` (`s = +1`)<br/>`(Root=0°, Forearm=+90°)` | `K1_ReachCw` (`s = -1`)<br/>`(Root=+90°, Forearm=-90°)` |
| --- | --- | --- | --- |
| `P0` / `P1` / `P2` 世界 | — | `(0, 0)` / `(+1, 0)` / `(+1, +1)` | `(0, 0)` / `(0, +1)` / `(+1, +1)` |
| `P0` / `P1` / `P2` 屏幕 | — | `(160, 90)` / `(180, 90)` / `(180, 70)` | `(160, 90)` / `(160, 70)` / `(180, 70)` |
| `v0` `(1:1.0)` 世界 / 屏幕 | `1:1.0` | `(0.0000, +0.5000)` / `(160.00, 80.00)` | `(-0.5000, 0.0000)` / `(150.00, 90.00)` |
| `v1` `(1:0.5,2:0.5)` 世界 / 屏幕 | `0.5/0.5` | `(+0.7500, +0.2500)` / `(175.00, 85.00)` | `(-0.2500, +1.2500)` / `(155.00, 65.00)` |
| `v2` `(2:1.0)` 世界 / 屏幕 | `2:1.0` | `(+0.5000, +1.0000)` / `(170.00, 70.00)` | `(+1.0000, +1.5000)` / `(180.00, 60.00)` |
| `v3` `(1:1.0)` 世界 / 屏幕 | `1:1.0` | `(0.0000, -0.5000)` / `(160.00, 100.00)` | `(+0.5000, 0.0000)` / `(170.00, 90.00)` |
| `v4` `(1:0.5,2:0.5)` 世界 / 屏幕 | `0.5/0.5` | `(+1.2500, -0.2500)` / `(185.00, 95.00)` | `(+0.2500, +0.7500)` / `(165.00, 75.00)` |
| `v5` `(2:1.0)` 世界 / 屏幕 | `2:1.0` | `(+1.5000, +1.0000)` / `(190.00, 70.00)` | `(+1.0000, +0.5000)` / `(180.00, 80.00)` |

- **三关节末端旋转对照（`K1_ThreeJointFree` vs `K1_ThreeJointConstrained`，`CCW`）**：两者 `P0=(0,0), P1=(1,0), P2=(1,1)` 与 `v0, v1, v3, v4` 同上表 `K1_ReachCcw`；
  - `constrain_effector_rotation = false`：`Tip` 局部角 `0.0000°`（世界角 `+90°`），`v2=(+0.5, +1.0)`、`v5=(+1.5, +1.0)`、`v6=(+0.5, +2.0)/(170,50)`、`v7=(+1.5, +2.0)/(190,50)`；
  - `constrain_effector_rotation = true`：`Tip` 局部角 `-90.0000°`（世界角 `0°` 对齐 `Target`），`v2=(+0.75, +1.25)/(175,65)`、`v5=(+1.25, +0.75)/(185,75)`、`v6=(+2.0, +1.5)/(200,60)`、`v7=(+2.0, +0.5)/(200,80)`。

#### 2) 案例 K2：超距直伸、不等长内圈折叠与近原点锐折真值

| 节点 / 顶点 | K2-A1 竖直超距 `(0, 3.0)`<br/>`K2_OverReach` `F0` `(Root=+90°, Forearm=0°)` | K2-A2 水平超距 `(3.0, 0)`<br/>`K2_OverReach` `F15` `(0°, 0°)` | K2-B1 内圈折叠 `UnequalLimb (0.2, 0)`<br/>`K2_InnerFold` `F0` `(0°, +180°)` | K2-B2 近原点锐折 `TwoJointArm (0.2, 0)`<br/>`K2_OverReach` `F30` `(-84.2608°, +168.5217°)` |
| --- | --- | --- | --- | --- |
| `P0` / `P1` / `P2` | `(0,0)` / `(0,+1)` / `(0,+2)` | `(0,0)` / `(+1,0)` / `(+2,0)` | `(0,0)` / `(+1.2,0)` / `(+0.6,0)` | `(0,0)` / `(+0.1000,-0.9950)` / `(+0.2000,0.0000)` |
| `v0` 世界 / 屏幕 | `(-0.5000, 0.0000)` / `(150, 90)` | `(0.0000, +0.5000)` / `(160, 80)` | `(0.0000, +0.5000)` / `(160, 80)` | `(+0.4975, +0.0500)` / `(169.95, 89.00)` |
| `v1` 世界 / 屏幕 | `(-0.5000, +1.0000)` / `(150, 70)` | `(+1.0000, +0.5000)` / `(180, 80)` | `(+1.2000, 0.0000)` / `(184, 90)` | `(+0.1000, -0.9450)` / `(162.00, 108.90)` |
| `v2` 世界 / 屏幕 | `(-0.5000, +2.0000)` / `(150, 50)` | `(+2.0000, +0.5000)` / `(200, 80)` | `(+0.6000, -0.5000)` / `(172, 100)` | `(-0.2975, +0.0500)` / `(154.05, 89.00)` |
| `v3` 世界 / 屏幕 | `(+0.5000, 0.0000)` / `(170, 90)` | `(0.0000, -0.5000)` / `(160, 100)` | `(0.0000, -0.5000)` / `(160, 100)` | `(-0.4975, -0.0500)` / `(150.05, 91.00)` |
| `v4` 世界 / 屏幕 | `(+0.5000, +1.0000)` / `(170, 70)` | `(+1.0000, -0.5000)` / `(180, 100)` | `(+1.2000, 0.0000)` / `(184, 90)` | `(+0.1000, -1.0450)` / `(162.00, 110.90)` |
| `v5` 世界 / 屏幕 | `(+0.5000, +2.0000)` / `(170, 50)` | `(+2.0000, -0.5000)` / `(200, 100)` | `(+0.6000, +0.5000)` / `(172, 80)` | `(+0.6975, -0.0500)` / `(173.95, 91.00)` |

#### 3) 案例 K3（动画后置权重 `0.0 / 0.5 / 1.0`）、K4（双镜像入口）与 K5（移除目标回退 + `Undo` 重连）

1. **案例 K3（`ArmBend` + `Target=(1,1)`，`CCW`）**：
   - `K3_Weight00` `F0`（`w=0.0`）：`(0°, 0°)`，`P2=(+2.0, 0.0)`，6 顶点同上表 K2-A2（与 `sprite-skinning-2d.md` `F0` 完全一致）；
   - `K3_Weight05` `F0`（`w=0.5`）：`(0°, +45.0000°)`，`P0=(0,0), P1=(+1,0), P2=(+1.7071, +0.7071)/(194.14, 75.86)`，`v0=(0,+0.5)`、`v1=(+0.8232,+0.4268)/(176.46,81.46)`、`v2=(+1.3536,+1.0607)/(187.07,68.79)`、`v3=(0,-0.5)`、`v4=(+1.1768,-0.4268)/(183.54,98.54)`、`v5=(+2.0607,+0.3536)/(201.21,82.93)`（与 `sprite-skinning-2d.md` `F15` 一致）；
   - `K3_Weight05` `F15`（动态动画后置混合必测点）：底层 `ArmBend` 采样 `Forearm_anim = +45.0000°`，叠加 `w=0.5` 最短弧混合输出 `Forearm = +67.5000°`，`P2 = (+1.3827, +0.9239) / (187.65, 71.52)`；
   - `K3_Weight10` `F0`（`w=1.0`）：`(0°, +90.0000°)`，6 顶点同 K1-CCW（与 `sprite-skinning-2d.md` `F30` 一致）。
2. **案例 K4（`K4_MirrorFlipX`：`flip_x=true` vs `K4_MirrorNegScaleX`：`scale=(-1,1,1)`，`PreserveAnatomy`，`Target=(-1, +1)`）**：
   两种镜像入口输出完全一致：局部角 `(0°, +90°)`，世界骨点 `P0=(0,0)/(160,90)`、`P1=(-1,0)/(140,90)`、`P2=(-1,+1)/(140,70)`，世界顶点 `v0=(0,+0.5)/(160,80)`、`v1=(-0.75,+0.25)/(145,85)`、`v2=(-0.5,+1.0)/(150,70)`、`v3=(0,-0.5)/(160,100)`、`v4=(-1.25,-0.25)/(135,95)`、`v5=(-1.5,+1.0)/(130,70)`。
3. **案例 K5（`K5_TargetLifecycle` / `K5_TargetMissing`：`ArmBend` + `IkTarget @ (0, +2.0)`，`w=1.0`）**：
   - `F0..F15`：IK 生效压制底层动画，保持竖直上举 `(+90°, 0°)`，`P0=(0,0), P1=(0,+1), P2=(0,+2)`（顶点同 K2-A1）；
   - `F30`（提交 `SceneOp::Despawn(IkTarget)` / Player 加载 `K5_TargetMissing` 至 `F30`）：产出 1 条去重 `IkFault2D::TargetMissing`，**当帧精确回退 `ArmBend` `F30` 动画姿态 `(0°, +90°)`**，`P0=(0,0), P1=(+1,0), P2=(+1,+1)`（顶点同 K1-CCW）；
   - `F30 + Undo`（Editor `Ctrl+Z`）：凭 `stable_id` 自动重连新代际 `IkTarget`，清除诊断，当帧恢复竖直上举 `(+90°, 0°)`；
   - `Stop`：恢复作者 `bind_pose (0°, 0°)`、选中项、撤销栈与干净脏标。

### 5.3 `320 × 180` 屏幕像素 RGB 真值表（sRGB 容差 `±1`，红 `=(255,0,0)`、青 `=(0,255,255)`、黄 `=(255,255,0)`、黑 `=(0,0,0)`）

| 采样点 `(x, y)` | 检验几何语义 | K1-CCW / K3(`w=1`) / K5(`F30`移除) | K1-CW (`s=-1`) | K2-A1 `(0,3)` / K5(`F15`&`Undo`) | K2-A2 `(3,0)` / K3(`w=0`) | K2-B1 `UnequalLimb` | K3 (`w=0.5` `F0`) | K4 (`flip_x` & `scale.x=-1`) |
| --- | --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `P_horiz_red (168, 94)` | 右向水平上臂内部 | 红 | 黑 | 黑 | 红 | 红 | 红 | 黑 |
| `P_rest_tip (192, 95)` | 水平直伸前臂内部 | 黑 | 黑 | 黑 | 青 | 黑 | 黑 | 黑 |
| `P_mid_45 (190, 78)` | `+45°` 半权重前臂内部 | 黑 | 黑 | 黑 | 黑 | 黑 | 青 | 黑 |
| `P_bent_tip (180, 76)` | `CCW +90°` 竖起前臂内部 | 青 | — | 黑 | 黑 | 黑 | — | 黑 |
| `P_ccw_outer (185, 76)` | `CCW` 前臂右侧翼（区分 `CW`） | 青 | 黑 | 黑 | 黑 | 黑 | 青 | 黑 |
| `P_cw_upper (156, 76)` | 竖直上举上臂左侧内部 | 黑 | 红 | 红 | 黑 | 黑 | 黑 | 黑 |
| `P_cw_tip (174, 65)` | `CW` 顶部水平前臂内部 | 黑 | 青 | 黑 | 黑 | 黑 | 黑 | 黑 |
| `P_up_tip (160, 58)` | 竖直上举前臂内部 | 黑 | 黑 | 青 | 黑 | 黑 | 黑 | 黑 |
| `P_up_over (160, 36)` | 超距目标 `(0, 3.0)` 处（不拉伸） | 黑 | 黑 | 黑 | 黑 | 黑 | 黑 | 黑 |
| `P_un_fold (175, 90)` | `UnequalLimb` 内圈反向对折覆盖区 | 红 | 黑 | 黑 | 红 | 青 | 红 | 黑 |
| `P_mir_red (152, 94)` | 镜像左向水平上臂内部 | 黑 | 黑 | 黑 | 黑 | 黑 | 黑 | 红 |
| `P_mir_tip (138, 75)` | 镜像 `x=140` 竖起前臂内部 | 黑 | 黑 | 黑 | 黑 | 黑 | 黑 | 青 |

- **三关节末端旋转像素采样附加断言**：在 `(168, 94)` 恒为红、`(180, 80)` 恒为青；`K1_ThreeJointFree` 在 `(180, 56)` 为**黄**、`(194, 70)` 为黑；`K1_ThreeJointConstrained` 在 `(180, 56)` 为黑、`(194, 70)` 翻转为**黄**。

### 5.4 双端无窗口复现命令与旧骨架回归规程

遵循 `crates/me-player/src/args.rs` 参数契约（`me-player` 使用 `--headless-capture <png>` 时直接进入无窗口离屏模式，不与 `--nographics` 混用），临时产物统一输出至 `tmp/docs-artifacts/testing-batches/sprite-ik-2d/`，禁止污染 `docs/` 或复制 `target/` 与 `.pdb`：

```powershell
$ErrorActionPreference = 'Stop'
python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-anim ik2d
cargo test --locked -p me-scene sprite_ik_2d

$run = Join-Path 'tmp/docs-artifacts/testing-batches/sprite-ik-2d' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null
cargo build --locked --release -p me-cli -p me-editor -p me-player
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'

# 1. Editor 无窗口全链路验证（K1~K5 骨点/顶点 <=1e-4、保存重开、K5 移除目标回退 F30 + Undo 重连、Play/Stop 六要素恢复）
& $editor --nographics --verify-sprite-ik-2d "$run/editor"
if ($LASTEXITCODE -ne 0) { throw "me-editor verify-sprite-ik-2d failed ($LASTEXITCODE)" }
$project = "$run/editor/project"
$ikScenes = 'assets/sprite-ik-2d/scenes'

# 2. Player 无窗口逐场景逐帧抓图对账（与 Editor Game 视口及 §5.3 像素真值逐项核对）
$captures = @(
    @('K1_ReachCcw', 0, 'K1-ReachCcw-f0.png'),
    @('K1_ReachCw', 0, 'K1-ReachCw-f0.png'),
    @('K1_ThreeJointFree', 0, 'K1-ThreeJointFree-f0.png'),
    @('K1_ThreeJointConstrained', 0, 'K1-ThreeJointConstrained-f0.png'),
    @('K2_OverReach', 0, 'K2-OverReach-Up-f0.png'),
    @('K2_OverReach', 15, 'K2-OverReach-Horiz-f15.png'),
    @('K2_OverReach', 30, 'K2-SharpFold-f30.png'),
    @('K2_InnerFold', 0, 'K2-InnerFold-f0.png'),
    @('K3_Weight00', 0, 'K3-Weight00-f0.png'),
    @('K3_Weight05', 0, 'K3-Weight05-f0.png'),
    @('K3_Weight05', 15, 'K3-Weight05-Dynamic-f15.png'),
    @('K3_Weight10', 0, 'K3-Weight10-f0.png'),
    @('K4_MirrorFlipX', 0, 'K4-MirrorFlipX-f0.png'),
    @('K4_MirrorNegScaleX', 0, 'K4-MirrorNegScaleX-f0.png'),
    @('K5_TargetLifecycle', 15, 'K5-TargetActive-f15.png'),
    @('K5_TargetMissing', 30, 'K5-TargetFallback-f30.png')
)
foreach ($c in $captures) {
    & $player --project $project --scene "$ikScenes/$($c[0]).mscene.ron" `
        --width 320 --height 180 --frames "$($c[1])" --headless-capture "$run/$($c[2])"
    if ($LASTEXITCODE -ne 0) { throw "me-player capture $($c[2]) failed ($LASTEXITCODE)" }
}

# 3. 旧双关节蒙皮夹具 Bend.mscene.ron SHA-256 零修改与 F0/F15/F30 回归核验
& $editor --nographics --verify-sprite-skinning-2d "$run/legacy-skinning"
if ($LASTEXITCODE -ne 0) { throw "legacy sprite-skinning-2d verification failed ($LASTEXITCODE)" }
```
