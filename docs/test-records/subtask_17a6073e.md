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
- Player 首次快检退出 1，`observe.rs` 的投影坐标闭包错误为 E0282。已补充 `[f32; 2]` 参数类型并排队复查。
- MS-06 Inspector 作者事务复用 [task_b65fc31b 记录](task_b65fc31b.md) 的 61 条作者观测和报告指纹。候选需补齐完整作者像素回放与双端 Release 矩阵。
- 本地快速取证目录为 `tmp/docs-artifacts/canvas-rect-mask-softness/subtask_17a6073e/`。
