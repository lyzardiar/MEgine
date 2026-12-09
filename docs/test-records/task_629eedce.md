# task_629eedce · RawImage 共享 Release 验收

## 结论

候选 `dd83e6e75e0274277c3a730a3c8a313e1b3085e7` 未通过 RI-01～08 整体验收。RI-07 作者事务探针退出 101。RI-05 手写坏 UV 修复后的诊断清除、RI-06 指定父提交的完整零差对照尚未验证。三路渲染、隔离 Cook、已执行的旧内容与 RT 回归通过。

本单只新增本记录，项目源码和资产沿用候选内容。Cook、旧内容和作者事务的分项回执分别见 [Cook](subtask_f155aa46.md)、[旧内容](subtask_4c8a1079.md)、[作者事务](subtask_955272f2.md)。

## 候选与夹具

远端 `origin/rewrite/v2` 为上述提交，包含独立夹具 `52a897e` 和 RawImage 实现 `becf00a`。共享目录原有候选的构建输入均有差异，因此通过 PATH 中的受管 Cargo 执行一次 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 0。使用共享 `target/`，Windows MSVC x86_64 Release、默认 features，Rust 1.100.1。本分支合入分项文档后与候选的 Cargo 配置、锁文件、crates、assets 和 scripts 无差异，复核阶段直接复用。

候选根目录 `G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/`。以下 SHA-256 均已实测。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `fbb2dd88c10c0031c8c169dcfe5ab18f5718fcd99fa397853486aa5ead2dd6f5` |
| `me-editor.exe` | `08986c30e53c4f49ce65c4787362134ec159f9525a4314838f4c02c6243e066c` |
| `me-player.exe` | `bad7d37c45de13a7ac5eb675173b2e60e17fed9187573f2c15c4fa3f9a596846` |
| `me-cli.exe` | `b47494680e8e54437ba2fe5fe0bb834ebe867fc0e60c6a38c5c71cbaa2f6c118` |
| `assets/canvas-raw-image/raw-image.png` | `2f42385d8c8fc8f1e0c3ce0eea30badf377103946fc3c82f52d078b869615f60` |
| `assets/canvas-raw-image/mask.png` | `16d60f660176265475efc87b208bf666ec99235d23ae51be9504b4a5d8ce6b56` |
| `assets/canvas-raw-image/expected.md` | `d5a5d43d581ef5a19379581ba2209fc7a70f18fbae330910609365615a2d2658` |

## RI-01～08

| 用例 | 判定 | 实测 |
| --- | --- | --- |
| RI-01 | 通过 | 三路两档的 16 色表和上下方向正确。半透明白格合成 RGBA 为 `188,188,188,255`。 |
| RI-02 | 通过 | 三路局部四点、Tint 和无纹理白基底符合独立真值。Tint 与组 Alpha 合成 RGBA 为 `71,137,99,255`。 |
| RI-03 | 通过 | 源工程双端验证硬裁、180° 旋转、Camera／World 投影和滚轮。两档纹素边界上移 32／64 px，视口保持固定，Press 命中 `Raw, Under, Under`。补充 Horizontal Layout Group 将子节点从预置偏移解算到参考矩形，8 帧与原对照零差。裁剪外均为 `0,0,0,255`。 |
| RI-04 | 通过 | 三路模板孔与裁外命中下层，源 Alpha 半透明或 Tint Alpha 为零时保留几何命中。关闭 Raycast Target 或组 blocks_raycasts 后穿透。两档软边 RGB 为 188、183，均命中 Raw。 |
| RI-05 | 部分通过 | 双端 None 白基底、错误类型／缺源／错误 GUID 棋盘、GUID 改名、四步持续缺件诊断各一次、重绑下一帧恢复及 UV／Tint 保留均有证据。手写坏 UV 以全图预览并有诊断。越界 UV 作者拒绝与修复后清除诊断缺事务回执，Cook 对坏 UV 拒绝通过。 |
| RI-06 | 部分通过 | 候选普通 Image、九宫格、硬软裁、Alpha／遮罩命中、历史 RON／BIN，共 20/20 路通过，10 组 Editor／Player 全帧零差。旧冻结归档 `71bcbdde` 与候选夹具指纹一致，普通 Image、Alpha 命中、裁剪和模板命中的 8 个重叠路次全帧零差，命中回执一致。指定实现前父提交 `53c65b53e5cb7c3716f0e2b9af81339ecf704370` 无匹配冻结产物，九宫格及历史归档缺该基线对照。 |
| RI-06 RT | 通过 | Editor RT 探针退出 0，两档首帧、空闲透明、同帧 Resize、反馈截断与恢复、主辅相机通过。补测双端各跑屏幕及离屏对照，4/4 退出 0。屏幕命中 `ScreenButton, AuxButton`，RT 绑定后命中 `ScreenButton, None`。Player Frame Debugger 确认存在 CameraSample 的辅助 Canvas 绘制 Pass。 |
| RI-07 | 失败 | 作者事务入口在定位 `RawUvX` 时 panic，退出 101，位置 `crates/me-editor/src/headless_canvas/auto_layout.rs:142`。创建、绑定、UV、Tint、清除 Undo／Redo，取消／无效输入零历史，文本与二进制重开、Prefab 源传播／键级还原／物化、Play／Stop 隔离均未取得运行回执。 |
| RI-08 | 通过 | Cook 退出 0，三种可达身份各一份载荷，排除诱饵、关闭场景及原始 PNG。隔离包内 Player 与冻结 Player SHA-256 相同。缺源、坏侧车、错误类型、坏 UV 各退出 1，分别报缺源或侧车、GUID 纹理缺失、要求 TextureColor、无效 UV。 |

Cook 索引 `cook/package/Library/RawImage/index.ron` SHA-256 为 `157085fbbfc21744a2354d115e7a9167df16ac17dae53587a691b28831b2a4d7`。同目录 direct `70d5b813-406f-4ca9-9d01-42815b99c911.mcook`、Prefab `70d5b813-406f-4ca9-9d01-42815b99c812.mcook`、物化覆盖 `70d5b813-406f-4ca9-9d01-42815b99c813.mcook` 权属独立，三份内容 SHA-256 均为 `d9da5b5230f6690c1a2bb90058d13e44a116e3971d6d121e2165e73602aa6fd5`。

## 回放与证据

将 `$c` 设为候选根目录，`$proof` 设为 `G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce`。交接用脚本和原始证据均在该目录。

```powershell
python -B scripts/replay-canvas-raw-image.py --out "$proof/source-retest" --editor "$c/me-editor.exe" --player "$c/me-player.exe" --scale 1 --case full
python -B "$proof/source-parity/truth-check.py"
crew-build -- python scripts/replay-canvas-raw-image.py --cli "$c/me-cli.exe" --out "$proof/cook-retest"
python -B scripts/replay-canvas-raw-image.py --player "$c/me-player.exe" --project "$proof/cook-retest/package" --out "$proof/cook-retest/replay-1x" --scale 1 --case full --case local --case tint --case none --case mask --case mask-alpha --case mask-transparent --case mask-raycast-off --case mask-group-off --case soft
python -B "$proof/compare-three-routes.py"
python -B "$proof/compare-archived-controls.py"
python -B "$proof/verify-rt-input.py"
& "$c/me-editor.exe" --nographics --verify-canvas-raw-image-authoring "$proof/fixture/source" assets/scenes/full.mscene.ron "$proof/authoring-retest"
```

隔离回放将 `--scale` 与输出目录改为 2 档即可复跑。源工程示例可替换用例和档位。原始运行的逐条命令和退出码见 `source-parity/run-results.json`、`cook/invalid/*-managed.log` 与分项回执。布局组补测将 `--project` 设为 `$proof/layout-group/source`，两档各加 `--case clip --case clip-scroll`，同时传入冻结 Editor 和 Player。

- 源工程 84/84 次基础回放、8/8 次额外命中和诊断回放通过。独立真值统计 524 个有效 RGBA 探针，最大误差 0。隔离包 20/20 帧、78 个独立探针，最大误差 0。
- `three-route-report.json` SHA-256 `c4d96245a4380b4258ce7aa47436131a59bf3e4675e728b2e501408ff0f72472`。42 组源工程双端全帧等价，其中 20 组包含 Cooked Player。所有配对最大通道差 0 LSB，硬裁与模板裁剪外非黑像素 0。分辨率 (320×180、640×360)，Vulkan / AMD Radeon RX 6800 XT。按同一脚本最终状态对帧，回执保留各端原生捕获计数。遮罩交互在 Editor 为 1 帧，在 Player 为 4 步；两端命中和最终画面一致。
- `legacy/archived-control-diff.json` SHA-256 `a05d22b5444887e5723fe5b1667861bbb79dd981b84e38e1c4705a9895b12e95`。`legacy/rt-input/report.json` SHA-256 `c60f33ba011d28990c302d5c127a67eba4147990c97d3419da5f8087e117bedf`。
- `authoring/run.log` SHA-256 `bbbc818783c2486af75c3c65de2331933e335de2b17bfaeecac72288c6d60c0b`。修复探针或控件定位后复跑 RI-07，并补齐 RI-05 诊断清除与 RI-06 指定基线证据。
