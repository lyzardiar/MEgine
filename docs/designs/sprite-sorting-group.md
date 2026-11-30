# Sprite 层级分组排序（`SortingGroup`）规格

- **任务编号**：`task_ba3ba874`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（世界空间 2D 复合角色／物件原子分组排序、散图与图集交错保序合批闭环）
- **前置规格**：[sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [particles-2d.md](particles-2d.md) · [lighting-2d.md](lighting-2d.md) · [script-component-lifecycle.md](script-component-lifecycle.md) · [frame-debugger.md](frame-debugger.md)
- **源码与门禁基线**：`crates/me-ecs/src/{hierarchy.rs, scene_hierarchy.rs}` · `crates/me-render/src/{lib.rs, extract.rs, frame_2d.rs, sprite_pass.rs, sprite_assets.rs, tilemap.rs, tilemap/pass.rs, particle_2d_frame.rs, lighting_2d.rs, lighting_frame_2d.rs, frame_debugger.rs}` · `crates/me-gpu/src/{ordered_quad.rs, ordered_quad/stream.rs, resources.rs, draw_truncate.rs}` · `crates/me-scene/src/{lib.rs, hierarchy.rs, format.rs, format/binary.rs, transaction.rs, removed_entity.rs}` · `crates/me-script/src/{host_api.rs, codegen.rs}` · `crates/me-editor/src/{inspector_2d.rs, inspector_2d_actions.rs, scene_ops.rs}` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 范围、模块切分与 `SortingGroup` 组件字段契约

### 1.1 设计目标与非目标边界

本规格对齐 Unity 6 `UnityEngine.Rendering.SortingGroup`，在复用现有世界 2D 排序层（`SORTING_LAYERS_2D`）与单步排序键（`world_sort_key`）的基础上，定义 **`SortingGroup`** 组件的数据结构、全场景前序编号补齐、层级字典序排序路径（`World2dSortPath`）、组对外原子次序、组内局部排序、多层嵌套与根级逃逸（`sort_at_root`）、禁用穿透、重挂与兄弟调序单事务撤销、散图与 `SpriteAtlas` 交错合批、历史场景无损兼容及双端七场景验收夹具。

1. **多渲染器统一全序**：统一覆盖世界空间 2D 渲染流中的全部三类可绘制项——`Tilemap`、`SpriteRenderer`（含 `Simple`、`Sliced`、`Tiled` 模式）与世界空间 `ParticleSystem2D`（含外部注入的 `World2dDraw`）。
2. **零回归向后兼容**：当可绘制项不存在任何已启用祖先 `SortingGroup`（有效组深度 $k = 0$）时，排序路径退化为单元素路径，比较结果与既有 `World2dOrder` 在含 `ScenePlugin` 与仅含 `RenderPlugin` 的两类 `World` 中均 **100% 等价**。
3. **非目标边界**：
   - **Canvas 子树隔离**：`SortingGroup` 仅作用于世界空间 2D 渲染流，不改变 `UiCanvas` / `CanvasGroup` 子树的 UI 布局、裁剪、绘制与指针命中顺序。
   - **无离屏整组混合 RT**：`SortingGroup` 只建立画家顺序原子屏障，不为每个分组分配额外离屏渲染目标，半透明子精灵保持逐图元顺序混合与跨组单流合批能力。

### 1.2 模块职责切分（遵守 `scripts/check-arch.py` 护栏与离线锁文件约束）

当前主线 `crates/me-scene/src/format.rs`（`705` 行，`SCENE_SCHEMA_VERSION = 14`）、`transaction.rs`（`793` 行）、`crates/me-editor/src/scene_ops.rs`（`782` 行）已超 `600` 行软上限，`crates/me-render/src/extract.rs`（`568` 行）、`tilemap/pass.rs`（`543` 行）与 `crates/me-editor/src/inspector_2d_actions.rs`（`532` 行）接近软上限；且工作区 `Cargo.toml` 未引入 `smallvec`。实现时严禁新增第三方 crate 破坏 `--locked --offline` 构建，并按表 1-1 拆入独立子模块：

| Crate | 新增／修改模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- | --- |
| `me-ecs` | `crates/me-ecs/src/scene_hierarchy.rs` | `<= 60` 行 | 在 `SceneHierarchy` 上新增只读查询方法 `pub fn parent_of(&self, entity: Entity) -> Option<Entity>`，供渲染提取遍历父链复用。 |
| `me-render` | `crates/me-render/src/sorting_group.rs`（新）<br/>`crates/me-render/src/{lib.rs, extract.rs, sprite_pass.rs, tilemap.rs, tilemap/pass.rs, particle_2d_frame.rs}` | 新文件 `<= 220` 行 | 定义 `SortingGroup`、`World2dStepKind`、`World2dSortStep`、零外部依赖内联缓冲 `World2dSortPath` 与 `SortingGroupQueries`（`SystemParam`）；`me-gpu` 保持零 ECS 依赖。 |
| `me-scene` | `crates/me-scene/src/hierarchy.rs`<br/>`crates/me-scene/src/format/sorting_group.rs`（新）<br/>`crates/me-scene/src/format/legacy/v{N}.rs`（新）<br/>`crates/me-scene/src/sorting_group_transaction.rs`（新） | 新文件各 `<= 320` 行 | 补齐 `SortingGroup` 与 `Tilemap` 的 `HierarchyOrder`；按需捕获／恢复 `EntityRecord.sorting_group`（不扩充 `SceneRecordData` 元组）；冻结主线合入前第 `N` 版二进制归档（当前基线 `N = 14`）；实现增删改、重挂与兄弟调序单事务。 |
| `me-script` | `crates/me-script/src/host_api/sorting_group.rs`（新，或并入子模块）<br/>`crates/me-script/src/codegen.rs` | 新文件 `<= 240` 行 | 零 `serde_json` 暴露 `ctx.*` / `ME.*` 共 8 个读写宿主函数，经 `StagedScriptOps` 校验提交并同步生成 `@mengine/sdk` `.d.ts`。 |
| `me-editor` | `crates/me-editor/src/inspector_sorting_group.rs`（新）<br/>`crates/me-editor/src/hierarchy_reparent.rs`（新）<br/>`crates/me-editor/src/headless_sorting_group.rs`（新） | 新文件各 `<= 450` 行 | 承载菜单创建、Inspector 四字段与 `Order in Layer` 拖拽合并单事务、保持世界位姿重挂、整树后序删除及 `--verify-sprite-sorting-group` 后台入口。 |

### 1.3 `SortingGroup` 组件定义、默认值与层名三端规则

```rust
use me_ecs::{Component, LocalTransform, WorldTransform};

#[derive(
    Component, Clone, Debug, Eq, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SortingGroup {
    pub enabled: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub sort_at_root: bool,
}

impl Default for SortingGroup {
    fn default() -> Self {
        Self {
            enabled: true,
            sorting_layer: "Default".to_owned(),
            order_in_layer: 0,
            sort_at_root: false,
        }
    }
}
```

| 字段 | 类型 | 默认值 | 值域与持久化契约 | 运行时精确语义 |
| --- | --- | --- | --- | --- |
| `enabled` | `bool` | `true` | `true \| false`；缺省反序列化为 `true` | `true` 时生效并封装子树；`false` 时组件透明失效——不生成组排序步 `Step(G)`，忽略自身的 `sort_at_root`，且**不隐藏**自身或后代渲染器，后代直接向上穿透继承更外层有效 `SortingGroup` 或回退全局世界流。 |
| `sorting_layer` | `String` | `"Default"` | UTF-8 字符串；缺省反序列化为 `"Default"` | 100% 复用 `me_render::sorting_layer_rank(&str)`：`"Background" -> -100`、`"Default" -> 0`、`"Gameplay" -> 100`、`"Foreground" -> 200`、`"Overlay2D" -> 300`。严禁分叉维护第二套层名表。 |
| `order_in_layer` | `i32` | `0` | 全 `i32`（`i32::MIN..=i32::MAX`），归档与运行期严禁截断 | 同一 `sorting_layer` 内组排序步的升序次序：较小值先绘制（垫底），较大值后绘制（覆盖）。 |
| `sort_at_root` | `bool` | `false` | `true \| false`；缺省反序列化为 `false` | 对齐 Unity 6 `SortingGroup.sortAtRoot`，仅在 `enabled == true` 时生效。`false` 时作为外层有效父组内部的单个原子单元参与父组内排序；`true` 时截断全部严格外层祖先 `SortingGroup` 前缀，作为排序路径首元素 $G_1$ 直接参与根级世界排序。**不截断** `WorldTransform` 继承与 `SceneHierarchy::is_active` 激活判定。 |

**`sorting_layer` 三端统一处理规则（消除读写口径冲突）**：
1. **渲染提取端（`me-render::sorting_layer_rank`）**：对任意未知层名（含裸 `World` 单元测试直接构造的空串 `""`）统一回退至 `"Default"` 层秩 `0`，并沿用 `lighting_2d.rs` 进程级去重集合对每个未知名称仅输出 `1` 次 `tracing::warn!`。
2. **场景归档端（`me-scene::format::sorting_group`）**：`upgrade_scene` 与 `spawn_record` 对手写或外部 RON 中 `sorting_layer.trim().is_empty()` 的记录自动归一化为 `"Default"`；对非空未知层名**原样保留字符串值**（防止打开再保存意外抹除作者自定义层名）。
3. **事务与脚本写入端（`me-scene` / `me-script`）**：`AddSortingGroup`、`UpdateSortingGroup` 与 QuickJS `setSortingGroupLayer` 要求 `layer.trim()` 非空且 UTF-8 长度 `1..=64` 字节，越界时分别返回 `TxError::InvalidSortingGroupLayer` 或抛出 `RangeError`。

---

## 2. 全场景前序编号补齐与 `World2dSortPath` 字典序排序模型

### 2.1 `HierarchyOrder` 全覆盖与同帧同步刷新契约

核查 `crates/me-scene/src/hierarchy.rs` 现有实现存在三处缺口：① `HierarchyNodes` 仅查询 `(Has<SpriteRenderer>, Has<ParticleSystem2D>)`，导致纯容器 `SortingGroup` 与 `Tilemap` 缺失 `HierarchyOrder`；② 查询过滤限定 `With<LocalTransform>`，遗漏挂在 `Grid2D` 下未显式附加 `LocalTransform` 的 `Tilemap`；③ `TransactionLog` 执行事务后未立即刷新 `HierarchyOrder`。必须执行以下修正：

1. **扩展节点受控谓词与查询过滤（`crates/me-scene/src/hierarchy.rs`）**：
   - 将节点过滤由 `With<LocalTransform>` 扩展为 `Or<(With<LocalTransform>, With<Tilemap>)>`；
   - 将受控组件判定扩展为 `Has<SpriteRenderer> || Has<SortingGroup> || Has<Tilemap> || Has<ParticleSystem2D>`；
   - 在 `TopologyChanges` 中新增 `Added<SortingGroup>`、`Added<Tilemap>`，并在 `sync_hierarchy_order` 中同步监听 `RemovedComponents<SortingGroup>`、`RemovedComponents<Tilemap>`。
2. **全场景 DFS 前序两条核心不变量**：
   - **祖先先于后代**：若实体 $A$ 是实体 $B$ 的严格祖先，则 $\text{HierarchyOrder}(A) < \text{HierarchyOrder}(B)$；
   - **兄弟子树区间不交**：若同父兄弟 `sibling_sort_key(S_1) < sibling_sort_key(S_2)`，则对任意 $u \in \text{Subtree}(S_1), v \in \text{Subtree}(S_2)$ 恒有 $\text{HierarchyOrder}(u) < \text{HierarchyOrder}(v)$。
3. **事务与帧调度双路径同帧就绪**：
   - `TransactionLog::apply`、`undo_with_restored`、`redo` 及失败回滚 `reverse_ops` 完成 ECS 写入后，立即同步调用 `crate::hierarchy::update_hierarchy_order(world)` 与 `me_ecs::propagate_transforms(world)`；
   - `ScenePlugin` 在 `Stage::PostUpdate` 运行 `sync_hierarchy_order`（Bevy `Schedule::run` 在进入 `Stage::RenderExtract` 前自动冲刷延迟 `Commands`），保证编辑态、Play 态与独立 `me-player` 均在修改当帧按最新 `HierarchyOrder` 与 `WorldTransform` 提取绘制，零跨帧跳变。

### 2.2 单步键 `World2dSortStep`、内联路径 `World2dSortPath` 与 `World2dOrder` 兼容封装

> [!IMPORTANT]
> 在 `bevy_ecs 0.20` 中，`Entity::to_bits()` 低 32 位采用 `NonMaxU32` 反转编码（先创建实体的 `to_bits()` 反而更大），而 `entity.index_u32()` 按创建顺序递增。因此第 4 级决胜必须**原样保留既有 `world_sort_key`** 的 `order.map_or(entity.index_u32(), |i| i.0)` 规则：在安装 `ScenePlugin` 的正式场景中全部受控实体均具有唯一 `Some(HierarchyOrder(h))`，按场景树前序决胜；在未安装 `ScenePlugin` 的 `RenderPlugin` 裸单测中保持按实体创建序决胜，实现真正的零回归。

```rust
use crate::sprite_pass::{World2dDrawKind, World2dSortKey};
use me_ecs::Entity;
use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum World2dStepKind {
    Group,
    Tilemap,
    Sprite,
    Particle,
}

impl From<World2dDrawKind> for World2dStepKind {
    fn from(kind: World2dDrawKind) -> Self {
        match kind {
            World2dDrawKind::Tilemap => Self::Tilemap,
            World2dDrawKind::Sprite => Self::Sprite,
            World2dDrawKind::Particle => Self::Particle,
        }
    }
}

/// Six-level total-order step key:
/// (L1: layer_rank, L2: order_in_layer, L3: quantized_z, L4: hierarchy_or_index, L5: entity_bits, L6: step_kind).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct World2dSortStep {
    pub key: World2dSortKey,
    pub entity_bits: u64,
    pub step_kind: World2dStepKind,
}

/// Zero-external-dependency path buffer: inline up to 3 nested SortingGroups + 1 leaf (4 steps),
/// spilling to Vec only when active group nesting depth k >= 4.
#[derive(Clone, Debug)]
pub enum World2dSortPath {
    Inline { len: u8, steps: [World2dSortStep; 4] },
    Heap(Vec<World2dSortStep>),
}

impl World2dSortPath {
    pub fn as_slice(&self) -> &[World2dSortStep] {
        match self {
            Self::Inline { len, steps } => &steps[..usize::from(*len)],
            Self::Heap(steps) => steps.as_slice(),
        }
    }
    pub fn root_layer_rank(&self) -> i32 { self.as_slice()[0].key.0 }
    pub fn leaf(&self) -> World2dSortStep { *self.as_slice().last().expect("non-empty sort path") }
}

impl PartialEq for World2dSortPath {
    fn eq(&self, other: &Self) -> bool { self.as_slice() == other.as_slice() }
}
impl Eq for World2dSortPath {}
impl PartialOrd for World2dSortPath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}
impl Ord for World2dSortPath {
    fn cmp(&self, other: &Self) -> Ordering { self.as_slice().cmp(other.as_slice()) }
}
impl Hash for World2dSortPath {
    fn hash<H: Hasher>(&self, state: &mut H) { self.as_slice().hash(state); }
}
```

**`World2dOrder` 无损升级契约（`crates/me-render/src/sprite_pass.rs`）**：
- 保留公开字段 `pub key: World2dSortKey`（存放叶子局部键，兼容 `particle_2d_frame.rs` 等既有字段访问单测），内部持有 `path: World2dSortPath`，类型由 `Copy` 调整为 `Clone`（`frame_2d.rs` 中 `World2dDraw` 同步改为 `#[derive(Clone)]`），`Ord / PartialOrd / Eq / PartialEq / Hash` 统一委托给 `self.path`。
- 保留 `World2dOrder::new(key, entity, kind)` 生成单步路径 `[LeafStep]`；新增 `World2dOrder::with_path(key, path)` 与 `pub fn root_layer_rank(&self) -> i32`。

### 2.3 路径构造算法、防环终止与多分块连续提交不变量

对挂载在实体 $E_D$ 上的任意激活世界 2D 可绘制项 $D$，其完整排序路径为从外层到内层的有效组前缀加末尾叶子步：

$$\text{Path}(D) = \big[\text{Step}(G_1),\ \text{Step}(G_2),\ \dots,\ \text{Step}(G_k),\ \text{LeafStep}(D)\big] \quad (k \ge 0)$$

任意两项 $D_a, D_b$ 的画家先后顺序由切片字典序唯一决定：$D_a \prec D_b \iff \text{Path}(D_a).\text{as\_slice}() < \text{Path}(D_b).\text{as\_slice}()$。

1. **向上回溯采集算法（`SortingGroupQueries::build_path`）**：
   - **步骤 1（激活与叶节点有限性门控）**：对 `SpriteRenderer` 与 `Tilemap` 先校验 `SceneHierarchy::is_active(E_D)` 为 `true` 且叶节点变换与 `leaf_z.is_finite()` 为真，否则直接跳过提取；对 `ParticleSystem2D`，若 `E_D` 不在 `SceneHierarchy` 中（如仅构造模拟快照的裸单测），直接返回单步路径 `[LeafStep(D)]`。
   - **步骤 2（从 `curr = E_D` 自身起步向上遍历并防环）**：维护栈上访问集 `visited`（16 元素内联数组加溢出 `Vec`）与逆序组缓冲 `rev_groups`：
     - 若 `visited` 已包含 `curr`（防御损坏数据或测试手工注入的自环／互环），**立即 `break` 终止回溯**，绝不死循环或重复推入组步；否则记录 `curr`。
     - 若 `curr` 挂载 `SortingGroup` 且 **`group.enabled == true`**：
       1) 校验 `curr` 的 `WorldTransform` 矩阵及 `group_z = model.w_axis.z` 有限；若 `!group_z.is_finite()`，返回 `None` 并**跳过提取 $D$**（严禁将 `NaN / ±Inf` 量化为 `i32`）；
       2) 压入 `World2dSortStep { key: world_sort_key(&group.sorting_layer, group.order_in_layer, group_z, curr, group_h), entity_bits: curr.to_bits(), step_kind: World2dStepKind::Group }`；
       3) 若 **`group.sort_at_root == true`**，将 `curr` 锁定为有效组链首元素 $G_1$，**立即 `break` 停止继续向更外层父节点采集 `SortingGroup`**。
     - 若 `curr` 未挂载 `SortingGroup` 或 `group.enabled == false`：不生成组步，且忽略 `group.sort_at_root`。
     - 通过 `hierarchy.parent_of(curr)` 取得父实体继续迭代，无父实体时 `break`。
   - **步骤 3（反转合成）**：将 `rev_groups` 反转为 $[G_1, \dots, G_k]$，末尾追加 `LeafStep(D)` 产出 `World2dSortPath`。
2. **零前缀包含定理**：路径下标 $0\dots k-1$ 的 `step_kind` 恒为 `Group`，末尾下标 $k$ 的 `step_kind` 恒为 `Tilemap | Sprite | Particle`，故任意两条路径绝不可能互为严格前缀，必在有限步 $\le \min(k_a, k_b)$ 内严格决出先后。
3. **组根自身携带渲染器规则**：当实体 $G$ 同时携带启用态 `SortingGroup` 与 `SpriteRenderer`（或 `Tilemap` / `ParticleSystem2D`）时，其自身图元路径为 $[\dots, \text{Step}(G), \text{LeafStep}(D_G)]$，与子节点 $[\dots, \text{Step}(G), \text{LeafStep}(\text{Child})]$ 共享组前缀并在组内比较末尾局部步；若局部 `(layer_rank, order_in_layer, quantized_z)` 完全相同，因 DFS 前序 $\text{HierarchyOrder}(G) < \text{HierarchyOrder}(\text{Child})$，**父自身图元确定性先绘制垫底，子节点覆盖其上**。
4. **`Simple / Sliced / Tiled` 连续提交不变量**：排序以整个 `ExtractedSprite` 为原子单位；生成 `OrderedQuad` 时，九宫格（最多 9 块）与平铺网格的所有子分块按 `SpriteGeometry::build` 从上到下、从左到右顺序在该精灵槽位连续追加，严禁被其它精灵、瓦片或粒子穿插打断。

### 2.4 全分支排序真值推导表（T1–T6）

记单步为 `S(r, o, z_q, h, E, K)`（`K ∈ {Grp, Map, Spr, Ptc}`；`#1 -> #N` 表示从底到前提交次序）：

#### 表 T1：组对外次序与跨层封装真值表（全部 `world_z = 0.0`）

| 实体 | 父节点 | `h` | 组件配置 | 有效 `World2dSortPath` | 提交次序与封装判定 |
| --- | :---: | :---: | --- | --- | --- |
| `E1 (WorldBg)` | Root | `0` | `Sprite("Background", 0)` | `[S(-100,0,0,0,E1,Spr)]` | **#1**（全局背景垫底） |
| `E2 (GpBackRef)` | Root | `1` | `Sprite("Gameplay", -1)` | `[S(100,-1,0,1,E2,Spr)]` | **#2**（排在组 `E3` 之前） |
| `E3 (HeroGroup)` | Root | `2` | `SortingGroup(true, "Gameplay", 0, root=false)` | *容器节点，提供前缀 `S(100,0,0,2,E3,Grp)`* | 锁定对外原子槽位 `(100, 0)` |
| `E4 (HeroCape)` | `E3` | `3` | `Sprite("Overlay2D", 999)` | `[S(100,0,0,2,E3,Grp), S(300,999,0,3,E4,Spr)]` | **#5**（组内最前，但被锁在 `E7` 之下，不泄漏至全局顶层） |
| `E5 (HeroShadow)` | `E3` | `4` | `Sprite("Background", -999)` | `[S(100,0,0,2,E3,Grp), S(-100,-999,0,4,E5,Spr)]` | **#3**（组内最底，但高于 `E2`，不跌落至全局背景） |
| `E6 (HeroBody)` | `E3` | `5` | `Sprite("Default", 10)` | `[S(100,0,0,2,E3,Grp), S(0,10,0,5,E6,Spr)]` | **#4**（组内居中：`E5 -> E6 -> E4`） |
| `E7 (GpFrontRef)` | Root | `6` | `Sprite("Gameplay", 1)` | `[S(100,1,0,6,E7,Spr)]` | **#6**（整块覆盖 `HeroGroup` 全树） |
| `E8 (WorldFg)` | Root | `7` | `Sprite("Foreground", -500)` | `[S(200,-500,0,7,E8,Spr)]` | **#7**（全局最前） |

#### 表 T2：三层嵌套局部封装（`sort_at_root = false`）与根级逃逸（`sort_at_root = true`）真值表

| 实体 | 父节点 | `h` | 组件配置（`z = 0.0`） | 分支 A：`E4.sort_at_root = false` | 分支 B：`E4.sort_at_root = true` |
| --- | :---: | :---: | --- | --- | --- |
| `E1 (GlobalBg)` | Root | `0` | `Sprite("Background", 0)` | `[S(-100,0,0,0,E1,Spr)]` $\to$ **#1** | `[S(-100,0,0,0,E1,Spr)]` $\to$ **#1** |
| `E2 (OuterGroup)` | Root | `1` | `SortingGroup(true, "Gameplay", 0, false)` | 前缀 `G2 = S(100,0,0,1,E2,Grp)` | 前缀 `G2 = S(100,0,0,1,E2,Grp)` |
| `E3 (OuterBody)` | `E2` | `2` | `Sprite("Default", 0)` | `[G2, S(0,0,0,2,E3,Spr)]` $\to$ **#2** | `[G2, S(0,0,0,2,E3,Spr)]` $\to$ **#2** |
| `E4 (WeaponGroup)` | `E2` | `3` | `SortingGroup(true, "Foreground", 10, X)` | `G4 = S(200,10,0,3,E4,Grp)`（嵌于 `G2` 内） | `G4 = S(200,10,0,3,E4,Grp)`（**截断 `G2` 成为链首**） |
| `E5 (WeaponBlade)` | `E4` | `4` | `Sprite("Background", 0)` | `[G2, G4, S(-100,0,0,4,E5,Spr)]` $\to$ **#3** | `[G4, S(-100,0,0,4,E5,Spr)]` $\to$ **#5** |
| `E6 (GemSubGroup)` | `E4` | `5` | `SortingGroup(true, "Default", -5, false)` | `G6 = S(0,-5,0,5,E6,Grp)`（嵌于 `G4` 内） | `G6 = S(0,-5,0,5,E6,Grp)`（随 `G4` 同步提升） |
| `E7 (GemSpark)` | `E6` | `6` | `Sprite("Overlay2D", 0)` | `[G2, G4, G6, S(300,0,0,6,E7,Spr)]` $\to$ **#4** | `[G4, G6, S(300,0,0,6,E7,Spr)]` $\to$ **#6** |
| `E8 (OuterCloak)` | `E2` | `7` | `Sprite("Overlay2D", 0)` | `[G2, S(300,0,0,7,E8,Spr)]` $\to$ **#5**（盖住武器组） | `[G2, S(300,0,0,7,E8,Spr)]` $\to$ **#3** |
| `E9 (GlobalFgRef)` | Root | `8` | `Sprite("Foreground", 0)` | `[S(200,0,0,8,E9,Spr)]` $\to$ **#6**（盖住整个 `E2`） | `[S(200,0,0,8,E9,Spr)]` $\to$ **#4**（被逃逸 `G4(200,10)` 覆盖） |

#### 表 T3–T6：禁用穿透、失活隐藏、父自身分块、六级同分决胜与防环边界汇总

| 分支编号 | 场景与输入条件 | 精确路径与输出序列 | 确定性规则结论 |
| --- | --- | --- | --- |
| **T3-A/B**（禁用穿透） | `Outer(Gp,0) -> { Mid(Def,0), Inner(Bg,-50, root=true) -> Leaf(Fg,0) }` 与根 `BgRef(Bg,0)`；将 `Inner.enabled` 由 `true` 切为 `false` | `true`：`Leaf -> BgRef -> Mid`；<br/>`false`：**忽略 `Inner` 及 `root=true`**，`Leaf` 继承 `Outer(Gp,0)`，翻转为 `BgRef -> Mid -> Leaf` | `enabled=false` 仅解除本层组边界，后代保持可见并向上穿透 |
| **T3-C/D**（失活与非有限 Z） | `Inner` 设 `SceneActive(false)`，或 `Inner.z = NaN` / `Leaf.z = +Inf` | `Leaf` 直接跳过提取，仅输出 `BgRef -> Mid` | `sort_at_root` 不豁免 `SceneActive(false)`；非有限 Z 强制剔除 |
| **T4-A/B**（父自身渲染器＋分块） | `PanelGroup(h=10, Grp(Gp,0) + Sliced 9块(Def, P_ord))` 下挂 `Icon(h=11, Simple(Def,0))`、`Ribbon(h=12, Tiled 4块(Def,0))` | `P_ord=0`：`Quad[0..9]`(父9块) $\to$ `Quad[9]`(`Icon`) $\to$ `Quad[10..14]`(`Ribbon` 4块)；<br/>`P_ord=5`：`Icon -> Ribbon -> 父9块` | 同分时父 `h=10 < 11` 垫底；`Sliced/Tiled` 分块连续不中断 |
| **T5-L1..L3**（层秩／层内序／量化Z） | `D1("Background",999,z=9)`、`D2("UnknownFoo",-1,z=0)`、`D3("Default",0,z=-5)`、`D4("Gameplay",10,z=-0.0001)`、`D5("Gameplay",10,z=-0.00004)` | `D1(-100,..) -> D2(0,-1,..) -> D3(0,0,-50000,..) -> D4(100,10,-1,..) -> D5(100,10,0,..)` | 未知层名回退 `0` 单次告警；`z` 按 `(z*10000.0).round() as i32` 量化（`±0.00004` 同入 `0` 桶） |
| **T5-L4..L6**（前序／实体／组件类） | 同 `(100,10,z_q=0)`：`D5(Spr, h=20)`、`D6(Tilemap, h=21)`；同实体 `E_same(h=30)` 同时挂 `Tilemap`、`Sprite`、`Particle2D` | `D5(h=20) -> D6(h=21) -> E_same:Map -> E_same:Spr -> E_same:Ptc` | 不同实体由 `HierarchyOrder`（裸 `World` 回退 `index_u32()` + `entity_bits`）决胜；同实体按 `Tilemap < Sprite < Particle` 决胜 |
| **T6-A..D**（$k=0$ 与互环防护） | 全链无组或全禁用组；或损坏数据 `E1.parent=E2, E2.parent=E1` | 无有效组时 $k=0$ 单步键 100% 等价旧实现；运行期互环由 `is_active==false` 剔除，单测直调构造器由 `visited` 在 $O(\text{唯一祖先})$ 步内 `break` | 零回归、零死循环、零重复组步膨胀 |

---

## 3. 散图与 `SpriteAtlas` 交错合批、`WorldStream` 混排及光照／调试一致性

### 3.1 画家顺序绝对优先铁律与 `BindlessTextureTable` 同页合批规则

1. **严禁跨序合批红线**：`me-render` 与 `me-gpu` 严格按 `World2dSortPath` 升序提交实例，**严禁**为了减少批次而跨越不同 `World2dSortPath` 将后序 `SpriteAtlas` 页、原始散图或混合态图元提前合并。
2. **Bindless 同绑定页跨源自动合批（`Atlas -> Raw -> Atlas` 单批次）**：
   - `Frame2d` 以 `BindlessTextureTable::new(&gpu, 128)` 管理全局 2D 纹理（槽 `0` 固定为 `1×1` 纯白回退纹理，每页可容纳 $P = S - 1 = 127$ 张业务纹理，原始散图与 `SpriteAtlas` 页纹理同为 `u16` 纹理句柄 $t \ge 1$）：
     $$\text{binding\_page}(t) = \begin{cases} 0, & t = 0 \lor t \ge N_{\text{tex}} \\ \lfloor (t - 1) / (S - 1) \rfloor, & S > 1 \land 1 \le t < N_{\text{tex}} \\ t, & S = 1 \land 1 \le t < N_{\text{tex}} \end{cases}$$
   - `ordered_quad/stream.rs` 仅在相邻实例的 `textures.binding_page(t)` 变化时切分 `runs`（采样过滤、`uv_clamp` 与页内槽号 `batch_slot(t)` 均编码于 128 字节 `QuadInstance` 中）。因此当组内或组间发生 `SpriteAtlas(page 0) -> StandaloneBadge.png(原始散图) -> SpriteAtlas(page 0)` 高频交错且同属 `binding_page == 0` 时，全部实例写入同一缓冲并发出 **`1` 次 `draw(0..4, 0..N)`（`world.batches == 1`）**。
3. **跨绑定页保序切分与非 Bindless 回退**：
   - 当交错跨越绑定页（如 `page 0 -> page 1 -> page 0`）时，实例按原序保留在同一顶点缓冲中，切分为最少连续页段 `[(0, 0..a), (1, a..b), (0, b..c)]`，精确产生 **`batches = 3`**；
   - 在 `slots_per_page == 1` 的降级硬件上按物理纹理槽变化切批，画家覆盖顺序与输出 RGBA 与 Bindless 硬件 **100% 一致**。

### 3.2 `WorldStream` 多源混排与 `TileBlock` 缓存零重传契约

```mermaid
flowchart LR
    A["RenderExtract 有序流<br/>sprites / tilemaps / external<br/>(按 World2dSortPath 升序)"] --> B{"存在可见 Tilemap<br/>或非空粒子/外部流?"}
    B -- "否 (纯 Sprite 快路径)" --> C["build_sprite_quads -> render_lit_with_trace<br/>同绑定页全部 SortingGroup 单批提交 (batches = 1)"]
    B -- "是 (WorldStream 混排路径)" --> D["TilemapCache::prepare<br/>partition_point(sprite_order < item_order)<br/>保序切分前序 Sprite Stream"]
    D --> E["生成最少连续 WorldBatch:<br/>Stream(Alpha) | TileBlock(ChunkKey) | External"]
    E --> F["render_stream_lit_with_trace<br/>相邻同 Alpha Stream 自动串联;<br/>遇 TileBlock 或 Additive 精确切批"]
```

- **混排批次规律（同属 Bindless `page 0`）**：
  - `Sprites_A -> Particle(Alpha) -> Sprites_B`：相邻 `Stream(Alpha)` 由 `draws.next_if` 自动串联，`world.batches = 1`；
  - `Sprites_A -> Particle(Additive) -> Sprites_B`：管线按 `Alpha -> Additive -> Alpha` 切换，`world.batches = 3`；
  - `Sprites_A -> Tilemap(K 个可见静态块) -> Sprites_B`：前后精灵各 1 批，中间复用持久 GPU `OrderedQuadBuffer` 绘制 `K` 块，`world.batches = 2 + K`、`tilemap.batches = K`、`sprite_stats().batches = 2`。
- **`TileBlock` 静态缓存零重传保证**：`ChunkKey { scene, layer, coord, revision }` 与几何重建条件完全独立于 `SortingGroup` 属性。修改父／外层 `SortingGroup` 的任意字段或在组内外重挂精灵时，`CachedBlock.buffer` 直接原位复用，稳态帧恒满足 **`stats.tilemap.uploaded_chunks == 0`**。

### 3.3 图集缺页回退、`Light2D` 根组层秩继承与 Frame Debugger 追踪一致性

1. **图集缺页回退（`SourceFallback`）零差异**：当图集索引或 `.mcook` 页缺失／损坏时，`SpriteAssets::resolve_with_sampling` 输出 1 次去重 `tracing::warn!` 并回退加载源 PNG。回退前后 `World2dSortPath` 展开次序完全不变；同处 Bindless `page 0` 时 `batches` 零退化；纯色采样点 RGBA 零误差。
2. **`Light2D` 有效受光层秩继承**：对齐 Unity URP 2D 规则，启用态 `LightMode2D::Lit` 可绘制项 $D$ 采样 `LightMap2D` 所用的层秩统一取 **`order.root_layer_rank()`**（即 $\text{Path}(D)[0].\text{key}.0$）。无有效组（含禁用组穿透）时等于自身 `sorting_layer`；处于有效组内时继承根组 $G_1$（若内层子组开启 `sort_at_root = true` 则为该逃逸子组）的排序层，使整棵角色子树受同一世界层光源与硬阴影照射，且 `with_light_slice` 实例属性不打断同页单批次合批。
3. **Frame Debugger 事件源保真**：`OrderedQuadSource` 的 `entity_bits` 始终记录**实际发出 Quad 的叶子渲染器实体**（绝不覆写为空容器 `SortingGroup` 实体），`sprite_guid` 与 `sprite_slice_id` 在图集命中、原始散图与缺页回退三种状态下 100% 逐字段相等。

---

## 4. 场景归档兼容、重挂调序单事务撤销与双端运行期契约

### 4.1 场景持久化与历史归档 100% 兼容规则

1. **`EntityRecord` 按需挂载与零污染落盘**：
   - 在 `crates/me-scene/src/format.rs` 的 `EntityRecord` 末尾新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub sorting_group: Option<SerializedSortingGroup>`（`pub use me_render::SortingGroup as SerializedSortingGroup`）。
   - 规避 Bevy `QueryData` 元组上限：`snapshot_record` 严禁扩充 `SceneRecordData`，统一调用 `sorting_group::capture(world, e)` 按需读取 `world.get::<SortingGroup>(e).cloned()`。
   - 未挂载 `SortingGroup` 的实体在 `.mscene.ron` 与 `.prefab.ron` 中完全省略该字段；`PrefabAsset`、`capture_scene_snapshot` 与 `SceneSubtree` 自动同步支持嵌套 `SortingGroup` 的预制体实例化与复制粘贴。
2. **版本单调递增与全量历史解码矩阵**：
   - 设本功能合入主线前 `SCENE_SCHEMA_VERSION` 为 `N`（当前主线 `N = 14`，`MSCENE14`）：合入时在 `crates/me-scene/src/format/legacy/v{N}.rs` 冻结第 `N` 版 `rkyv` 解码器（映射 `sorting_group: None`），并将 `SCENE_SCHEMA_VERSION` 升至 `N + 1`（如 `15`）、`SCENE_BIN_MAGIC` 升至 `b"MSCENE15"`。
   - 历史 `.mscene.ron`（`v2..=v{N}`）、历史二进制归档（`MSCENE03..MSCENE{N}`）及只读 3D `.mscene` 加载后均解码为 `sorting_group: None`，**只读打开或进入 Play 严禁改写磁盘文件，严禁将 `EditorState.scene_dirty` 置为 `true`**；显式保存时保留原 `.mscene.ron.meta` 侧车文件与 `AssetGuid` 逐字节不变。

### 4.2 `TransactionLog` 原语扩展与五类单事务撤销契约

在 `crates/me-scene/src/sorting_group_transaction.rs` 与 `transaction.rs` 中新增事务原语，并在 `CommittedTransaction::rebind` 与 `InverseOp::rebind` 中全量接入跨删恢复／跨 `Play -> Stop` 句柄重绑（`remapped: &HashMap<u64, Entity>`）：
- **`SceneOp` 新增变体**：`AddSortingGroup { entity_bits, group }`、`UpdateSortingGroup { entity_bits, group }`、`RemoveSortingGroup { entity_bits }`、`ReparentEntity { entity_bits, new_parent_bits, new_sibling_index, new_local }`、`ReorderSibling { entity_bits, new_sibling_index }`。
- **`InverseOp` 新增变体**：`RestoreSortingGroup(Entity, Option<SortingGroup>)`、`RestoreHierarchyPlacement { entity, old_parent, old_local, peer_siblings: Vec<(Entity, u32)> }`。
- **`TxError` 新增变体**：`DuplicateSortingGroup { entity_bits }`、`MissingSortingGroup { entity_bits }`、`InvalidSortingGroupLayer { entity_bits }`。

| 编辑动作 | 正向单事务与预检规则 | 当帧生效与单步 `Ctrl+Z / Ctrl+Y` 保证 |
| --- | --- | --- |
| **1. 重挂进组／出组／跨组**（`ReparentEntity`） | `dry_run` 与 `apply` 一致拒绝自挂载与祖先挂载后代环路（`TxError::InvalidParent`）；读取当前世界变换 $(T_c, R_c, S_c)$ 与新父世界变换 $(T_p, R_p, S_p)$（根级取单位变换），闭式换算保持世界位姿：$R_{\text{new}}=\text{normalize}(R_p^{-1}R_c)$，$S_{\text{new}}[k]=S_c[k]/S_p[k]$（$|S_p[k]|<10^{-6}$ 保留旧局部缩放且位移置 `0`），$T_{\text{new}}=R_p^{-1}\text{safe\_div}(T_c-T_p,S_p)$；重排新旧父下连续 `SiblingIndex(0..len)`。 | 拖入／移出当帧立即归入新排序路径且屏幕世界坐标零偏移；`undo_len + 1`；1 次 `Ctrl+Z` 同时还原 `ParentEntity`、全部受波及兄弟 `SiblingIndex`、`LocalTransform` 与 `HierarchyOrder`。 |
| **2. 同父兄弟调序**（`ReorderSibling`） | 仅在同一 `ParentEntity`（或根级）下重排连续 `SiblingIndex(0..len)`；**严禁改写 `ParentEntity` 与 `LocalTransform`**（位级零位姿漂移）；槽位未变返回 `NOOP_TRANSACTION_ID`。 | 同分精灵或同分纯容器 `SortingGroup` 在调序当帧立即翻转覆盖关系；1 次 `Ctrl+Z` 当帧精确翻转回原序。 |
| **3. 挂载与移除组件**（`Add / RemoveSortingGroup`） | 提供 `Component > Rendering 2D > Sorting Group`、`GameObject > 2D Object > Sorting Group` 与 Inspector `Add Component` 入口；**严禁在挂载 `SortingGroup` 时自动插入 `RectTransform` 或切换 `RectTool`**（支持空 `LocalTransform` 容器或与 `SpriteRenderer` 共存）。 | 挂载当帧收拢子树成组；移除当帧保留父子层级并将后代解散回外层排序；1 次 `Ctrl+Z` 当帧恢复原四字段并重新成组。 |
| **4. 属性编辑与拖拽合并**（`UpdateSortingGroup`） | `Enabled`、`Sorting Layer`、`Order in Layer`（`i32` 饱和步进／输入）与 `Sort At Root` 离散修改各提交 1 条事务；连续拖拽 `Order in Layer` 标签时实时写 `World` 预览，`PointerUp`（若终值 $\ne$ 初值）先写回 `drag_before` 再提交 **1 条**事务，`Esc`／失焦／进 Play 立即回退 `drag_before` 且撤销栈 `+0`。 | 连续滑过任意多个整数松开后 `undo_len` 仅 `+1`，1 次 `Ctrl+Z` 直回按下前初值；`Esc` 取消不标脏、不清空 `redo_stack`。 |
| **5. 整组子树删除与恢复**（`Despawn` / `RemovedEntity`） | `EditorState::delete_selected` 按 `scene_preorder` 收集选中根及全部后代并反转为**后序序列（叶在前、根在后）**，封装进**同一条** `TransactionBatch("delete_entity")` 执行 `Despawn`。 | 删除当帧整棵组子树彻底销毁（零悬空孤儿精灵残留）；1 次 `Ctrl+Z` 按先序回放 `RespawnRemoved`，经 `RemovedEntity::rebind` 重连全部子孙与嵌套组，画面逐像素还原。 |

### 4.3 Editor `Play / Pause / Step / Stop` 与零 `serde_json` 脚本宿主接口

1. **`Play / Pause / Step / Stop` 闭环**：
   - `Enter Play`：先中止未释放的 `Order in Layer` 拖拽预览，通过 `capture_scene_document` 将 `EntityRecord.sorting_group` 与层级序完整存入 `edit_snapshot`（不在 `PlayModeRuntimeBackup` 中重复备份），暂存编辑态 `TransactionLog` 与 `pre_play_dirty`。
   - `Play / Step`：脚本或动画修改 `SortingGroup` 字段、动态生成／销毁／重挂子节点后，均在本帧 `Stage::PostUpdate` 刷新 `HierarchyOrder` 与 `WorldTransform`，当帧 `RenderExtract` 立即出图。
   - `Stop`：销毁运行期 `QuickJsVm` 后调用 `restore_scene_snapshot` 清除全部运行期动态实体与修改，调用 `edit_transactions.rebind_scene_entities(&id_map)` 重绑编辑态撤销栈句柄，恢复 `scene_dirty = pre_play_dirty` 并执行 `tick_edit_only()` 当帧还原编辑态画面。
2. **QuickJS 宿主接口（`ctx.*` 与 `ME.*` 同步暴露，零 `serde_json`）**：
   - 读取接口（目标为 `null`、已销毁或未挂 `SortingGroup` 返回 `null`；若当前回调 `StagedScriptOps` 有未提交写入则返回最新暂存值）：
     - `getSortingGroupEnabled(target?: EntityHandle | null): boolean | null`
     - `getSortingGroupLayer(target?: EntityHandle | null): string | null`
     - `getSortingGroupOrder(target?: EntityHandle | null): number | null`
     - `getSortingGroupSortAtRoot(target?: EntityHandle | null): boolean | null`
   - 写入接口（`ctx` 上支持 `(value)` 自身快捷重载与 `(target, value)` 二元重载；`ME` 上显式传 `(target, value)`）：
     - `setSortingGroupEnabled(target, enabled: boolean): void`（非布尔抛 `TypeError`）
     - `setSortingGroupLayer(target, layer: string): void`（非字符串抛 `TypeError`；`trim()` 为空或 `> 64` UTF-8 字节抛 `RangeError`）
     - `setSortingGroupOrder(target, order: number): void`（非数值抛 `TypeError`；`NaN / ±Inf` 抛 `RangeError`；向零截断钳制至 `i32`）
     - `setSortingGroupSortAtRoot(target, sortAtRoot: boolean): void`（非布尔抛 `TypeError`）
   - **缺失容错与异常回滚**：提交时刻目标已销毁或未挂 `SortingGroup` 静默跳过（严禁隐式自动挂载组件）；若同一回调后续抛出未捕获异常、超时或 OOM，**整批丢弃该回调的 `StagedScriptOps`**，仅将该 `ScriptSlot` 标为 `Faulted`，同实体其余健康脚本槽照常生效。

---

## 5. 原创确定性验收夹具（`assets/sprite-sorting-group/`）与双端七场景真值表

### 5.1 夹具资产清单、零误差色板与双分辨率整数像素映射

全部夹具由引擎内确定性纯色几何生成，固定 128 位 `AssetGuid` 前缀为 `[83, 71, 50, 68, 174, 91, 74, 129, 150, 42, 199, 18, 88, 204, 0, <id>]`，全部资产配对 `schema_version: 2` `.meta` 侧车并通过 `npm run check:asset-meta`：

1. **核心纹理、图集、瓦片与脚本资产**：
   - `Textures/Atlas/AtlasSprites.png`（`<id>=1`，`128×64`，`Multiple`，`Nearest`，`PPU=16.0`，`srgb=true`）：收录入 `GroupAtlas.spriteatlas.ron`（`<id>=3`，单页 `page 0`），含 6 个纯色切片（全取 `{0, 255}` 零舍入通道值；严禁使用留给 `MISSING_SPRITE` 的洋红 `[255,0,255]`）：
     - `#1 "Red"` `(0,0,32,32)` `[255,0,0,255]` · `#2 "Green"` `(32,0,32,32)` `[0,255,0,255]` · `#3 "Blue"` `(64,0,32,32)` `[0,0,255,255]` · `#4 "Yellow"` `(96,0,32,32)` `[255,255,0,255]` · `#5 "WhitePanel"` `(0,32,32,32, border=4)` `[255,255,255,255]` · `#6 "SlateTile"` `(32,32,16,16)` `[255,255,255,255]`。
   - `Textures/Standalone/StandaloneBadge.png`（`<id>=2`，`32×32`，`Single`，`Nearest`，`PPU=16.0`）：独立子目录纯青色 `[0,255,255,255]` 原始散图，**不加入任何 `SpriteAtlas`**（配 `color=(0,1,0,1)` 时可零误差乘算为散图纯绿 `[0,255,0,255]`）。
   - `Tiles/FloorSlate.tile.ron`（`<id>=4`）：引用 `AtlasSprites#6` 的 `1×1` 纯白瓦片；`Scripts/SortingGroupPlayRepro.js`（`<id>=5`）：Play 模式动态调序与异常槽回滚脚本。
   - 场景文件 `scenes/`：`S1_CrossLayer`（`<id>=11`）、`S2_NestedLocal`（`12`）、`S2_NestedRootEscape`（`13`）、`S3_InterleaveSprites`（`14`）、`S3_WorldStreamTilemap`（`15`）、`S4_DisabledGroup`（`16`）、`S5_ReparentTieBreak`（`17`）、`S6_PlayStop`（`18`）。
2. **正交主相机与双分辨率（`1280×720` / `1024×768`）整数像素坐标表**：
   全部场景共用正交主相机 `translation=(0, 0, 10)`、`orthographic_size = 3.0`（可视高 `6.0` 单位）、纯黑清屏 `[0,0,0,255]`。在 `1280×720` 下 $1\text{ unit} = 120\text{ px}$，$p=(640+120x,\ 360-120y)$；在 `1024×768` 下 $1\text{ unit} = 128\text{ px}$，$p=(512+128x,\ 384-128y)$，全部采样点均为精确整数像素且距最近边缘 $\ge 15\text{ px}$：

| 采样点 | 世界坐标 `(x, y)` | `1280×720` `(px, py)` | `1024×768` `(px, py)` | 几何用途 |
| --- | :---: | :---: | :---: | --- |
| `P_bg` / `P_left` / `P_right` | `(-2.5, 0)` / `(-1.5, 0)` / `(+1.5, 0)` | `(340,360)` / `(460,360)` / `(820,360)` | `(192,384)` / `(320,384)` / `(704,384)` | 清屏纯黑基准 / 左右外侧单层露出验证 |
| `P_step1` / `P_step2` / `P_step3` | `(-1.0, 0)` / `(-0.5, 0)` / `(+0.5, 0)` | `(520,360)` / `(580,360)` / `(700,360)` | `(384,384)` / `(448,384)` / `(576,384)` | 阶梯双层与三层交叠区中心 |
| **`P_center`** | **`(0.0, 0.0)`** | **`(640, 360)`** | **`(512, 384)`** | **全精灵中心公共靶心** |
| `P_root_escape` / `P_group_tie` | `(+0.5, +0.75)` / `(0.0, +1.5)` | `(700, 270)` / `(640, 180)` | `(576, 288)` / `(512, 192)` | 场景 2 逃逸＋父位移继承点 / 场景 5 同分容器组决胜点 |
| `P_i1..P_i4` | `(-1.375 / -1.125 / -0.875 / -0.625, 0)` | `(475 / 505 / 535 / 565, 360)` | `(336 / 368 / 400 / 432, 384)` | 场景 3A 五层散图与图集交错阶梯采样点 |
| `P_tm_L / M / C` | `(-1.25 / -0.75 / 0.0, +0.25)` | `(490 / 550 / 640, 330)` | `(352 / 416 / 512, 352)` | 场景 3B `Sprite -> TileBlock -> Sprite` 行中心采样点 |

### 5.2 双端七大验收场景完整像素与合批真值表

以下全部采样点在 `me-editor --nographics` 与 `me-player --headless-capture`（`1280×720` 与 `1024×768`）双端均执行 **`RGBA` 零误差断言（`max_abs_diff == 0`）**；批次数以默认 Bindless `page 0`（`slots_per_page = 128`）为准：

| 场景编号与夹具 | 场景拓扑与输入操作 | 必过像素真值（RGB，Alpha 恒为 `255`） | 合批、状态与一致性必过真值 |
| --- | --- | --- | --- |
| **S1 跨层封装**<br/>`S1_CrossLayer` | 根 `BgProp`（`(-0.75,0)`, 蓝, `Background:99`）· 根 `HeroGroup(Gameplay:0)` 含 `Cloak`（`(-0.25,0)`, 红, `Background:-50`）与 `Armor`（`(+0.25,0)`, 绿, `Foreground:50`）· 根 `FgObstruction`（`(+0.75,0)`, 黄, `Gameplay:1`） | `P_bg=[0,0,0]` · `P_left=[0,0,255]` · **`P_step1=[255,0,0]`**（组内 `Bg:-50` 高于组外 `Bg:99`）· **`P_step2=[0,255,0]`**（组内保持 `Bg<Fg`）· **`P_center=[255,255,0]`**（组内 `Fg:50` 不越过组外 `Gp:1`）· `P_step3=P_right=[255,255,0]` | 展开序 `蓝->红->绿->黄`；`world: { quads: 4, batches: 1 }`，`tilemap.batches == 0` |
| **S2 多层嵌套与 `sort_at_root`**<br/>`S2_NestedLocal` (2A)<br/>`S2_NestedRootEscape` (2B) | `HeroGroup(Gameplay:0, Y=+0.5)` 下含：`Body`（世界 `(-0.75,0)`, 蓝, `order=0`）、`WeaponGroup(Gameplay:1, sort_at_root=X)`［含 `Hilt`(`(-0.25,0)`, 红, `10`) 与 `Gem`(`(+0.25,0)`, 黄, `20`)］、`FrontHand`（`(+0.75,0)`, 绿, `order=2`）；根兄弟 `ExtSiblingGuard`（`(+0.75,+0.75)`, `1×1` 白, `Gameplay:0`） | • **2A (`X=false`)**：`P_step1=[255,0,0]` · `P_step2=[255,255,0]` · **`P_center=[0,255,0]`**（绿手盖黄宝石）· **`P_root_escape=[255,255,255]`**（外部白块盖组）<br/>• **2B (`X=true`)**：**`P_center=[255,255,0]`**（武器跃至根 `Gp:1` 反超绿手）· **`P_root_escape=[255,255,0]`**（反超外部白块且保留父 `+0.5` 世界 Y 位移） | 2A 与 2B 均为 `world: { quads: 5, batches: 1 }`；双端整图 `max_abs_diff == 0` |
| **S3A 散图×图集交错＋缺页回退＋跨页切批**<br/>`S3_InterleaveSprites` | `SquadAlphaGroup(Gp:0)` 内 `#1 Atlas蓝(o=0) -> #2 Raw青(o=1) -> #3 Atlas红(o=2)` $\to$ 根 `#4 Raw乘色绿(Gp:1)` $\to$ `SquadBetaGroup(Gp:2)` 内 `#5 Atlas黄(o=-99)`。<br/>• 第 1 轮：正常烘焙命中；<br/>• 第 2 轮：在临时副本删除图集页 `.mcook` 触发 `SourceFallback`；<br/>• 附加子项：128 纹理跨 `page 0 -> page 1 -> page 0` | 两轮完全相同：`P_i1=[0,0,255]` · `P_i2=[0,255,255]` · `P_i3=[255,0,0]` · `P_i4=[0,255,0]` · **`P_center=[255,255,0]`**；第 1 轮与第 2 轮整图 `max_abs_diff == 0`；跨页子项中心像素 `[255,0,0]` | 第 1、2 轮均恒为 **`world: { quads: 5, batches: 1 }`**，Frame Debugger 5 段 `QuadSourceSpan` 的叶子 `entity_bits / sprite_guid / slice_id` 零差异；跨页子项精确 `batches == 3` |
| **S3B `WorldStream` 混排**<br/>`S3_WorldStreamTilemap` | `SquadAlphaGroup(Gp:0)` 内：`#1 AlphaBackRaw`（散图青, `o=-1`）$\to$ `GroupGrid -> #2 ArenaTilemap`（4 格白瓦片, `o=0`）$\to$ `#3 AlphaFrontAtlas`（图集红, `o=+1`） | `P_tm_L=[0,255,255]`（青）· **`P_tm_M=[255,255,255]`**（瓦片白盖散图青）· **`P_tm_C=[255,0,0]`**（图集红盖瓦片白） | `world: { quads: 6, batches: 3 }`，`tilemap: { quads: 4, batches: 1 }`；第 2 帧及改组 `order_in_layer` 后 **`tilemap.uploaded_chunks == 0`** |
| **S4 禁用穿透**<br/>`S4_DisabledGroup`（及 S1 实时置 `false`） | 将 `S1` 中 `HeroGroup.enabled` 置为 `false`（子精灵保持激活） | `P_left=[0,0,255]` · **`P_step1=[0,0,255]`**（由红翻蓝：`Cloak` 退回 `BgProp` 之下）· **`P_center=P_step3=[0,255,0]`**（由黄翻绿：`Armor` 跃至 `FgObstruction` 之上）· `P_right=[255,255,0]` | 展开序翻转为 `红->蓝->黄->绿`；`world: { quads: 4, batches: 1 }`；Editor 实时禁用图与 Player `S4` 图 `max_abs_diff == 0` |
| **S5 重挂与双同分决胜**<br/>`S5_ReparentTieBreak` | • `5-0` 初态：`HeroGroup(Bg:0, X=+1.0)` 含同分 `(Gp:5)` 的 `TwinA(红, h=1)` 与 `TwinB(绿, h=2)`；根同分 `(Gp:0)` 纯容器组 `MidA(蓝)` 与 `MidB(黄)`；根散图 `LooseRaw(青, Gp:1)` 在世界 `(0,0)`。<br/>• `5-1`：`ReparentEntity` 将 `LooseRaw` 挂入 `HeroGroup`（换算 `new_local=(-1,0,0)`）。<br/>• `5-2`：`ReorderSibling` 分别调换 `TwinB/TwinA` 与 `MidB/MidA` 兄弟次序 | • `5-0`：`P_center=[0,255,255]`（青），`P_group_tie=[255,255,0]`（黄）<br/>• `5-1`：**当帧 `P_center=[0,255,0]`（青翻绿）**，`LooseRaw` 世界坐标误差 `<= 1e-6`<br/>• `5-2`：**当帧 `P_center=[255,0,0]`（绿翻红）** 且 **`P_group_tie=[0,0,255]`（黄翻蓝）** | 每步均当帧生效（零空转帧），`world: { quads: 5, batches: 1 }`；保存后与 Player 双分辨率抓图零差异 |
| **S6 撤销重做与 `Play/Stop`**<br/>`S1` / `S5` / `S6_PlayStop` | • `6A`：`enabled=false -> Undo -> Redo -> Undo` + `Order in Layer` 连续滑过 `0..15` 松开后单步 `Undo` 及 `Esc` 取消；<br/>• `6B`：S5 三步后 `Undo×3 -> Redo×3 -> Undo×3`；<br/>• `6C`：`RemoveSortingGroup -> Undo` 及整树后序 `Delete -> Undo`；<br/>• `6D`：`S6_PlayStop` 运行 1 帧（健康槽设 `order=5`，故障槽设 `enabled=false` 后 `throw`）$\to$ `Stop`；再带编辑脏标 `Play -> Stop -> Undo` | • `6A..6C`：每次 `Undo / Redo` 当帧精确翻转至对应阶段 RGBA；移除组件未误挂 `RectTransform`；整树 `Delete` 当帧 `world.quads==2`（零孤儿），1 次 `Undo` 恢复 `quads==4`；<br/>• `6D`：Play 第 1 帧 / Player `--frames 1` 故障槽回滚使 `P_step1` 保持 `[255,0,0]`，健康槽使 `P_center=[0,255,0]`；`Stop` 当帧还原 `P_center=[255,255,0]` | 连续拖拽松开 `undo_len` 仅 `+1`；首轮 `Stop` 后 `scene_dirty == false`；带脏标 `Stop` 后保留 `scene_dirty == true` 且编辑态 `Ctrl+Z` 精确命中重绑后的 `HeroGroup` |
| **S7 旧场景与合批回归**<br/>既有历史归档与生产夹具 | 只读加载历史 `v2..=v{N}` `.mscene.ron`、冻结 `MSCENE03..MSCENE{N}` 二进制样本，以及 `sprite-atlas-pixel-perfect/{Main, AtlasPages}`、`tilemap-grid/Main`、`canvas-2d-mvp/Main`（若分支已含 `canvas-platformer-sample/Main` 则一并纳入，否则记录 `PendingUpstreamAsset`） | 全部旧场景渲染输出与合入前基线 `max_abs_diff == 0`；Canvas HUD 布局与点击响应不变 | 全部实体 `SortingGroup == None`；只读打开 `scene_dirty == false`；`AtlasPages` 保持 `batches == 1`（`quads == 11`），`tilemap-grid` 保持 `batches == 6` 且稳态 `uploaded_chunks == 0` |

### 5.3 双端后台验证命令与临时产物自清理规程

所有验证副本、模拟缺页破坏实验、双端离屏 PNG 与报告统一写入 `tmp/docs-artifacts/testing-batches/sprite-sorting-group/`，禁止污染 `docs/` 或在 `tmp/` 留存编译 `target/` 与 `.pdb`：

```powershell
$ErrorActionPreference = 'Stop'
python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-render -p me-scene -p me-script -p me-editor --lib
cargo build --locked --release -p me-cli -p me-editor -p me-player

$out = 'tmp/docs-artifacts/testing-batches/sprite-sorting-group'
.\target\release\me-editor.exe --nographics --verify-sprite-sorting-group "$out/editor"
.\target\release\me-cli.exe cook "$out/editor/project" --clean

foreach ($scene in @(
    'S1_CrossLayer', 'S2_NestedLocal', 'S2_NestedRootEscape',
    'S3_InterleaveSprites', 'S3_WorldStreamTilemap', 'S4_DisabledGroup', 'S5_ReparentTieBreak'
)) {
    foreach ($res in @(@(1280, 720), @(1024, 768))) {
        .\target\release\me-player.exe --project "$out/editor/project" `
            --scene "assets/sprite-sorting-group/scenes/$scene.mscene.ron" `
            --width $res[0] --height $res[1] --frames 0 `
            --headless-capture "$out/player-$scene-$($res[0])x$($res[1]).png"
    }
}
foreach ($f in @(0, 1)) {
    foreach ($res in @(@(1280, 720), @(1024, 768))) {
        .\target\release\me-player.exe --project "$out/editor/project" `
            --scene "assets/sprite-sorting-group/scenes/S6_PlayStop.mscene.ron" `
            --width $res[0] --height $res[1] --frames $f `
            --headless-capture "$out/player-S6_PlayStop-f$f-$($res[0])x$($res[1]).png"
    }
}
```
