# task_52e180ed · AspectRatioFitter 双端 Release 验收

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
