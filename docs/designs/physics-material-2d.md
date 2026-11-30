# 2D 物理材质资产与接触合成规格（`PhysicsMaterial2D`）

- **文档路径**：`docs/designs/physics-material-2d.md`
- **关联任务**：`task_98883780`
- **状态**：Approved Specification（供程序实现、编辑器 UE 接入与 QA 批次验收执行）
- **上游对齐基线**：`rapier2d 0.36.1` · `scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · `crates/me-base` · `crates/me-asset` · `crates/me-physics` · `crates/me-scene` · `crates/me-script` · `crates/me-editor` · `crates/me-player` · `crates/me-cli` · `docs/designs/physics-2d.md` · `docs/designs/webgpu-player-build.md` · `docs/designs/android-player-build.md`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块统一口径

本规格基于现有 `Collider2D` 与 `TilemapCollider2D` 的内联摩擦／恢复系数，定义可跨实体与跨场景复用的 2D 物理共享材质资产（`*.pmat2d.ron`）、双通道稳定身份绑定、三级有效来源仲裁、两侧接触合成全序优先级、固定步（`60 Hz`）原位热更新与休眠刚体唤醒契约、历史场景归档零回归兼容，以及斜面滑动与垂直反弹的精确数值真值表。

全篇强制执行以下七项跨子系统统一契约：

1. **共享枚举与双向分层隔离**：在无 ECS 底座 `crates/me-base/src/physics_material_2d.rs` 统一定义 `PhysicsMaterialCombine2D { Average = 0, Minimum = 1, Multiply = 2, Maximum = 3 }`、`PhysicsMaterial2DData` 与 `normalize_material_guid`。`me-asset` 保持零 ECS 与零 `me-physics` 依赖；`me-physics` 保持零 `me-asset` 依赖；由 `me-scene`、`me-editor` 与 `me-player` 单向桥接注入 `PhysicsMaterial2DRegistry`。
2. **源文件与侧车身份格式**：共享物理材质源资产统一采用 `*.pmat2d.ron`（`schema_version: 1`），同目录必须配对 `*.pmat2d.ron.meta` 侧车（`schema_version: 2`，`importer: PhysicsMaterial2D`，`guid` 采用仓库标准 16 字节元组 `((b0, ..., b15))`），并纳入 `scripts/check-frost-asset-meta.py` 提交门禁校验。
3. **默认值双轨隔离（新建材质对齐 Unity 6，未绑碰撞体零回归）**：新建 `PhysicsMaterial2DAsset` 默认 `friction = 0.4, restitution = 0.0, friction_combine = Average, restitution_combine = Average`；未绑定材质（`material == None`）时，`Collider2D` 保持既有默认 `friction = 0.5, restitution = 0.1`，`TilemapCollider2D` 保持既有默认 `friction = 0.5, restitution = 0.0`，历史场景轨迹 0 ULP 零变化。
4. **保持组件 `Copy` 与作者内联值零破坏**：`Collider2D` 与 `TilemapCollider2D` 尾部仅追加 `#[serde(default, skip_serializing_if = "Option::is_none")] pub material: Option<AssetGuid>`，100% 保持 `Copy` 特征。绑定共享材质仅接管运行期有效表面四元组，严禁修改或清零组件自身存储的内联 `friction` 与 `restitution`；解绑后无损恢复原内联值。
5. **全序合成优先级与交换律**：两侧碰撞体接触时，摩擦与恢复系数各自独立按判别值最大者裁决：**`Maximum (3) > Multiply (2) > Minimum (1) > Average (0)`**，严格满足交换律 $c_{\text{eff}}(A, B) \equiv c_{\text{eff}}(B, A)$。
6. **原位句柄更新、窄相回收失效与睡眠岛唤醒**：材质热更新、运行期改绑或内联参数修改统一在既有 `ColliderHandle` 上原位调用 `Surface::apply`，通过 `solver_groups` 脉冲置位 `ColliderChanges::GROUPS` 破除 `rapier2d 0.36.1` 的 `contact_recycling` 旧流形缓存，并对活动接触动态刚体调用 `wake_up(true)`，全程产生 **`0` 条伪 `CollisionExit2D / CollisionEnter2D` 或 `TriggerExit2D / TriggerEnter2D`**。
7. **非目标范围**：本规格不涉及 3D 物理材质（`PhysicsWorld3D`），不拆分静摩擦与动摩擦系数（沿用库仑单一摩擦模型），不引入非零接触切向传送带速度。

---

## 1. 架构边界、字段值域、默认参数与两侧接触合成数值契约

### 1.1 模块切分与 `scripts/check-arch.py` 行数预算

所有新增与修改源码必须通过 `python scripts/check-arch.py` 的六项硬门禁（单文件软上限 `<= 600` 行，硬上限 `<= 1000` 行，无环 DAG，`ECS_FORBIDDEN_CRATES` 隔离，`NO_SERDE_JSON_CRATES` 零 `serde_json`）。严禁向已超软限的大文件（如 `me-asset/src/cooker.rs` 730 行、`me-scene/src/format.rs` 728 行、`me-scene/src/transaction.rs` 793 行、`me-editor/src/asset_import.rs` 970 行）直接堆叠实现：

```mermaid
flowchart LR
    Base["me-base (AssetGuid + PhysicsMaterialCombine2D + PhysicsMaterial2DData)"]
    Asset["me-asset (PhysicsMaterial2DAsset / MECOOK02·2R / Index)"]
    Ecs["me-ecs + me-app"]
    Phys["me-physics (PhysicsMaterial2DRegistry / Surface / WakeUp)"]
    Scene["me-scene (归档升版 + 路径提示 + TransactionLog)"]
    Script["me-script (暂存读写 API)"]
    Hosts["me-editor / me-player / me-web-player / me-android-player / me-cli"]

    Base --> Asset
    Base --> Ecs
    Ecs --> Phys
    Asset --> Scene
    Phys --> Scene
    Script --> Scene
    Asset --> Hosts
    Phys --> Hosts
    Scene --> Hosts
    Script --> Hosts
```

| Crate / 脚本 | 新增或修改文件路径 | 目标行数预算 | 核心职责边界 |
| :--- | :--- | :---: | :--- |
| `me-base` | 新增 `crates/me-base/src/physics_material_2d.rs`；修改 `src/lib.rs` | `<= 95` | 定义零 ECS 值类型 `PhysicsMaterialCombine2D`、`PhysicsMaterial2DData`、值域常量、清洗纯函数与 `normalize_material_guid`。 |
| `me-asset` | 新增 `crates/me-asset/src/physics_material_2d.rs`、`src/cooker/physics_material.rs`；修改 `src/{meta.rs, lib.rs}` | 新文件各 `<= 320` | 新增 `ImporterKind::PhysicsMaterial2D`；实现 `.pmat2d.ron` 两阶段校验、原子成对创建、双通道索引 `PhysicsMaterial2DIndex` 与 `MECOOK02` / `MECOOK2R` 烘焙解码。 |
| `me-physics` | 新增 `crates/me-physics/src/material2d.rs`；修改 `src/{components2d.rs, tilemap_contract.rs, colliders2d.rs, world2d.rs, lib.rs}` | 新文件 `<= 250`；`world2d.rs <= 580` | 定义 `PhysicsMaterial2DRegistry`（含 `revision: u64` 与 Play 覆写层）、L1/L2/L3 仲裁器、`Surface::apply` 窄相回收失效及活动接触睡眠刚体唤醒。 |
| `me-scene` | 新增 `crates/me-scene/src/format/physics_material.rs`、`src/format/legacy/v{N}.rs` | 新文件各 `<= 160` | 参数化升版 `N -> N + 1`，持久化碰撞体 `material` 与路径提示，接入 `TransactionLog`、Prefab 覆盖与 `Play / Stop` 恢复。 |
| `me-script` | 新增 `crates/me-script/src/physics_material_2d.rs` | `<= 240` | 零 `serde_json` 提供脚本侧碰撞体材质绑定／解绑、运行期材质克隆覆写与有效表面只读查询，异常自动整批回滚。 |
| `me-editor` | 新增 `crates/me-editor/src/{physics_material_2d_ui.rs, physics_material_2d_actions.rs}` | 各 `<= 380` | 提供 `Assets > Create > 2D > Physics Material 2D` 创建入口、`.pmat2d.ron` 资产检视器、碰撞体 `Material` 槽位绑定及 `--verify-physics-material-2d` 无窗口验收入口。 |
| `me-cli` / `scripts` | 修改 `crates/me-cli/src/cook.rs`、`scripts/check-frost-asset-meta.py` | `<= 420` / `<= 130` | 收集场景与脚本材质依赖闭包并输出 `physics_materials_2d/index.bin`；在提交钩子拦截孤立 `.pmat2d.ron` 或孤立 `.meta`。 |

---

### 1.2 核心数据类型、值域边界与默认参数规范

#### 1.2.1 底座共享数据类型（`crates/me-base/src/physics_material_2d.rs`）

```rust
pub const DEFAULT_MATERIAL_FRICTION_2D: f32 = 0.4;
pub const DEFAULT_MATERIAL_RESTITUTION_2D: f32 = 0.0;
pub const DEFAULT_COLLIDER_FRICTION_2D: f32 = 0.5;
pub const DEFAULT_COLLIDER_RESTITUTION_2D: f32 = 0.1;
pub const DEFAULT_TILEMAP_FRICTION_2D: f32 = 0.5;
pub const DEFAULT_TILEMAP_RESTITUTION_2D: f32 = 0.0;

pub const MIN_FRICTION_2D: f32 = 0.0;
pub const MAX_FRICTION_2D: f32 = 100.0;
pub const MIN_RESTITUTION_2D: f32 = 0.0;
pub const MAX_RESTITUTION_2D: f32 = 1.0;

#[repr(u8)]
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub enum PhysicsMaterialCombine2D {
    #[default]
    Average = 0,
    #[serde(alias = "Min")]
    Minimum = 1,
    Multiply = 2,
    #[serde(alias = "Max")]
    Maximum = 3,
}

#[derive(
    Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct PhysicsMaterial2DData {
    pub friction: f32,
    pub restitution: f32,
    pub friction_combine: PhysicsMaterialCombine2D,
    pub restitution_combine: PhysicsMaterialCombine2D,
}

impl Default for PhysicsMaterial2DData {
    fn default() -> Self {
        Self {
            friction: DEFAULT_MATERIAL_FRICTION_2D,
            restitution: DEFAULT_MATERIAL_RESTITUTION_2D,
            friction_combine: PhysicsMaterialCombine2D::Average,
            restitution_combine: PhysicsMaterialCombine2D::Average,
        }
    }
}

#[inline]
pub const fn normalize_material_guid(guid: Option<AssetGuid>) -> Option<AssetGuid> {
    match guid {
        Some(g) if g.0 == [0; 16] => None,
        other => other,
    }
}
```

#### 1.2.2 载体默认参数对照表

| 参数载体 | `friction` 默认值 | `restitution` 默认值 | `friction_combine` 默认值 | `restitution_combine` 默认值 | 设计依据 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`PhysicsMaterial2DAsset` / `PhysicsMaterial2DData`**（新建共享材质） | **`0.4`** | **`0.0`** | **`Average`** | **`Average`** | 对齐 Unity 6 `PhysicsMaterial2D` 新建默认值（`friction = 0.4, bounciness = 0.0`）。 |
| **`Collider2D::default()`**（未绑材质内联基线） | **`0.5`** | **`0.1`** | `Average`（隐式固定） | `Average`（隐式固定） | 保持 `crates/me-physics/src/components2d.rs` 既有默认值不变。 |
| **`TilemapCollider2D::default()`**（未绑材质内联基线） | **`0.5`** | **`0.0`** | `Average`（隐式固定） | `Average`（隐式固定） | 保持 `crates/me-physics/src/tilemap_contract.rs` 既有默认值不变。 |

#### 1.2.3 字段合法值域、资产严格校验与运行时防溢出清洗

1. **合法有限闭区间**：
   - **`friction`**：合法区间固定为 **`[0.0, 100.0]`**（允许 `> 1.0` 的高抓地库仑摩擦，封顶 `100.0` 防止两侧 `Multiply` 或切向冲量上限溢出）。
   - **`restitution`**：合法区间固定为 **`[0.0, 1.0]`**（严禁 `> 1.0` 造成每次碰撞动能倍增发散与永不休眠）。
   - **正零归一化**：所有加载与清洗入口统一执行 `if v == 0.0 { 0.0 } else { v }`，将 `-0.0_f32` 归一为 `+0.0_f32`，消除 `BLAKE3` 烘焙摘要与位比较分歧。
2. **双层校验与清洗职责区分**：
   - **层 A：磁盘 `.pmat2d.ron` 资产严格校验（`PhysicsMaterial2DAsset::from_ron_str`）**：当 `.pmat2d.ron` 出现 `NaN`、`±Inf`、`friction < 0.0`、`friction > 100.0`、`restitution < 0.0` 或 `restitution > 1.0` 时，直接判定为 **`MaterialLoadError::InvalidAsset`**，拒绝污染已注册的有效资产并触发 §2.2 的 **L3** 安全回退（`me-cli cook / build` 构建期直接阻断报错）。Editor Inspector 数值框在编辑提交时自动钳制在合法闭区间内，保证正常创作落盘 100% 合规。
   - **层 B：碰撞体内联字段与 `Surface` 防御性清洗（`sanitize_friction_2d` / `sanitize_restitution_2d`）**：碰撞体内联字段或代码直接构造的参数进入 `colliders2d::Surface` 前，统一执行确定性清洗（同步将现有 `colliders2d.rs` 无上界的 `.max(0.0)` 升级为 `.clamp(0.0, 100.0)`）：

| 原始输入值 | 内联 `Collider2D.friction`（回退 `0.5`） | 内联 `Collider2D.restitution`（回退 `0.1`） | 内联 `Tilemap.restitution`（回退 `0.0`） | `.pmat2d.ron` 资产加载判定 |
| :---: | :---: | :---: | :---: | :--- |
| `NaN` / `+Inf` / `-Inf` | `0.5` | `0.1` | `0.0` | 拒绝（`InvalidAsset` $\to$ **L3** 回退） |
| `-5.0` | `0.0` | `0.0` | `0.0` | 拒绝（`InvalidAsset` $\to$ **L3** 回退） |
| `-0.0` | `+0.0` | `+0.0` | `+0.0` | 合法，归一为 `+0.0` |
| `0.0` / `0.4` / `1.0` | 原值保留 | 原值保留 | 原值保留 | 合法，原值保留 |
| `1.25` | `1.25` | **`1.0`** | **`1.0`** | `friction` 合法；`restitution` 报 `InvalidAsset` |
| `250.0` | **`100.0`** | **`1.0`** | **`1.0`** | `friction` 与 `restitution` 均报 `InvalidAsset` |

---

### 1.3 两侧接触合成规则（`PhysicsMaterialCombine2D`）与四级全序优先级矩阵

#### 1.3.1 四档枚举映射与异侧冲突全序仲裁公式

`PhysicsMaterialCombine2D` 四个枚举变体与 Unity 6 `PhysicsMaterialCombine2D` 及 `rapier2d 0.36.1` `CoefficientCombineRule` 一一对应（不暴露 Rapier 内部的 `ClampedSum` 与 `GeometricMean`）：

| `PhysicsMaterialCombine2D` | 优先级序号 | Rapier `CoefficientCombineRule` | 闭式合成算式（$a, b \ge 0$） | 典型 2D 玩法语义 |
| :--- | :---: | :--- | :---: | :--- |
| **`Average`**（默认） | **`0`**（最低） | `CoefficientCombineRule::Average` | $0.5 \times (a + b)$ | 常规地面、木箱、石块均衡过渡。 |
| **`Minimum`** | **`1`** | `CoefficientCombineRule::Min` | $\min(a, b)$ | **低值主导**：冰面设 `(0.0, Minimum)`，普通角色（`Average`）踩上有效摩擦即降为 `0.0`。 |
| **`Multiply`** | **`2`** | `CoefficientCombineRule::Multiply` | $a \times b$ | **双高门控**：死泥设 `(restitution=0.0, Multiply)`，吸收普通弹球（`Average`）的全部回弹。 |
| **`Maximum`** | **`3`**（最高） | `CoefficientCombineRule::Max` | $\max(a, b)$ | **极值主导**：防滑靴 `(1.0, Maximum)` 克制冰面 `Minimum`；弹簧蹦床 `(1.0, Maximum)` 克制死泥 `Multiply`。 |

设发生窄相接触的两侧碰撞体为 $A$ 与 $B$，清洗后单侧系数为 $(a, b)$，单侧规则为 $(R_A, R_B)$：
1. **异侧冲突胜出规则**：$R_{\text{eff}}(R_A, R_B) = \max(R_A, R_B)$（摩擦与恢复系数各自独立仲裁，互不耦合）。
2. **严格交换律**：对任意碰撞体对恒有 $c_{\text{eff}}(a, b, R_A, R_B) \equiv c_{\text{eff}}(b, a, R_B, R_A)$，结果与实体 `Entity` 编号、`HierarchyOrder` 及 Rapier 边方向完全无关。
3. **值域封闭性**：对任意合法单侧输入，恒有 $\mu_{\text{eff}} \in [0.0, 10000.0]$（无 `Multiply` 时 $\in [0.0, 100.0]$）且 $e_{\text{eff}} \in [0.0, 1.0]$。

#### 1.3.2 $4 \times 4 = 16$ 格合成优先级矩阵与基准向量真值表（$a = 0.20,\; b = 0.80$）

| $R_A \setminus R_B$ | `Average (0)` | `Minimum (1)` | `Multiply (2)` | `Maximum (3)` |
| :--- | :---: | :---: | :---: | :---: |
| **`Average (0)`** | `Average` $\to$ **`0.50`** | `Minimum` $\to$ **`0.20`** | `Multiply` $\to$ **`0.16`** | `Maximum` $\to$ **`0.80`** |
| **`Minimum (1)`** | `Minimum` $\to$ **`0.20`** | `Minimum` $\to$ **`0.20`** | `Multiply` $\to$ **`0.16`** | `Maximum` $\to$ **`0.80`** |
| **`Multiply (2)`** | `Multiply` $\to$ **`0.16`** | `Multiply` $\to$ **`0.16`** | `Multiply` $\to$ **`0.16`** | `Maximum` $\to$ **`0.80`** |
| **`Maximum (3)`** | `Maximum` $\to$ **`0.80`** | `Maximum` $\to$ **`0.80`** | `Maximum` $\to$ **`0.80`** | `Maximum` $\to$ **`0.80`** |

---

### 1.4 `rapier2d 0.36.1` 接触约束求解器底层数值机制

经逐行核实锁表源码 `rapier2d-0.36.1/src/`，引擎物理步（默认 `fixed_dt = 1/60 s`）遵循以下精确求解规律：
1. **4 子步半隐式欧拉与无偏通道库仑摩擦**：`IntegrationParameters::default()` 将每个 `1/60 s` 物理步等分为 `num_solver_iterations = 4` 个内部子步（$h = 1/240\text{ s}$）。默认 `friction_in_bias_pass = false`，带偏置通道仅修穿透，位置积分后的无偏松弛通道按逐接触点库仑摩擦锥 $|J_{t,k}| \le \mu_{\text{eff}} J_{n,k}$ 求解切向冲量。在倾角 $\theta$ 斜面上，$\mu_{\text{eff}} > \tan\theta$ 时静置锁止并在满 `0.50 s`（`30` 步）后入睡；$\mu_{\text{eff}} < \tan\theta$ 时锁旋转刚体沿斜面净切向加速度为 $a_{\parallel} = g(\sin\theta - \mu_{\text{eff}}\cos\theta)$。
2. **无固定速度死区的 `is_bouncy` 新接触恢复通道**：`rapier2d 0.36.1` 不设硬编码 `1.0 m/s` 恢复速度阈值，而由 `is_new = (contact.data.impulse == 0.0)` 门控：首次冲击步（`is_new == true`）只要 $e_{\text{eff}} > 0$ 即在 4 个子步结束后执行一次性刚性 `apply_restitution`，将分离法向速度推向 $-e_{\text{eff}} \cdot v_{\text{proj}}$；若反弹高度未脱离 `prediction_distance = 0.02 m` 导致次步 `is_new == false`，当 $e_{\text{eff}} < 1.0$ 时自动归零消弹防微颤，当 $e_{\text{eff}} == 1.0$ 时继续保持完全弹性。
3. **正交的接触软度穿透修正**：穿透分离由 `IntegrationParameters` 弹簧软度（动态—固定几何固有频率 `60 Hz`、阻尼比 `10.0`、单子步最大推出速度 `3.0 m/s`）独立控制，当 $e_{\text{eff}} = 0.0$ 时无偏通道剥离推出偏置，确保零伪回弹。

---

## 2. 资产格式、双通道身份解析、三级来源仲裁与固定步热更时序契约

### 2.1 `*.pmat2d.ron` 格式、`.meta` 侧车与五级身份解析协议（P1–P5）

#### 2.1.1 源文件 Schema、两阶段版本预检与侧车门禁

1. **源文件定义（`crates/me-asset/src/physics_material_2d.rs`）**：
   - 文件后缀固定为 `.pmat2d.ron`，单文件体积上限 `MAX_PHYSICS_MATERIAL_2D_BYTES = 65_536`（`64 KiB`），拒绝符号链接与重解析点。
   ```rust
   pub const PHYSICS_MATERIAL_2D_SCHEMA_VERSION: u32 = 1;
   pub const PHYSICS_MATERIAL_2D_EXTENSION: &str = ".pmat2d.ron";

   #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
   #[serde(deny_unknown_fields)]
   pub struct PhysicsMaterial2DAsset {
       pub schema_version: u32,
       #[serde(default, skip_serializing_if = "String::is_empty")]
       pub name: String,
       #[serde(default = "default_material_friction")]
       pub friction: f32,
       #[serde(default = "default_material_restitution")]
       pub restitution: f32,
       #[serde(default)]
       pub friction_combine: PhysicsMaterialCombine2D,
       #[serde(default)]
       pub restitution_combine: PhysicsMaterialCombine2D,
   }
   ```
   - **两阶段加载预检**：阶段 A 先用允许未知字段的轻量 `SchemaProbe { schema_version: u32 }` 检查版本号，若 `schema_version != 1` 立即返回 `MaterialLoadError::UnsupportedVersion`；阶段 B 执行带 `#[serde(deny_unknown_fields)]` 的完整解析并校验值域（`friction ∈ [0.0, 100.0]`, `restitution ∈ [0.0, 1.0]`，显示名不含控制字符；`name` 为空时运行态回退取文件主干名），违者返回 `MaterialLoadError::InvalidAsset`。
2. **`.pmat2d.ron.meta` 侧车与原子双文件发布**：
   - 配对侧车采用 `ASSET_META_SCHEMA_VERSION = 2`、`importer: PhysicsMaterial2D` 及仓库标准 16 字节 `AssetGuid` 元组：
     ```ron
     (
         schema_version: 2,
         guid: ((69, 251, 77, 158, 224, 59, 84, 184, 131, 55, 222, 153, 119, 106, 142, 64)),
         importer: PhysicsMaterial2D,
     )
     ```
   - 新建材质复用 `publish_pair` 协议（先落盘 `.meta` 后落盘 `.pmat2d.ron`）；跨目录移动或重命名时配对 `.meta` 同步迁移，`guid` 100% 不变。
   - `scripts/check-frost-asset-meta.py` 在 `assets/` 原生资产分支新增 `.pmat2d.ron -> PhysicsMaterial2D` 识别，拦截未配对 `.meta` 或孤立 `.pmat2d.ron.meta` 的提交。

#### 2.1.2 双通道身份五级解析协议（P1–P5）

当组件 `normalize_material_guid(material) == None` 且场景侧车 `material_path.is_empty()` 时，实体处于未绑定态（直入 **L1**）；否则按 **P1 $\to$ P5** 严格顺序裁决：

| 优先级 | 匹配条件 | 解析结果与运行态转移 | 路径安全与脏标边界 |
| :---: | :--- | :--- | :--- |
| **P1：GUID 唯一命中** | `material == Some(g)` 在索引 `by_guid[g]` **唯一命中 1 条**路径 | 内容合法则绑定该材质（进入 **L2**）；若该文件自身损坏或版本超前则直转 **P5**（禁止滑落路径回退误绑其他资产） | 跨目录移动／改名零断链；`scene_dirty == false`，下次显式保存时刷新路径提示 |
| **P2：重复 GUID 拦截** | `material == Some(g)` 在索引 `by_guid[g]` 命中 **`>= 2` 条**路径 | 拒绝字典序盲猜，返回 `InvalidAsset(DuplicateGuid)`（进入 **L3** 回退，`me-cli` 构建期阻断报错） | 输出含全部冲突路径的单次 `WARN`；清理重复 `.meta` 后自动恢复 P1 |
| **P3：纯路径首绑** | `material == None` 且 `material_path` 非空，经 `me_project::contained_file` 校验命中合法 `.pmat2d.ron` | 读取配对 `.meta` 的 `resolved_guid` 填入运行态 `material = Some(resolved_guid)`（进入 **L2**） | `contained_file` 彻底拦截 `..` 逃逸、盘符注入与符号链接越界；打开场景不置脏 |
| **P4：失效 GUID 路径重绑** | `material == Some(g)` 在索引 `0` 命中，但 `material_path` 经 `contained_file` 命中唯一合法 `.pmat2d.ron`（`new_guid`） | 运行态映射 `new_guid` 材质参数（进入 **L2**），按 `(entity, g)` 输出单次 `WARN PhysicsMaterial2DReboundByPath` | 内存不置 `scene_dirty = true`，用户显式保存时固化新 `AssetGuid` |
| **P5：缺失／损坏／超版本** | P1–P4 未命中合法资产（归类为 `MissingAsset`、`InvalidAsset` 或 `UnsupportedVersion`） | 转入 **L3** 容错回退态 | 保留原 `Some(g)` 与原始 `material_path`，零崩溃、零阻塞加载 |

---

### 2.2 有效表面三级来源仲裁（L1／L2／L3）与缺失回退恢复契约

非表面属性（`Collider2D.density`、`TilemapCollider2D` 固定密度 `1.0`、`is_sensor`、`collision_mask`、`SceneLayer`）在全部层级中始终 100% 取自碰撞体组件自身。表面四元组 `(friction, restitution, friction_combine, restitution_combine)` 统一按以下三级规则仲裁：

```mermaid
stateDiagram-v2
    [*] --> L1_Inline: material == None (无路径提示)
    L1_Inline --> L2_Shared: 绑定 Some(guid) 且 P1/P3/P4 解析成功
    L1_Inline --> L3_Fallback: 绑定 Some(guid) 但命中 P2/P5 缺失或损坏
    L2_Shared --> L1_Inline: 解绑 material = None (无损恢复组件内联值)
    L3_Fallback --> L1_Inline: 解绑 material = None (恢复内联值并清除诊断键)
    L2_Shared --> L3_Fallback: 外部删除或写坏 .pmat2d.ron (单次 WARN + 回退内联值)
    L3_Fallback --> L2_Shared: 磁盘补回或修复 .pmat2d.ron (revision +1, 原地切回共享材质)
```

| 仲裁层级 | 触发状态 | 有效 `friction` / `restitution` | 有效 `friction_combine` / `restitution_combine` | 组件字段保护与诊断行为 |
| :---: | :--- | :--- | :---: | :--- |
| **L1：内联态** | 未绑定共享材质 | 组件内联净化值 `(inline_f, inline_e)` | `(Average, Average)` | `0` 条告警；与历史场景逐比特一致。 |
| **L2：共享材质态** | 绑定材质且状态为 `Resolved(mat)` | **`(mat.friction, mat.restitution)`**（100% 接管 `Collider2D` 或 `TilemapCollider2D` 全部非空分块） | **`(mat.friction_combine, mat.restitution_combine)`** | **严禁覆盖或清零组件内联 `friction` / `restitution`**；解绑为 `None` 时原内联值逐位回归。 |
| **L3：容错回退态** | 绑定材质但处于 `MissingAsset` / `InvalidAsset` / `UnsupportedVersion` | **安全回退至组件自身内联净化值 `(inline_f, inline_e)`**（绝不回退为硬编码 `0.0`） | `(Average, Average)` | **三不破坏**：保留 `Some(guid)` 与路径提示、不中断场景加载、不禁用碰撞体几何；按 `(Entity, AssetGuid, FaultKind)` 去重仅输出 **1 条 `WARN`**；磁盘修复后下一同步步自动原地切回 **L2**。 |

---

### 2.3 资源变更、热重导入与运行期改绑的固定步（`60 Hz`）生效时序

#### 2.3.1 帧内阶段与 `revision: u64` 世代同步边界

`PhysicsMaterial2DRegistry` 维护单调递增的 `revision: u64`。`PhysicsWorld2D::synchronize` 在步前同步（`sync_before_step`）首部对比 `self.observed_material_revision != registry.revision()`：

| 变更触发源 | 所处引擎阶段 | 精确生效时机 | 确定性保证 |
| :--- | :--- | :--- | :--- |
| 脚本 `onFixedUpdate` 改绑或修改运行期材质副本 | `Stage::FixedUpdate`（位于 `PhysicsFixedUpdate` 之前） | **当前固定子步（`0` 子步延迟）** `synchronize` 立即生效并参与本步 `step` | 固定步脚本与物理求解同拍闭环。 |
| 脚本 `onUpdate` 改绑或修改运行期材质副本 | `Stage::ScriptUpdate`（位于 `FixedUpdate` 之后） | **下一产生固定步帧的第 `0` 个 `FixedUpdate` 子步**入口生效 | 严格对齐 `60 Hz` 步界，消除 `30/60/144 Hz` 渲染帧率差异引发的半步物理漂移。 |
| 编辑态 Inspector 提交、`Undo / Redo`、磁盘 `.pmat2d.ron` 热重导入 | `is_playing == false` 编辑帧 | **当前编辑帧** `sync_bodies_and_colliders_2d` 原位刷新 Rapier `Collider`（`Play` 期间外部磁盘改动置 `pending_reload = true` 延至 `Stop` 后消费） | 编辑态实时同步，回放态不受外部文件抖动干扰。 |

#### 2.3.2 原位更新破除 `contact_recycling` 缓存与活动接触睡眠刚体唤醒

核实 `rapier2d 0.36.1` 源码：`Collider::set_friction` / `set_restitution` / `set_*_combine_rule` 不置位 `ColliderChanges::GROUPS` 或 `SHAPE`，在默认 `contact_recycling = true`（漂移阈值 `0.05 m`）下，静止接触对会短路复用旧流形缓存的 `manifold.data.friction / restitution` 且不唤醒对端睡眠刚体。因此 `colliders2d::Surface::apply` 与 `PhysicsWorld2D::sync_colliders` 强制执行以下两步闭环：

1. **`Surface::apply` 原位刷新与 `ColliderChanges::GROUPS` 脉冲**：
   - 保持原 `ColliderHandle` 不销毁、不重建；当表面四元组任一字段变化（`mat_dirty == true`）且 `collision_groups` 未变时，在写入新摩擦、恢复系数与合成规则后，执行一次无副作用的 `solver_groups` 翻转还原脉冲：
     ```rust
     let sg = collider.solver_groups();
     let temp = if sg == InteractionGroups::none() { InteractionGroups::all() } else { InteractionGroups::none() };
     collider.set_solver_groups(temp);
     collider.set_solver_groups(sg);
     ```
   - 该脉冲不触发 BroadPhase BVH 重建（`needs_broad_phase_update() == false`），但强制置位 `ColliderChanges::GROUPS` 绕过单步 `contact_recycling`，驱动窄相在紧随其后的首个子步重算 `CoefficientCombineRule::combine` 并保留温启动冲量，**全程产生 `0` 条伪 `CollisionExit2D / CollisionEnter2D` 事件**。
2. **`wake_bodies_touching_collider` 精确唤醒**：
   - 当 `mat_dirty == true` 时，收集该 `ColliderHandle` 自身挂载的非冻结 `Dynamic` 刚体，以及 `self.narrow_phase.contact_pairs_with(collider_handle)` 中满足 **`pair.has_any_active_contact() == true`** 的全部对端非冻结 `Dynamic` 刚体，排序去重后逐一调用 **`rb.wake_up(true)`**，确保斜面上已入睡的刚体在下表面切换为冰面的第 `1` 个固定步立即唤醒下滑。

---

## 3. 旧场景兼容、归档持久化、撤销重做、Play／Stop 隔离与跨端打包契约

### 3.1 碰撞体组件尾部扩展与未绑材质 `.mscene.ron` 零行污染保证

1. **组件结构体扩展（保持 `Copy`）**：
   - 在 `crates/me-physics/src/components2d.rs` 的 `Collider2D` 与 `crates/me-physics/src/tilemap_contract.rs` 的 `TilemapCollider2D` 结构体尾部各新增：
     ```rust
     #[serde(default, skip_serializing_if = "Option::is_none")]
     pub material: Option<AssetGuid>,
     ```
   - 全仓既有按值拷贝（`*world.get::<Collider2D>(e)?`）与 `..Default::default()` 构造 100% 免改兼容。
2. **`EntityRecord` 路径提示字段（拆入子模块 `crates/me-scene/src/format/physics_material.rs`）**：
   - 在 `EntityRecord` 尾部新增：
     ```rust
     #[serde(default, skip_serializing_if = "String::is_empty")]
     pub collider_2d_material_path: String,
     #[serde(default, skip_serializing_if = "String::is_empty")]
     pub tilemap_collider_2d_material_path: String,
     ```
   - 当 `material == None` 时，组件字段与 `EntityRecord` 路径提示同时被 `skip_serializing_if` 省略，**未绑定材质的 `.mscene.ron` 保持 0 新增行污染**；当 `material == Some(guid)` 处于 **L3** 缺失态时，保存场景保留加载时的原始非空路径线索。

---

### 3.2 场景格式参数化升版（`N -> N + 1`）与 `v2..v{N}` 历史归档零差异兼容

合入时读取 `crates/me-scene/src/format.rs` 当前 `SCENE_SCHEMA_VERSION = N`（当前主线 `N = 17` / `MSCENE17`，升版为 `18` / `MSCENE18`；若前置任务先升版则按实际 `N -> N + 1` 顺延）：
1. **冻结解码器**：新增 `crates/me-scene/src/format/legacy/v{N}.rs`（`<= 140` 行）冻结 `SceneV{N}` / `EntityV{N}` 二进制布局；在 `v6.rs` 的 `From<ColliderV6> for Collider2D` 与 `From<TilemapColliderV6> for TilemapCollider2D` 统一填入 `material: None`，并在 `EntityV2..EntityV{N}` 转换中填入空路径提示，将 `SCENE_BIN_MAGIC` 递增为 `b"MSCENE{N+1:02}"` 并补充 `legacy-v{N}.{ron,bin}` 冻结夹具。
2. **历史轨迹逐比特守恒与只读零脏标**：
   - `v2..v5` 场景升级后无 2D 物理组件；`v6..v{N}` 场景升级后 `material == None`，内联 `friction`（默认 `0.5`）与 `restitution`（`0.1` / `0.0`）浮点位模式（`f32::to_bits()`）100% 不变，写入 Rapier 的参数与合入前完全一致，固定步轨迹与事件帧序 **0 ULP 零漂移**。
   - 编辑器只读打开任意旧场景或旧 `.prefab.ron` 仅在内存升级，`EditorState.scene_dirty` 保持 `false`，`TransactionLog` 保持为空，显式保存前严禁改写磁盘文件。

---

### 3.3 Inspector 交互、撤销重做、Prefab 覆盖与 `Play / Stop` 双层隔离契约

1. **碰撞体 Inspector 三态展示与单事务往返**：
   - 在 `Collider 2D` 与 `Tilemap Collider 2D` 的 `Surface` 分组顶部提供 `Material` 槽（支持弹窗点选、Project 拖放与 `[×]` 清除；`Density` 保持独立可编辑）：
     - `material == None`：显示 `"None (Inline Surface)"`，内联 `Friction` 与 `Bounciness` 正常可编辑；
     - `material == Some(guid)` 且 `Resolved`：槽位显示材质名，`Friction` 与 `Bounciness` 切换为灰显只读并预览生效材质值与合成规则；
     - `material == Some(guid)` 且缺失／损坏：告警色显示 `"Missing (...)"` 并提示当前回退至内联值，`Friction` 与 `Bounciness` 保持灰显只读展示回退值。
   - 绑定、切换与 `[×]` 清除均生成单笔 `TransactionBatch`，连续 `Ctrl+Z / Ctrl+Y` 精确往返 `material` 引用且原内联浮点值零损耗。
2. **Project 面板 `.pmat2d.ron` 独立撤销栈**：
   - 在 Project 面板编辑 `.pmat2d.ron` 使用按 `AssetGuid` 隔离的本地草稿撤销队列（上限 `64` 步），不污染场景 `TransactionLog` 且不置 `scene_dirty = true`；拖拽松手或回车提交时通过 `atomic_ron` 原子更新 `.pmat2d.ron`（保留 `.meta` `AssetGuid` 不变）并递增 `Registry.revision`。`Play` 期间资产检视器锁定只读。
3. **Prefab 覆盖与子树复制粘贴**：
   - 新增独立覆盖键 `"collider_2d.material"` 与 `"tilemap_collider_2d.material"`（按 `normalize_material_guid` 128-bit 比较，忽略路径字符串差异），支持单字段 `RevertPrefabField` 与 `Ctrl+Z` 恢复；子树复制粘贴与整树删除撤销原样保留全局 `AssetGuid` 并剥离运行态 `ComputedTileColliderChunks2D`。
4. **`Play / Stop` 双层注册表隔离**：
   - `PhysicsMaterial2DRegistry` 分离 `authored_assets`（磁盘／烘焙权威层）与 `play_overrides`（Play 会话动态覆写／克隆层）。`Play` 期间脚本调用 `set_collider_material_2d` 或修改运行期材质副本仅作用于运行态 ECS 世界与 `play_overrides`，**零磁盘写操作**；`Stop` 时清空 `play_overrides`、消费延迟的 `pending_reload` 并完整还原 `edit_snapshot`、`scene_dirty` 与 `TransactionLog`。

---

### 3.4 `me-cli cook / build` 跨平台离线烘焙与零源码泄漏契约

1. **全链路依赖闭包扫描**：`SceneDependencyCollector` 扫描全部启用场景中 `Collider2D.material`、`TilemapCollider2D.material` 及脚本组件 `ScriptFieldValue::AssetRef` 引用的物理材质；若被引用材质缺失损坏或存在重复 GUID，构建立即以非零退出码阻断并精确定位至 `<scene_rel>: entity <stable_id>`。
2. **多目标容器与 `physics_materials_2d/index.bin`**：
   - 每个被引用材质烘焙为 `CookedPhysicsMaterial2DHeader { guid: [u8; 16], friction: f32, restitution: f32, friction_combine: u8, restitution_combine: u8 }`（载荷仅存材质短名）：桌面 Windows 写入 `Library/Cache`（`MECOOK02`），WebGPU 与 Android APK 分别写入 `Library/WebCache` 与 `Library/AndroidCache`（未压缩 `MECOOK2R`）。
   - 同步生成魔数为 `b"MEPMAT01"` + `BLAKE3` 摘要的 `physics_materials_2d/index.bin`（`AssetGuid -> CookKey` 升序表）。
3. **发布包零源码泄漏**：独立导出的桌面 `<out>`、WebGPU `<out>` 与 Android APK `assets/mengine/` 下**严禁包含任何 `*.pmat2d.ron` 或 `*.pmat2d.ron.meta` 源文件**；各端 Player 启动时直接从 `Library/Cache/physics_materials_2d/index.bin` 校验加载注入 `PhysicsMaterial2DRegistry`。

---

## 4. 原创固定步验收夹具、滑动与反弹精确数值真值表及后台验证规程

### 4.1 原创确定性验收夹具集（`assets/physics-material-2d/`）

实现阶段随代码提交原创纯文本与 `8×8` 纯白单格像素图夹具集 `assets/physics-material-2d/`（共 8 对、16 个文件，全部配对 `schema_version: 2` 的 `.meta` 侧车并通过 `npm.cmd run check:asset-meta`）：

| 资产相对路径（含 `B4` 故意缺失引用键） | `ImporterKind` | UUIDv5 标准十六进制 | RON 16 字节 `AssetGuid` 元组 | 核心参数定义 |
| :--- | :---: | :--- | :--- | :--- |
| `assets/physics-material-2d/Materials/IceZero.pmat2d.ron` | `PhysicsMaterial2D` | `45fb4d9e-e03b-54b8-8337-de99776a8e40` | `((69, 251, 77, 158, 224, 59, 84, 184, 131, 55, 222, 153, 119, 106, 142, 64))` | `f=0.0, e=0.0, Minimum, Average` |
| `assets/physics-material-2d/Materials/StickyGrip.pmat2d.ron` | `PhysicsMaterial2D` | `13293300-f55f-5008-8747-6741fe3ae1db` | `((19, 41, 51, 0, 245, 95, 80, 8, 135, 71, 103, 65, 254, 58, 225, 219))` | `f=1.0, e=0.0, Maximum, Average` |
| `assets/physics-material-2d/Materials/SuperBounce.pmat2d.ron` | `PhysicsMaterial2D` | `6103655e-e499-55c9-b113-2f329b741f6d` | `((97, 3, 101, 94, 228, 153, 85, 201, 177, 19, 47, 50, 155, 116, 31, 109))` | `f=0.4, e=1.0, Average, Maximum` |
| `assets/physics-material-2d/Materials/DeadClay.pmat2d.ron` | `PhysicsMaterial2D` | `91400e9d-35da-541b-bdd0-ff5c128e5de8` | `((145, 64, 14, 157, 53, 218, 84, 27, 189, 208, 255, 92, 18, 142, 93, 232))` | `f=0.6, e=0.0, Average, Multiply` |
| `assets/physics-material-2d/Textures/WhiteCell.png` | `Sprite` | `1a802449-f973-5758-884b-6baa676b0f07` | `((26, 128, 36, 73, 249, 115, 87, 88, 136, 75, 107, 170, 103, 107, 15, 7))` | `8×8` 纯白 RGBA，`PPU=8, Nearest` |
| `assets/physics-material-2d/Tiles/BouncePad.tile.ron` | `Tile` | `4e3541c4-00f5-50f9-ae96-2062c0731ba6` | `((78, 53, 65, 196, 0, 245, 80, 249, 174, 150, 32, 98, 192, 115, 27, 166))` | 引用 `WhiteCell.png`，`SolidCell` |
| `assets/physics-material-2d/scenes/SlopeSlidingLab.mscene.ron` | `Scene` | `3d5a65a9-ff5e-5452-aeab-8b37941752ff` | `((61, 90, 101, 169, 255, 94, 84, 82, 174, 171, 139, 55, 148, 23, 82, 255))` | 实验组 A：三跑道 $3\text{-}4\text{-}5$ 斜面滑行与热更 |
| `assets/physics-material-2d/scenes/BounceCombineLab.mscene.ron` | `Scene` | `c4963d91-714e-5e25-b83f-45f19d0227fa` | `((196, 150, 61, 145, 113, 78, 94, 37, 184, 63, 69, 241, 157, 2, 39, 250))` | 实验组 B：五列自由落体反弹与 Tilemap 对照 |
| `assets/physics-material-2d/Materials/MissingGhost.pmat2d.ron` | *故意不存在* | `b71aff62-2cf6-5a48-a1c1-a6f7743def91` | `((183, 26, 255, 98, 44, 246, 90, 72, 161, 193, 166, 247, 116, 61, 239, 145))` | 供工位 `B4` 验证缺失材质 **L3** 回退 |

---

### 4.2 实验组 A（`SlopeSlidingLab`）：斜面滑动与热更新唤醒 `60 Hz` 精确真值表

#### 4.2.1 几何布置与有效摩擦不变量

- **有理三角斜面与相机**：重力 `gravity = (0.0, -10.0)`（$g = 10.0\text{ m/s}^2$）；正交相机 `orthographic_size = 6.0`（`1280×720` 为 `60 px/m`，`1024×768` 为 `64 px/m`）。三条平行 `Fixed` 斜道（有效尺寸 `9.0 × 0.4 m`）顺时针倾角满足 $\sin\theta = 0.6,\; \cos\theta = 0.8,\; \tan\theta = 0.75$（四元数 `(0.0, 0.0, -0.316227766, 0.948683298)`，下滑切向量 $\hat{\mathbf{t}} = (0.8, -0.6)$）。三个 `Dynamic` 滑块（有效尺寸 `0.5 × 0.5 m`，`lock_rotation = true, linear_damping = 0.0, can_sleep = true`）贴合斜道顶面零初速释放，按 `SceneLayer(1..3)` 隔离：
  - **`S1`（冰面压制）**：滑块内联 `(0.5, Average)` + 斜道 `IceZero(0.0, Minimum)` $\implies$ 胜出 `Minimum`，**$\mu_{\text{eff}} = 0.000000$**，净切向加速度 **$a_\parallel = 6.000000\text{ m/s}^2$**（滑块初态 `(-4.00, +5.00)`，斜道中心 `(-1.47, +2.54)`）。
  - **`S2`（均值基线）**：滑块内联 `(0.5, Average)` + 斜道内联 `(0.5, Average)` $\implies$ 胜出 `Average`，**$\mu_{\text{eff}} = 0.500000$**，净切向加速度 **$a_\parallel = 10(0.6 - 0.5 \times 0.8) = 2.000000\text{ m/s}^2$**（滑块初态 `(-4.00, +2.20)`，斜道中心 `(-1.47, -0.26)`）。
  - **`S3`（极值防滑反超冰面）**：滑块 `StickyGrip(1.0, Maximum)` + 斜道 `IceZero(0.0, Minimum)` $\implies$ 胜出 `Maximum`，**$\mu_{\text{eff}} = 1.000000 > \tan\theta (0.75)$**，静摩擦锁止 **$a_\parallel = 0.000000\text{ m/s}^2$**（滑块初态 `(-4.00, -0.60)`，斜道中心 `(-1.47, -3.06)`）。

#### 4.2.2 `S1..S3` 关键帧（`F0, F15, F30, F60`）与 `S4` 热更唤醒（`F90..F150`）真值表

在 `rapier2d 0.36.1` 真实 4 子步半隐式欧拉（$h = 1/240\text{ s}$）下，恒加速度位移满足 $s_{\text{rapier}}(F) = \frac{1}{2} a h^2 (4F)(4F+1)$：

| 工位 | 采样帧（物理时间） | 连续解析位移 $s_{\text{cont}}$ | `rapier2d 0.36.1` 精确位移 $s_{\text{rapier}}$ | 位移验收紧界 `[min, max]` | `rapier2d 0.36.1` 世界坐标 $(x, y)$ | 精确线速度 $|v|$ | 速度验收紧界 `[min, max]` | `is_sleeping()` 与事件断言 |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **`S1`** | `F0`（`0.00 s`） | `0.0000 m` | `0.0000 m` | `[0.000, 0.000] m` | `(-4.0000, +5.0000)` | `0.0000 m/s` | `[0.000, 0.000] m/s` | `false` |
| **`S1`** | `F15`（`0.25 s`） | `0.1875 m` | **`0.1906 m`** | `[0.180, 0.205] m` | `(-3.8475, +4.8856)` | **`1.5000 m/s`** | `[1.485, 1.515] m/s` | `false` |
| **`S1`** | `F30`（`0.50 s`） | `0.7500 m` | **`0.7563 m`** | `[0.735, 0.780] m` | `(-3.3950, +4.5462)` | **`3.0000 m/s`** | `[2.980, 3.020] m/s` | `false` |
| **`S1`** | `F60`（`1.00 s`） | `3.0000 m` | **`3.0125 m`** | `[2.980, 3.055] m` | `(-1.5900, +3.1925)` | **`6.0000 m/s`** | `[5.980, 6.020] m/s` | `false` |
| **`S2`** | `F15`（`0.25 s`） | `0.0625 m` | **`0.0636 m`** | `[0.058, 0.070] m` | `(-3.9491, +2.1618)` | **`0.5000 m/s`** | `[0.490, 0.510] m/s` | `false`（`s_S2 / s_S1 == 1/3 ± 0.003`） |
| **`S2`** | `F30`（`0.50 s`） | `0.2500 m` | **`0.2522 m`** | `[0.242, 0.262] m` | `(-3.7983, +2.0487)` | **`1.0000 m/s`** | `[0.990, 1.010] m/s` | `false`（`|v_S2| / |v_S1| == 1/3 ± 0.002`） |
| **`S2`** | `F60`（`1.00 s`） | `1.0000 m` | **`1.0042 m`** | `[0.990, 1.022] m` | `(-3.1966, +1.5974)` | **`2.0000 m/s`** | `[1.985, 2.015] m/s` | `false` |
| **`S3`** | `F30`（`0.50 s`） | `0.0000 m` | **`0.0001 m`** | `[0.000, 0.005] m` | `(-4.0000, -0.6001)` | **`0.0000 m/s`** | `[0.000, 0.005] m/s` | `true`（`F30/F31` 达到睡眠阈值） |
| **`S3`** | `F60` / `F90` | `0.0000 m` | **`0.0001 m`** | `[0.000, 0.010] m` | `(-4.0000, -0.6001)` | **`0.0000 m/s`** | `[0.000, 0.010] m/s` | **`true`**；累积 `Enter == 1, Exit == 0` |
| **`S4`** | `F91`（热更 `StickyGrip.f=0.0` 后首步） | `0.0008 m` | **`0.0010 m`** | `[0.0005, 0.003] m` | `(-3.9992, -0.6007)` | **`0.1000 m/s`** | `[0.095, 0.105] m/s` | **`is_sleeping() == false`（零延迟唤醒），新增 `Exit == 0, Enter == 0`** |
| **`S4`** | `F150`（热更后 `+1.00 s`） | `3.0000 m` | **`3.0125 m`** | `[2.980, 3.055] m` | `(-1.5900, -2.4075)` | **`6.0000 m/s`** | `[5.980, 6.020] m/s` | `F91..F150` 全程 `CollisionExit2D == 0` |

---

### 4.3 实验组 B（`BounceCombineLab`）：垂直反弹、缺失回退与 Tilemap 一致性 `60 Hz` 真值表

#### 4.3.1 五列自由落体几何与冲击参数

重力 `gravity = (0.0, -10.0)`；沿 $X \in \{-6.0,\; -3.0,\; 0.0,\; +3.0,\; +6.0\}$ 布置 5 个顶面统一位于 $y_{\text{top}} = -2.00\text{ m}$ 的承接台（`B1..B4` 为 `Fixed` `Cuboid`；`B5` 为 `TilemapCollider2D` `MergedRects` 合并 `(5,-3)` 与 `(6,-3)` 双格）。5 颗半径 `0.50 m` 的 `Dynamic` 圆球从球心 $y_0 = +0.50\text{ m}$（初始离地净高 $h_0 = y_0 - (-1.50) = 2.0000\text{ m}$）零初速下落，统一在第 **`F39`** 步（`0.6500 s`）触发首次接触求解（离散冲击前速度 $|v_{\text{pre}}| = 6.333333\text{ m/s}$，连续解析速度 $\sqrt{40} \approx 6.324555\text{ m/s}$）：

| 工位 | 落球配置 $\times$ 承接台配置 | 胜出规则与精确 $e_{\text{eff}}$ | 连续解析峰值净高 $e_{\text{eff}}^2 h_0$ | `rapier2d` `F39` 弹起速度 $v_y$ | 首次反弹最高帧与精确净高 $h_{\max}$ | 峰值净高 $h_{\max}$ 验收紧界 | 专属契约断言 |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| **`B1`** | 内联 `(e=0.8, Avg)` $\times$ `DeadClay(e=0.0, Mul)` | `Multiply(2)`<br>**`0.000000`** | **`0.0000 m`** | `0.0000 m/s` | `F39..F120` 贴地静止<br>**`0.0000 m`** | **`< 0.020 m`**<br>（`y_max < -1.480 m`） | 死泥乘法消弹：`Enter == 1, Exit == 0`，零二次弹跳 |
| **`B2`** | 内联 `(e=0.1, Avg)` $\times$ 内联 `(e=0.9, Avg)` | `Average(0)`<br>**`0.500000`** | **`0.5000 m`** | `+3.1667 m/s` | **`F58`**（`0.9667 s`）<br>**`0.4802 m`**（`y = -1.0198`） | **`[0.450, 0.550] m`** | 旧未绑材质均值合成零回归；`F41` 产生 `Exit == 1` |
| **`B3`** | `DeadClay(e=0.0, Mul)` $\times$ `SuperBounce(e=1.0, Max)` | `Maximum(3)`<br>**`1.000000`** | **`2.0000 m`** | `+6.3333 m/s` | **`F77`**（`1.2833 s`）<br>**`1.9778 m`**（`y = +0.4778`） | **`[1.920, 2.080] m`** | `Maximum` 反超 `Multiply` 全弹性反弹 |
| **`B4`** | 缺失 **`MissingGuid`**（内联 `e=0.8`）$\times$ 内联 `(e=0.8, Avg)` | **L3 回退** `Average(0)`<br>**`0.800000`** | **`1.2800 m`** | `+5.0667 m/s` | **`F69`**（`1.1500 s`）<br>**`1.2583 m`**（`y = -0.2417`） | **`[1.230, 1.330] m`** | 仅输出 **1 条**去重 `WARN MissingPhysicsMaterial2D`；组件 `Some(MissingGuid)` 保留不丢 |
| **`B5`** | `DeadClay(e=0.0, Mul)` $\times$ `Tilemap` 绑 `SuperBounce(e=1.0, Max)` | `Maximum(3)`<br>**`1.000000`** | **`2.0000 m`** | `+6.3333 m/s` | **`F77`**（`1.2833 s`）<br>**`1.9778 m`**（`y = +0.4778`） | **`[1.920, 2.080] m`** | 任意 $F \in [0, 120]$ 满足 **`\|y_B5(F) - y_B3(F)\| <= 1e-4 m`** |

---

### 4.4 双端无窗口后台验证规程与零残留自清理要求

1. **按包定向单元测试（日常实现必跑）**：
   - `cargo test --locked -p me-asset physics_material_2d`（覆盖两阶段版本预检、越界拒绝、`publish_pair`、P1–P5 双通道身份解析与 `MECOOK02` / `MECOOK2R` 往返）；
   - `cargo test --locked -p me-physics material2d`（覆盖 $4 \times 4 = 16$ 格合成矩阵、交换律、L1–L3 仲裁、`Surface::apply` 窄相缓存失效、睡眠刚体唤醒、`TilemapCollider2D` 多分块原位更新及 `S1..S4` / `B1..B5` 轨迹真值）；
   - `cargo test --locked -p me-scene physics_material`（覆盖未绑零行污染、`v2..v{N}` 全历史归档升级、Inspector/Prefab `Undo/Redo` 与 `Play/Stop` 隔离）。
2. **双端无窗口与独立打包批次验收（合并至测试批次执行）**：
   - **Editor 离屏验收**：执行 `me-editor --nographics --verify-physics-material-2d <tmp_out>`，自动跑完 `SlopeSlidingLab`（`F0..F150` 含 `F90` 热更唤醒）、`BounceCombineLab`（`F0..F120` 含 `B4` 单次告警与 `B5 == B3` 对齐）、`1600×900` / `1024×720` Inspector 往返以及 `assets/physics-2d-mvp` 90 步零回归。
   - **独立导出包与双分辨率 Player 离屏像素对账**：执行 `me-cli build` 断言导出目录内 **`0` 个 `*.pmat2d.ron*` 源文件泄漏**；调用 `me-player --headless-capture` 在 **`1280×720`** 与 **`1024×768`** 双分辨率下核对 `F0`、`F58`、`F60`、`F69`、`F77` 各工位像素色块落点。
   - **强制零残留清理**：全部临时工程、独立导出 Player 目录与离屏 PNG 统一写入 `tmp/docs-artifacts/verify-pmat2d-<pid>/`，并在 PowerShell `try ... finally` 中无条件递归删除，严禁向 `docs/` 提交任何截图或测试 JSON，确保磁盘零大文件残留。
