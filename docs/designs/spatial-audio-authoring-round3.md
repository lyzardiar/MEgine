# 第 3 轮活动音频监听器与空间衰减交接

任务 `task_75fdee39`。现有设计与 UE 的验收编号继续适用。本交接固定当前场景归档的兼容口径、运行时与作者工具的共享接口，以及 `mixer-ui` 的修改顺序。[功能规格 §1～4](spatial-audio-authoring.md) · [UE §1～5](spatial-audio-authoring-ue.md)

## 1. 场景、预制体与 Play 快照

当前工作树基线 `4ea09e7` 使用场景版本 `57` 和二进制魔数 `MSCENE57`。`EntityRecord` 已持久化 `audio_source` 与 `audio_listener`。`SerializedAudioSource` 已包含路由、距离与播放配置，沿用其字段布局和默认值。`SerializedAudioListener` 当前为单元结构，已发布的 RON 存在 `audio_listener: Some(())`。实现合入时用当时的最新版本 `N`，冻结该版二进制布局，再升 `N + 1`。按当前基线为 `57 → 58`。在 `format/legacy` 留存独立的旧单元监听器归档类型，检查所有引用现用类型的历史解码器，确保 rkyv 仍按各版本原布局解码，再显式升级。

| 归档输入 | 加载与重存判据 |
| --- | --- |
| 没有监听器字段的 RON 场景或预制体，以及旧二进制未挂监听器的实体 | 组件保持缺省，保存时该字段继续省略。加载保持 `scene_dirty == false`，相机层级原样，空间音源按原点回退。 |
| 历史 RON 的 `Some(())` 或旧二进制中的单元组件 | 保留原实体上的组件，迁为 `enabled = true`。验证实际已发布的 Mixer 场景 RON 与从升版前生成的 `MSCENE57` 固定夹具。 |
| 新版 `Some((enabled: false))`、`Some((enabled: true))` 或 `Some(())` | 具名状态保留显式值，缺省 `enabled` 为 `true`。新格式写具名状态，RON、BIN、Prefab 与 Play 快照共用同一作者态语义。 |
| 历史音源与混音数据 | 保留 `clip`、`bus`、`output_group`、距离、循环、优先级、`play_on_awake` 与场景快照覆盖。未绑定分组保持未绑定，孤儿分组保留 ID。运行期参数消毒保留原作者值，显式归一化才修改。 |

复用 `SceneAsset` 与音频场景事务，把监听器状态纳入实例化、收集、预制体及撤销／重做。`Play` 关闭共享独占试听；`Pause` 冻结游标；48 kHz 下 `Step` 推进 800 帧；`Stop` 同帧关停语音，恢复作者场景、选择、撤销栈和脏标。瞬态播放位、语音、游标及仲裁告警去重状态留在运行会话。新建场景与 Player 内置演示的主相机可默认挂载监听器，辅助相机保持显式挂载。见功能规格 §1.2～1.3、§3.3、SP-06。

## 2. 共用仲裁、空间同步与夹具切换

`me-scene` 在层级顺序和世界变换更新后、音频同步及本帧混音前提供 ECS 候选数据，运行时、编辑态读数和范围叠加共用 `me-audio` 的解析器。`me-audio` 保持零 `me-render`／`me-gpu`／`me-scene` 依赖。独立 ECS 只运行 `AudioPlugin` 时复用同一解析器，以 Tier 0 和可用的 ECS 层级顺序为默认输入。候选每次从当前世界刷新，启动时登记的 ID 缓存无法覆盖动态创建、删除和相机开关。

- 候选需有有效层级、启用的监听器及已传播的世界变换。独立监听器与 `Camera3D.active == true` 同属 Tier 0，待命相机监听器属 Tier 1。按 `(tier, hierarchy_order, record_id_or_entity_bits)` 升序取首项，缺序取 `u32::MAX`，缺稳定 ID 取实体 bits，键碰撞时用实体 bits 最终决胜。姿态取获胜实体的世界位置和矩阵第一列右轴，非有限或退化的右轴回退 `+X`。Scene 观察相机保留在视口侧。
- 冲突列表只包含胜出层，按裁决顺序向 Inspector 和验收报告提供稳定 ID 或实体 bits。按会话对同一冲突集合去重。零候选同帧回退世界原点与 `+X`，仅在 Play 中有在播空间音源时记录一次 `NoActiveListener`。编辑态通过同一解析结果展示状态。
- 复用 `compute_spatial_gain_pan`、`linear_to_decibels`、活动语音同步与 Mixer 路由。消毒后连续更新同一语音，以 `1e-4` 死区和 `10 ms` 平滑更新增益与声像。`distance >= max_distance` 时保持语音与游标推进并满足采样静音阈值，移回范围后连续恢复。非空间音源保持作者音量、声像居中。
- `SP-04c` 按表禁用东侧监听器并启用吊麦，西侧待命监听器留在 Tier 1。`SP-05a` 单独布置前置状态，先禁用或移除西侧和吊麦监听器，仅保留东侧；删去东侧后才断言原点回退，随后由新监听器同帧接管。这样分别覆盖待命回退与零候选回退，见 `L-SEL-08/10` 与 `SP-04/05`。

## 3. AudioSource Inspector 与 mixer-ui 修改顺序

1. 以已合入的 Mixer 路由为共享基线。对齐 `crates/me-editor/src/inspector_audio.rs` 对 `inspector_audio_routing::build` 的调用，以及 `inspector_audio_routing.rs` 的分组拾取、失效回退、打开 Mixer 和键盘焦点。如果同批还有 `mixer-ui` 改动，先集成它对这些共享入口的修改，再由空间作者工具任务接手共同文件。当前工作树已有路由入口，可据此开展程序任务。路由作用域见 [Mixer UE §2.3、§3～5](audio-mixer-snapshots-ue.md)。
2. 空间作者工具沿用 `Fold_Audio` 与 `Fold_AudioLst` 两个入口，保留 Clip 后的 `Output Group` 路由区。空间项在现有通用播放字段后接入，范围图和恢复控件按 UE §2～3 落位。Scene 半径手柄与 Inspector 距离字段共用校验与事务提交；侧栏在 200 px 下各区使用单列宽度，数字输入焦点屏蔽全局单键。复用共享独占试听槽，编辑态默认非空间并沿用所选混音分组。Mixer 资产撤销归其面板，音源路由与监听器、距离编辑归场景撤销栈。见 UE §1～4、SAAU-01～08、SAAU-12。
3. 同一候选检查两类回归。`AMX-04/05/11` 覆盖路由回退重绑、共享试听、200 px 与键盘操作；`SAAU-02～08/12` 覆盖距离联动、监听器冲突／回退、单步撤销、Scene／Game 隔离及窄栏布局。共享 Inspector 与作者事务只由 Editor 程序单写入，夹具单与视觉走查消费这些接口与产物。

## 4. 交付与采样验收

- 场景、侧车与可再生音频夹具遵循功能规格 §4.1～4.2；夹具可并行制作。运行时单交付迁移、共享仲裁及 Player 逐步采样入口，Editor 单在其接口上交付作者工具与离屏采样／抓帧入口。两单各自做定向检查并记退出码。
- QA 在实现与夹具集成后，按当批主干提交复用或冻结一份 Release Editor／Player 至 `tmp/shared-release-candidates/<shortSha>/`。候选清单记录提交、实际二进制路径及 SHA-256；验证回执记录命令、退出码、用例和可定位的原始产物。统一离屏覆盖 `L-SEL-01～10`、`SP-01～06`、`SAAU-01～12` 和 §3 的 Mixer 回归。Player 现有 `--headless-audio-capture` 参数收 WAV 路径，另输出结构化回执；UE 走查以候选回执的实际命令重现。
- `SP-01～05` 在 Editor 与 Player 各自按 60 Hz 推进并核对 `frames[512..768)` 的双声道峰值和 RMS，误差限 `1.5e-3`。固定步回执绑定操作、监听器状态、语音 ID／游标和采样窗口；仅静态场景录音无法证明切换与不断流。`SP-06` 对账双端归档和编辑器生命周期。视觉走查引用同批候选与离屏抓帧，临时证据写 `tmp/docs-artifacts/spatial-audio/`。
