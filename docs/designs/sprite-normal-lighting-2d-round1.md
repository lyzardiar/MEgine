# Sprite 法线与 Light2D · 方向光场集成及双端验收

本轮 `task_6c85801c` 接续程序任务 `task_6c197851`，固定 Release 候选供 `task_e3686917` 走查。共用 [系统规格 §2～4.3](sprite-normal-lighting-2d.md) 与 [编辑器规格 §2～5](sprite-normal-lighting-2d-ue.md)。本轮核验主线为 `rewrite/v2@f48984e`。

## 1. 已交付能力与可复用提交

| 提交或回执 | 本轮使用方式 |
| --- | --- |
| `696b9e0` 与 [前置验收台账](../testing-batches.md) `task_af1426a5` | 已在主线。复用 `SpriteAssetIndex::resolve_normal_pair`、`SpriteAssets::resolve_normal` 和 `normal_status`，保留独立纹理采样、线性图集、散图／平面回退、Cook 依赖收集和 Player 预检。沿用原 33 项定向结果作为前置证据。 |
| `b117dc5`／`9a84f32`，回执 `b944f6b` | 同一 GPU 补丁的两个版本，择一接入。复用 `crates/me-gpu/src/{lightmap_2d,ordered_quad}` 的四切片 MRT、双纹理页绑定、有序流与 GPU 测试。 |
| `aaa7aa5`，回执 `175bb49`，早期用例 `1e979c1` | 复用字段、默认值、校验及历史读档用例。支线使用的 24 号已被主线正交相机占用。从合入时的实际布局向后分配，当前预期冻结 v24、写出 v25，保留粒子翻页 v23 与全部既有读取路径。 |
| `201c9f9`，早期实现 `2c1a2d7` | 优先复用已基于相机布局的 Sprite Importer、Light2D Inspector、图集面板与手势补丁，接通真实运行时采样和诊断。 |
| `cb6e615` | 复用 `assets/sprite-normal-lighting-2d/` 十对夹具与侧车、`crates/me-editor/src/headless_sprite_normal_2d.rs`、`scripts/verify-sprite-normal-2d.py`，保留固定 GUID、坐标和闭式真值。 |
| `965faf9` 与 `4b1d2a4` | 已合入的旧 Light2D 基线及 `task_21c2b121` 回执。验收单记录实际使用的旧 Editor／Player 提交与指纹。 |

## 2. 程序集成和夹具就绪

- 将方向光场接入共享 `World2dDraw` 和 `crates/me-render/src/frame_2d.rs`，让 Editor Scene／Game 与 Player 共用接线。按系统 §2 保留镜像、负缩放抵消和旋转的切线基，主图／法线 UV 各自采样。有效法线 Lit 启用四切片 MRT，无激活法线 Lit 时使用原单切片。硬阴影沿用模板约束。法线 Lit、平面 Lit、Unlit、瓦片及粒子按既有世界画家序提交，只按相邻绑定页拆批。Overlay 不参与世界光照。
- 按系统 §3 和 UE §2～4 接通绑定、清除、Fix Now、重导入、环绕预览、双页状态、Normal Scale、Height、Lighting 和 Frame Debugger。侧车与场景事务独立。验证滑条单笔撤销、Esc 零事务及 Play／Pause／Stop 恢复干净或预脏状态和历史栈。历史 RON 与二进制补齐 `1.0`，只读打开不置脏，并保留 v24 相机与 v23 粒子数据。
- 将四场景和验证驱动接到真实 Editor／Player 入口，检查事务、归档与采样状态来自实际代码路径。合入夹具时资产与 `.meta` 成对，保留 GUID。交付集成提交、可执行入口和定向检查结果后，启动统一 Release 验收。

## 3. 固定 Release 候选与独立验收

QA 使用集成提交及已就绪夹具统一构建一次 Release Editor／Player／Cook CLI，登记源码与三程序 SHA-256、配置、后端及启动命令。运行系统 §4.3 和 UE §5 的四场景及相关跨包回归。冻结产物在验收和视觉走查之间共用。验证驱动入口如下。

```powershell
crew-build -- python -B scripts/verify-sprite-normal-2d.py --candidate <SHA> --binary-dir <Release目录> --baseline-editor <旧Editor> --baseline-player <旧Player>
```

按 UE 的 NL-03～05、NL-07～08、NL-12 锁定镜像旋转、混排像素与实际顺序、硬阴影本影、Overlay 零差异和异常平面回退。分别验证主图／法线的四种独立驻留组合，以及散图、pad=2、pad=8、删除线性页回退四阶段的双端差值绝对值 ≤1 LSB。旧场景、旧图集像素相机及既有 Light2D／硬阴影同配置对照零像素退化。运行架构和资产配对门禁，保留实际退出码及逐项证据。摘要登记 `docs/testing-batches.md`，原始验证产物存 `tmp/docs-artifacts/`。

## 4. 原生走查

`task_e3686917` 使用 §3 候选 Editor、夹具和像素证据，按 UE §5.2 的 NL-02、NL-05～11 逐项回填实际操作、结果、候选和证据。核对绑定／清除／恢复、重导入、双页诊断、独立 Scene／Game 预览、事务、播放恢复与 200 px 窄栏。DESK-NL-01～03 分别记录真实鼠标拖入及环绕、原生 Scene 拖光经过遮挡体、混合 DPI 切换后窄栏点击。按实际覆盖标明通过、失败或未执行及其条件。

### 制作人退回复验（`task_8aa1b31f`）

复算 Windows x64 Release Editor `711f445` 的 SHA-256 为 `400ce88ef5c75114aeac325d4cf4966fe64c471f08e907ead688ca143a068b24`，复核前轮 ZIP 的 20 个资产及侧车和 6 份 QA 回执指纹。从原 ZIP 展开四份独立工程，用同一 Editor 执行 `--project <工程> --scene <场景> --hub-result <回执> --nographics`，四次均退出 `0` 并返回 Editor Ready，源文件指纹保持。另用 QA 的 `07c9db0` 冻结 CLI 为 `dpi-atlas` 烘焙，退出 `0`，报告 1 个图集、2 页。 [复验工程、命令与 Ready 回执][nl-recheck-index] · [同候选 UI 回执][nl-recheck-ui]

| 门禁 | 隔离工程与现场采证 | 本轮判定 |
| --- | --- | --- |
| DESK-NL-01 | `projects/bind-orbit`。在 `FlatBadge.png` 保持未绑定初态，从 Project 实拖 `BevelGem_n.png` 到法线槽，记录落点、草稿、Apply／清除后侧车差异。再选 `BevelGem.png`，在 Lit Orbit 按住左键连画一圈，记录四向斜面、指针连续跟随及资产／场景脏标。 | 原生未执行。离屏已验证绑定／清除及 0°、90°、180°、270° 对比 `115/116/118/117 LSB`。连续环绕与真实拖放需桌面鼠标。 |
| DESK-NL-02 | `projects/drag-light` 的 `ScaleAndShadow`。并排打开 Scene 2D／Game，连续拖动 `PointLight` 横越 `GemScaleZero`、`GemScaleHalf`、`GemScaleDouble` 与 `ShadowWall`。记录拖光轨迹及进入、离开本影时的高光，单独切换 Scene 受光开关并对照 Game。 | 原生未执行。离屏 Scene 开关往返、Game 隔离均为 `0 LSB`，固定本影三点均为 RGB `(80,80,80)`。连续拖光的画面平滑度需窗口化交换链及桌面输入。 |
| DESK-NL-03 | `projects/dpi-fix` 仅将 `BevelGem_n.png.meta` 的 `srgb` 改为 `true`，供检查 Normal Scale 和 Fix Now。 `projects/dpi-atlas` 保留正常绑定与已发布双页图集。在 `100%` 与 `150%`／`200%` 之间双向拖移，登记实际 DPI、客户区和 Inspector 逻辑宽；于 `200 px` 时分别测试滑条、Fix Now、双页切换、滚动和右边界。 | 原生未执行。离屏三档布局和两类预览滚动命中已通过，实际 DPI、栏宽和跨屏后命中需混合 DPI 显示器。 |

当前会话的运行验收限于后台无头／离屏。三项新原生判定、实际 DPI 与客户区尺寸留空。现场证据存入 `tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_8aa1b31f/producer-recheck/`。 [复验索引][nl-recheck-index]

[nl-recheck-index]: ../../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_8aa1b31f/producer-recheck/evidence-index.json
[nl-recheck-ui]: ../../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/ui-summary.json

## 5. 本轮大纲检查

主线 `696b9e0` 祖先检查退出 0，归档源码为 `MSCENE24`。在 `cb6e615` 的现有夹具工作树执行 `python -B scripts/verify-sprite-normal-2d.py --fixtures-only --staged-fixtures`，退出 0，10 对资产与侧车匹配索引，39 个闭式像素真值与公式一致。程序集成、Release 双端像素和原生输入待后续执行。
