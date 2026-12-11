# task_a3cddf3a Animator 二维方向混合树固定步夹具

依据 [二维方向混合树 §1、§4](../designs/animator-blend-tree-2d-directional.md)（BT2D-01、04）。本单交付源夹具和身份清单。旧双状态与单 Clip 控制组使用 `task_0b25da5a` 的 `92e9e49` QA 回执。单 Clip 双端 13 个检查点通过，旧双状态 F29／F30 断点通过，另外两个过渡场景因候选缺对应夹具和入口失败。该候选用于旧控制组。

## 资产与固定步入口

以下文件均在 `assets/animator-blend-tree-2d-directional/`。每个场景的同名 Controller 位于 `Animations/`。场景由 `PlayerHost`（501）驱动 Sprite（槽 1，510）和 Canvas UiImage（槽 2，520），作者切片均为 6、Opacity 均为 1。按 1/60 s 步进，F0 作为进入步。场景和 Move 的播放速度均为 1，固定步输入由验证驱动注入。

| `scenes/` 下的场景（后缀 `.mscene.ron`） | 固定步用途 |
| --- | --- |
| `BlendTree` | 初始 XY 为 (0,0)，C/E/N/W/S，关闭转移。覆盖 §4 F0–F9，幅度、角度、缝附近以及主导等权。 |
| `NoCenter` | 四方向，中心为空。零向量选 E，F0 发 E0。 |
| `TwoDirections` | 仅 E/N，中心为空。向 (-1,-1) 测跨缝 270° 扇区及等权。 |
| `MissingTracks` | N 替换为 `N-MissingTracks`，仅省略槽 2 的 ImageFrame、ImageOpacity，保留位置和 N0/N4。F3 预期 Sprite 3/0.75、UiImage 6/1。 |
| `Transition` | Go 从 F1 置真，Exit Time 1、线性 0.0625 s、离散权重 0.5。F12 以 Return 硬切。 |
| `ExitCutoff` | 过渡同上，Exit Time 0.75。F6 预期 C6、D0。 |
| `Interrupt` | Exit Time 1，Return 使用同长的线性 0.0625 s。F9 置 Return，读取冻结源与 E0。 |
| `Cook` | XY 默认 (1,0)，F0 选 E，W、C 权重为 0，独立的 `Fallback` 挂在 Move.motion_2d。无转移。 |

`Animations/` 包含配套 Controller 和 8 个 60 ticks/s Clip。所有 Clip 均带双显示轨，只有缺轨变体按上表省去两条轨。D 为 24 tick 的 Once Clip，x 恒为 100。回退 Clip 以 x=120、切片 7 单独标识。事件均发往槽 0，由 `Scripts/DirectionalEvents.js` 在 501 上的脚本槽 ID 1 接收。函数写入最后到达的名称，逐步顺序以引擎实际送达回执为准。

[机器可读身份清单](../../scripts/animator-blend-tree-2d-directional-identities.json) 给出 Clip GUID、逐 Clip 有序标记索引（`clip_events` 数组从 0 开始）、tick、槽和参数、脚本接收身份及各切片的纹理 GUID。文件 SHA-256 为 `f3428baf80e8791cef66579185e3b7035cce7c320c5fa4848090d10a4655a3a8`。

## Cook 样本

以 `scenes/Cook.mscene.ron` 为入口，在隔离 VFS 中分别查询并实际读取下表 Clip 与纹理。三个探针纹理各自独立，并且均在 `Directional.spriteatlas.ron` 的条目范围外。图集打包主纹理的 E、N、S、D 四片。基础场景与 Cook 场景的作者帧使用主纹理，三个探针纹理仅由对应 Clip 引用。

| Move 依赖 | Clip GUID | 传递纹理与切片 |
| --- | --- | --- |
| 零权重方向 W | `f8108806-fd4d-56e0-bdf3-99b0d9cca34f` | `Textures/WestFrame.png` #4 |
| 零权重中心 C | `808de8db-b13f-5b52-8040-31f0890e0143` | `Textures/CenterFrame.png` #1 |
| 回退 Fallback | `c05818e0-fab6-567d-aa78-3a07cb158410` | `Textures/FallbackFrame.png` #7 |

## 本次快速检查与待测

- `npm run check:asset-meta` 退出 0，扫描 101 项，缺失、未跟踪和错误均为 0。该命令对本夹具覆盖原生脚本；其余类型由下一项补齐。
- `python tmp/docs-artifacts/task_a3cddf3a/check-fixture.py` 退出 0。读取 Git 暂存内容，检查 30 对资产与 sidecar、30 个唯一资产 GUID、8 组场景与 Controller、8 个 Clip、7 个 PNG 切片、15 个事件身份，逐一核对 GUID 与路径、导入器、PNG 与切片范围、场景绑定及规格数据。证据在同目录 `fixture-check.txt`。
- `node tmp/docs-artifacts/task_a3cddf3a/check-events.mjs` 退出 0。直接加载 JS 模块，调用全部 15 个处理函数，另按 N4→N0 顺序调用，验证写入名称。证据在同目录 `event-check.txt`。
- `git diff --cached --check` 退出 0。验证原始输出留在 `tmp/docs-artifacts/task_a3cddf3a/`。
- 当前基线的 `AnimatorStateNode` 尚未实现二维字段。待 `task_355c47ae` 合入后，由 `task_54e7af1f` 在同一 Release Editor／Player 候选上跑 BT2D-04 固定步与事件取证、Cook 预检和隔离 VFS 读取。NaN／Inf、极值、次正规值、最短弧和不同 tick rate 按规格由运行时定向探针覆盖。本单没有双端实测或 Cook 结果。
