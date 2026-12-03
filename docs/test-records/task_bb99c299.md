# task_bb99c299 · Canvas Image Alpha 定向修复

依据 [Alpha 规格 AH-05／07](../designs/canvas-image-alpha-hit.md) 和 task_3291335a 的 `64f1cde` Release 回执。任务证据路径中的 `E` 指 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-image-alpha-hit/task_bb99c299/`，`Q` 指同级的 `task_3291335a/`，`C` 指 `G:/work/github/MEgine/tmp/shared-release-candidates/64f1cde/`。

## 修复与边界

- `crates/me-ui-bridge/src/canvas_alpha_hit_replay.rs` 统一从节点局部坐标计算左上原点报告值。旧回执的 RelativeOverlay 第 2 步已有 `local_y_up=[5,-25]`、`Alpha=1`、赢家 Top、Top 点击 1，旧 `local_top_down=[3.75,18.75]` 来自目标像素偏移。生产采样继续在相同绘制坐标中求值，夹具清单、事件和真值均沿用。
- `crates/me-player/src/headless_canvas_alpha_hit.rs` 在场景切换时显式提交和等待上传。每个变体创建的 renderer 会写入内置网格缓冲和纹理。输入回放没有正常渲染提交，单独轮询设备无法提交这些上传，队列会持有已退出变体的 GPU 资源。提交后等待该提交完成，每个变体仍以独立运行时和资产沙箱启动。
- `crates/me-editor/src/headless_canvas_alpha_hit.rs` 的可选取证输出基准 Overlay、0.75 倍 Overlay、祖先 RectMask2D 和祖先 UiMask 的第 2 步裁剪图。回放 JSON 在对应步骤登记 PNG、源尺寸、裁剪范围和 BLAKE3。
- `crates/me-editor/src/headless_canvas.rs`、`crates/me-editor/src/headless_canvas/image_alpha_hit_authoring.rs` 为 AH-07 作者操作增加可选取证，在真实 Inspector 绘制后保留全窗口原帧并记录 Inspector 和控件范围。
- `crates/me-editor/src/inspector_image_fill.rs` 将源绑定显示解析移到 `crates/me-editor/src/inspector_image_fill/source.rs`，主模块由 185 降为 164 行，保留缺图、切片和 Mask 展示分支。`crates/me-editor/src/inspector_image_fill/guide.rs` 的保比例 Scene 导引复用同一解析入口。

## 基线与门禁

- `C/me-player.exe --nographics --project Q/cooked --canvas-image-alpha-hit-report E/baseline-ah05 --canvas-image-alpha-hit-case AH-05` 在本机重新执行，退出 1，重现 10 条坐标差异和 Camera 后的 `wgpu error: Out of Memory`。日志 `E/baseline-ah05.log`，报告 SHA-256 `abc96b8a7fe630ba7e44b1585ee11c972305214d9f03e29e1b0c177a5747a5c4`。原全矩阵 OOM 记录保留在 `Q/player/player-alpha-hit.json`。
- `crew-build -- python -B scripts/verify-canvas-image-fill.py --gates-only --baseline-ref af8b921 --feature-ref 76af5b2 --report tmp/docs-artifacts/canvas-image-alpha-hit/task_bb99c299/cifu01.json` 退出 0。架构、资产侧车、功能区间水位和当前源码行数共 4 项通过。水位沿用批次台账登记的功能区间，模块上限仍读取当前工作树。报告副本 `E/cifu01.json`，SHA-256 `00390306c18d858094f2359adf1863e0f133d87114cdc2c838859acfd0cdc094`。

## Debug 无头验收

在任务工作树执行，`D` 指受管共享 `target/debug/`。Player 复用 `Q/cooked`，场景格式与夹具相对 `64f1cde` 无差异。

| 命令 | 实测 | 证据 |
| --- | --- | --- |
| `cargo build --locked --offline -p me-player --message-format=short` | 退出 0 | `E/player-build.log`，Player SHA-256 `4e0a913185e18f0d3fa03be168d8c9b7dbab0be5a5f55334f0497c4966a59529` |
| `D/me-player.exe --nographics --project Q/cooked --canvas-image-alpha-hit-report E/player-matrix` | 退出 0，按原顺序连续完成 AH-01–07、46 变体、559 步，零失败 | `E/player-matrix.log`、`E/player-matrix/player-alpha-hit.json`，SHA-256 `e3d7bed54388bb17cd06b0a53e08ddc11dda921bdfc8a82255b09dc11b8fa6e8` |
| `D/me-player.exe --nographics --project Q/cooked --canvas-image-alpha-hit-report E/player-ah05 --canvas-image-alpha-hit-case AH-05` | 退出 0，13 变体、64 步，零失败 | `E/player-ah05.log`、`E/player-ah05/player-alpha-hit.json`，SHA-256 `57eed4d3e26136e52c7bec8407b72cbd2ca8920f25723da479ab57723cf4231f` |
| `cargo build --locked --offline -p me-editor --message-format=short` | 修正 Scene 导引调用后退出 0 | `E/editor-build.log`，Editor SHA-256 `17f2edae01819407ff89813af493f03e8a7da58dab35fe46e72994fd8a8db8ec` |
| `D/me-editor.exe --nographics --project assets/canvas-image-alpha-hit --verify-canvas-image-alpha-hit E/editor-ah05 --canvas-image-alpha-hit-case AH-05 --canvas-image-alpha-hit-capture` | 退出 0，13 变体、64 步，零失败 | `E/editor-ah05.log`、`E/editor-ah05/editor-alpha-hit.json`，SHA-256 `eac446ea27cdf250c79b7991fb39300e29bba59036634359e70b5df92b5bf028` |
| `D/me-editor.exe --nographics --verify-canvas-image-alpha-hit-authoring E/editor-ah07 --canvas-image-alpha-hit-capture` | 退出 0，作者事务、保存重开与 7 帧取证完成 | `E/editor-ah07.log`、`E/editor-ah07/editor-authoring-report.json`，BLAKE3 `90806b3833c0bbfeff551f8cf6db037d44329d4388fd334ea7d8841c79afb315` |
| `D/me-editor.exe --nographics --project assets/canvas-image-alpha-hit --verify-canvas-image-alpha-hit E/editor-ah07-game --canvas-image-alpha-hit-case AH-07` | 退出 0，保存重开及 Game 回放通过 | `E/editor-ah07-game.log`、`E/editor-ah07-game/editor-alpha-hit.json`，SHA-256 `6dbd5d304f2e5406aec3c193f30eb99a55b0e66981fd90aef94a774b78ec5905`；新 Cook 输入 `E/editor-ah07-game/ah07-reopened.mscene.ron` |

首次 Editor 编译退出 101，记录在 `E/editor-build-initial.log`。补齐 Scene 导引对共享源解析入口的调用后，重跑同一单包命令。

对照两端 AH-05 的 64 步报告与 PNG 头，检查退出 0。RelativeOverlay 的 Y 均为 25，X 为 5、15、25、35、45，Alpha 为 1、0、128/255、1、0，赢家为 Top、Under、Top、Top、Under，最终点击 Top 3 次、Under 2 次。基准、缩放和两种祖先遮罩共 4 张 PNG，尺寸依次为 62×62、50×51、62×62、62×62，回放第 2 步的赢家依次为 Top、Top、Under、Under。AH-07 的 7 张 PNG 均为 880×640，Inspector 实测宽度均为 200 px，覆盖 Rectangle、键盘开启、非法阈值、Raycast Target 锁定、Filled 锁定、缺图及恢复。

## 批次复验

由 task_3291335a 以合入候选冻结同源 Release。用本候选 Editor 重开产物 Cook，再复验双端 AH-05、Player 原序矩阵和 AH-05 单跑、Editor AH-05／07 离屏取证及 CIFU-01。风险集中在不同 GPU 后端的上传回收和 Release 抓帧，以上定向 Debug 实测覆盖本机，视觉判定由下游消费本次 PNG 和步骤指纹。
