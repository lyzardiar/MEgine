# task_629eedce · RawImage 共享 Release 验收

## 结论

**初轮记录。** 候选 `dd83e6e75e0274277c3a730a3c8a313e1b3085e7` 未通过 RI-01～08 整体验收。RI-07 作者事务探针退出 101。RI-05 手写坏 UV 修复后的诊断清除、RI-06 指定父提交的完整零差对照尚未验证。三路渲染、隔离 Cook、已执行的旧内容与 RT 回归通过。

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

## 修复候选总验收

**RI-01～08 通过。** 规格用例在修复版三路复跑，并复核同候选的 RI-05～07 回执。初轮记录保留用于追溯。额外的 Prefab 探针发现覆盖键与场景值不一致时的跨端差异，复现和明确覆盖键的对照另列。

远端 `rewrite/v2` 为 `0a020c223cc8323b0a6d9bf36e91cecaa7c38aed`。与冻结 `d3eace03257aa37a5fb7676635852658fc1b6959` 只差四份验收文档。以 `git diff --name-only d3eace0 0a020c2`、`git rev-parse '0a020c2:crates' '0a020c2:assets'` 和 `Get-FileHash` 核对源码、资产、锁文件、配置和产物，直接复用 Windows x86_64 MSVC Release、默认 features。候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/` 可供视觉走查使用。

| 文件 | SHA-256 |
| --- | --- |
| candidate.json | bfed30f93968bdb998e1b867a03199c9da5145c9f792ad229c5c6f28b09fc520 |
| me-editor.exe | 2f8c0bec0476b2ff35314e344f3ddeead8fc0794a3697bf3621aaab3b04c9ada |
| me-player.exe 与回放包内 Player | f2f97f1ea5f08d99f462f4d0d308c6893d8c83438dd04a063ca4f8a5cda7d64a |
| me-cli.exe | 4f9dc25eb41bf0263b765161a673a553fa0decd59705ef5b3c2594f47f110bdb |
| Cargo.lock | a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e |
| Cargo.toml | 54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3 |
| raw-image.png / mask.png | 2f42385d8c8fc8f1e0c3ce0eea30badf377103946fc3c82f52d078b869615f60 / 16d60f660176265475efc87b208bf666ec99235d23ae51be9504b4a5d8ce6b56 |
| assets/canvas-raw-image/expected.md | d5a5d43d581ef5a19379581ba2209fc7a70f18fbae330910609365615a2d2658 |

| 用例 | 修复候选结论 |
| --- | --- |
| RI-01 | 320×180 与 640×360 三路均通过 16 色和方向对账，半透明白格为 RGBA 188,188,188,255。 |
| RI-02 | 两档三路的局部四点、线性 Tint 和 None 白基底通过，Tint 合成为 71,137,99,255。 |
| RI-03 | 两档源工程双端的布局、硬裁、滚轮、旋转和 Camera／World 投影通过。布局组 8 帧，两档滚轮后 Press 均为 Raw、Under、Under。裁外为 0,0,0,255。 |
| RI-04 | 两档三路的模板孔和裁外底色精确，几何及穿透命中一致，软边为 RGB 188、183。 |
| RI-05 | 两档重跑 None、缺件、错误类型／GUID、改名、手写坏 UV 与重绑。作者补验实际修正坏 UV 并重开，双端诊断清除，8 帧的 128 个独立样点零差。 |
| RI-06 | 指定父提交 53c65b5 复用构建输入等效的冻结 687b5826。22 路旧画面和事件零差，26 张 RT 归档零差。两档主按钮各命中 3 次、点击 1 次，离屏目标命中、接收、捕获、点击均为 0。 |
| RI-07 | 作者回放退出 0，20 项事务断言齐全，360／200 px 各 10 个控件命中。 |
| RI-08 | 隔离 Cook 退出 0，direct、Prefab、物化覆盖各一份载荷，重复项去重。诱饵和关闭场景排除，源 PNG 与侧车不在包中，包内 Player 与冻结 Player 同指纹。缺源、坏侧车、错误类型、坏 UV 均退出 1，各有实体和原因，均无成功清单。 |

RI-05～07 的原始复核在 `G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/`，`python -B "$supp/audit.py"` 再次退出 0。完整事务、诊断和基线指纹见 [task_8573031e.md](task_8573031e.md)。

### 回放命令

```powershell
$b = 'G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce'
$p = "$b/d3eace0"
$c = 'G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0'
$supp = 'G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e'
$replay = 'scripts/replay-canvas-raw-image.py'
crew-build -- python -B $replay --out "$p/cook" --cli "$c/me-cli.exe"
foreach ($n in 1,2) {
  python -B $replay --out "$p/source-$($n)x" --scale $n --editor "$c/me-editor.exe" --player "$c/me-player.exe"
  python -B $replay --out "$p/layout-$($n)x" --project "$b/layout-group/source" --scale $n --editor "$c/me-editor.exe" --player "$c/me-player.exe" --case clip --case clip-scroll
  python -B $replay --out "$p/cook/replay-$($n)x" --project "$p/cook/package" --scale $n --player "$p/cook/package/me-player.exe" --case full --case local --case tint --case none --case mask --case mask-alpha --case mask-transparent --case mask-raycast-off --case mask-group-off --case soft
}
foreach ($case in 'missing','bad-sidecar','wrong-type','bad-uv') {
  crew-build -- "$c/me-cli.exe" build "$p/cook/invalid/$case" --target windows --out "$p/cook/rejected-confirm/$case"
}
python -B "$supp/audit.py"
python -B "$p/compare.py"
python -B "$p/audit-final.py"
```

源工程命令两档各退出 0，46 帧、262 个探针。布局组两档各退出 0，4 帧、16 个探针。隔离包两档各退出 0，10 帧、39 个探针，使用包内 Player。按最终脚本状态对齐，规格覆盖的 20 组三路、其余 24 组源工程双端及 4 组布局组双端均为 0 LSB、0 差异像素，裁外非黑像素为 0。`three-route-report.json` 逐帧登记 PNG 指纹、后端、帧号、ROI、命中和通道差，SHA-256 `d86256ba2a4db0475dfe871204324f17706b45799d49fa0c4962eebcb86e5790`。

Cook 构建清单 SHA-256 `784761f0dbb97d72b851c64fc7cbb528c4799d643f52a6c506ee9d2cb0334771`。RawImage 索引与三份载荷指纹均与初轮一致。负例详细退出码和诊断见 `cook/negative-results.json`。

### Prefab 附加探针

原夹具在物化实体中写入 Tint，但覆盖键只声明 Texture、UV 等字段。Editor 继承源 Tint，两路 Player 显示物化 Tint，源 Player 与 Cooked Player 零差。Editor 与 Player 的最大通道差为 156 LSB，差异只在覆盖实体矩形，1× 为 4096 像素、2× 为 16384 像素。旧冻结 `dd83e6e` 用同一源工程以 `--case prefab-dependency --scale 1` 运行，退出 0 并复现相同 1× 差异。原始扩展比较 `compare.py` 因此退出 1。

保留原夹具和原帧，另在临时副本 `prefab-aligned/assets/scenes/prefab-dependency.mscene.ron` 添加 `ui_raw_image.tint` 覆盖键，使其与已有物化值一致。以 `crew-build -- python -B $replay --project "$p/prefab-aligned" --out "$p/cook-aligned" --cli "$c/me-cli.exe"` 再 Cook。以该副本和 `cook-aligned/package` 两档运行 `--case prefab-dependency`，输出分别为 `aligned-<档位>x` 和 `aligned-cooked-<档位>x`。所有运行退出 0，两档各四个样点符合预期且三路全帧零差。`audit-final.py` 验证规格用例、旧版复现和明确覆盖键的对照，退出 0。`prefab-followup.json` SHA-256 `eacb4733bb3268872b453844ace46316dd51cebde6beefd77ccffbe410edf41f`。原夹具的跨端差异仍可复现。
