# QuickJS 脚本槽执行优先级

任务 `task_41317b44`。承接 [组件生命周期](script-component-lifecycle.md) §2–4、[热重载](script-play-hot-reload.md) §2–3 与 [Inspector 多槽编辑](script-component-lifecycle-ue.md) §2、§5。适用于 Editor Play 与原生 Player 的组件槽调度。

## 1. 作者字段、Inspector 与归档

- `ScriptSlot.execution_priority: i32`，默认 `0`，支持完整带符号 32 位十进制整数。字段随槽 ID 保存，同模块挂在不同实体或同实体的多个槽上可各设不同值。移动槽只改变原始槽下标，资产重绑、停用或热重载保留优先级。该值属于槽元数据，独立于 JS `fields`、`reloadState` 与模块缓存键。现有脚本字段 `Paste Values`／重置不改优先级。场景或 Prefab 的整槽复制保留该值，并继续沿用复制目标的槽 ID 规则。
- Inspector 在每个展开槽的 `Script` 资产行下显示 `Execution Priority` 整数输入，提示 `Lower values run first in Fixed Update and Update. Equal values use hierarchy and slot order.` Edit 中含未赋值或禁用的槽均可编辑，Play／Pause／Step／调试暂停只读。200 逻辑像素下标签可独占一行，输入能看全 `-2147483648`，键盘焦点和错误可见。Enter 提交有限范围内的整数，Esc 取消；小数、指数、空值及溢出提示合法范围，保留旧值。有效变更经 `SetScripts` 事务只入栈一次，标脏，撤销／重做只改值。同值、拒绝输入、取消及锁定态均无事务。Prefab 使用既有整槽 `scripts.<slot_id>` 覆盖与恢复。
- RON 缺字段读为 `0`。场景、Prefab、Variant／场景中的已有整槽覆盖及 Cook 后成品均可往返，保留槽 ID、槽序、启用状态、资产绑定、字段与 `next_slot_id`。在基线 `MSCENE44` 上按实际合入版本升版。旧二进制解码须沿用各魔数原布局，尤其 `format/legacy/` 中当前直接引用 `ScriptSlot` 的历史记录，须改用对应冻结槽结构再显式转换为 `execution_priority = 0`。覆盖直接引用当前槽布局的早期版本、紧邻上一版及旧 RON；更早已冻结模型转换时同样补 `0`。

## 2. 排序与生效边界

正常 Play／Player 启动从已加载场景取值。每个 `Stage::FixedUpdate` 子步的 `onFixedUpdate` 和每个 `Stage::ScriptUpdate` 的 `onUpdate` 各自在既有同步／激活结算后建立派发快照，以 `(execution_priority, HierarchyOrder 或 u32::MAX, entity.to_bits(), slots 下标)` 字典序升序。等价实现可对既有完整顺序稳定按优先级排序。优先级对整个阶段的所有槽生效，因此子节点可先于父节点，后槽也可先于前槽。同优先级完整沿用原序；使用真实向量下标作为最终键。禁用、未分配、失活、移除及故障槽沿用既有过滤；快照中仍须按现有规则复核活动性和故障。已开始的派发不重新插队；宿主写入槽数据在下一次正常阶段同步后才影响新快照。普通调试暂停、错误隔离、变换阶段、物理前置及帧末全局 `onBatchUpdate` 的位置沿用原调度。

初始化与激活的 `onAwake`、`onEnable` 沿用层级／槽序，失活和销毁沿用既有逆序。正常实例的 `onStart` 在首次轮到该槽更新时，紧邻该槽第一次固定步或帧更新的调用机会，保留当前惰性标记（即使该阶段钩子未定义），因此多槽首次 `onStart` 的先后随该阶段派发顺序。重新启用同一实例不重复 `onAwake` 或 `onStart`，优先级变更也不改变实例标识、代号、状态或生命周期次数。Canvas、动画、物理事件和其他回调继续用各自原有路由与槽序。未到脚本阶段的 Edit、暂停刷新无更新，手动 Step 沿现有路径。

## 3. 热重载与会话恢复

- Editor Play 保存源码只改变候选模块修订。优先级取自同一个槽的场景元数据，候选的初始化、整组验证和旧代退休使用原有正／逆层级槽序。新代发布于首个合格固定步的脚本派发前，当步从最新发布槽建立优先级快照。每帧多子步也只提交一次。以现有事务规则处理失败候选，老代、原优先级与原实例继续运行。零固定步帧、暂停手动 Step、调试暂停保持原代；恢复后的常规固定步才允许发布。
- Stop 撤销未发布的源码候选，按旧生命周期退出已发布代，恢复 Play 前场景槽优先级、顺序、选中项、撤销栈与脏标。下一次 Play 从当时作者快照重建实例，读取已保存的最新源码。独立 Player 在会话加载时读取其成品中的优先级与脚本版本，通过重新加载／重启测试新修订，沿用其既有模块加载策略。

## 4. 双端真值与生命周期计数

共享固定夹具采用 `H=1/64 s`，在同一已 Cook 工程中回放 Editor Play 与 Player。`P` 为父实体，槽向量 `A(#41), B(#7)`，子实体 `Q` 的槽为 `C(#25)`；沿原 `HierarchyOrder` 其后为实体 `R` 的 `D(#9), E(#2)`。`A/B/C/D/E` 的优先级为 `10/0/-10/0/-20`，`E` 初始禁用。正常顺序基线是 `A B C D E`。`A`、`C` 使用同一脚本资产且各自记录槽和世代，`B/D/E` 不属于热重载组。每个脚本实现记录 `Awake/Enable/Start/Fixed/Update/Disable/Destroy` 的钩子，另置全局 `onBatchUpdate` 标记 `Batch`；每条记录包含会话、帧、固定步、事件序号、实体稳定 ID、槽 ID 与源码修订。以下 `Awake(A)` 等表示一条实际观测到的回调，`Fixed[C B D A]` 表示四条独立记录。

| 编号 | 操作及期望序列 |
| --- | --- |
| SP-01 跨实体及同实体多槽 | 启动依次 `Awake(A),Enable(A),Awake(B),Enable(B),Awake(C),Enable(C),Awake(D),Enable(D)`。首帧输入 `H/2`，固定步为 0，依次 `Start(C),Update(C),Start(B),Update(B),Start(D),Update(D),Start(A),Update(A),Batch`。再输入 `H/2`，`Fixed[C B D A] → Update[C B D A] → Batch`。再输入 `2H`，固定步连续两次 `Fixed[C B D A]`，随后一次 `Update[C B D A] → Batch`。从干净会话另以 `H` 起步，首个子步同样依次 `Start(C),Fixed(C),Start(B),Fixed(B),Start(D),Fixed(D),Start(A),Fixed(A)`，当帧 `Update[C B D A] → Batch` 全无额外 Start。 |
| SP-02 等值、边界与旧档 | 将所有优先级设 `0`、从缺字段旧 RON、从冻结旧二进制（早期和上一版）三路启动，双阶段均 `A B C D`。把父槽向量改为 `B A`，必要时交换同层实体的兄弟序，等值时随现有基线变动；不同优先级仍先比较优先级。独立用例将两实体设置相同 `HierarchyOrder`，核验按各端自己的 `entity.to_bits()` 排序。边界取 `A=i32::MIN`、`C=i32::MAX` 后，两阶段 `A B D C`，验证直接比较无溢出。 |
| SP-03 禁用、重启用与 Stop | 从干净会话按 SP-01 执行两个 `H/2` 帧（累计一个固定步），再禁用 `C`、启用 `E` 并输入 `H`。阶段先 `Disable(C),Awake(E),Enable(E)`，随后 `Start(E),Fixed(E),Fixed(B),Fixed(D),Fixed(A)`，帧更新 `Update[E B D A] → Batch`。再启用 `C` 并输入 `H`，下一步 `Enable(C)` 一次，`Fixed[E C B D A] → Update[E C B D A] → Batch`，C 无 Awake／Start 重播。退出逐槽 `Disable→Destroy` 的次序为 `E D C B A`。到退出时 C 总计 Awake=1、Enable=2、Start=1、Disable=2、Destroy=1，A/B/D/E 的这五类生命周期钩子各 1 次。按 `(Fixed,Update)` 计数，A/B/D 各 `(3,4)`，C 为 `(2,3)`，E 为 `(2,2)`。另跑始终禁用的 `E`，其七种槽回调均为 0。Player 用同样的会话关闭入口收集退出事件。 |
| SP-04 调整、保存与恢复 | Edit 将 `A` 从 `10` 改为 `-30`，下一 Play 或新 Cook 的双阶段序列为 `A C B D`，启动 Awake／Enable 顺序仍同 SP-01。撤销为 `C B D A`，重做回 `A C B D`。保存重开、Prefab 继承／覆盖恢复、旧场景迁移后再 Cook 都验证对应序列。Play 锁定的编辑请求无副作用，Stop 保留进入前的作者优先级、槽序、选中项、撤销栈与脏标。另用定向探针在同一步执行期间改槽值，当前快照仍用旧序，下一阶段用新序，现有实例代号与生命周期计数不变。 |
| SP-05 热重载成功与失败 | 从完成 SP-01 首个固定步的 Rev1 开始，保存只影响 `A/C` 的 Rev2。先执行零步帧，仍为 `Update[C₁ B₁ D₁ A₁] → Batch`。首个合格固定步，候选初始化 `Awake(A₂),Enable(A₂),Start(A₂),Awake(C₂),Enable(C₂),Start(C₂)`，发布一次；旧代退休 `Disable(C₁),Destroy(C₁),Disable(A₁),Destroy(A₁)`。当步 `Fixed[C₂ B₁ D₁ A₂]`，当帧 `Update[C₂ B₁ D₁ A₂] → Batch`，同帧再有固定步时顺序与修订相同且无重播。重复语法失败／初始化抛错，所有槽保持 Rev1、候选有效提交次数为 0、旧代退休为 0，后续回调顺序不变。另查暂停 Step 仍用 Rev1，Pending 时 Stop 后再 Play 读磁盘 Rev2 并正常初始化。Player 对同夹具分别启动 Cook 的 Rev1／Rev2，双阶段顺序相同，记录对应修订和单次启动生命周期。 |

SP-01 补查 `C` 无 `onFixedUpdate` 的变体，从首帧恰好一个固定步开始，`Start(C)` 在该步仍调用一次，`Fixed(C)` 无记录，首帧 `Update(C)` 不重播 Start。SP-03～05 中 `Batch` 单次且位于全部槽 `Update` 之后。退出和热替换的退休回调通过真实宿主派发观测收集，待发布的候选日志只在成功提交后计入业务序列；退休探针沿用只读保护，避免把故意拒绝的日志写入当成业务事件。各端同一输入至少重复两个独立会话，按稳定 ID 比对完整序列；只有 SP-02 刻意重复层级键的变体改用各端运行实体键。

## 5. 无头验收与候选复用

程序提供 `me-editor --nographics --verify-script-execution-priority <报告目录>` 及 `me-player --nographics --project <同一已 Cook 夹具工程> --script-execution-priority-report <报告目录>`。使用生产 ScriptPlugin、归档加载与 Editor Play／Stop 入口；失败返回非零。报告包含有效排序键、生命周期事件、源码修订、热重载提交点、Inspector 事务深度与场景指纹。以 Editor 离屏取证检查 SP-04 的 200 px 输入、范围错误和 Play 只读态。

QA 按同一集成提交或默认三特性批次复用 `tmp/shared-release-candidates/<shortSha>/` 的冻结 Release Editor／Player。仅当缺少同版候选时由候选单构建一次，记录双方 EXE、源夹具与 Cook 指纹。运行 SP-01～05，并复用已有脚本生命周期、热重载／调试器、Canvas／动画／物理事件回归。原始报告和视觉证据保存在 `tmp/docs-artifacts/script-execution-priority/`。
