# 2D 点重叠查询｜脚本契约与验收真值

## 1. 现状与接入范围

| 已有入口 | 现有行为与接入缺口 |
| --- | --- |
| `PhysicsWorld2D::intersect_point(Vec2, QueryFilter2D) -> Vec<Entity>` | 已支持点包含判定、层与传感器过滤、按实体排序去重。普通形状及 Tilemap 子形状走 Rapier，边链、多边形和复合体使用其运行时几何。直接复用此入口。 [`queries2d.rs`](../../crates/me-physics/src/queries2d.rs) |
| 原生脚本宿主和 SDK | `ctx` 与 `ME` 已共享 `boxCast2D`、`capsuleCast2D` 的过滤约定。现有分发、场景适配与 `ScriptHostApi` 均缺少点查询。补齐 JS 包装、QuickJS 分发、场景适配和 SDK 声明。 [`host_api.js`](../../crates/me-script/src/host_api.js) · [`bridge.rs`](../../crates/me-script/src/host_api/bridge.rs) · [`script_host.rs`](../../crates/me-scene/src/script_host.rs) · [`sdk_behavior.d.ts`](../../crates/me-script/src/sdk_behavior.d.ts) |
| 双端验收 | 现有 Editor 探针直接查物理世界。胶囊扫掠已具备无头 Editor Play 与 Cooked Player 的生产脚本验证路径。沿用该装载方式，新增点查询的脚本调用与回执。 [`runtime.rs`](../../crates/me-editor/src/headless_canvas/physics/runtime.rs) · [`headless_capsule_cast_2d.rs`](../../crates/me-editor/src/headless_capsule_cast_2d.rs) · [`capsule_cast_2d_replay.rs`](../../crates/me-player/src/capsule_cast_2d_replay.rs) |

本期面向原生 QuickJS Editor Play 和 Player。返回单位是实体。结果顺序采用现有物理实体顺序。本期接口范围为有序多命中，调用方可取 `[0]` 获取首项。Unity 的单结果重载按最小 Z 选择碰撞体，并有深度过滤。本期参数只有世界 XY 和现有 2D 查询选项。 [Unity Physics2D.OverlapPoint](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/Physics2D.OverlapPoint.html)

## 2. 脚本契约

```ts
// ScriptHostApi，ctx 与 ME 共用
overlapPoint2D(point: Readonly<ScriptVec2>, options?: ScriptBoxCastOptions2D): ReadonlyArray<Readonly<EntityId>>;
```

- `point` 是长度恰为 2 的数组。两项必须为实际 JS `number`，且转为 `f32` 前后均有限。单位是世界单位，分量顺序为 `[x, y]`。输入按 `f32` 取整后的坐标查询。
- `options` 省略或为 `undefined` 时使用默认值。给出时必须为对象，数组、函数和 `null` 无效。可选布尔项只接受布尔值，省略或 `undefined` 取默认。其余字段忽略。过滤字段沿用 `ScriptBoxCastOptions2D`，包括 `layerMask`（默认 `4294967295`）、`includeSensors`（默认 `false`）、`includeSolids`（默认 `true`）、`excludeSelf`（默认 `false`）及 `excludeEntity`（省略或 `null` 表示无排除）。
- `layerMask` 接受 `0` 至 `4294967295` 的整数。按 `owner.group & layerMask != 0` 过滤，位 31 用 `2147483648` 表示。按候选的 `is_sensor` 应用对应类别开关。两类都关闭或掩码为零时返回 `[]`。模拟配对掩码、层碰撞矩阵、单向接触规则与渲染排序均不参与点查询。
- `excludeSelf:true` 使用当前脚本实体。`excludeEntity` 使用既有 `{lo, hi}` 实体句柄，按完整代际 ID 比较。格式有效但已失效的实体句柄不会排除复用同一索引的新实体。`excludeSelf:true` 与有效的非空 `excludeEntity` 须指向同一实体，冲突视为无效输入。排除作用于该实体的所有碰撞体。
- 先逐碰撞体做过滤和包含判定，再按实体去重。任一槽位通过即可命中该实体。依次按已同步的 `HierarchyOrder`（缺省为 `u32::MAX`）和完整 `Entity::to_bits()` 升序排列。每项只返回实体句柄。冻结返回数组及其中的句柄，数组长度为命中实体数。
- 已授权的原生运行时回调中，空结果、参数不合法或无已发布物理世界均返回冻结的 `[]`。解析失败须在读取物理世界前收敛为该结果，后续合法调用仍可执行。调用沿用宿主回调的作用域校验。热重载快照回调拒绝该实时读取，过期 `ctx` 不可查询新回调的世界。

### 几何与发布时序

- 查询读取最近一次已完成同步或固定步发布的运行时世界。查询本身不提交脚本暂存写入、不刷新宽相、不推进物理时间、不唤醒刚体、不生成事件。姿态、层、启用状态和触发器更改以物理发布为界。夹具的初始查询在启动同步发布之后执行。
- 使用已发布世界位姿和有效几何，含父级变换及碰撞体局部偏移。盒、圆、胶囊和填充多边形按闭合区域判定，边或顶点计入命中。凹形缺口及复合空洞内部为空，空洞边界属于复合体。复用多边形和复合体已有的世界 `f32` 边界舍入规则。Tilemap 只命中生成的实际子形状，复合体只返回已发布的归属实体，已消费源体不单列。
- 边链按点到各闭线段的最小世界距离判定，含端点。阈值沿用 `f32(1e-5)` 世界单位，距离等于阈值时命中。宽相仅筛候选。边链容差不应用于填充形状。

## 3. 独立真值

每个编号使用独立夹具。除另有说明，目标均为启用的静态实体碰撞体，层为 0，比例为 1，初始物理步为 0。样本 `label` 使用下表标识。表中 `标签: [点] → [实体]` 给出完整有序结果。目标符号映射到唯一的场景 `SceneRecordId`，夹具清单在运行前固定该映射。

独立判定用夹具参数和双精度算式。已知世界中心为 `c`、逆旋转后局部点为 `q` 时，盒用 `abs(q.x) <= hx && abs(q.y) <= hy`，圆用 `q·q <= r²`，胶囊用到中心线闭线段的距离平方 `<= r²`。线段最近点取 `a + clamp(dot(p-a,b-a)/dot(b-a,b-a),0,1)*(b-a)`。多边形用明示的闭矩形并集，复合空洞直接做矩形相减。所有填充形状的相切与分离样本采用可精确表示的二进制分数。边链阈值样本按脚本 `f32` 输入计算。预期结果不得取自引擎查询、报告中的自评或屏幕像素。

| 用例 | 夹具与独立预期 |
| --- | --- |
| OP2-01 盒、圆、胶囊边界 | 盒 B 中心 `(0,0)`、半宽高 `(2,1)`。`box-in: (0,0) → [B]`，`box-edge: (2,0) → [B]`，`box-corner: (2,1) → [B]`，`box-out: (2+1/1024,0) → []`。圆 C 圆心 `(8,0)`、半径 `1`。`circle-in: (17/2,0) → [C]`，`circle-edge: (9,0) → [C]`，`circle-out: (9+1/1024,0) → []`，`circle-aabb: (9,1) → []`。水平胶囊 K 中心 `(16,0)`，中心线端点 `(15,0)` 和 `(17,0)`，半径 `1/2`。`capsule-side: (16,1/2) → [K]`，`capsule-cap: (35/2,0) → [K]`，`capsule-out: (35/2+1/1024,0) → []`，`capsule-aabb: (35/2,1/2) → []`。将 K 改为竖直胶囊 K，`capsule-y: (16,3/2) → [K]`。 |
| OP2-02 旋转与偏移 | 父级位于 `(4,3)`、绕 Z 逆时针 90°。子实体局部原点 `(1,0)`，盒局部偏移 `(1,0)`、半宽高 `(2,1/2)`。世界中心为 `(4,5)`，长轴沿 Y，逆变换 `q=(y-5,4-x)`。`rot-in: (4,13/2) → [R]`，`rot-out: (11/2,5) → []`，`offset-out: (4,11/4) → []`。 |
| OP2-03 凹形与复合空洞 | P 的外轮廓为 `(0,0),(4,0),(4,1),(1,1),(1,4),(0,4)`，填充 `[0,4]×[0,1]` 与 `[0,1]×[0,4]` 的并集。`poly-in: (1/2,2) → [P]`，`poly-edge: (1,2) → [P]`，`poly-vertex: (1,1) → [P]`，`poly-gap: (2,2) → []`。复合体 G 由四条矩形源体形成 `[8,12]×[0,4]` 去掉开洞 `(9,11)×(1,3)`，源体设为并入 G。`ring-fill: (17/2,2) → [G]`，`ring-wall: (9,2) → [G]`，`ring-hole: (10,2) → []`，`ring-out: (12+1/1024,2) → []`。 |
| OP2-04 边链 | E 从 `(0,0)` 到 `(2,0)`。`edge-line: (1,0) → [E]`，`edge-close: (1,1/262144) → [E]`，`edge-limit: (1,Math.fround(1e-5)) → [E]`，`edge-far: (1,1/65536) → []`，`edge-tip: (2+1/262144,0) → [E]`，`edge-extension: (2+1/65536,0) → []`。两侧偏移分别约 `3.81e-6` 与 `1.53e-5`。 |
| OP2-05 层、触发器与排除 | 四个同心单位圆在 `(0,0)`，按 `HierarchyOrder` 依次为层 31 实体 H、层 0 触发器 T、层 0 实体 S（也是脚本所有者）、层 1 实体 U。模拟配对掩码均为零。所有样本查询圆心。`default → [H,S,U]`，`all`（两类开启）`→ [H,T,S,U]`，`high-bit`（两类开启、掩码 `2147483648`）`→ [H]`，`layer-zero`（两类开启、掩码 `1`）`→ [T,S]`，`sensor-only`（仅触发器）`→ [T]`，`zero-mask`（掩码 `0`）`→ []`，`no-types`（两类关闭）`→ []`。默认项加 `excludeSelf:true` 得 `self → [H,U]`，加 `excludeEntity:H` 得 `explicit → [S,U]`，同时指定自身与 S 得 `same → [H,U]`，同时指定自身与 H 得 `conflict → []`。 |
| OP2-06 顺序与代际 ID | 五个同心单位圆均命中 `(0,0)`。A 的 `HierarchyOrder=2`，L 与 H 均为 10，M 与 N 缺省。在夹具装载后读取完整 ID，按 `L.bits < H.bits`、`M.bits < N.bits` 分配这两对的符号。`ordered → [A,L,H,M,N]`。`repeat` 在同一快照重复查询，结果相同。用逆序登记碰撞体重跑 `reverse`，保留场景实体与顺序键，结果相同。预期按固定顺序键推导，禁止按查询结果给符号赋值。 |
| OP2-07 同实体去重 | Tilemap D 在两相邻 chunk 的交界各有一块填充矩形子形状，世界边界分别为 `[-1,0]×[-1,1]` 与 `[0,1]×[-1,1]`。只设 D，两个有效槽位均含 `(0,0)`。`chunk-seam: (0,0) → [D]`，`chunk-left: (-1/2,0) → [D]`，`chunk-right: (1/2,0) → [D]`，`chunk-excluded: (0,0)` 且排除 D `→ []`。夹具先独立确认两个 chunk 均已发布。 |
| OP2-08 无效输入及恢复 | 同心单位圆 V。分别调用 `missing-point`（省略点）、`null-point`（`null`）、`short`（`[0]`）、`long`（`[0,0,0]`）、`hole`（`[,0]`）、`string`（`["0",0]`）、`nan`（`[NaN,0]`）、`inf`（`[0,Infinity]`）、`f32-overflow`（`[1e40,0]`）。再用 `(0,0)` 分别传 `null-options`（`null`）、`array-options`（`[]`）、`function-options`（`() => ({})`）、`negative-mask`（`-1`）、`fraction-mask`（`0.5`）、`overflow-mask`（`4294967296`）、`bad-bool`（`includeSensors:1`）、`bad-ref`（`excludeEntity:{lo:0.5,hi:0}`）。每项独立返回冻结的 `[]`，合法 `recover: (0,0) → [V]`。另在有效回调、无物理资源时验证 `no-world: (0,0) → []`。 |
| OP2-09 同步与替换 | 初始静态盒 Q 中心 `(0,0)`、半宽高 `(1,1)`。在 F0 验证 `initial → [Q]`。将其 ECS 位姿改到 `(4,0)`，同步前 `unpublished-old: (0,0) → [Q]`，`unpublished-new: (4,0) → []`。显式同步且固定步仍为 0 后，`published-old: (0,0) → []`，`published-new: (4,0) → [Q]`。撤下 Q 并在同处创建 Q2，设置不同 `SceneRecordId` 且让夹具复用 Q 的 ECS 索引。同步后 `replacement: (4,0)` 且排除旧 Q 句柄 `→ [Q2]`。正常固定步 1 后 `fixed: (4,0) → [Q2]`。未注明坐标的样本点为 `(0,0)`。 |

OP2-01 至 OP2-08 的常规样本在初始发布后执行。`capsule-y` 使用单独的竖直变体。`reverse` 使用同一场景实体，按相反次序发布碰撞体，并保持固定步为 0。G 的四块源矩形分别为 `[8,12]×[0,1]`、`[8,12]×[3,4]`、`[8,9]×[1,3]`、`[11,12]×[1,3]`。

每个样本用 `ctx` 和 `ME` 各调用一次，并校验返回数组和每个句柄均被冻结。`no-world` 使用单独的有效脚本宿主回调。OP2-09 中每次查询前后读取固定步、碰撞体数量、目标物理位姿和事件队列，要求该次查询期间四项无变化。夹具执行的显式同步和固定步单独记账。

## 4. 双端回执与验收判定

Editor 使用项目源场景进入无头 Play，Player 使用同一夹具 Cook 产物中的启动场景 `.mscene.bin`，以 `--nographics` 运行。两端在各自正常脚本会话中执行同份探针，收集 `ctx` 和 `ME` 的真实返回，再解析实体的 `SceneRecordId`。两端回执均包含有效回调的 `no-world` 样本，可由同版 QuickJS 宿主探针在独立世界采集。过期上下文和热重载由 QuickJS 宿主测试单独验收。直接调用 Rust 点查询不能代替脚本回执。

回执写入 `tmp/docs-artifacts/task_f22d9a66/editor/overlap-point-2d.json` 与 `tmp/docs-artifacts/task_f22d9a66/player/overlap-point-2d.json`。下例仅展示单条记录，假设夹具中 B 的稳定 ID 为 101。

```json
{
  "schema": "me.overlap-point-2d.v1",
  "side": "editor-play",
  "fixture_sha256": "<64位小写十六进制夹具摘要>",
  "errors": [],
  "samples": [
    {"id":"OP2-01","label":"box-edge","phase":"f0","fixed_step":0,
     "ctx":["101"],"me":["101"],"frozen":true,"query_state_unchanged":null}
  ]
}
```

- `side` 取 `editor-play` 或 `cooked-player`。摘要取 Cook 前同一夹具清单的 SHA-256。清单包含场景和探针脚本的内容摘要、样本输入及符号到稳定 ID 的映射。OP2-06 的实体位次须由夹具在查询前确定，两端按相同符号构造完整 ID 的大小关系。
- 每条样本按用例与表中出现的顺序记录，`(id,label)` 唯一。`phase` 默认 `f0`。OP2-08 的 `no-world` 用 `no-world`，`fixed_step=null`。OP2-09 的 `initial` 用 `f0`，两个 `unpublished-*` 用 `before-sync`，两个 `published-*` 与 `replacement` 用 `after-sync`，这些步号均为 0。`fixed` 用 `fixed`、步号 1。
- `ctx`、`me` 均为按原顺序记录的稳定 ID 十进制字符串数组，保留完整 `u64` 精度。未解析或重复 ID、异常、漏样本均判失败。`frozen` 表示两个入口的结果数组与各句柄都冻结。`query_state_unchanged` 对 OP2-09 各样本必须为 `true`，其余为 `null`。
- 验证器逐端按独立真值校验样本覆盖、阶段、步号、冻结状态及状态不变判定，并逐项比较有序 ID。再对拍两端摘要、样本键及结果。两端均完整、各端 `errors=[]` 且逐端与对拍都通过时退出码为 0。缺失、额外或重复样本，结果顺序或内容不同，以及原生脚本未执行均返回非零并定位 `side/id/label`。同一份错误结果在两端出现也须失败。
