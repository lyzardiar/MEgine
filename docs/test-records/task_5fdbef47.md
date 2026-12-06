# CDDU-09 禁用色校准

依据 `docs/designs/canvas-drag-drop-ue.md` §0.2、§4.3，接续 `task_9092eb1d`。偏差位于 `assets/canvas-drag-drop/repros/visual-truth.json` 的 `rgba.disabled`，将 `[73,73,77,255]` 改为 `[91,91,97,255]`，每通道容差仍为 3。本单复用冻结候选 `28016e38e00e8e046356016c475e335ce81f3bf0`，可继续共用同批 Editor／Player 候选。

## 逐通道复算

`assets/canvas-drag-drop/scenes/Main.mscene.ron` 的 `#203 DropZone_QuestOnly` 为无纹理实色图元，作者 RGBA 为 `(0.8, 0.8, 0.8, 1)`，`disabled_color` 为 `(0.55, 0.55, 0.58, 0.65)`。默认有效 CanvasGroup alpha 为 1，因此源 alpha 为 `1 × 0.65 × 1 = 0.65`。`#10` 正交相机清屏为不透明黑，双档空白点实测均为 `(0,0,0,255)`。Quest 取样点 `(812,216)`、`(609,162)` 不与第 3 步的幽灵重叠。

对每个颜色通道先求 `c = 作者通道 × 禁用乘色`。sRGB 解码 `D(c)` 在 `c ≤ 0.04045` 时取 `c/12.92`，其余取 `((c+0.055)/1.055)^2.4`。以 `L = 0.65 × D(c) + 0.35 × D(0)` 混合，sRGB 编码 `E(L)` 在 `L ≤ 0.0031308` 时取 `12.92 × L`，其余取 `1.055 × L^(1/2.4) − 0.055`。色值取 `round(255 × E(L))`，Alpha 取 `round(255 × (0.65 + 0.35 × 1))`。

| 通道 | 乘色后编码值／源 Alpha | 解码后 | 合成后 | 量化前字节 | 真值 |
| --- | ---: | ---: | ---: | ---: | ---: |
| R | 0.440000 | 0.16264719 | 0.10572068 | 91.46046 | 91 |
| G | 0.440000 | 0.16264719 | 0.10572068 | 91.46046 | 91 |
| B | 0.464000 | 0.18221988 | 0.11844292 | 96.57491 | 97 |
| A | 0.650000 | 0.65000000 | 1.00000000 | 255.00000 | 255 |

旧字节恰好等于 `round(255 × c × 0.65)`，即直接在 sRGB 编码值上混合。冻结源码中 `crates/me-ui-bridge/src/canvas_drag_drop.rs:292` 以 `interactable` 和有效 CanvasGroup 判定 `Disabled`，`crates/me-ui-bridge/src/canvas_draw/drag.rs:149` 读出禁用乘色，`crates/me-ui-bridge/src/canvas_draw.rs:119` 在只读 `World` 的提取过程中将乘色写入绘制命令。`crates/me-gpu/src/ordered_quad.wgsl:64` 解码绘制命令 RGB，`crates/me-gpu/src/ordered_quad/stream.rs:77` 使用 `ALPHA_BLENDING`。`crates/me-player/src/presentation.rs:27` 定义 `Rgba8UnormSrgb` 离屏目标，`crates/me-player/src/main.rs:471` 将回读 RGBA8 字节直接存为 PNG。取样读取 PNG 原始 RGBA，无 ICC 转换。

## 冻结候选离屏验证

本任务提交只含真值与本记录。执行环境为任务工作树。`E` 为共享主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_5fdbef47/28016e3`，`C` 为 `G:/work/github/MEgine/tmp/shared-release-candidates/28016e3`。核对 `C/candidate.json` 及 Player 指纹，Player SHA-256 为 `60b9d8fc8b8a34e717fb1a786862c7521a134e4769018260ccebd859bd8c502a`。正式回放使用与冻结候选逐字节核对过的原场景和控制器，归一 Git 换行后一致。

| 命令 | 实际结果 |
| --- | --- |
| `python -B "$E/verify.py"` | 退出 0。12 个冻结 Player 进程均退出 0，包含 8 帧正式回放、2 帧初始基线及 2 帧复启探针。`report.json` 含每次运行的完整命令、退出码、PNG、日志及断言。 |
| `npm.cmd run check:asset-meta` | 退出 0，141 项，0 错误。沿用配对的 `visual-truth.json.meta`。 |
| `git diff --cached --check` | 退出 0。 |

两档各按 `X → Press → Move → Release` 回放，8/8 处 Quest 禁用像素精确命中新真值，并与原失败帧实际字节一致。每一步 Quest 皆无悬停，四个钩子累计 `(0,0,0,0)`。第 3 步幽灵中心像素为 `[80,145,229,255]`。第 4 步为 `RejectedDisabledTarget`，捕获回到 `Idle`、源与悬停目标为空、幽灵不可见，中心恢复 `[91,91,97,255]`。临时副本 `E/restore-project` 的控制器仅增加 `Z` 复启交互，两档跑完相同四步后复启，Quest 恢复初始 `[204,204,204,255]`。作者字段无写入由提取路径的只读访问复核，复启帧验证其实际呈现。

原失败证据保留在 `tmp/docs-artifacts/task_d4f324bc/28016e3/supplement/disabled-truth.json` 及同目录八张 `disabled-{720p,540p}-{1..4}.png`。原报告 SHA-256 为 `90155fd61583ce99c5ddc5b29cb2e6d3b043c58c95c1080d06c70cd86a91a951`。新 `E/report.json` SHA-256 为 `db78e42bf10b7155f102d1195e571e02cb53594af1d6ffd12971ea49295c3e59`，内含原帧逐张指纹。

本次覆盖 CDDU-09 的 Quest 禁用色与释放专项。顶层失活穿透及源失效／销毁沿用同候选已有 DD-04 回执，本轮未重跑。Editor 与全矩阵留在共享批次，无需新构建。
