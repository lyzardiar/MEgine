# task_21cdb31c · WB-05 轮廓、禁用提示与窄栏取证

## 变更范围

- `crates/me-editor/src/inspector_skin2d/brush_overlay.rs` 按投影后的轮廓线段避让顶点标签和回退明细，保留明细的索引顺序与滚动。非法状态在 Scene 底部按可用宽度换行。
- `crates/me-editor/src/scene_skin2d_overlay.rs` 为权重读数提供可在离屏 UI 树中定位的标签。
- `crates/me-editor/src/headless_skinning_2d/weight_brush_replay.rs` 扩充既有正式输入回放，核对胶囊像素、预测读数、禁用原因及入口同框、按下期间的非法输入阻断，以及 Inspector 键盘滚动和布局断点。

## 冻结候选复现

复用 [task_5e6e7337](task_5e6e7337.md) 的 `0639652` 帧，路径为 `G:/work/github/MEgine/tmp/docs-artifacts/task_32427295/0639652/wb/scene/`。Pillow 读取和像素取样退出 `0`。在 880×640 的 `drag.png` 中，x=264–281 的上切线邻域有 36 个轮廓色像素，下切线的对应 54 个像素均为 RGB(25,25,25)。`invalid.png` 复用上游已经确认的截断结论，完整原因取自同批 `report.json`。

## 定向验证

```powershell
cargo run -q -p me-editor -- --nographics --verify-sprite-skin-weight-brush tmp/docs-artifacts/task_21cdb31c/debug
$LASTEXITCODE
```

验证范围为 `me-editor` 单包 Debug 离屏，设备 880×640，适配器 Vulkan / AMD Radeon RX 6800 XT。最终探针退出 `0`，WB-01、WB-02、WB-03 及 Editor 变更前后 Game 抓帧全数通过。活动拖动的 Editor Game RGBA 与基线一致。

| 项目 | 实测结果 | 证据相对产物目录 |
| --- | --- | --- |
| 固定笔画 | Forearm (#2)，Add／8 px／50%。左右圆弧各命中 11/11 采样点，上下切线各命中 19/19。Scene 同时呈现 `v0 0 → 0.5` 和 `v1 0.5 → 0.75`，位于胶囊左侧。 | `scene/drag.png`、`report.json.scene.drag` |
| 负权重 | Scene 两行、Inspector 三行，完整文本包含 `InvalidWeights at vertex 0 (joint Some(1)): slot 0 must have a finite nonnegative weight`。禁用入口与提示同框，左键按下期间捕获为 false，Scene 保存和 Rig Inspector 保存后的 Rig BLAKE3 均等于注入后的 `f1b3790469c038b476745780564c0535672a6a2a4b6c680bb8d9261bd7b67bf7`，元数据哈希一致。 | `scene/invalid.png`、`report.json.scene.invalid`、`report.json.faults.negative` |
| 220 px 键盘 | 正向六步、反向五步均检查焦点与完整命中框。正向入口滚动 859→863，反向 Joint 滚动 965→946。 | `scene/narrow-tab.png`、`scene/narrow-shift-tab.png`、`report.json.inspector.keyboard` |
| 239／240 px 布局 | 239 px 时 Radius／Strength 的 y 坐标为 104／131，240 px 时为 93／93，且两字段水平分列。 | `scene/width-239.png`、`scene/width-240.png`、`report.json.inspector.breakpoints` |

帧、日志和报告已保存在主工作区的 `tmp/docs-artifacts/task_21cdb31c/debug/`。报告 SHA-256 为 `d9111d291f6206aa109adf42e2717b51828d3620804454484d8ebb823664368c`。提交完整性检查 `git diff --cached --check` 退出 `0`。

本次运行的是 Editor Debug 定向探针。待测范围为共享 Release 的候选对账和帧面视觉复审，见下节。

## 合入后共享 Release 补验

使用合入后的共享 Release 候选执行如下命令，保留原始帧、报告和适配器信息。

```powershell
$candidate = 'tmp/shared-release-candidates/<shortSha>'
$out = "tmp/docs-artifacts/task_21cdb31c/release-$([guid]::NewGuid().ToString('N'))"
crew-build -- python scripts/verify-sprite-skin-weight-brush.py --binary-dir $candidate --out $out
$LASTEXITCODE
```

用 `scene/drag.png` 和 `scene/invalid.png` 复审轮廓、数值和错误正文的可读性，结合 `report.json.scene.drag`、`report.json.scene.invalid` 核对帧内测量。用 `scene/narrow-tab.png`、`scene/narrow-shift-tab.png`、`scene/width-239.png`、`scene/width-240.png` 及 `report.json.inspector` 核对键盘滚动和断点。共享 Release 仍需完成 Editor Game／Player 对账并保留 `verification.json`。
