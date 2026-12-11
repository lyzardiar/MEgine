# task_9612d5af · 传送带 Inspector 与 Scene 方向预览走查

**SFE-10 通过。** 依据 [2D 表面效应器 §3、§4.2 SFE-10](../designs/physics-2d-surface-effector.md)。复核 11 态原帧、6 张补抓 Inspector 帧和 Scene／Editor Game／Player 三组开关对照。本单仅提交此记录。

## 冻结候选与证据

- Windows x64 MSVC Release 默认特性，Vulkan。提交 `687b5826e6efadbd7a272fbf12f59a2323f3e9a4`。主工作区 `tmp/shared-release-candidates/687b5826/candidate.json` SHA-256 `2edc1d3c70a3651f77a43b232c10da5fa484a204901e62895d957376b1ac789b`，`me-editor.exe` SHA-256 `1abb890879359770ec5fb939a2fdd02710686c0e432d34413f15ad40a8966350`。实测三件程序与清单一致。
- 原帧根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_a7e31425/sfe/`，`report.json` SHA-256 `67eee85ad8c1f9466095791ed8847f07821ae087d552f7a27bc5ab43b76de63c`，`editor.json` SHA-256 `e5c25f4f1255cb2cd1fd64db3238e0af8ef08904ff922d2c08c507b592f30789`。报告的三端程序指纹及全部 17 张 PNG 指纹已实测匹配。
- [QA 冻结回执](task_a7e31425.md#sfe-10) 对应当前原帧。[subtask_c9207da8 历史回执](subtask_c9207da8.md) 对应 `e33fbfaf` 和当时的抓帧入口失败。两次运行曾使用同一输出路径，按当前报告指纹识别本批。
- 补抓与审计根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_9612d5af/687b5826/`。`review-audit.json` SHA-256 `850d9be563a57ae663d1f9d5b3f12155cc08f3690fa7030dec3d08a60ad1cdf1`，内含候选、原帧、补抓帧 SHA-256 和 RGBA 统计。原帧中的效应器字段多在首屏下方。补抓沿用原夹具结构与冻结程序，在临时 RON 复制对应状态并滚动 Inspector。文字通过 OCR 与原像素字形核对，开关以复选框像素核对。

## 逐项判定

表中原帧与补抓帧均相对于各自根目录。普通原帧为 1280×760，窄 Scene 原帧为 100×340。

| 状态 | 原帧 | Inspector 与 Scene 判定 |
| --- | --- | --- |
| 选中、正速 | `positive.png` | **通过。** `inspector-positive.png` 显示完整组件标题、选中的复选框、菜单入口、完整 `Speed (units/s)`、`1.2` 与 `Affect Layers / Everything`。Scene 从有效碰撞体中心向右画青色实线箭头，标注 `1.2 units/s`。 |
| 负速 | `negative.png` | **通过。** `inspector-negative.png` 的速度保留 `-1.2`。Scene 箭头向左，标注绝对值 `1.2 units/s`。 |
| 零速 | `zero.png` | **通过。** `inspector-zero.png` 显示 `0` 与 `Stationary`。Scene 用中心中性短横线和 `0 units/s`。 |
| 旋转父级 X 镜像 | `mirrored-parent.png` | **通过。** 父级绕 Z 转 30° 并镜像 X，子级沿本地 +X 配置正速。原帧箭头向左下，对应屏幕向量约 `(-0.8660, 0.5)`，速度仍为 `1.2 units/s`。 |
| 旋转下的子级 X 镜像 | `mirrored-child.png` | **通过。** 同一旋转移除父级镜像并改为子级 X 镜像，箭头仍向左下，单位与绝对速度一致。 |
| 取消选中 | `deselected.png` | **通过。** 平台仍可见，效应器箭头和速度标签均隐藏。 |
| 关闭效应器 | `disabled.png` | **通过。** `inspector-disabled.png` 的复选框清空，速度和层字段仍显示。Scene 箭头与标签隐藏。 |
| 空受力层 | `empty-mask.png` | **通过。** `inspector-empty-mask.png` 显示 `Nothing` 和 `No affected layers`，保留速度字段。Scene 箭头与标签隐藏。 |
| 缺少 Collider 2D | `missing-collider.png` | **通过。** `inspector-missing-collider.png` 显示完整原因 `Requires a solid Collider 2D on this object`，数值框和层选择框仍显示。Scene 箭头与标签隐藏。 |
| 窄 Scene | `narrow.png` | **通过。** Scene 实际视口 100×196，保留指向右侧的青色箭头，省略速度标签。 |
| 单向平台叠加 | `one-way.png` | **通过。** 青色实线切向箭头与绿色单向辅助线各自可辨，`1.2 units/s` 与 `One Way` 错开。冻结探针断言两标签纵向间隔至少 16 px。 |
| Scene overlay 隔离 | `scene-overlay-{on,off}.png`、`game-overlay-{on,off}.png`、`player-overlay-{on,off}.png` | **通过。** Scene 中心 18×8 对照区域差 28 像素，最大通道差 80。Editor Game 与 Player 各自开关对照均差 0 像素、最大通道差 0。四张游戏帧每张有 2184 个非背景像素、2 批次和 24 个四边形。固定步为 0，新增碰撞和触发均为 0。 |

冻结抓帧的几何探针核对中心附近的箭头落点。原夹具碰撞体 offset 为零，非零 offset 的预期锚点见冻结候选 `crates/me-editor/src/physics_2d/surface_effector_tests.rs` 的 `surface_effector_scene_preview_geometry_and_visibility`。Add Component 搜索、签入数值、Layer Mask 弹层及移除交互属 SFE-09，见 [编辑入口记录](subtask_f6680d86.md)。本次快照核对控件外观和状态，交互及非零 offset 用例未另行重跑。

## 复现与实际退出码

从任务工作树运行。原始证据保留在 QA 路径，复跑输出使用独立目录。

```powershell
$root = 'G:/work/github/MEgine/tmp'
$bin = "$root/shared-release-candidates/687b5826"
$out = "$root/docs-artifacts/task_9612d5af/687b5826"
python "$out/review-audit.py"
crew-build -- python -B scripts/verify-surface-effector-2d-overlay.py --editor "$bin/me-editor.exe" --cli "$bin/me-cli.exe" --out "$out/replay"
& "$bin/me-editor.exe" --nographics --capture-editor "$out/inspector-positive-replay.png" --mscene "$out/inspector-scenes/positive.mscene.ron" --select Platform --width 1280 --height 760 --inspector-scroll 800
```

- QA 原运行总退出码 0，Cook、Editor、两次 Player 各为 0。本次复用该运行，独立原帧审计退出 0。
- 本次 6 次 Inspector 离屏补抓均退出 0。正、负、零、禁用、空掩码使用滚动量 800，缺 Collider 使用 490。退出码和 OCR／像素复核见 `inspector-exits.json`、`inspector-ocr.json` 和 `inspector-pixels.txt`。
- 本次未编译，未扩大到其他 SFE 批次。SFE-10 走查无待补项。
