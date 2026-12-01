# 3D 物理事件、层过滤与句柄清理 · 第 1 轮接续大纲

制作人任务 `task_3faa5ed3`。程序接续 `task_65b0b247`，视觉接续 `task_30fda6db`。共同依据为 [系统规格](physics-3d-events-and-layers.md) 与 [编辑器规格](physics-3d-events-and-layers-ue.md)，均已入库 `f1c1d36`。

## 工作区核验

本节保留原接续轮现场。当前基线、归档顺序和四轨交付依赖见下方 `task_0f896a82`。

基线 `rewrite/v2@8670bf4f5bda98e233681e8d7cf474d2d07cc369`。`crates/me-physics/src/{lib.rs,world3d.rs}` 已注册 3D 固定步、刚体和基础射线，仍使用延迟组件式 `PhysicsHandle3D`，尚无规格所需的双向映射、事件资源、完整层过滤与清理管线。`subtask_c60f21ae` 为只读核查。以下可复用提交均未进入当前基线，祖先检查退出 `1`。

| 历史提交 | 接续文件及接口 |
| --- | --- |
| `d1f3027` / `subtask_50f2db69` | `crates/me-script/src/{physics_3d.rs,physics_3d_tests.rs,sdk_behavior.d.ts}`、`crates/me-scene/src/script_host/physics_3d.rs`。复用 `raycast3D`、掩码事务和四类脚本回调。适配 `QueryFilter3D`、`PhysicsEvents3D` 和固定子步事件游标，核对同子步重分类退出先于进入。 |
| `1b3781f` / `subtask_4be669c8` | `crates/me-scene/src/{physics_3d_transaction.rs,format/binary.rs,format/physics_3d_tests.rs}`。历史补丁写 `MSCENE20`，按合入时布局从当前 `MSCENE22` 或更新基线冻结并顺延，保留历史读档。 |
| `afaa9e9` / `subtask_a30bf35a` | `crates/me-editor/src/physics_3d/`、`crates/me-render/src/overlay_physics_3d.rs`。复用 Inspector、工程设置、掩码弹层、诊断与 Scene 3D 线框。 |
| `775fa7d` / `subtask_91023232` | `assets/physics-3d-events-layers/`、`crates/me-editor/src/headless_physics_3d.rs`、`crates/me-player/src/physics_3d_capture.rs`。复用四轨场景、静态真值及双端对账接口。历史脚本比较未变更双端，变更回放仅在 Editor，候选验收补齐同样的 Player 变更路径。 |

## 实现与候选验收

1. **共享运行时、归档与脚本。** 由原实现单负责 `me-physics`、`me-scene` 和 `me-script` 的共享契约。按系统 §2～4 实现实体／句柄双向映射和零步注册，`Stage::First` 清旧事件，固定子步按清理、同步、推送、求解、收集、回写执行。按实体对去重、保留子步因果顺序。使用 `u32` 双向与门，第 31 层无损。热改退场时即刻补发唯一 Exit 并唤醒邻居。仅删刚体时保留独立静态 Collider，删 Collider 或实体时立即排除旧句柄。保留现有 `raycast` 入口，新增过滤查询；默认跳过传感器，支持 F0。按包运行运行时、归档与脚本定向测试。
2. **Editor／Player 接线与四轨驱动。** 与共享实现并行迁移历史 UI 和固定夹具，联编时接入实际共享接口。负责 `me-editor`、`me-render` 的物理视图与 `me-player` 的采样入口。按 UE §1～5 接入创建、掩码、三轴重力、修复、Scene 3D 线框和 Play／Pause／Step／Stop。两端在同一固定步边界施加 F45 掩码清零和实体删除，禁止各自使用不同前置状态或独立时钟。保留 F0／F30／F60 未变更对照，并在变更段对账 F46／F90、射线和累计事件。
3. **独立 `candidate-validation`。** 仅从含两份实现的同一固定提交构建一次 Release Editor／Player。执行系统 §5、UE §5.2～5.3 的跨包回归与四轨测试。入口 `python -B assets/physics-3d-events-layers/verify.py --editor <候选Editor> --player <候选Player> --capture`，复用 `--nographics --verify-physics-3d`。按 `775fa7d` 夹具实体清单使用 F0 的 9 刚体／11 碰撞体及墙删除后的 8／10，替代系统表中汇总的 7／6。事件顺序和次数完全一致，位姿误差不超过 `1e-5`。验证 Layer 31、单向穿透、热改退出、组件及实体删除、多子步去重、F0 射线、旧场景与 Stop。记录提交、双端 SHA-256、命令、退出码、P3D-01～12 实测与原生待测到 `docs/testing-batches.md`。
4. **视觉 `task_30fda6db`。** 使用候选单提供的 Editor 与四轨回执，按 P3D-01～P3D-12 记录真实界面与运行反馈。核对 Layer 31 可达、掩码取消与互认、传感器、无效层修复、Scene 3D 线框隔离、200 px 布局及撤销。登记原生点击拾取、Gizmo 拖拽、混合 DPI 和旧 PBR 画面／性能的实际覆盖与待测项。

## 制作人任务 `task_0f896a82` · 当前交接

核验点为 `rewrite/v2@f48984e`，接续 `task_65b0b247`。以系统 §2～5、UE §1～5 为共同验收依据。以下可复用提交均可读，当前 HEAD 的祖先检查均返回 1。

| 交付 | 复用与联编顺序 |
| --- | --- |
| 共享核心 | 先适配并移植 `9fb7909` 的固定子步、反向句柄、事件与过滤查询，提供 `PhysicsEvents3D`、`QueryFilter3D`、F0 注册及 World 重置。保留旧射线入口与默认跳过传感器。 |
| 场景事务与归档 | 在共享组件和重置接口上适配 `1b3781f` 的场景设置、捕获／加载、事务及 Stop 恢复。历史支线写 `MSCENE20`，当前主线写 `MSCENE24`。冻结合入时主线布局并顺延，按本轮基线冻结 v24、写 v25；若并行模块先升版，继续从实际版本顺延。保留 MSCENE22 Canvas、MSCENE23 粒子翻页、MSCENE24 正交相机的字段级读档见证，兼容旧 RON 和历代读取路径。 |
| QuickJS | 共享事件和查询接口稳定后复用 `d1f3027` 的脚本方法和四类回调，参考 `630395d` 已接 `9fb7909` 的适配，按实际差异择用。验证固定子步消费、同子步退出先于进入、无重复派发与掩码写入事务。 |
| Editor／Player 宿主 | 可并行迁移 `afaa9e9` 的编辑 UI、设置与 Scene 3D 线框，以及 `775fa7d` 的夹具、侧车、捕获接口和对账器。在共享核心与场景接口就绪后联编，两个宿主统一接入实际固定步及同一变更输入。 |

### 四轨候选与原生走查

- 无变更路径继续核对 F0／F30／F60。变更路径从同一夹具初态运行，Editor 和 Player 都在 F45 末将 `Gate_Platform.collision_mask` 清零、销毁 `Blocker_Wall`。两个宿主在 F46 验证唯一 `CollisionExit3D` 与 `TriggerExit3D`、唤醒穿台、旧句柄移除和射线立即命中 `Back_Target`，并对账 F90 位姿、射线及累计事件。以夹具实际组成作为计数真值，F0 为 9 刚体／11 碰撞体，删除后为 8／10。双端规范化事件顺序及次数完全一致，逐项位姿误差 ≤1e-5。
- 核心、归档、脚本和两个宿主就绪后，独立 QA 按系统 §5、UE §5.2～5.3，从同一提交构建一次 Release Editor／Player，运行跨包回归和 `python -B assets/physics-3d-events-layers/verify.py --editor <Editor> --player <Player> --capture`。候选交付包含双端 SHA-256、命令、两条回放的逐步证据、MSCENE22～24 见证和 P3D-01～12 实测，台账写 `docs/testing-batches.md`，原始证据留在 `tmp/docs-artifacts/testing-batches/physics-3d-events-layers/`。
- `task_30fda6db` 使用同一 Release Editor 和四轨回执，回填 P3D-01～12 的实测或引用。原生记录包括掩码与 Layer 31、传感器、无效层修复、三档及 200 px 窄栏、Scene 3D 线框隔离、鼠标拾取／Gizmo 透传、Play／Stop。混合 DPI 与旧 PBR 画面／性能按实际覆盖记载，未执行项写明缺少条件。

本轮从 `775fa7d` 读取对账器执行 `--self-test`，退出 0，位姿、等价四元数、射线格式、事件顺序及重复检测通过。集成、真实四轨及桌面验收待执行。

## 原接续轮自测

`python scripts/check-arch.py` 通过，覆盖 23 个 crate，17 项文件尺寸软告警。从 `775fa7d` 临时提取夹具执行 `python -B assets/physics-3d-events-layers/verify.py --self-test`，退出 `0`，覆盖位姿、等价四元数、射线格式、事件顺序与重复检测；临时夹具已清理。运行时编译、双端真实物理及原生走查待接续执行。
