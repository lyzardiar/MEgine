# task_da78d43f · SpriteShape2D 同候选离屏视觉走查

## 结论

SS2U-07 通过合并提交 `5073101` 的 Debug Editor 定向复测，覆盖 360 px 和 200 px 栏的自交、解结与撤销。冻结候选 `ed9c23ab19cc506155060c8e98ebda17fe933636` 的双端矩阵继续有效。首轮按 UE §1～5 走查时，自交诊断卡识别 `Seg #0 × #2`，轮廓摘要仍显示 `4/64 pts · CCW · –/512 verts`，卡片缺少 §4 要求的端点索引。首轮帧和结构化报告保留于 `matrix/`。

输入规格为 `docs/designs/sprite-shape-2d-ue.md` §1～5，机器基线为 `docs/test-records/task_5cab516b.md` 的复验段落（`9981866`）。回放涉及 `crates/me-editor/src/headless_sprite_shape_2d/replay/{inspector,spline,archive}.rs`，并关联 `crates/me-editor/src/inspector_sprite_shape_2d.rs`、`crates/me-editor/src/sprite_shape_gizmo.rs` 和 `crates/me-editor/src/sprite_shape_gizmo_draw.rs`。首轮驱动为 `scripts/verify-sprite-shape-2d.py`，采集工作树基线为 `16a675a`。QA 工作树的抓帧路径不可用，因此用原冻结二进制重新采集。全程无头，无 Release 重建。

## SS2U-07 修复

`crates/me-editor/src/inspector_sprite_shape_2d.rs` 自交摘要显示 `Self-Intersecting`，有效网格恢复后显示 `CCW` 和顶点数。诊断卡每个冲突段各占一行，显示段号及两端索引。闭合段终点回到 `#0`，单段自环只显示一行。

`crates/me-editor/src/headless_sprite_shape_2d/replay/inspector.rs` 在 360 px 和 200 px 栏分别验证诊断文字、端点行和可视边界，点击解结再撤销，逐状态保留离屏帧。解结同时核对事务、Inspector、Scene 交点及 Game 像素，撤销核对原组件、历史、诊断文字和交点恢复。

```powershell
cargo run --locked -p me-editor --bin me-editor -- --nographics --verify-sprite-shape-2d tmp/docs-artifacts/task_da78d43f/diagnostics-retest/sandbox
```

该命令使用共享 Cargo 缓存构建 Debug Editor，在新沙箱运行 SpriteShape2D Editor 回放。SS2U-09～11 的 Release 双端结论沿用 `ed9c23a`。

- 实测退出 `0`，报告 `failed=0`，19 个 Editor 检查通过。360 px 和 200 px 下，异常摘要与两条端点行完整可见。解结后显示 `4/64 pts · CCW · 4/512 verts`，撤销后恢复红色自交摘要、两条端点行及 Scene 交点。每栏各提交 1 笔解结事务，撤销后 Game 帧与自交初始帧逐像素一致。
- 复验证据位于 `tmp/docs-artifacts/task_da78d43f/diagnostics-retest/`。普通栏帧为 `scene_conflict.png`、`scene_untangled.png`、`scene_conflict_undo.png`，窄栏帧在对应文件名添加 `_200px`。目视抽检 `review_inspector_states.jpg` 和 `review_inspector_states_200px.jpg`，画面按自交、解结、撤销排列。另保留 `inspector_normal.png`、`inspector_200px.png` 和 `editor.log`。采集后回收 `sandbox/`，路径检查返回 `False`。
- Debug Editor SHA-256 为 `3fd025f44d82256765c805c6d684f2ed13ab019c6fcfe274c3e13db281192e2b`。新 `editor_verify_report.json` SHA-256 为 `1194b64db3a205038ee16c2c32da21b586494b052aa27b03087e8d64eebaf141`。冻结候选报告的原 SHA-256 复核一致。

## 合并版 Editor 复验

合并提交 `5073101a8dd3fe6ef9ed7aa966abe9ccb1d52063` 的第二父提交为 `rewrite/v2` 的 `7561a2324d8dd9905fbd1a804b997a5af9d417c1`。冲突涉及 Inspector 和离屏回放两个 Rust 文件。合并保留两栏的三态帧、原报告字段和三态逐栏标签，并将 `CCW` 摘要限定于无诊断且有有效顶点数的轮廓。`git ls-files -u` 输出为空，合并差异的 `git diff --check` 退出 `0`。

```powershell
cargo build --locked -p me-editor --bin me-editor --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
Get-FileHash -LiteralPath $editor -Algorithm SHA256
& $editor --nographics --verify-sprite-shape-2d tmp/docs-artifacts/task_da78d43f/merge-5073101/replay
```

受管构建 `84848-57356-c7ac0311-f011-4dc0-ad2e-28de4d4938b2` 退出 `0`。Windows x64 Debug Editor 无头回放退出 `0`，报告 19 通过、0 失败，`capture_error=null`。二进制运行前后的 SHA-256 一致，均为 `cee9c2ca6a156d4469009511c259b73ed24587b4fb60b07851b8421297a36a0e`。报告 SHA-256 为 `379ca108c18d74b4c1dac72fb44e862112f831d0709538f4c3a52b3bbc62139d`。

SS2U-07 / SS3-06 在两个栏宽的自交与撤销状态均显示红色 `Self-Intersecting` 摘要及 `Seg #0 · Points #0 → #1`、`Seg #2 · Points #2 → #3`。标签横向溢出为 0 px。解结各提交 1 笔事务，恢复 `4/64 pts · CCW · 4/512 verts`，诊断卡和 Scene 冲突标记消失。撤销恢复诊断、Scene 交点和自交初始 Game 帧。

证据目录 `tmp/docs-artifacts/task_da78d43f/merge-5073101/` 保留 `build.log`、`editor.log`、`editor_verify_report.json`、两次退出码和候选指纹，以及 `scene_conflict.png`、`scene_untangled.png`、`scene_conflict_undo.png` 和各自的 `_200px` 帧。两张 `review_inspector_states*.jpg` 已目视抽检。`collect.log` 记录六张对应帧与 `diagnostics-retest/` 逐像素 RGB 一致，合并前复验报告及 `ed9c23a` 矩阵报告的指纹均匹配。回放沙箱 `replay/` 已回收。

## 候选与证据

Windows x64 Release，默认特性。候选清单位于 `G:/work/github/MEgine/tmp/shared-release-candidates/ed9c23a/candidate.json`，实测 SHA-256 如下。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `a9f08fc7ed8fe9250a01970a5137965461dc027ef7ee2f9acf180b1a0546057c` |
| `me-editor.exe` | `87e75ce67d4128cf457fe20df8db4912645e4ec3c12b94e269e2d30cd68c2825` |
| `me-player.exe` | `0f4ef5c4687548704972d8b1a5e47e522838a26d2668be1714cf7c37642d9e12` |
| `editor_verify_report.json` | `da02193161cdc5012ad31c4459c1afee6dff03919ed8b9b36cde19673c0202bd` |

本地证据根目录为 `tmp/docs-artifacts/task_da78d43f/`。`matrix/` 保存冻结候选帧、JSON 和 Player 日志，`diagnostics-retest/` 保存修复版 Editor 复验证据。标准矩阵输出 13 张 PNG、6 份日志和 1 份 JSON。首轮目视抽检 `review_inspectors.jpg` 和 `review_conflict.jpg`，分别对照原始 Inspector 双栏帧和自交帧。动态操作采用同候选的结构化回放及帧比较。

## SS2U-01～12 逐项判定

| ID | 判定 | 实测与证据 |
| --- | --- | --- |
| SS2U-01 | 通过 | 复用 QA `9981866` 的架构与资产检查退出 0。`git diff --numstat dfa4efd 02c3db4 -- crates/me-editor/src/controls.rs crates/me-editor/src/scene_ops.rs crates/me-scene/src/transaction.rs` 退出 0，前两文件分别增删 9/9、3/3，事务入口沿用已有分派。 |
| SS2U-02 | 通过 | `editor_verify_report.json` 的 SS2U-02 / SS3-01。`GameObject` 新建默认 2×2 四点正方形，选中 #0，单次撤销删除、重做恢复。`Component` 挂载一笔事务，重复挂载及 `RectTransform` 行置灰并提示。Hierarchy、Scene 右键及 `+ Add Component` 路由通过源码核对，共用相应菜单项和守卫。 |
| SS2U-03 | 通过（含修复版复测） | `matrix/` 和 `diagnostics-retest/` 的 `inspector_normal.png`、`inspector_200px.png`、SS2U-03。1600×900 帧的栏宽 360 px，位置与两条切线各占同一行。880×640 帧的栏宽 200 px，位置分行且滑条下移。两栏各 49 个控件，横向溢出和重叠均为 0。回放确认四分区存在、窄栏的两条切线也分行，三模式组宽度为 174 px。窄栏帧首屏止于位置区，模式组和下方分区以结构化几何核对。 |
| SS2U-04 | 通过 | SS2U-04 / SS3-03 中切线距锚点 1.903 px 时切线获命中，锚点固定。Continuous 右切约 `(0.6, 0.8)`、左切约 `(-0.3, -0.4)`，保留左切模长 0.5。Broken 保留对侧，经过 Linear 后切回可恢复存储切线。`sprite_shape_gizmo_tests.rs` 覆盖 P1 > P2 > P3 的同位竞争和 6/6.5 px 边界，SS3-10 断言 Scene 中 #0 两道接缝环存在。 |
| SS2U-05 | 通过 | SS2U-05 / SS3-04、05。De Casteljau 插点 9→10，最大误差 `2.3841858e-7`，入栈 1 笔并可撤销。3 点时 Delete 由控点编辑消费，实体保留，历史 +0。64 点时无 Scene 中点标，插点历史 +0。 |
| SS2U-06 | 通过 | SS2U-06 / SS3-02、03。锚点连续 10 次移动，松手前轮廓和 Game 帧变化、历史与脏标不变。Esc、右键、失焦分别恢复初值和初始像素。松手和滑条提交各 1 笔，删除实体后两次撤销可恢复实体并回退控点。切线松手前已读到耦合后的数值。 |
| SS2U-07 | 通过（合并版复测） | `merge-5073101/` 的六张状态帧和报告 SS2U-07 / SS3-06 记录双栏自交摘要、端点索引、解结和撤销。普通栏和窄栏分别捕获 194 与 110 个红色虚线节点，交点邻域 8 与 6 个标记像素，每栏去重告警 1。合并前的双栏证据见 `diagnostics-retest/`。冻结候选 Game 与 Player 的冲突探针为清屏色，见 `matrix/`。 |
| SS2U-08 | 通过（回放范围） | SS2U-08 / SS3-07 确认空 Fill 为纯色、空 Edge 无边，Project 可拖回两个通道。Edge slice 99 仅在该通道出现棋盘格，正常填充及相邻实体的探针像素保持。`Ctrl+S` 后参考图保留原 GUID、path、slice 99，重新打开组件完全相同，拖回合法精灵后 Game 全帧恢复。`player_broken.log` 记录同候选 Player 在同一断链上预检退出 1，未生成帧。Picker 的重绑入口通过源码核对，回放使用 Project 拖放。 |
| SS2U-09 | 通过 | SS2U-09 / `atlas` 段显示 padding 2→8 且绑定矩形确实移动，网格重建 0。`E/P_s*_pad*.png`、`E/P_s1_fallback.png` 对拍的 `MAE_RGB=0.0`、`MaxChannelDiff=0`。`player_fallback_s1.log` 报告图集缺页后使用源精灵。 |
| SS2U-10 | 通过 | `E/P_s1_pad*.png` 与标准驱动的 S1-P01～13。凹湾保持清屏、圆拱内外命中真值、接缝两侧相邻像素连续，Bevel 尖角外探针为清屏。两组双端全帧 RGBA 差 0。 |
| SS2U-11 | 通过 | `E/P_s2_pad*.png` 与标准驱动的 S2-P01～13。旋转、X/Y 负缩放及草顶朝向、覆盖顺序全部命中真值。交点 `(520,180)` 与上叶 `(520,148)` 均为 `(18,24,38,255)`，两组双端全帧 RGBA 差 0。 |
| SS2U-12 | 通过 | SS3-08 单键还原控点并保留 Edge Width，可以撤销。SS3-09 旧 RON 往返差 0 字节。SS3-10 在 Stop 后恢复编辑快照、#6 选择、脏标及 Undo/Redo 各 1 笔，Game 开关 Scene 手柄前后全帧一致。两场景 Game 与 Player 全帧差 0，Player 自交区无诊断叠层。矩阵沙箱和断链临时工程均已回收。 |

## 复现与待测项

在任务工作树执行。标准驱动的 `--evidence-dir` 每次用新目录。该命令以 `--nographics` 启动冻结 Editor 和 Player。

```powershell
python scripts/verify-sprite-shape-2d.py --bin-dir G:/work/github/MEgine/tmp/shared-release-candidates/ed9c23a --evidence-dir tmp/docs-artifacts/task_da78d43f/matrix-repro
```

- 实测目录 `matrix/`，退出 `0`，输出 `SPRITE_SHAPE_2D_ALL_7_DIMENSIONS_VERIFIED_OK`。报告 `failed=0`，SS3-01～10 均 `passed`，双端各 26 探针通过。检查 `Test-Path tmp/docs-artifacts/task_da78d43f/matrix/sandbox` 返回 `False`。
- 自交反馈对照。检查 `matrix/scene_conflict.png` 的首轮摘要和 `diagnostics-retest/scene_conflict*.png` 的修复后摘要及端点索引。夹具为 `assets/sprite-shape-2d/scenes/TransformMirrorAndSelfIntersect.mscene.ron`，目标为 `SelfIntersectingShape`。
- 断链预检复现。在临时项目复制 `assets/sprite-shape-2d/`，把 `ConcaveCurveAndSeam.mscene.ron` 内 `ConcaveArchIsland` 的 `edge_sprite_slice_id` 改为 `99`，用冻结 `me-player.exe --project <临时项目> --scene assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron --width 640 --height 360 --frames 0 --nographics --out <临时输出>`。Player 按预期退出 `1`，日志包含实体、edge、GUID、源路径和 slice 99。临时核对脚本 `tmp/docs-artifacts/task_da78d43f/review-check.py` 退出 `0`，同时核对 10 对全帧 RGBA 最大通道差均为 0，见同目录 `review-check.log`。
- 当前返工指定的 Editor 复验项均已完成。本轮 Release 双端矩阵沿用冻结候选的结果，新 Release 构建按共享批次安排。
