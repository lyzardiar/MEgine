# 脚本组件与双端生命周期规格

- **任务编号**：`task_cc7752c9`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3A（脚本组件创作与运行时闭环）
- **实现基线**：`rewrite/v2` 提交 `d6a3269`（含 `rquickjs 0.15.0`、Canvas 2D MVP、原生工程清单与 2D 物理规格）
- **关联规格**：[canvas-2d-mvp.md](canvas-2d-mvp.md) · [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [physics-2d.md](physics-2d.md) · [native-hub-project-launch.md](native-hub-project-launch.md) · [testing-batches.md](../testing-batches.md)

---

固定步与帧回调的可选作者排序见 [脚本槽执行优先级](script-slot-execution-priority.md)。

## 1. 现状核对与模块职责

### 1.1 现有实现与关键缺口核对

| 现有入口 | 源码位置与当前行为 | 首版需闭合的缺口 |
| --- | --- | --- |
| **QuickJS-NG 虚拟机与批处理桥** | `crates/me-script/src/{lib.rs,vm.rs}`。`ScriptPlugin` 插入非 `Send` 资源 `ScriptHost`（初始 `enabled = false`），`Stage::ScriptUpdate` 仅调用 `tick_batch_transforms`。若已启用但脚本未定义 `globalThis.onBatchUpdate`，每帧报错 `MissingEntryPoint("onBatchUpdate")`。`format_js_error` 仅读取 `message` 丢弃 `stack`。 | 将 `onBatchUpdate` 改为可选入口（未定义时静默跳过）；支持 ES Module 实例级生命周期、每回调原子事务提交、`50 ms` 中断看门狗与完整堆栈提取。 |
| **脚本资产与工程清单入口** | `me-cli new`（`crates/me-cli/src/build_cmd.rs`）生成 `meproject.ron`（`script_entry: "scripts/main.js"`）、`scripts/main.js` 和 `scripts/sdk/mengine.d.ts`。Editor `Assets > Create > JS Script (.js)`（`asset_db.rs:334`）在 `assets/` 下写 `.js` 模板但无 `.meta` 侧车；`me_asset::ImporterKind` 缺少 `Script`；Editor 与 Player 均未读取 `script_entry` 或加载实体脚本。 | 新增 `ImporterKind::Script` 并为 `assets/` 下脚本生成配对 `.meta`；打通 Editor Play 与独立 Player 对工程 `script_entry` 和实体挂载脚本的统一加载。 |
| **Canvas 按钮脚本回调** | `ButtonClickBinding::ScriptCallback { fn_name }` 在 `crates/me-ui-bridge/src/canvas_actions.rs:58-64` 调用 `QuickJsVm::call_canvas_click` 执行 `globalThis[fn_name](lo, hi, count)`。当前因 `ScriptHost.enabled` 恒为 `false` 默认不生效，且回调内无受控宿主 API 修改场景实体或 UI 文本。 | 会话启动自动激活 `ScriptHost`，保留 `(lo, hi, count)` 签名，注入受控全局 `ME` 与实例 `ctx` 读写接口，并支持按钮实体上的组件级 `onCanvasClick`。 |

### 1.2 模块职责与架构红线（`scripts/check-arch.py`）

- **`me-asset`**：新增 `ImporterKind::Script`。对工程 `assets/` 下的 `.js`、`.mjs`（及预留 `.ts`）维护 `AssetMeta` 侧车与 `AssetGuid`，保持物理零 ECS 依赖。
- **`me-script`**：保持零 `serde_json` 依赖，单文件控制在 `<= 600` 行（拆分为 `model.rs`、`loader.rs`、`host_api.rs`、`lifecycle.rs`、`vm.rs`、`codegen.rs`、`debug_hook.rs`）。定义可序列化的 `ScriptComponents`、`ScriptSlot`、`ScriptFieldValue` 与受控宿主命令缓冲。
- **`me-scene`**：单向依赖 `me-script`（`me-base -> me-ecs -> me-app -> me-script -> me-scene`，无环），在 `EntityRecord` 持久化 `scripts: Vec<ScriptSlot>`，在 `spawn_records` 第二遍解析脚本实体引用，在 `TransactionLog` 支持脚本槽与字段撤销／重做。
- **`me-ui-bridge`**：保留 `ButtonClickBinding::ScriptCallback` 原路径，新增向按钮实体挂载脚本派发 `onCanvasClick` 的桥接调用。
- **`me-editor` / `me-player`**：共用会话构建、模块加载、生命周期调度与异常隔离；Editor 提供脚本挂载检视器、Console 堆栈展示、重复 Play／Stop 虚拟机重建及 `--nographics --verify-script-lifecycle <输出目录>`。

---

## 2. 脚本挂载、实例模型与可序列化字段

### 2.1 脚本资产身份与模块规范

1. **双源脚本入口**：
   - **组件脚本资产（`assets/**/*.js` / `.mjs`）**：通过 `ImporterKind::Script` 侧车持久化 `AssetGuid`。Editor `Assets > Create > JS Script (.js)` 创建新模板时同步写入配对 `.js.meta`。脚本以 ES Module 方式编译求值（`rquickjs::Module`），模块文件名固定传入规范化工程内相对路径（如 `"assets/scripts/CounterMover.js"`），禁止使用匿名 `"<eval>"`。
   - **可选全局入口（`meproject.ron` 的 `script_entry`，默认 `"scripts/main.js"`）**：用于承载全局 `globalThis.onBatchUpdate` 与全局函数形式的 `ButtonClickBinding::ScriptCallback`。路径必须位于工程根内（禁止绝对路径、`..`、盘符前缀或越界链接）。
2. **ES Module 行为导出契约**：
   组件脚本默认导出一个行为描述对象，新模板默认生成如下结构：
   ```javascript
   /// <reference path="../../scripts/sdk/mengine.d.ts" />
   export default {
     fields: {
       speed: { type: "f32", default: 1.0 },
     },
     onAwake(ctx) {},
     onStart(ctx) {},
     onUpdate(ctx, dt) {},
   };
   ```

### 2.2 实体挂载结构（`ScriptComponents` 与 `ScriptSlot`）

同一实体允许挂载 `0..N` 个独立脚本槽，存于组件 `ScriptComponents { pub slots: Vec<ScriptSlot> }`（在 `EntityRecord` 中映射为 `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub scripts: Vec<ScriptSlot>`）：

| `ScriptSlot` 字段 | 类型 | 缺省值 | 语义与约束 |
| --- | --- | --- | --- |
| `slot_id` | `u32` | `1` 起递增 | 同一实体内唯一且单调递增，删除槽位不回收旧号（撤销删除时恢复原 `slot_id`）。 |
| `enabled` | `bool` | `true` | 组件启用开关。`false` 时不触发 `onEnable / onStart / onFixedUpdate / onUpdate / onCanvasClick`。 |
| `script_guid` | `Option<AssetGuid>` | `None` | 首选脚本资产身份；移动或重命名脚本及侧车后仍可解析。 |
| `script_path` | `String` | `""` | 工程根内 `/` 分隔相对路径提示；`script_guid` 存在时以索引解析结果为准，路径过期时记录提示并在下次显式保存时修正。 |
| `fields` | `Vec<ScriptFieldEntry>` | `[]` | 按字段名稳定排序或保持声明顺序的 `(name: String, value: ScriptFieldValue)` 列表；禁止使用无序 `HashMap` 以保证 `.mscene.ron` 落盘字节确定。 |

- **多实例隔离规则**：即使多个实体或同一实体的两个槽位引用同一份 `.js` 模块，模块源码在同一 VM 会话内仅编译求值 **1 次**；每个 `(Entity, slot_id)` 独立构造专属 JS 实例对象作为各生命周期钩子的 `this` 绑定，修改前把合并后的字段值深拷贝写入该 `this` 对象（数组字段每次克隆新 JS Array），严禁跨实例共享可变引用。

### 2.3 可序列化字段类型、默认值与校验规则

`ScriptFieldEntry` 包含 `pub name: String`（合法标识符 `[A-Za-z_$][A-Za-z0-9_$]*`，最长 `64` 字节）与 `pub value: ScriptFieldValue`。所有变体均实现 `Serialize`、`Deserialize`、`Archive`、`RkyvSerialize`、`RkyvDeserialize`（零 `serde_json`）：

| 类型名 (`fields.<k>.type`) | `ScriptFieldValue` 变体 | 缺省值（未声明 `default` 时） | 值域校验与脏数据处理 | 注入 `this.<k>` 的 JS 值 |
| --- | --- | --- | --- | --- |
| `"bool"` | `Bool(bool)` | `false` | `true` / `false`。 | `boolean` |
| `"i32"` | `I32(i32)` | `0` | 32 位有符号整数；JS 侧声明小数时向零截断，超出 `i32` 钳制至边界。 | `number` |
| `"f32"` | `F32(f32)` | `0.0` | 必须有限（`is_finite()`）；Inspector 拒绝 `NaN/Inf`，读取损坏文件回退声明默认值（再无则 `0.0`）并记一次告警。 | `number` |
| `"vec2"` | `Vec2([f32; 2])` | `[0.0, 0.0]` | 每分量有限；非有限分量回退对应默认值并告警。 | `[number, number]` 独立数组副本 |
| `"vec3"` | `Vec3([f32; 3])` | `[0.0, 0.0, 0.0]` | 每分量有限；非有限分量回退对应默认值并告警。 | `[number, number, number]` 独立数组副本 |
| `"color"` | `Color([f32; 4])` | `[1.0, 1.0, 1.0, 1.0]` | sRGB RGBA，每通道有限且钳制至 `[0.0, 1.0]`。 | `[number, number, number, number]` |
| `"string"` | `Str(String)` | `""` | UTF-8 文本，单字段上限 `16384` 字节；超限拒绝编辑，载入超限截断至有效 UTF-8 边界并告警。 | `string` |
| `"entity"` | `EntityRef(ScriptEntityRef)` | `Unassigned` | RON 取 `Unassigned`、`Entity(u64)`（同场景 `stable_id`）或 `Missing(u64)`；在 `spawn_records` 第二遍解析为带代际的运行时 `Entity`。 | 有效且存活时为冻结对象 `{ lo, hi }`；`Unassigned`、已销毁或 `Missing` 为 `null` |
| `"asset"` | `AssetRef { guid: Option<AssetGuid>, path: String }` | `guid: None, path: ""` | 路径须为工程内安全相对路径；缺失资产保留原引用并在 Inspector 标红提示。 | 已赋值时为冻结对象 `{ guid, path }`；未赋值为 `null` |

- **Schema 合并与孤立字段保护**：
  1. Editor 在导入或选中脚本时，使用无 World 访问权限、内存上限 `16 MiB`、超时 `50 ms` 的只读沙箱提取 `export default.fields` 元数据，绝不在编辑态执行任何业务回调。
  2. 实例化与 Inspector 展示时：同名同类型字段采用场景已存覆盖值；脚本新增字段补充脚本 `default`（不自动标脏场景）；脚本暂时删除、改名或语法报错导致未匹配的旧已存字段**原样保留在 `ScriptSlot.fields` 中**（Inspector 标记为 `Orphaned / TypeMismatch` 可手动清理），防止修改脚本源码意外冲掉场景调参数据。

---

## 3. 生命周期时序、受控宿主接口与异常隔离

### 3.1 实例状态机与回调时序

每个运行期槽实例维护状态：`awake_called: bool`、`currently_enabled: bool`、`start_called: bool`、`fault: Option<ScriptFault>`。记槽位有效激活条件为 `effective_active = SceneHierarchy::is_active(entity) && slot.enabled && !slot_is_unassigned && fault.is_none()`。

```mermaid
stateDiagram-v2
    [*] --> Pending : 会话启动或运行期新增槽位
    Pending --> Awake : effective_active 为真 -> 调用 onAwake(ctx) [仅一次]
    Awake --> Enabled : 调用 onEnable(ctx)
    Enabled --> Started : 首次 onFixedUpdate 或 onUpdate 前 -> 调用 onStart(ctx) [仅一次]
    Enabled --> Disabled : effective_active 变假 -> 调用 onDisable(ctx)
    Started --> Disabled : effective_active 变假 -> 调用 onDisable(ctx)
    Disabled --> Enabled : effective_active 重新变真 -> 调用 onEnable(ctx) [不重跑 onAwake/onStart]
    Enabled --> Destroyed : 实体销毁/移除槽/Stop -> onDisable(ctx) 后调用 onDestroy(ctx) [仅一次]
    Started --> Destroyed : 实体销毁/移除槽/Stop -> onDisable(ctx) 后调用 onDestroy(ctx) [仅一次]
    Disabled --> Destroyed : 实体销毁/移除槽/Stop -> 调用 onDestroy(ctx) [若 awake_called 为真]
    Pending --> Faulted : 缺资产/语法错
    Awake --> Faulted : 回调抛错/超时/OOM (回滚当次写入)
    Enabled --> Faulted : 回调抛错/超时/OOM (回滚当次写入)
    Started --> Faulted : 回调抛错/超时/OOM (回滚当次写入)
```

1. **跨实体与同实体确定性顺序**：
   - 跨实体严格按 `(HierarchyOrder(entity), entity.to_bits())` 升序（父节点先于子节点，同级按 `sibling_index` 升序）；同一实体内严格按 `slots` 下标 `0..len` 升序。`onDisable` 与 `onDestroy` 在整树批量销毁或会话停止时按**逆序**（子先于父、后槽先于前槽）调用。
2. **帧阶段精确时序（对齐 `me-app` 九阶段调度）**：
   - **会话初始化（`begin_play_session`，位于 `CanvasRuntime::begin_play` 之前）**：
     1) 重建全新 `QuickJsVm` 并安装常量与受控宿主桥；
     2) 若存在有效 `script_entry`，求值该全局脚本；
     3) 扫描场景全部 `ScriptSlot`，编译求值去重后的 ES Module；
     4) 对初始 `effective_active == true` 的槽依次执行 `onAwake(ctx)` → `onEnable(ctx)`（故初始 `SceneActive(false)` 的实体不会在首帧运行 `onAwake`，直至首次被激活）。
   - **输入与 Canvas 点击派发阶段（宿主输入刷新时）**：
     当 `UiButton` 触发点击时，先执行原有 `ButtonClickBinding`（若为 `ScriptCallback { fn_name }`，调用 `globalThis[fn_name](lo, hi, count)`）；随后若该按钮实体挂载有 `currently_enabled && !faulted` 且定义了 `onCanvasClick` 的槽位，按槽序调用 `onCanvasClick(ctx, count)`。若回调修改了 `SceneActive`，立即刷新层级序与受影响槽的 `onAwake / onEnable / onDisable`。
   - **`Stage::FixedUpdate`（每帧执行 `0..fixed_steps` 次，步长 `fixed_dt`）**：
     在物理系统步进**之前**运行 `script_fixed_update_system`：对所有 `effective_active` 的槽，若 `start_called == false` 先调用一次 `onStart(ctx)`，随后调用 `onFixedUpdate(ctx, fixed_dt)`（未定义该钩子的槽直接跳过）。
   - **`Stage::ScriptUpdate`（每渲染帧执行 `1` 次，步长 `dt = Time.delta_seconds`）**：
     1) 同步新激活实体的 `onAwake` → `onEnable`；
     2) 对所有 `effective_active` 的槽，若 `start_called == false` 先调用一次 `onStart(ctx)`，随后调用 `onUpdate(ctx, dt)`；
     3) 若 `globalThis.onBatchUpdate` 为函数，执行既有 `tick_batch_transforms(world, dt)`（未定义则零开销跳过，不报错）；
     4) 结算本阶段内触发的停用或销毁钩子（`onDisable` / `onDestroy`），确保同帧 `Stage::PostUpdate`（变换传播）与 `Stage::RenderExtract` 读取到一致结果。

### 3.2 受控宿主读写接口（`ctx` 与全局 `ME`）

为杜绝借用冲突及异常中途脏写，所有回调采用**“即时只读查询 + 缓冲校验提交”**模式：读取直接查询当前 `World`；修改先写入当前回调私有的 `StagedScriptOps` 队列，仅当该次 JS 调用无异常返回时才按序校验并应用到 `World`。全局 `ME` 对象提供与 `ctx` 同名的静态函数（供旧式 `globalThis` 回调使用）。

| 接口签名 | 行为与边界校验 |
| --- | --- |
| `ctx.entity` / `ctx.slotId` / `ctx.time` | 只读属性：当前实体 `{ lo, hi }`、槽 ID、`{ dt, fixedDt, elapsed, frame }`。 |
| `ctx.findEntityByName(name)` | 按场景层级先序返回首个同名存活实体的 `{ lo, hi }`，未找到返回 `null`（忽略非存活实体）。 |
| `ctx.getTransform(target?)` / `ctx.setPosition(target, [x,y,z])` / `ctx.setTransform(target, trs)` | `target` 省略时取 `ctx.entity`。写入要求所有数值有限，否则抛出 JS `RangeError("non-finite transform")` 触发该回调原子回滚；目标已销毁时静默忽略该条写入。 |
| `ctx.getText(target?)` / `ctx.setText(target, text)` | 读写 `UiText.text`（上限 `16 KiB`）。 |
| `ctx.getSpriteOrder(target?)` / `ctx.setSpriteOrder(target, order)` / `ctx.setSpriteColor(target, rgba)` | 读写 `SpriteRenderer` 的 `order_in_layer`（截断至 `i32`）与 `color`（钳制 `[0,1]`）。 |
| `ctx.isActive(target?)` / `ctx.setActive(target, active)` | `isActive` 返回层级有效激活态 `SceneHierarchy::is_active`；`setActive` 修改目标局部 `SceneActive(bool)`。 |
| `ctx.log.info(msg)` / `warn(msg)` / `error(msg)` | 写入 `tracing` 及 Editor `Console` 面板，自动附带 `[Script <path>#<slot>]` 前缀（单帧每槽上限 `64` 条防刷屏）。 |

### 3.3 错误分类与异常隔离契约

| 故障类型 | 触发条件 | 隔离范围与 Editor / Player 双端行为 |
| --- | --- | --- |
| **槽未赋值（`Unassigned`）** | `script_guid.is_none() && script_path.is_empty()` | 正常空槽，静默跳过，不记错误。 |
| **脚本资产缺失或越界（`ScriptAssetMissing` / `InvalidScriptPath`）** | 已填写引用但文件不存在、侧车身份冲突或路径非法 | **Editor Play**：记录 1 条 `ERR`，仅将该槽标为 `Faulted(AssetMissing)`，其余脚本与全局回调照常运行。<br/>**独立 Player**：启动预检失败，向 `stderr` 输出具体实体、槽 ID 与路径并返回退出码 `1`（若 `meproject.ron` 填写了非空 `script_entry` 但文件缺失同样退出 `1`）。 |
| **模块语法或顶层求值错误（`SyntaxError` / 顶层 `throw`）** | 模块编译或首次求值抛错 | 提取完整异常消息与文件行列号记录 1 条 `ERR`；引用该损坏模块的所有槽标为 `Faulted(ModuleEval)`，**其余健康脚本模块与旧 Canvas 回调继续正常运行**（双端一致，Player 不崩溃退出）。 |
| **生命周期回调运行期异常（Runtime Exception）** | `onAwake / onEnable / onStart / onFixedUpdate / onUpdate / onCanvasClick / onDisable / onDestroy` 内部抛错 | 捕获异常并提取 `message + stack`，**丢弃该次回调尚未提交的全部 `StagedScriptOps` 写入**，将该槽永久标为本轮会话 `Faulted(RuntimeException)`（后续帧不再调用该槽任何钩子，杜绝每帧刷屏）；同一实体上的其它健康槽位、其它实体脚本及渲染管线不受任何影响。若 Editor 开启 `Error Pause`，自动暂停在当前帧。 |
| **旧全局 Canvas 回调异常** | `ButtonClickBinding::ScriptCallback` 找不到函数或函数抛错 | 丢弃该次点击回调内的暂存写入，记录 1 条 `ERR`，**不关闭 `ScriptHost`**，不阻断同按钮组件脚本或其它按钮后续点击。 |
| **死循环超时（`ExecutionTimeout`）** | 单次模块求值或单次回调墙钟耗时超过 `50 ms` | 通过 `rquickjs::Runtime::set_interrupt_handler` 强制中断，回滚当次暂存写入，仅将该槽标为 `Faulted(ExecutionTimeout)` 并记 `ERR`，编辑器与 Player 保持响应。 |
| **内存超限（`OutOfMemory`）** | 触发 `128 MiB` 虚拟机上限 | 捕获分配异常、回滚当次写入、标记触发槽 `Faulted(OutOfMemory)` 并执行一次 `runtime.run_gc()`。 |

---

## 4. 双端会话生命周期：Editor Play／Stop 与独立 Player

### 4.1 Editor 编辑态、保存与重复 Play／Stop 恢复

1. **编辑态零副作用**：非 Play 模式下 `ScriptHost.enabled = false`，仅允许 Inspector 只读解析字段 Schema 与通过 `TransactionLog` 编辑 `ScriptComponents`（支持添加／移除脚本槽、开关 `enabled`、修改任意 `ScriptFieldValue` 并完整支持 `Ctrl+Z / Ctrl+Y`）。
2. **`Enter Play`（每次均重建干净 VM）**：
   - 先执行 `capture_scene_snapshot` 保存完整编辑态快照（含 `scripts` 槽列表及全部字段值、变换、UI 文本、激活状态与 `scene_dirty`）；
   - 销毁旧 `QuickJsVm`，新建全新 `QuickJsVm` 实例从磁盘重读最新 `.js` 源码与快照后的组件字段，执行 3.1 节 `begin_play_session`（彻底根除第 1 次 Play 残留的 `globalThis` 全局变量、闭包状态或 `Faulted` 标记污染第 2 次 Play）。
3. **`Exit Play (Stop)`（完整销毁与编辑态还原）**：
   - 对当前仍存活且已唤醒的非故障实例按逆序调用 `onDisable` → `onDestroy`（期间产生的世界写入随运行态世界一并丢弃），立即销毁运行期 `QuickJsVm` 并重置为空闲禁用态；
   - 从 `edit_snapshot` 还原全部实体、变换、UI 文本、精灵层序、激活态与编辑态 `ScriptComponents`，通过 `rebind_scene_entities` 重绑撤销栈句柄，恢复 `scene_dirty` 与 Inspector 选中对象。

### 4.2 独立 `me-player` 加载与执行行为

1. **工程与清单解析**：
   - 若 `<project>/meproject.ron` 存在：校验清单；未传 `--scene` 时采用清单 `startup_scene`；若清单 `script_entry` 非空，校验并加载 `<project>/<script_entry>`。
   - 若 `<project>/meproject.ron` 不存在（如独立样例目录）：按显式 `--scene` 加载场景；若同工程根下存在默认 `scripts/main.js` 则按需加载，不存在不报错。
2. **启动与步进顺序**：
   - 加载 `.mscene.ron` / `.mscene.bin` 并执行 `restore_scene_snapshot`（解析 `ScriptEntityRef`）；
   - 执行脚本资产完整性预检（存在缺失脚本资产时立即返回非零退出码）；
   - 调用 `begin_play_session`（运行全局入口与初始激活槽的 `onAwake -> onEnable`），随后调用 `CanvasRuntime::begin_play`；
   - 窗口模式每帧按输入路由 → `app.tick(1.0 / 60.0)` → 渲染推进；无头抓图模式（`--headless-capture`，配合 `--frames <N>` 与 `--simulate-click`）按指定帧数确定性执行固定步长与 `ScriptUpdate` 后出图。

### 4.3 场景版本兼容规则

- 在 `EntityRecord` 新增 `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub scripts: Vec<ScriptSlot>`。
- RON 读取兼容 `v2..=当前版本`，缺省补空 `scripts: []`；写出时按主干合入顺序推进 `SCENE_SCHEMA_VERSION` 与二进制魔数（衔接 Phase 2A `v4/MSCENE04`、2B `v5/MSCENE05`、2C `v6/MSCENE06` 递增为 `v7/MSCENE07`，若先于前置阶段合入则按主干当前版本 `+ 1` 递增，并保留各历史魔数的独立冻结 `rkyv` 解码器）。
- 旧 3D 场景与既有 `assets/canvas-2d-mvp/` 场景零改动可正常打开、保存、Play／Stop 与独立运行。

---

## 5. TypeScript 与断点调试预留接口契约

为保证后续接入 TypeScript 即时编译与断点调试器时无需修改场景格式或重写 `QuickJsVm` 调度器，首版在 `me-script` 固化以下四项接口：

1. **源码加载与转译抽象（`ScriptSourceLoader`）**：
   ```rust
   pub struct LoadedScriptModule {
       pub module_specifier: String,      // 固定格式规范名，如 "assets/scripts/Mover.ts"
       pub executable_js: String,         // 可直接交给 QuickJS 的 ES2022 源码
       pub source_map_v3: Option<String>, // 可选 SourceMap 原文（不在热路径解析）
       pub content_blake3: [u8; 32],
   }
   pub trait ScriptSourceLoader: Send + Sync {
       fn load(&self, guid: Option<AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, ScriptError>;
   }
   ```
   - 首版提供 `RawJsSourceLoader` 直接读取 `.js / .mjs`（遇到 `.ts` 返回明确的 `TypeScriptTranspilerUnavailable` 错误码）；后续 TypeScript 任务只需注入 `CachedTsTranspileLoader`（将转译产物与 `.map` 缓存至 `Library/Cache/scripts/`），`EntityRecord` 中的 `script_guid` 与 `.ts` 路径无需任何迁移。
2. **堆栈行列映射钩子（`StackFrameMapper`）**：
   - `ScriptHost` 格式化错误堆栈时统一经过 `map_location(module_specifier, line, col) -> SourceLocation`。首版原样返回 `.js` 行列号；接入 SourceMap 后自动还原为 `.ts` 源文件行列号供 Console 双击跳转与断点对齐。
3. **零 JSON 调试器钩子（`ScriptDebugHook`）**：
   - 因 `me-script` 禁止引入 `serde_json`，DAP（Debug Adapter Protocol）网络与 JSON 编解码后续放入独立桥接包（如 `me-script-dap`），`me-script` 仅暴露纯 Rust 结构体回调接口：
     - `on_module_evaluated(&mut self, module_specifier: &str, line_range: (u32, u32))`
     - `on_breakpoint_or_step(&mut self, loc: &SourceLocation, inspector: &dyn JsStackInspector) -> DebugResumeAction`
     - `on_exception_thrown(&mut self, loc: Option<&SourceLocation>, msg: &str, uncaught: bool, inspector: &dyn JsStackInspector) -> DebugResumeAction`
   - **看门狗协同硬规则**：当线程停在 `ScriptDebugHook` 断点等待开发者单步操作时，必须暂停 `50 ms` 死循环看门狗计时，恢复执行后再继续累计纯 JS 执行时间。
4. **`@mengine/sdk` 声明同步扩展（`codegen.rs`）**：
   - `generate_sdk_dts` 除导出 `TypeRegistry` POD 布局外，同步输出 `ScriptContext`、`ScriptFieldSchema`、`BehaviourModule<F>` 与全局 `ME` 命名空间声明，使当前 `.js`（JSDoc 引用）与后续 `.ts` 共用同一份强类型声明。

---

## 6. Editor 与 Player 后台可复现验收

### 6.1 固定验收夹具（`assets/script-lifecycle-mvp/`）

实现提交提供 `assets/script-lifecycle-mvp/`，所有场景与 `.js` 脚本均带配对 `.meta` 侧车并通过 `npm run check:asset-meta`。分辨率 `1280 × 720`、正交半高 `5.0`（`1` 世界单位 `= 72 px`，世界原点对应 `(640, 360)`，清屏色 `#0D121A`）：

1. **脚本文件清单**：
   - `Scripts/CounterMover.js`：声明字段 `stepPerFrame`（`f32`，默认 `0.02`，场景覆写为 **`0.10`**）、`tagPrefix`（`string`，默认 `"Def"`，场景覆写为 **`"Live"`**）、`statusLabel`（`entity`，场景绑定至 `Script_StatusText`）。记录生命周期轨迹串 `this.trace`（`onAwake` 追加 `"A"`、`onEnable` 追加 `"E"`、`onStart` 追加 `"S"`、`onDisable` 追加 `"D"`），每帧 `onUpdate` 将自身 `LocalTransform.x` 增加 `this.stepPerFrame` 并把 `${this.tagPrefix}:${this.trace}:F${this.frames}:C${this.clicks}` 写入 `statusLabel`；实现 `onCanvasClick` 使 `this.clicks += 1` 并立即刷新文本。
   - `Scripts/FaultyThrower.js`：声明 `targetLabel`（`entity`，绑定至 `Fault_StatusText`）。第 `1` 帧正常写入 `"Fault:F1_OK"`；第 `2` 帧先调用 `ctx.setText(this.targetLabel, "DIRTY_UNCOMMITTED")` 紧接着 `throw new Error("BoomFrame2")`（同时检验异常隔离与未提交写入原子回滚）。
   - `Scripts/ClickRelay.js`：声明 `moverEntity`（`entity`，绑定至 `Mover_Actor`）与 `statusLabel`（`entity`，绑定至 `Script_StatusText`），实现 `onCanvasClick(ctx, count)` 将点击次数写入 `Script_StatusText` 末尾（更新为 `...C<count>`）。
   - `Scripts/LegacyGlobal.js`：不定义 `onBatchUpdate`，在顶层注册 `globalThis.onLegacyHudClick = function(lo, hi, count) { ME.setText(ME.findEntityByName("Legacy_StatusText"), "Legacy:" + count); };` 并导出空行为对象。

2. **场景实体表（`assets/script-lifecycle-mvp/scenes/Main.mscene.ron`）**：

| `stable_id` | 实体名称 | 组件与脚本绑定配置 | 预期观测结果 |
| --- | --- | --- | --- |
| `1` | `MainCamera2D` | 正交 `size=5.0`，`pos=(0, 0, 10)`，`SolidColor=[0.05, 0.07, 0.10, 1.0]` | 1280×720 下 `X=-3.0` 对应像素 `(424, 360)`，`X=0.0` 对应 `(640, 360)`。 |
| `2` | `Mover_Actor` | `pos=(-3.0, 0.0, 0.0)`，`scale=(1.2, 1.2, 1.0)`，翠绿纯色 `SpriteRenderer` `[0.10, 0.85, 0.45, 1.0]`；挂载**槽 1 `FaultyThrower.js`** 与**槽 2 `CounterMover.js`**（`stepPerFrame=0.10`, `tagPrefix="Live"`, `statusLabel=Entity(11)`） | 验证**同实体多槽隔离**：第 `2` 帧槽 1 抛错熔断后，同实体的槽 2 继续每帧右移 `+0.10`，第 `30` 帧到达 `(0.0, 0.0)`（图像中心 `(640, 360)` 落在翠绿方块内）。 |
| `3` | `Legacy_Host` | 空实体，挂载 `LegacyGlobal.js` | 会话启动注册 `globalThis.onLegacyHudClick`，无 `onBatchUpdate` 零报错。 |
| `10` | `HUD_Canvas` | `ScreenSpaceOverlay`，参考分辨率 `1280 × 720`（`1:1` 像素映射） | 承载状态文本与两枚测试按钮。 |
| `11` | `Script_StatusText` | 左上 `UiText`，初值 `"Edit:Idle"` | Play 第 `1` 帧变为 `"Live:AES:F1:C0"`；第 `30` 帧变为 `"Live:AES:F30:C0"`；点击 `Comp_ClickBtn` 后末段变为 `C1`。 |
| `12` | `Fault_StatusText` | 左中 `UiText`，初值 `"Fault:Init"` | Play 第 `1` 帧变为 `"Fault:F1_OK"`；第 `2` 帧槽 1 抛错回滚后**保持 `"Fault:F1_OK"`**（绝不出现 `"DIRTY_UNCOMMITTED"`）。 |
| `13` | `Legacy_StatusText` | 左下 `UiText`，初值 `"Legacy:0"` | 点击旧式回调按钮后变为 `"Legacy:1"`。 |
| `14` | `Comp_ClickBtn` | 底部左侧 `UiButton`（中心像素 `(440, 650)`，`size=(240, 56)`，`on_click=None`），挂载 `ClickRelay.js`（`moverEntity=Entity(2)`, `statusLabel=Entity(11)`） | 验证按钮实体挂载脚本的 `onCanvasClick(ctx, count)` 派发链路。 |
| `15` | `Legacy_ClickBtn` | 底部右侧 `UiButton`（中心像素 `(840, 650)`，`size=(240, 56)`，`on_click=ScriptCallback { fn_name: "onLegacyHudClick" }`） | 验证既有 `ButtonClickBinding::ScriptCallback` 完整回归通过。 |

### 6.2 Editor 后台无窗口验收步骤（`--nographics --verify-script-lifecycle`）

验证入口将夹具复制到 `<输出目录>/project/`，按序执行并断言以下 6 项检查（全部通过退出 `0`）：

1. **字段编辑、撤销／重做、孤立字段保护与保存重开**：
   - 在 Inspector 将 `Mover_Actor` 槽 2 的 `stepPerFrame` 从 `0.10` 改为 `0.20`，验证 `Undo`（回到 `0.10`）、`Redo`（`0.20`），再改回 `0.10`；向槽注入一条未声明孤立字段 `legacyKeep = I32(42)` 后点击 `Save Scene`。
   - 核对 `.mscene.ron.meta` 字节未变；重新加载 `.mscene.ron` 并往返 `.mscene.bin`，断言 `stepPerFrame == 0.10`、`statusLabel` 正确解析至 `Script_StatusText` 且 `legacyKeep == I32(42)` 未丢失。
2. **首轮 Play：回调时序、同实体异常回滚隔离与启停转换**：
   - 进入 Play 并单步 `1` 帧：断言 `Script_StatusText == "Live:AES:F1:C0"`（证明 `onAwake -> onEnable -> onStart -> onUpdate` 严格顺序），`Fault_StatusText == "Fault:F1_OK"`。
   - 单步第 `2` 帧：断言 Console 恰好新增 `1` 条包含 `"BoomFrame2"` 与 `"FaultyThrower.js"` 的 `ERR`；断言 `Fault_StatusText` **仍为 `"Fault:F1_OK"`**（异常前回滚生效），同时 `Script_StatusText == "Live:AES:F2:C0"`。
   - 将 `Mover_Actor` 设为 `SceneActive(false)` 推进 `1` 帧，再设回 `SceneActive(true)` 推进 `1` 帧：断言 `trace` 变为 `"AESDE"`（`onDisable` 与 `onEnable` 各触发一次，`onAwake` 与 `onStart` 未重跑），且期间 `FaultyThrower` 零额外报错。
   - 在 `Game` 视口分别点击 `Comp_ClickBtn` 与 `Legacy_ClickBtn`：断言 `Script_StatusText` 计数变为 `C1` 且 `Legacy_StatusText == "Legacy:1"`。
3. **死循环超时隔离检查**：
   - 在内存测试实体挂载 `while (true) {}` 脚本并推进 `1` 帧：断言单帧在 `< 150 ms` 内正常返回，该槽标为 `Faulted(ExecutionTimeout)`，健康槽继续推进。
4. **重复 Play → Stop → Play → Stop 纯净度验证**：
   - 点击 `Stop`：断言 `Mover_Actor` 回到 `(-3.0, 0.0, 0.0)`，三处 `UiText` 全部恢复 `"Edit:Idle" / "Fault:Init" / "Legacy:0"`，`scene_dirty == false` 且选中项保留。
   - 再次点击 `Play`（第 2 轮）推进 `1` 帧：断言重建了全新 VM，`FaultyThrower` 重新在第 `1` 帧输出 `"Fault:F1_OK"`，`CounterMover` 重新从 `"Live:AES:F1:C0"` 起步（无首轮残留状态）；再推进至 `30` 帧后点击第 2 次 `Stop`，断言与第 1 次 `Stop` 快照完全一致。
5. **既有 Canvas 2D MVP 样例回归**：
   - 打开仓库 `assets/canvas-2d-mvp/scenes/Main.mscene.ron`，执行 Play → 点击底部按钮 → Stop，断言计数与精灵换层与原基线完全一致。

### 6.3 Player 后台无窗口复现命令

所有临时日志与图像输出至 `tmp/docs-artifacts/testing-batches/script-lifecycle/`，禁止写入 `docs/`：

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/script-lifecycle'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

cargo test --locked -p me-asset -p me-script -p me-scene -p me-ui-bridge -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-script-lifecycle "$proof/editor" | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-script-lifecycle failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene = 'assets/script-lifecycle-mvp/scenes/Main.mscene.ron'

# 1) 零步进初态：Mover_Actor 在 (-3.0, 0.0) -> 像素 (424, 360) 为翠绿色，(640, 360) 为深色背景
& $player --project $project --scene $scene --width 1280 --height 720 --frames 0 --headless-capture "$proof/player-f00.png" 2>&1 |
    Tee-Object -FilePath "$proof/player-f00.log"
if ($LASTEXITCODE -ne 0) { throw "player f00 failed" }

# 2) 推进 30 帧 + 点击组件按钮与旧式全局回调按钮：虽第 2 帧 FaultyThrower 抛错，Mover_Actor 仍精确移至中心 (640, 360)
& $player --project $project --scene $scene --width 1280 --height 720 --frames 30 --simulate-click 440,650 --simulate-click 840,650 --headless-capture "$proof/player-f30-clicked.png" 2>&1 |
    Tee-Object -FilePath "$proof/player-f30-clicked.log"
if ($LASTEXITCODE -ne 0) { throw "player f30-clicked failed" }

# 3) 缺失脚本资产负向预检：将拷贝场景中的脚本路径指向不存在文件，Player 必须返回非零退出码
$broken = "$proof/editor/project/assets/script-lifecycle-mvp/scenes/BrokenMissingScript.mscene.ron"
& $player --project $project --scene 'assets/script-lifecycle-mvp/scenes/BrokenMissingScript.mscene.ron' --width 320 --height 180 --headless-capture "$proof/should-not-exist.png" 2>"$proof/missing-script.err.log"
if ($LASTEXITCODE -eq 0) { throw "expected non-zero exit code on missing script asset" }
```

- **Player 定量验收判据**：
  1. `player-f00.png`：像素 `(424, 360)` 为翠绿色（`G > 180, R < 60`），中心 `(640, 360)` 为深色背景（`R,G,B < 40`）。
  2. `player-f30-clicked.png`（注：`--frames 30` 推进 30 帧后依次执行两次 `--simulate-click`，共推进 34 帧，或由验证脚本按对应帧位置采样 `(640 + 4 * 7.2, 360) = (669, 360)`）：原出生点 `(424, 360)` 已变回深色背景，移动目标位变为翠绿色；`player-f30-clicked.log` 包含 `BoomFrame2` 单次隔离记录及两枚按钮的 `Canvas click:` 输出，退出码为 `0`；左上 `Script_StatusText` 与左下 `Legacy_StatusText` 像素均较 `f00` 发生更新，左中 `Fault_StatusText` 保持第 `1` 帧画面无脏写。
  3. 缺失脚本资产负向测试退出码非零，`missing-script.err.log` 明确包含缺失脚本路径诊断。
