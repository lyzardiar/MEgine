# task_e1b0295a · Canvas RawImage 实现与离屏回放

已按合入的 RawImage 规格实施。源工程和桌面 Player 共用静态 RGBA8 sRGB 驻留、左下原点 UV、最近点采样、线性 Tint、祖先剪裁与几何命中。缺件使用现有棋盘。旧 Image 和 Render Texture 保留现有入口。

- `crates/me-scene/src/raw_image.rs`、`canvas_transaction.rs`、`format/`、`prefab_diff/` 保存作者字段和独立覆盖键。新档为 MSCENE69，冻结 MSCENE68 布局。
- `crates/me-asset/src/color_texture.rs`、`crates/me-ui-bridge/src/canvas_raw_image.rs`、`canvas_draw.rs`、`canvas_nodes.rs` 负责纹理身份、驻留和绘制输入。
- `crates/me-editor/src/inspector_raw_image.rs` 及 Canvas 操作接线提供创建、Picker、Locate、清除、拖放、整组 UV、Tint 和 Raycast Target。
- `crates/me-cli/src/raw_image_pkg.rs` 从发布根的物化场景收集并按 GUID 去重，桌面包写入 `Library/RawImage`；`crates/me-player/src/presentation.rs` 使用同一驻留入口。
- `scripts/replay-canvas-raw-image.py` 生成源工程并调用 Editor Game、Player headless 和桌面打包入口。`crates/me-editor/src/headless_canvas/raw_image.rs` 提供 Inspector 布局与历史回放。
- `crates/me-editor/src/color_picker.rs` 复用色板。RawImage 色板暂存 Tint，应用后登记一条历史，Esc 丢弃草稿。`crates/me-ui-bridge/src/canvas_stack_probe.rs` 提供双端共用的重绑回放操作。

## 本单快检

| 范围 | 命令 | 实际结果 |
| --- | --- | --- |
| 当前档、事务、MSCENE65／68 | `cargo test -q -p me-scene raw_image_` | 退出 0，3 通过，0 失败。首次运行因测试实体缺少 LocalTransform 退出 101，夹具补齐后复跑通过。 |
| Editor 和 CLI | `cargo check -p me-editor --message-format=short`、`cargo check -p me-cli --message-format=short` | 两项退出 0。 |
| Player | `cargo check -p me-player --message-format=short` | 退出 0。 |
| 回放生成 | `python scripts/replay-canvas-raw-image.py` | 退出 0，输出清单、场景与资产侧车。 |
| 架构和差异 | `python scripts/check-arch.py`、`git diff --check` | 退出 0，26 个 crate，49 条架构软警告。 |

## 运行入口与待验证范围

下列命令使用冻结候选目录的二进制。生成源位于 `tmp/docs-artifacts/task_e1b0295a/source`。日志、帧、包、Inspector 输出保留在 `tmp/docs-artifacts/`。

- RI-01～05。在 PowerShell 设 `$candidate` 为共享候选目录，执行 `python scripts/replay-canvas-raw-image.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --scale 1`，再执行第二档 `--scale 2`。可用 `--case` 选取场景。定点断言覆盖全图、局部、Tint、硬裁、滚轮位移、旋转、Camera／World、模板、软边、透明、命中和重绑保留 UV／Tint。缺件状态与恢复使用 `--case missing --case recovered`。诊断去重及恢复时序仍需 QA 对照回执。
- RI-06。沿用 `scripts/replay-canvas-image-gradient.py` 的旧 Image／历史场景入口和 Editor `--nographics --verify-camera-render-texture <输出目录>`。批次与冻结基线对比。
- RI-07、RI-UE-01～03。执行 `& "$candidate/me-editor.exe" --nographics --verify-canvas-raw-image-authoring tmp/docs-artifacts/task_e1b0295a/source assets/scenes/full.mscene.ron tmp/docs-artifacts/task_e1b0295a/inspector`。回放包含两档宽度、正反 Tab、清除、无效值、取消、撤销重做、保存、Play/Stop、创建、有效与无效拖放、Picker、Locate、Tint 应用及 Prefab 源传播与 Inspector 单键还原。将场景参数换成 `assets/scenes/{none,local,missing,wrong-type,bad-uv}.mscene.ron` 中任意一个并追加 `--layout-only`，可采集对应状态的两档截图和控件坐标。每个状态使用独立输出目录。窄栏各控件的完整键盘顺序和边界外命中待视觉验收。
- RI-08。执行 `crew-build -- python scripts/replay-canvas-raw-image.py --cli "$candidate/me-cli.exe"`。脚本检查三个可达 GUID、重复引用去重、诱饵排除和四种拒绝用例。使用 `--project tmp/docs-artifacts/task_e1b0295a/package --player "$candidate/me-player.exe"` 回放隔离包。

本轮执行了场景单测和单包快检。GPU 双端、旧路径对拍、完整 Cook 与 Inspector 离屏走查待共享 Release 候选，交 task_629eedce 和 task_2ac3f212。源工程每次同步会重读颜色纹理索引，用于检测改名及缺件恢复。大资源目录的开销待后续性能验证。
