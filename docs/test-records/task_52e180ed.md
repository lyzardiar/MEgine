# task_52e180ed · AspectRatioFitter 双端 Release 验收

**当前候选 `e113df3` 验收通过。** 下文保留首轮拒收回执，本轮结果见「制作人退回后的定向复验」。

## 首轮候选回执

**候选拒收。** 冻结版本为 `0888a74505f0b5c807159a5872650d4d8fffb7f3`，Windows x64 MSVC Release，Rust/Cargo 1.100.1，thin LTO、16 个 codegen units。PATH 中的 Cargo 在共享 target 执行 `cargo build --locked --offline --release -p me-editor -p me-player --message-format=json-render-diagnostics`，退出 0。源树构建前后均无未提交变更。当前工作树相对候选涉及后续 Editor 探针改动，实测固定在原候选，48 项登记输入指纹已复核。

候选目录为主工作区 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-0888a74/`，二进制实际路径见 `candidate.json`。Editor SHA-256 `27991b9ba45b2bba8e67a72ad72e6de525c6b4f71265e3f32a38cf2faa1ec131`，Player SHA-256 `5cabf3ebe8ed218e377b2d0fe75ec9ea171d6c495ae98772d9f6cfd6f8286cb5`，候选清单 SHA-256 `b03e012d07c101f7f01507e7c9f422d8064dc10bc5a515eb5effb08f9f08fc9e`。

| 范围 | 判定与证据 |
| --- | --- |
| AR-01 | Overlay 宽驱动高及拉伸后的 400×225，矩形、像素、命中双端通过。 |
| AR-02 | Overlay 320×180 矩形、像素及命中双端通过。折行和 ContentSizeFitter 冲突的双端取证缺失。 |
| AR-03 | Overlay 初始和另一父框的 Fit 矩形、像素及命中双端通过。独立投影倍率对照缺证。 |
| AR-04 | Overlay 初始、另一父框及父 Clip 对照双端通过。同一点在无裁剪时出图并命中，加裁剪后为背景且零新增点击。旋转缩放的 ScreenSpaceCamera／WorldSpace 仍缺独立双端对照。 |
| AR-05／06／07 | 复核上游共享求解证据及对应渲染代码差异。保留 AR-06 的 Clamped 80／Unrestricted 180 定向证据，以及 AR-07 非法档案作者检查。缺冻结双端的降级、首帧裁剪与零尺寸完整矩阵。 |
| AR-08 作者 | 冻结 Editor 的 `--nographics --verify-canvas-aspect-ratio-fitter-authoring` 退出 0，134 条断言、7 张离屏帧。覆盖 200 px 实际命中、单笔撤销、保存重开与 Play／Stop。 |
| AR-08 历史档 | **失败。** 同适配器 AMD Radeon RX 6800 XT／Vulkan 的 6 组可比较旧 RON／MSCENE40 同宿主全帧均为 196 LSB，规约为 0。旧对照为源码与 `830ae82` 仅差三份文档的冻结 `5a08bf4`。Editor 的 Wheel 探针四次退出 1，报 unsupported Editor camera stack probe event。 |
| 跨包回归 | 19 通过、1 失败。Content Fit 和 Player Auto Layout 通过，Editor Auto Layout L15 退出 101，`viewport_hints.rs:126` 报 missing embedded SceneToolsOverlay。 |

`run-geometry.py`／`retry-geometry.py` 共运行 20 次，宿主均退出 0。首轮断言误设拉伸坐标和按钮悬停颜色，保留原回执，修正后只复跑 4 个受影响检查，16 组最终 Overlay 结果通过。驱动、规格派生场景、输入、实际 argv、退出码及 SHA-256 在 `geometry/`、`geometry-retry/`。

通过 `python -B <候选目录>/run-legacy.py` 在新证据目录复跑旧档。单项命令见 `legacy/receipt.json`，选取 `legacy-editor-ron-static` 与 `current-editor-ron-static` 可复现 196 LSB。通过 `python -B <候选目录>/run-regression.py` 或直接执行清单中的 `<冻结 Editor> --nographics --verify-canvas-auto-layout <新输出目录>` 复现 L15。命令与退出码在 `regression/commands.json` 和日志。执行 `python -B <候选目录>/verify-acceptance.py` 独立复核已采证据退出 0，`acceptance.json` SHA-256 为 `95639d53bf578ec9e5eb327fce04a1e470cfe5ca41ae3d9f340d631997ee78d7`。

`editor-handoff-task_54419eec.json` 登记同一冻结 Editor、200 px 作者数据及七张帧的指纹，供独立视觉走查使用。正式候选维持拒收。业务源码和主干批次台账未修改。

## 制作人退回后的定向复验

Windows x64 MSVC Release 候选为 `e113df3455dd4ab7a3b90281d9fcfacda0bd3b18`，源树 `298a20f6afccfe7c687f976c3187075f188e2e0c`，构建前后工作树干净。两项程序前置 `d23da6d`、`8cfc05a` 均在候选祖先中。沿用 Rust/Cargo 1.100.1、thin LTO、16 个 codegen units 和共享 `target/`。执行 `cargo build --locked --offline --release -p me-editor -p me-player --message-format=json-render-diagnostics`，退出 0，耗时 6 分 41 秒。两端 `--engine-info` 均退出 0。

本轮证据根目录为主工作区 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/`。两端产物位于共享 `target/candidate-validation/e113df3455dd4ab7a3b90281d9fcfacda0bd3b18/windows-x64-release/`。`candidate.json` 登记完整路径、工具链、配置、命令与 48 项原夹具 SHA-256。新生成的回放场景和输入另见矩阵报告。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `2d2ad243aa825befe2081218fe78c775bf2b70b651349de4e4c166d023caf769` |
| `me-editor.exe` | `53f7681fa51cdd50bdcd54516b3362b1dc26905c3a2afa36e5e87f471885316a` |
| `me-player.exe` | `467a798eac1dda960717926ba9890474ba5a5e3bb52e248c40124ccf1ae9961e` |
| Legacy40 RON | `a308b50caaf894f2aaf6e8a1b13b2262836567675c6aad56797f0a5008c244a2` |
| Legacy40 MSCENE40 | `721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f` |

`reuse-audit.json` 复核 `0888a74`、`3e7508a` 的干净源码状态、Git 树、工具链、配置、目标、构建日志和产物。两者与当前候选均有取证或入口源码差异，需要冻结新双端。保留 `3bb9fb8` 的 16 组 Overlay、134 条作者断言、19 项通过及原失败证据。原夹具指纹全部一致，共享矩形求解、裁剪、滚动和绘制模块等价，已有 AR-01 与通过的回归项沿用原回执，双端新增探针和受影响的 L15 使用新候选。

AR-08 的归档编码提交仍是 `830ae82`。原对照 `5a08bf4` 早于 Scrollbar 运行时 `d91a5f8`。复核原六组 196 LSB 全帧，每组 9,600 个差异像素均落在 Legacy40 的两条 Scrollbar 轨道内，见 `original-delta.json`。选择具有 Scrollbar 运行时的 Aspect 求解前候选 `083da9a1c55dcc3bbc44c8f543df3f082d36b632`。它与 `e6700b0b68793dffb62e2f0521c4f4a40d729405` 仅差两份文档，已独立复核归档一致、源码快照、构建配置及二进制指纹，见 `historical-baseline.json`。

历史 Editor 的旧抓帧入口对原生 Wheel 的两次调用均退出 1，保留完整命令。历史 Editor 的无头屏幕阅读器入口分别对两种档案实际派发 Wheel，均退出 0，报告 Game 命中、Canvas 消费、当帧更新及偏移 `(0,48)`。同一历史 Editor 通过视口拖动达到该偏移后离屏抓帧，Player 历史对照直接用真实滚轮抓帧。历史静态和滚动图采样点 `(110,110)` 分别为 `(133,181,227)` 和 `(59,79,105)`。实际命令、退出码与图像指纹见 `legacy/receipt.json`。

### 同候选复验结果

双端共用矩阵在 AMD Radeon RX 6800 XT／Vulkan 上完成 21 个场景、42 次宿主启动和 150 帧检查，宿主与驱动均退出 0。`matrix/4b255bb8f4d54c61a36b7d235be20990/report.json` 记录逐帧数值、测试夹具及输入的 65 项指纹，SHA-256 为 `bfacede20cc1d4dea305ccd418066d6753c7f4d152cbfa1f09232b6b5af58d15`。

| 规格项 | 判定与实测结果 |
| --- | --- |
| AR-01 | 复用等价的 Overlay 宽驱动高和拉伸回执，父宽变更首帧实际尺寸 400×225。 |
| AR-02 | 双端通过。320 px 使用 2 行，160 px 使用 4 行。自身折行拟合连续两帧产生 160×80，并记录 `AspectHeightDependency`，解除首帧恢复 320×180 和 2 行。 |
| AR-03 | 双端通过。固定逻辑父框的局部结果保持 400×225，倍率 0.5 的投影为 200×112.5，内外像素和命中成立。父框换向和作者锚点扰动对照通过。 |
| AR-04 | 双端通过。Overlay、旋转缩放 ScreenSpaceCamera 和 WorldSpace 的投影矩形、Clip、内外像素、拾取与实际点击符合预期。 |
| AR-05 | 双端通过。Group 的 X／Y 控制、SelfFitter 输入 X／输出 Y、Fit 与 Envelope 的槽位和父高依赖分别核对驱动来源、连续帧诊断和解除首帧。 |
| AR-06 | 双端通过。宽度从 640 改到 320 的同帧，内容高 360→180、滚动余量 260→80。Clamped 偏移钳到 80，Unrestricted 保持 180。两端均实测尾项命中及裁剪外零新增点击。 |
| AR-07 | 双端通过。0、负比、NaN、Inf、溢出分别回退和诊断。零尺寸连续帧无绘制和命中，恢复首帧有效。ScreenSpace 根降级、WorldSpace 根单轴有效。 |
| AR-08 旧档 | 双端通过。每端两种档案的静态及滚动同宿主历史对照共 8 对完整帧，最大差均为 **0 LSB**。候选内 RON／MSCENE40 的矩形、Clip、命中、偏移和 4 对完整帧一致。Legacy40 的 Content 为 400×400，裁剪为 100×100，`(110,110)` 命中 Viewport。历史与候选 Editor 的双格式额外路由共 4 次，均退出 0，两条滚动条矩形一致，视口外滚轮无消费，视口内真实滚轮依次到偏移 48、72。 |
| AR-08 作者 | 冻结 Editor 退出 0，172 条断言、35 张离屏帧。200 px 实际命中、比例输入、单笔撤销／重做、诊断分行、保存重开、Play／Stop 和 Undo 深度恢复通过。 |
| 跨包回归 | 原 19 项通过留档并按等价性复用。新 Release Editor 的 Auto Layout 16 项通过、0 失败，退出 0。L15 默认 694 px、窄栏 380 px 外置，900 px 内嵌。110／72 px、Timeline 避让与提示穿透通过。 |

`history-comparison.json` 的 SHA-256 为 `a6f6a14e1793bde0a1cb80240ac748de6bd4c223cf15e24b714ea43c1d7516c8`，`authoring-receipt.json` 的 SHA-256 为 `eb7cd4fc3f6f83c62b0746318dcc569802ba203833a9155ae226dc327178b979`。矩阵的 `failed_replays` 为空。新候选实际命令、输出目录和退出码见 `commands.json`。

新保存件 `AspectReopen.mscene.ron` 与 `AspectReopen.mscene.bin` 各在冻结 Editor 和 Player 重开。4 次宿主与复跑驱动均退出 0。父框中心坐标下矩形为 `(-266.6667,-150,533.3333,300)`，作者尺寸保留 320×90，两轴由 Aspect 驱动，内点命中、外点无命中。两种格式的实际矩形、Clip、命中及同宿主全帧一致，最大差 0 LSB。首轮四次宿主均退出 0，驱动因把保存件当成父框左下原点而错误断言，退出 1。首轮回执 `authoring-reopen/receipt.json` SHA-256 `455bd26b2c35ac952a2e4e5645141df7b2a286d1bf3f84794c1c17029658ca49`。修正断言后在新目录重跑，`authoring-reopen-retry/receipt.json` SHA-256 `c1551bc29cad6cb71c7d4a64e1d2449160f0c230703269cc483a16e79a7019e8`。

复跑时从本仓库根目录调用。以下变量分别指本轮证据根目录、清单中的二进制和新的输出目录。

- 双端回放及历史门禁用 `crew-build -- python -B scripts/verify-canvas-aspect-ratio-fitter.py --editor $editor --player $player --candidate "$evidence/candidate.json" --legacy-reference "$evidence/legacy/receipt.json" --output $fresh`。可追加 `--case ar08-legacy-ron --case ar08-legacy-bin` 只查历史档。
- L15 用 `& $editor --nographics --verify-canvas-auto-layout $fresh`。原始退出 101 用首轮冻结 Editor 执行同一参数复现。
- 历史 Editor 原抓帧入口的退出 1 可用 `legacy/receipt.json` 中的 `legacy-editor-ron-wheel-native` 或 `legacy-editor-bin-wheel-native` 的 argv，末尾输出目录换成新目录。旧基准 196 LSB 的原始复跑位置与命令保留在首轮回执。
- 新档断言首轮错误用 `crew-build -- python -B "$evidence/verify-reopen-first.py" authoring-reopen-failure-repro` 复跑，修正后用 `crew-build -- python -B "$evidence/verify-reopen.py" authoring-reopen-confirm` 复跑。两轮收据均包含宿主 argv、退出码和夹具指纹。

最终门禁汇总 `acceptance.json` SHA-256 `0d6071f4d0c65b527d1f670e42c413844e35eabe22f145e13fc63f6fe648e917`。下游 `task_54419eec` 使用 `editor-handoff-task_54419eec.json`，其中登记同一个 Release Editor、200 px 作者回执，以及 35 张离屏帧的路径和指纹。交付清单 SHA-256 `313dbbb57bb827292dd8f0d14c1d63261297120cd799bb090adb0a7cc3479e0b`。提交路径仅为本测试记录。
