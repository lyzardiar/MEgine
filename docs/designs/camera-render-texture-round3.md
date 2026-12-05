# 第 3 轮｜2D 相机输出渲染纹理与 Canvas 采样

任务 `task_49b2507e`。行为与像素真值沿用[功能规格 §1～4](camera-render-texture.md)及[作者体验 §2～5](camera-render-texture-ue.md)，资产创建与草稿编辑沿用作者体验 §1。以下接口核对基于 `14aafe0`，并落实本轮接入边界。

## 1. 已合入接口与本轮接入点

| 能力 | 已合入接口 | 本轮接法 |
| --- | --- | --- |
| 主屏相机堆叠 | `me-render/src/extract.rs::extract_scene_system`、`camera_stack_2d.rs::CameraStackPlan2D::build` | 按组件存在性划分主屏与辅助相机。主屏候选、堆叠成员与冻结回放均遵守此边界。清空目标保留辅助身份，显式 `[Main]` 移除组件才重新参与主屏选择。活动辅助相机按规格 §2.1 独立裁决。 |
| Pixel Perfect | `me-render/src/frame_camera.rs::frame_camera`、`pixel_perfect.rs::pixel_perfect_layout` | 辅助相机以实际分配的 `[w_eff, h_eff]` 重算投影、整数倍率和裁剪。主屏继续使用自己的输出尺寸。 |
| Canvas 图像 | `me-scene/src/canvas.rs::UiImage`、`me-ui-bridge/src/canvas_draw.rs::draw_commands`、`canvas.rs` 的呈现相机路由 | 渲染纹理是独立采样源。辅助遍历分流后再生成图元，反馈告警在裁剪通过后登记。主屏栈缺席的辅助相机不能作为主屏呈现相机。已由活动辅助相机绘制的专属画布在主屏静默分流，其余显式绑定沿用 `CameraNotPresented`。现有 Sprite 与九宫格字段贯穿保存和清除。 |
| Frame Debugger | `me-render/src/frame_debugger.rs` 的捕获、冻结回放与附件元数据以及 `me-editor/src/frame_debugger_actions.rs` | 同一帧捕获离屏生产、发布和主屏消费，辅助 Pass 排在主屏前。冻结回放使用该次捕获的资源状态与写入顺序，保留 RT 名称、附件尺寸、槽位和逐步截断预览。Frame Debugger 继续使用视口 `6`。 |
| 归档与预览编号 | `me-scene/src/format.rs`、`format/binary.rs` 当前为 `57 / MSCENE57`。Tile Inspector 在 `me-editor/src/tile_inspector_preview.rs` 已使用视口 `7` | 归档按落地时刻实取 `N` 冻结并升到 `N+1`，基线未变时即 `57 → 58`。RT 资产预览分配 `RT_PREVIEW_VIEW_ID = 10`，接入 compositor 的独立预览分支，保持 Tile Inspector `7` 与 Frame Debugger `6` 的原路由。 |

## 2. 程序产物边界

- **资产、归档与构建闭包**。实现资产与侧车、P0～P5、`CameraTargetTexture`、`UiImage` RT 字段、三条 Prefab 覆盖键及场景／Prefab 捕获与恢复。新增二进制历史分支前冻结当期真实 DTO 布局，固定旧 RON／BIN 均经正式加载入口验证，旧档主相机角色和 Sprite 行为保持原样。无引用对象的 RON 省略新增字段。提交 `CanvasComponentEdit` 所需的类型化事务入口，以及作者界面和运行共用的类型化状态契约。资产扫描不碰 GPU。Windows、WebGPU、Android 共用 RT 依赖可达性检查，坏引用构建退出 `3`，合法描述符连同侧车原样带入。Cook 只做元数据校验。按功能规格 §1.2、§3.3 接入资产门禁。
- **双端生产与消费**。负责 `me-gpu` 槽位、`me-render` 调度与缓存、`me-ui-bridge` 图元路由、`me-script` API、Editor compositor、Player presentation 和 Frame Debugger。独立 attachment/sampled 纹理、写栈截断、同帧 Resize、S0～S4、资源回收、Android 挂起／恢复和 Play／Stop 由共享运行逻辑驱动。Editor 同帧多视口与独立 Player 首帧共享流程，各自的阶段 1 只执行一次。主屏输入及 Editor Gizmo 不进入离屏输出。运行侧发布 GUID／相机／消费者对应的状态、有效尺寸、驻留与槽位、竞争胜者和告警事实，供 Inspector 与探针查询。以类型化只读接口接入本轮新增的预览槽 `10`，运行态不通过 UI 文案反推。
- **作者界面**。负责资产创建、草稿校验和 Apply／Revert、相机／图像 Inspector、选择器、拖拽、诊断动作与窄栏。资产、相机和图像界面分别消费共用类型与运行状态，本地操作经过正式编辑事务，拒绝操作零事务，撤销／重做各一步。作者模块发出视口 `10`，由运行单接入 compositor。正立预览、附件与状态取自同帧已发布纹理。至少覆盖 `1600×900`、`1024×720` 和 `880×640` 下的 `200 px` Inspector。作者单提供 `--nographics --verify-camera-render-texture <out_dir>` 的注册与作者检查，运行单提供该入口调用的运行探针（双夹具状态、抓帧、WGPU 错误域和 Frame Debugger 证据），双方分别维护 `headless_render_texture` 下各自子模块。

状态交接口径沿用功能规格 §2.1～2.4、§3.1～3.2 和作者体验 §2.2、§3.2。未绑定、无效、空闲、生产和回边状态保留独立语义。尺寸同时提供请求值和有效值。预览与诊断以最新已发布帧为准。按原规格执行架构门禁和模块预算，`textures.rs` 与 `controls.rs` 零净增行。

## 3. 夹具、冻结候选与验收

- **视觉夹具**。在 `assets/camera-render-texture/` 交付可重复生成的 `IsolationAndResize.mscene.ron`、`FeedbackLoopAndRecovery.mscene.ron`、确定性资产和配套侧车。以功能规格 §4.1～4.3 的锚点、RGB、透明底及容差为真值，另提供固定原 Sprite 切片与九宫格恢复见证。生成器、探针表和状态变换以版本控制中的纯数据／脚本提供，运行副本由验收入口写入临时工程。S1-B 由脚本 Resize 的同帧结果见证，Stop 首帧回测 S1-A。S2-5 在副本中改绑监控图像为缺失目标，保留可撤销恢复的合法基准。
- **共享候选**。资产归档、运行、作者入口及夹具合入同一验收提交后，由 QA 按同一主干提交或同批默认三特性复用一套 Windows x64 Release Editor／Player，构建闭包预检使用同批 CLI。冻结到共享 `tmp/shared-release-candidates/<shortSha>/`，记录源码提交、清单、二进制哈希及证据路径。程序各单只做定向校验。
- **自动化验收**。对照作者体验 §5 CRTU-01～12 记录实际通过、失败与未执行项。运行六个合法状态 × `1280×720`／`1024×768` 的 12 对全画幅对比，每对 `MAE_RGB ≤ 0.50`、`MaxChannelDiff ≤ 2`。同步校验小地图 40,000 像素零主 HUD／主世界污染、Resize 同帧正样本、回边五帧一次告警且 WGPU 验证错误为零、透明空闲与恢复、S2-5 Player 非零且无 PNG、旧 RON／BIN、原 Sprite 恢复及 Play／Stop。UI 布局的 `200 px` 与运行的双分辨率分别采证。
- **视觉走查**。消费同批冻结候选及 QA 回执，用无头捕获复核资产面板、相机与图像绑定、Frame Debugger 和窄栏。以 CRTU-02～11 对读交互及图像证据。原始输出只放 `tmp/docs-artifacts/`，清理临时工程、烘焙缓存及大图，仅保留供下游消费的精简证据和复现命令。
