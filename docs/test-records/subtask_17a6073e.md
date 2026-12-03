# subtask_17a6073e｜RectMask2D Softness 双端无头取证

## 变更

- `crates/me-ui-bridge/src/canvas_rect_mask_softness_probe.rs` 与 `canvas_rect_mask_softness_probe/observe.rs` 解析共用回放，读取生产 CanvasFrame、颜色读回、模板 GPU stencil 与 CPU 模板采样、实际点击／取消／滚轮及 ScrollRect 状态。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/rect_mask_softness.rs` 使用正式 Game 离屏与输入路由。Player 在 `crates/me-player/src/headless_capture/rect_mask_softness.rs` 使用正式 `--headless-capture` 与 `--canvas-event-script`。
- 两端以 `frames.json` 收录回放中的每个步骤，另输出每项最终 `frame.json` 供候选驱动读取。模板二值 PNG 与颜色 PNG 的路径均相对同目录报告。持续捕获回放分三帧记录按下、只改 softness、松手。旧档回放读取正式场景加载后的作者值。

## 夹具接口与复跑

Editor 接受 `--nographics --verify-canvas-rect-mask-softness <output> --manifest <manifest.json>`，也支持候选驱动的 `<manifest.json> <output>` 参数顺序。省略 `--manifest` 时查找 `softness-fixtures/manifest.json` 和仓库中的 `assets/canvas-rect-mask-softness/manifest.json`。

- 资产夹具的版本 1 manifest 使用 `cases` 和标准 Canvas 事件列表。Player 通过所选工程的 `manifest.json` 匹配场景和 viewport。两个宿主都在 F0 取初始帧，逐个回放后续输入组，逐帧报告实际新增点击目标。
- 候选驱动的版本 1 manifest 使用 `frames`，各项需要 `id`、`project`、`scene`、`replay`、`size`。项目及回放路径相对 manifest，场景路径相对项目。最终回放帧 ID 与 manifest 项 ID 一致。

共用 RON 采用下面的回放结构。常规 `input` 使用 Canvas 事件列表语法。颜色采样坐标为目标整数像素，命中使用像素中心。

```ron
RectMaskSoftnessProbe(
    child: "Child",
    under: Some("Underlay"),
    frames: [
        (id: "held-press", input: "[Press(44.5,56.5)]", samples: [(44,56)]),
        (id: "held-softness", softness: Some(("RectMask", (9,0))), samples: [(44,56)]),
        (id: "held-edit", input: "[Release(44.5,56.5)]", samples: [(44,56)]),
    ],
)
```

- 回放可选 `template: Some("Template")`、`scroll: Some("Scroll")` 和 `archive_mask: Some("Mask")`。模板步骤指定 `template_samples: [(44,56),(44,60)]`，这些点也列入 `samples`。后序白色兄弟可用 `sample_nodes: [((44,64),"Sibling")]` 读取该图元自身的裁剪链覆盖率。
- 运行 Editor／Player 入口与 QA 候选对账。

```powershell
me-editor.exe --nographics --verify-canvas-rect-mask-softness <editor-output> --manifest <softness-fixtures/manifest.json>
me-player.exe --project <project> --scene <scene> --width 320 --height 180 --headless-capture <player-output/frame.png> --canvas-event-script <replay.ron> --canvas-rect-mask-softness-report <player-output/frame.json>
crew-build -- python scripts/verify-canvas-rect-mask-softness.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/canvas-rect-mask-softness
```

## 快检与候选验证

- `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet <变更的 Rust 文件>` 与 `python scripts/check-arch.py` 退出 0。
- 包级快检为 `cargo check --locked --offline -p me-player --message-format=short` 与 `cargo check --locked --offline -p me-editor --message-format=short`。离屏烟测复用同一共享 target，以 `cargo run --locked --offline -q -p <me-player 或 me-editor> --bin <宿主> --message-format=short -- <上述宿主参数>` 启动。
- Player 首次快检退出 1，`observe.rs` 的投影坐标闭包错误为 E0282。补充 `[f32; 2]` 参数类型后，Player 单包复查、定向 Debug 构建及三段式回放均退出 0。Editor 单包快检退出 0。
- 修复提交 `ebd3249` 编译的 Debug Player 在 Vulkan 离屏输出 24 帧，报告 RGBA 与 PNG 逐样本精确一致。三段手势的裁剪框保持 `[40,32,104,80]`，柔化 X 从 0 改为 9，松手派发 1 次 `Child` 点击，0 次 Cancel。旧 RON 和 MSCENE44 文件都读回 `[9,0]`；ScrollRect 实测偏移 24、归一化 Y 0.5、1 次滚轮和 0 次点击。
- 模板边 `(44,56)` 的 GPU stencil／CPU 命中均通过，孔 `(44,60)` 均拒绝。所抓模板帧的两个二值 PNG 逐字节相同。共用夹具的 18 个定向帧记录 13 次点击，点击序列和模板真值零差异。越界样本 `(320,56)` 由 Player 返回退出 1。
- `17a103f` 的 Editor Debug 烟测复跑退出 0，输出 28 帧，报告 RGBA 与 PNG 精确一致。两端共有的 24 帧在裁剪、投影、取样、模板及事件上零差异。Editor 透视定向夹具的 `(167,89)` 反投影得到 `u≈3.840004`，三次点击的子按钮命中顺序为命中／穿透／命中。Editor 越界样本和缺帧清单各退出 1。
- 两次 Debug 构建的生产裁剪链均尚未合入 `9b81e2d` 的柔化接线。`(44,56)` 的实际颜色为 `[255,255,255,255]`，期望 `[188,188,188,255]`。共用夹具定向取样有 Player 42／72、Editor 46／84 项渐变差异。父任务合流后用相同回放复跑，待同提交 Release 候选验证渐变和历史基准。
- `player-smoke-summary.json` 的 SHA-256 为 `5fd8a61d12e210db9faf5d18d0c1623cc16fc4a1f4c2e60e05d5aba811b0241e`，`editor-smoke-summary.json` 为 `da3ad4865fc32cf6a9630d5ad17fe6f856e6177de016c95628e53f403929f190`。Editor 首轮运行编译遇到共享 target 的依赖输出路径缺失，退出 101，日志 `editor-cache-error.log`。复跑日志为 `editor.log`，负例日志为 `editor-bad-sample.log`、`editor-missing-frame.log`。
- MS-06 Inspector 作者事务复用 [task_b65fc31b 记录](task_b65fc31b.md) 的 61 条作者观测和报告指纹。候选需补齐完整作者像素回放与双端 Release 矩阵。
- 原始产物、定向夹具和复跑助手保留在主工作区 `tmp/docs-artifacts/canvas-rect-mask-softness/subtask_17a6073e/`。下列命令复现三段手势、模板和旧档的快速取证。

```powershell
$proof = 'tmp/docs-artifacts/canvas-rect-mask-softness/subtask_17a6073e'
cargo run --locked --offline -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-canvas-rect-mask-softness "$proof/editor" --manifest "$proof/softness-fixtures/manifest.json"
cargo run --locked --offline -q -p me-player --bin me-player --message-format=short -- --project "$proof/softness-fixtures/project" --scene assets/scenes/Held.mscene.ron --width 320 --height 180 --headless-capture "$proof/player/held-edit/frame.png" --canvas-event-script "$proof/softness-fixtures/held-edit.ron" --canvas-rect-mask-softness-report "$proof/player/held-edit/frame.json"
python -B "$proof/run-extra.py" editor <同一次构建的 Editor.exe>
python -B "$proof/run-extra.py" player <同一次构建的 Player.exe>
```
