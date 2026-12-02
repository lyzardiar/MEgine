# subtask_81ae6813 · AspectRatioFitter 隔离夹具与双端判定驱动

## 交付范围

- `scripts/verify-canvas-aspect-ratio-fitter.py` 通过 Editor Game 的 `--nographics --verify-canvas-aspect-ratio-fitter` 与 Player 的 `--headless-capture --canvas-event-script --canvas-aspect-report` 重放同一份 `AspectRatioProbe`。按顺序核对每帧，记录作者值、尺寸和位置来源、降级原因、裁剪、真实点击、滚轮响应、PNG 采样、实际 argv、工作目录、退出码、失败复跑命令和 SHA-256。
- `scripts/canvas_aspect_ratio_fitter_fixtures.py` 按规格 §4 生成 22 个隔离场景和对应帧输入，每个动态场景生成固定 GUID 的 `.meta`。原样复制 `assets/canvas-aspect-ratio-fitter-history/scenes/` 的旧 RON、MSCENE40 和各自的 `.meta`。生成内容都在 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/<运行 ID>/`。本次提交没有新增跟踪资产。
- 沿用 `task_52e180ed` 回执 `3bb9fb8b5bd9833cd57f66561652c26b505f2997` 的 Overlay 真值和无染色按钮。AR-02 核对 160／320 宽度的相对折行、按 20 单位行高产生的依赖高度和首帧恢复。AR-03 固定 400×300 父框并对比 400×225 与 200×112.5 投影。AR-04 在 ScreenSpaceCamera／WorldSpace 分别使用 0.75／0.625 倍及 20°，核对投影边向量、裁剪前后同点像素与命中。
- AR-05／07 核对两帧降级、来源、非法比例原始位及恢复帧。AR-06 在同一会话从距顶 180 缩窄内容，核对 Clamped 80／Unrestricted 180、尾项首帧点击和裁剪外像素。旧档核对两种格式的同宿主矩形、裁剪、命中和全帧像素，Editor 额外要求真实 Game 滚轮路由成立并消耗输入。
- `--candidate` 接受冻结构建清单，校验两端哈希并给出同一候选提交。未提供时，报告仍记录双端哈希和驱动 Git 提交，候选来源提交留空。`--legacy-reference` 接受旧候选的 `legacy/receipt.json`，要求同适配器、同归档、同宿主全帧零 LSB，旧回放失败也返回非零。历史编码基准为 `830ae826ccee999fde44fe06eb264fd485095e6a`。

## 本次快速检查

| 检查 | 实际结果 |
| --- | --- |
| 两份 Python 源码 AST 及驱动 `--help` | 退出 0。 |
| `python -B tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_81ae6813-contract-final-verified-v2/check.py` | 合约样例退出 0，44 次模拟宿主回放、156 帧通过。分别注入帧错序、轴驱动不符、像素不符、滚轮未消费和宿主退出 12，五组判定均退出 1，回执包含失败命令。 |
| `python -B tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_81ae6813-static-verified/check.py` | 冻结 Player `0888a745` 使用原有离屏入口，6 次静态回放退出 0。AR-03 的 0.5 倍投影实测为 200×112.5。覆盖 AR-01、两种非 Overlay 未裁剪状态及两份旧档。 |
| `python -B tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_81ae6813-static-clip-verified/check.py` | 同一冻结 Player 4 次离屏回放退出 0。两条非 Overlay 裁剪对照均为外点背景、内点填充且累计一次点击。旧 RON 和 MSCENE40 滚轮后标记点从 `[133,181,227]` 变为 `[59,79,105]`。 |
| `git diff --cached --check`、`git diff --cached --name-status -- docs`、`npm run check:asset-meta` | 均退出 0。暂存区仅含驱动、夹具生成器及本记录。资产检查报告 59 项、0 错误。 |

临时目录保留本轮命令、原始回执和离屏输出。主工作区 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_81ae6813/` 另存精简回执。

- `contract-summary.json` SHA-256 `6a20ea0f61452f8739ee08e924c3e656ab900380ab6f4f42f117654839277a78`。
- `frozen-static-receipt.json` SHA-256 `fdd7b04ef6aa12ea2236684fc1778cb1bc8963d8154c9039f0c0d6770f6e609e`。
- `frozen-clip-wheel-receipt.json` SHA-256 `fb22c616bb19e6cac74d982633cdee9f0ee7c1338c0d4a8d1fde989eb9073e3e`。

## 待合流验证

父单在共享协议、Editor 和 Player 入口与本驱动合流后，使用同一冻结候选执行以下命令。先用 `--case ar02 --case ar04-camera --case ar04-world --case ar06-clamped --case ar06-unrestricted --case ar08-legacy-ron --case ar08-legacy-bin` 或直接跑全量夹具。使用 Pillow 读取 PNG。历史基准录入独立的 `--legacy-reference`，原前置回执中的 Editor Wheel 退出 1 和 196 LSB 仍为既有失败，现有 quick check 没有覆盖新的 Editor Game 入口。

```powershell
crew-build -- python -B scripts/verify-canvas-aspect-ratio-fitter.py --editor <Editor.exe> --player <Player.exe> --candidate <candidate.json> --output tmp/docs-artifacts/canvas-aspect-ratio-fitter
```
