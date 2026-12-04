# task_ed7bd9d8｜2D 虚拟相机验收夹具与驱动

实现依据为 [虚拟相机规格 §4–5](../designs/camera-virtual-2d.md#4-公共夹具与验收矩阵) 和 [相机栈规格 §5](../designs/camera-stack-2d.md#5-验收夹具与像素真值)。确定性 RON 和 JSON 由脚本生成，在独立回放目录展开，生成物留在 `tmp/docs-artifacts/`。

## 验证范围

| 用例 | 驱动覆盖 |
| --- | --- |
| VC-01 | 双视口各 15 帧，首帧同分互换创建顺序及槽位，运行中保留同分目的，删除后重用 ECS 槽位、撤销重连、Base 失效和 Pixel Perfect。 |
| VC-02 | §4 原表、0 步硬切、零步后两步、仅源失效、暂停／单步／Stop。 |
| VC-03 | 每帧核对固定步数、尺寸、Base 稳定 ID、XYZ、朝向和半高；F3/F4 验算两档视口及 F3 Resize 时的投影，并在 PNG 上定位世界标记中心。 |
| VC-04 | 逐帧核对一 Clear、两 Load 和一次全局 Canvas；检查对照及虚拟驱动的中心色、Q 四点和唯一点击、透明次序与层掩码、Resize 和零尺寸取消、WorldSpace 归属与辅助目标隔离。独立 WorldSpace 夹具检查跨切镜的旧坐标释放、新坐标点击和 Base 失效取消。 |
| VC-05 | Editor Inspector 的预演、优先级提交、拖拽提交、Undo／Redo、Esc、保存重开、Play／Stop、引用删除和撤销、两种档案往返、旧格式及 Prefab／复制绑定；Player 复用 Editor 保存文件的原始字节。 |

驱动先逐端对独立真值，再比对取景、投影、提交顺序和输入事件，并记录每帧整图最大 RGB 与 alpha 差异。规格采样点逐端判定，整图差异作为诊断指标。世界标记使用独立场景，以免半透明 Overlay 改变标记颜色和可见质心。

## 程序接入约定

以下为本任务的交接接口。在集成候选上确认程序消费同一份输入并生成回执。用 `--preflight` 生成完整请求并查看脚本中的判定。

- 入口为 `--verify-virtual-camera-2d <scenario.json> <output-dir>`，Editor 加 `--nographics`。场景路径相对于输入，Base 为 `1`，虚拟相机为 `10/20`，跟随目标为 `11/21`，Overlay 为 `30/40`。普通场景 RON schema 为 `52`，沿用 `Entity(stable_id)`。虚拟字段暂用 `virtual_camera_rig_2d` 的 `cameras` 二元组和 `virtual_camera_2d`。
- 帧对象提供 `fixed_steps` 和有序 `actions`。动作由 `kind` 区分，稳定实体 ID 用 `id`。`slots`、`overlay_order` 有 `ids`，`move` 有 `xy`，`resize` 有 `extent`。`active` 表示实体活动，`undo_delete` 恢复原身份，`spawn_reusing_slot` 必须实际复用 `removed_id` 的运行槽位并使用新稳定 ID。`session` 取 `pause/step/stop`。`pointer` 的 `phase=down/up` 与 `xy` 走该帧正式 Canvas 路由，使用该帧已发布的投影。同帧顺序必须保留。DPI 与渲染倍率为 1，关闭 MSAA、光照及色调映射。
- `frames.json` 是对象，提供 `case_id`、`host`（`editor/player`）、实际读入的文件指纹 `scenario_sha256`、`scene_sha256`，以及 `frames` 数组。每帧使用规格 §5 字段，朝向为 XYZW 四元数，即时稳态用 `0/0`，无 Base 时 `base_id`、位姿、朝向和半高为 `null`。`extent` 始终是物理尺寸。`probes_px` 以探针名为键，世界 `(8,3)` 键为 `world_8_3`。`passes` 使用脚本 `STACK` 的颜色提交对象。`input_events` 只列该帧实际新增的 Click／Cancel，包含 `kind`、`target_id`、`camera_id`。`canvas_owners` 为实际呈现的 Canvas 根 ID 到对应相机稳定 ID 的映射。Pixel Perfect 冲突帧上报 `diagnostics=["base_pixel_perfect"]`。
- `capture` 为 `frame-NNN.png`，要求实渲染 RGBA8，零尺寸用 `null`。`inspector` 动作用 `operation` 指示同名真实 Inspector 操作并上报 `author` 快照，字段及验收步见脚本 `AUTHOR`。`author_scene_sha256` 对作者内容计算，供预演和退出操作比较。`duration_drag` 从 4 拖到 6 并只提交一次。Prefab 与复制各上报 `virtual_ids`、`target_ids`、`slots`、`follow_targets`。Editor 在其输出目录导出 `author-saved.mscene.ron`，回执根记录 `saved_scene_sha256`，Player 读取该文件的逐字节副本。
- Release `candidate.json` 采用现有冻结字段 `source.commit`、`source_after`、`build_exit`、`profile`、`target`、`artifacts.me-editor.sha256`、`artifacts.me-player.sha256`。驱动核对工作树输入与冻结提交及两端 SHA-256，记录命令、退出码、日志及回执指纹。

## 实际校验

- `python -B scripts/verify-virtual-camera-2d.py --preflight` 退出 0。21 个场景、134 个回放帧描述，两次生成逐文件 SHA-256 一致。已核对场景稳定 ID 唯一性、绑定存在性、JSON 回读和 F3/F4 投影检查点。
- `python -B tmp/docs-artifacts/task_ed7bd9d8/check-negative-receipts.py tmp/docs-artifacts/task_ed7bd9d8` 退出 0。合成的有效回执检查退出 0。错误半高、错误场景 SHA-256、错误宿主、缺帧、缺 PNG、冻结前后来源不一致各退出 1。
- 本地证据 `tmp/docs-artifacts/task_ed7bd9d8/run-682032b813f6/receipt.json`，SHA-256 `1d4a049094ac43d11571408e21f049610d16dfb8e73b7188a11315f1953f9507`。同目录含展开后的请求及负例。
- 待候选批次执行 `crew-build -- python -B scripts/verify-virtual-camera-2d.py --editor <Editor.exe> --player <Player.exe> --candidate <candidate.json> --output tmp/docs-artifacts/task_ec440f35`。程序工作树尚无该入口，当前已实测离线预检和驱动拒绝路径。虚拟组件 RON 字段、实际 JSON 回执、截图和 Inspector 输入仍需以集成候选验证。
