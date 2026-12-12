# task_a1575f9c｜2D 相机多边形约束 Release 双端验收

## CPC-U07 修复后复验｜候选 47a5e69

**本轮标准 Release 门禁及生产 Cook 往返通过。** CPC-U07 保存状态断言已关闭。

Windows x64 Release 候选 `47a5e696f059f7d2efeddb3e4e511536b0864a3f` 包含 `e557fe7`、`c59e6dc` 和 `ef0b6bf`。冻结时 `origin/rewrite/v2` 指向该提交，构建工作树 `e0fb06ed4359c07961c891f54391117e8548245c` 相对候选仅有测试记录及台账差异。共享目录无对应冻结产物，`d7b2d47` 缺少 CPC-U07 的 Editor 修复。本轮使用共享 `target/` 受管增量构建一次，目标 `x86_64-pc-windows-msvc`，Release 默认特性。业务源码和标准驱动沿用候选版本。

证据路径以 `G:/work/github/MEgine` 为基准。本节 `$candidate` 指 `tmp/shared-release-candidates/47a5e69`，`$proof` 指 `tmp/docs-artifacts/task_a1575f9c/47a5e69`，`$replay` 指 `$proof/replay/task_a1575f9c_47a5e69`。

| 冻结清单及输入 | SHA-256 |
| --- | --- |
| `$candidate/candidate.json` | `38c421bcbac0bc8dfca67ca327bac355e488f66b5d3ad8ead9e5b00dbe83f061` |
| `Cargo.lock` | `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3` |
| `Cargo.toml` | `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3` |
| `$candidate/me-editor.exe` | `2ace7bf08094554e9697087472cc27b171358a55ac1cf4bc53fa8042773ab5ac` |
| `$candidate/me-player.exe` | `0381b7e47ac41efce396e9fc6af3f38dc6f05283349bd6681bda26de7383607b` |
| `$candidate/me-cli.exe` | `95a2f4d8cbaefe292975d180a5c6cc1d77098740147a269906ca97981a3ff2e1` |

### 命令与退出码

| 实际命令 | 退出码与证据 |
| --- | --- |
| `python -B "$proof/freeze_release.py"` → `cargo build --locked --release -p me-editor -p me-player -p me-cli --bins --message-format=short` | 两者均为 0，含排队 1278 秒。三份 PE 为 x64，冻结后重算指纹一致。见 `$proof/build.log` |
| `python -B "$proof/run_qa.py" replay` → `python -B scripts/verify-camera-polygon-2d.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --run-id task_a1575f9c_47a5e69` | 包装器、标准脚本、Editor 及 13 个 Player 场景均为 0。见 `$proof/replay/receipt.json`、`$replay/summary.json`、`$replay/editor/summary.json` 和 `$replay/player/` |
| `python -B "$proof/run_qa.py" visual` | 包装器和四次 `--nographics --capture-editor` 均为 0。展开参数、尺寸及指纹见 `$proof/visual-final/receipt.json` |
| `python -B "$proof/run_qa.py" impact` → `"$candidate/me-editor.exe" --nographics --verify-sprite-shape-2d "$proof/spriteshape-impact/sandbox"` | Editor 0，19/19 通过。包装器在读取报告前清理沙箱时遇到 WinError 145，退出 1。复核保留的原始报告，19 项状态均为 `passed`，失败数 0。见 `$proof/spriteshape-impact/final-receipt.json` |
| `python -B "$proof/verify_cook.py"` | 0。复核 CPC-U07 的保存状态、旧档与 19 对标准精灵帧，执行下列生产命令。见 `$proof/cook/receipt.json` |
| `crew-build -- "$candidate/me-cli.exe" cook "$proof/cook/project"` | 0，生成 1 项纹理 Cook 数据。见 `$proof/cook/cook.log` |
| `crew-build -- "$candidate/me-cli.exe" build "$proof/cook/project" --target windows --out "$proof/cook/package"` | 0，Windows 包含 3 份场景 BIN 和 1 项 `.mcook`。见 `$proof/cook/build.log` |
| 冻结 Player 读取源档，实际包内 Player 读取对应 BIN。两端均传入 `--nographics --out <目录> --project <工程或包> --scene <相对档路径> --width <宽> --height <高> --camera-polygon-replay <计划> --camera-follow-report <JSON>` | 6 条命令各退出 0。完整参数、逐条退出码及源档、Cook 档和 PNG 指纹见 `$proof/cook/receipt.json` |

### 标准矩阵和 CPC-U07

- CPC-01～09 标准探针通过。13 个场景、48 个双端样本逐项对账，19 对帧含夹具精灵，最大 RGBA8 差为 0。标准汇总 SHA-256 为 `4eb460335cad2fd68001da4ed420b4060ff56af9015cf3b746024a008d114763`，Editor 汇总为 `9a7a6c4b20a0d73ce0cc2dd4553369edadf6ed83009dda96c4cfab63da61d7f5`。
- CPC-U01～08 的 6 组 Editor 检查全部通过。CPC-U03 Preview 中心为 `(7,0)`，应用前 Game 为 `(5,0)`，Game 像素不变、作者叠层为 0。Scene 导引首帧断言 43/43 通过。CPC-U08 的 200／260／300 px 横向溢出均为 0，64 点上限、尾行删除、Tab／Shift+Tab、Locate 和 Cancel 通过。
- CPC-U07 使用实际拖动中的草稿，通过 Ctrl+S 分别写启用 RON 和停用 BIN。保存前后草稿、选点、捕获和 Scene 编辑状态一致，两次均显示 `Saved applied bounds only`。重开保留开关、形状、逆绕向四点和休眠矩形端点，同时清除草稿、选点及捕获；两次迟到释放均未改动重开的场景。旧矩形中心为 `(10,1)`，旧正交 F0～F60 共 61 帧取景一致，F0／F60 像素差为 0。
- 影响回归覆盖共用取消入口的 SpriteShape Ctrl+S、Esc 和失焦。报告 SHA-256 为 `379ca108c18d74b4c1dac72fb44e862112f831d0709538f4c3a52b3bbc62139d`。
- 关键帧为 `$proof/visual-final/scene-first-output.png`、`narrow-200-static.png`、`narrow-260-static.png`、`narrow-300-static.png`。窄栏 PNG 是静态布局，实际输入、长错误、焦点与溢出读数见 Editor 汇总。已向 `task_73f36e33` 交接，清单位于 `tmp/docs-artifacts/task_73f36e33/from-task_a1575f9c-47a5e69.json`。

### 同候选生产 Cook

暂存源档逐字节匹配本轮 Editor 保存的启用 RON、停用 BIN 及标准 CPC06 旧布局 RON。包内 Player SHA-256 与冻结 Player 相同，已在回读后移除重复 EXE。Cook 回执 SHA-256 为 `3d1dd404637e39287ac58b1ac2a5a89984e667e96f013f63bdb418eac5ae7fb0`。

| 回读见证 | 双端一致样本 | 中心 | 精灵帧最大 RGBA8 差 |
| --- | ---: | --- | ---: |
| 启用多边形 RON → BIN | 2 | `(2.5,0.5)` | 0 |
| 停用多边形 BIN → 包内 BIN | 2 | `(4,2)` | 0 |
| 旧布局矩形 RON → BIN | 2 | `(10,1)` | 0 |

多边形的四点顺序及矩形端点在回读报告中均一致。三对精灵帧保存在 `$proof/cook/*-loose.1.png` 和 `$proof/cook/*-packaged.1.png`。

### 批次汇总条目

- `task_a1575f9c`，候选 `47a5e69`，纳入 `e557fe7`、`c59e6dc`、`ef0b6bf`。通过 CPC-01～09、CPC-U01～08 的标准探针、实际保存的 RON／BIN、旧矩形与旧正交、生产 Cook 和 SpriteShape 影响回归。功能失败 0，SpriteShape 包装清理退出 1 的原始记录保留。双端、Scene、窄栏与 Cook 的证据位于 `$proof`。
- 未执行本轮标准探针之外的 CPC-05／U02 其余非法轮廓、CPC-06 旧脚本入口及全仓回归。历史 v24 RON／BIN 和 CF-02／05 的独立实测保留在 `56c58ca` 回执中。本条供制作人汇总至 `docs/testing-batches.md`，历史 `7b62130` 与候选 `c543583` 的两份子单记录沿用原归属。

## 历史复验｜56c58ca（回执 7b62130）

**整单门禁失败。** CPC-U07 在 RON 保存后的 Editor 断言失败。运行时双端矩阵、Scene 首帧、窄栏、旧相机回归及生产 Cook 往返通过。以下结果均使用 Windows x64 Release 候选 `56c58ca36e59efd39f946310330a3d573cc88fe5`，包含 `e557fe7` 和 `c59e6dc`。

## 候选与历史证据

证据路径以共享仓库根目录 `G:/work/github/MEgine` 为基准。下文 `$candidate` 指 `tmp/shared-release-candidates/56c58ca`，`$proof` 指 `tmp/docs-artifacts/task_a1575f9c/56c58ca`，`$replay` 指 `$proof/replay/task_a1575f9c_56c58ca`。

| 产物 | SHA-256 |
| --- | --- |
| `$candidate/candidate.json` | `49a656739ab87c4d5f8359eefc0bab2c01c384db92dc4d01f4250e19274dcc1d` |
| `$candidate/me-editor.exe` | `7a5774b9d8f6821632b6bcfd8ce8c2133368e7fd55aba13686be284c93b33299` |
| `$candidate/me-player.exe` | `00cc91a28d4da9b5e1d4c30c13692fe0cf75b47ff8b70d8081ba6372f9455814` |
| `$candidate/me-cli.exe` | `6e1456e9610f7ee2e491c29f5955f1cdf938238059bda1e73edca91d961933d7` |
| `Cargo.lock` | `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3` |

冻结时远端 `rewrite/v2` 为 `56c58ca`。执行工作树 `1d7e4df72a57250bbef8b4c735ee8c8e466d9808` 与该基线仅有两份子单记录差异。既有候选缺少匹配的源码和目标配置，使用受管共享缓存构建一次，目标为 `x86_64-pc-windows-msvc`，采用默认特性。冻结后三端均核对为 x64 PE 并复算指纹。验收期间主干推进到 `d7b2d47`，差异属于 2D 浮力效应器探针，本轮命令继续使用已冻结的相机验收候选。

保留 [subtask_aa909e6a](subtask_aa909e6a.md) 与 [subtask_e55232d8](subtask_e55232d8.md)。两份子单使用 `c54358336d01b99c4c1873ac31bc955f34a0bba6`。前者记录 13 场景、48 阶段及旧驱动的两处故障，后者记录旧档、CF-02／05 和包内回读。新候选的 13 条 Player 命令均带 `--out`，成功回执可省略 `error`。本轮回执的候选归属见各自清单。

## 命令、退出码与证据

在托管工作树根目录执行。表中变量使用上述共享路径，回执保存展开后的命令行。

| 执行 | 退出码与证据 |
| --- | --- |
| `cargo build --locked --release -p me-editor -p me-player -p me-cli --bins --message-format=short` | 0。耗时 1057 秒，日志 `$proof/build.log` |
| `python -B scripts/verify-camera-polygon-2d.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --run-id task_a1575f9c_56c58ca` | 脚本 1，Editor 1，13 个 Player 场景各 0。原始回执 `$replay/summary.json`、`$replay/editor/summary.json`、`$replay/editor.log`、`$replay/player/` |
| `python -B "$proof/reconcile_pixels.py"` | 0。19 对帧均有夹具精灵色，每帧至少 582 个对应像素。`$proof/replay/marker-pixels.json` 含逐帧路径、指纹和像素统计 |
| `python -B "$proof/verify_drawn.py"` | 1。独立输出复现同一 CPC-U07 断言。包装器附加的 `draws > 0` 判据不适用于 2D，Player 的 `draws` 字段计数 3D 绘制，精灵证据以 PNG 色值复核为准。见 `$proof/replay/drawn/` |
| `python -B "$proof/verify_legacy.py"` | 0。历史 v24 RON、BIN 离屏回读均 0。逐条参数及输入指纹见 `$proof/legacy/receipt.json` |
| `python -B "$proof/verify_cf_legacy.py"` | 最终退出 0，CF-02／05 的 14 个场景与分辨率组合通过。1 条 Editor 命令及 28 条 Player 命令均退出 0，见 `$proof/cf-legacy-passed/summary.json` |
| `python -B "$proof/run_qa.py" visual` | 四条 `--nographics --capture-editor` 均退出 0，逐条参数及帧指纹见 `$proof/visual-final/receipt.json` |
| `crew-build -- "$candidate/me-cli.exe" cook "$proof/cook/project"` | 0，Cook 出 1 张纹理。见 `$proof/cook/cook.log` |
| `crew-build -- "$candidate/me-cli.exe" build "$proof/cook/project" --target windows --out "$proof/cook/package"` | 0，Windows 包与构建清单已生成。见 `$proof/cook/build.log` |
| `python -B "$proof/run_qa.py" cook` | 包装器 1。上述 Cook、打包和 6 条 Player 回放均为 0。包装器用 3D `draws` 字段检查 2D 精灵，记录了三条误报。原始参数、退出码及误报见 `$proof/cook/receipt.json` |
| `python -B "$proof/reconcile_cook.py"` | 0。基于同一批报告和 PNG 独立核对，三组 RON／Cook BIN 的 6 个样本和 3 对精灵帧一致 |

标准报告 SHA-256 为 `e2da15b2bec1d569f5f8cfc81525634a054ef78b6b896f14688d3af7f1f1f444`。Editor 详细报告 SHA-256 为 `99463a5fa357bcf87b531006deb75110ee7f09feea0a0aa28263f41b8c5e4cac`。初次标准脚本的受管请求在开始运行前取消，见 `$proof/replay/queued-standard.log`。随后直接运行冻结二进制。

CF-02／05 补验修正了 Editor 输出路径约束，并分别按 Player 所支持的命令模式执行追踪和抓帧。准备阶段失败日志见 `$proof/cf-legacy*/`，最终回执使用同一冻结候选。

## 逐项判定

| 用例 | 判定与实测 |
| --- | --- |
| CPC-01／02 | 通过。斜边与逆序中心均为 `(2.5,0.5)`，角点、接触和退化可行集真值通过 |
| CPC-03／04 | 通过。宽高比、暂停、零尺寸恢复和活动帧半高变化通过。超大视口回退量为 `1.7573593129`，双端各报告一次并在恢复时清除 |
| CPC-05 | 通过。非法草稿拒绝、非法档保留中心、修正并 Snap 后恢复约束。双端非法轮廓诊断各一次 |
| CPC-06 | 通过。旧布局启用矩形中心为 `(10,1)`。历史 v24 RON／BIN 回执相同，帧 SHA-256 均为 `422563b48486484dc93a8a04289864a2ab16e8bb9d3b7f1235b879699874c9bd`。该历史见证跟随关闭，启用行为由 CPC06 和 CF-02 覆盖 |
| CPC-07／08 | 通过。阻尼约束写回、后续固定步、Snap、旋转四角和 Pixel Perfect 暂停／恢复通过。双端 Pixel Perfect 诊断各一次 |
| CPC-09 | 双端显示对账与顶点 Undo／Redo 通过。13 场景、48 样本、19 对帧，最大 RGBA8 通道差 0。Editor 归档重开门禁失败，见 CPC-U07 |
| CPC-U01／02／05／06 | 通过。旋转 Game 取景、非法草稿、取消捕获、切换状态及编辑事务见 Editor 组合回执 |
| CPC-U03／04 | 通过。Preview 中心 `(7,0)`，应用前 Game `(5,0)`，Game 像素不变、作者叠层 0。Scene 首帧 43/43，超大视口提示和 Base 恢复自身取景检查通过 |
| CPC-U07 | **失败**。RON 已写盘。保存后的组合断言失败，Editor RON 重开、迟到释放、停用 BIN 保存及重开分支未执行 |
| CPC-U08 | 通过。200／260／300 px 横向溢出均为 0。64 点上限、尾行键盘定位、删除、长错误定位和取消通过 |

CPC-U07 首次失败见 `$replay/editor.log:55`。保存后的断言位于 `crates/me-editor/src/headless_camera_follow_2d/ui.rs:578`，同时检查脏标记、草稿／捕获和状态栏。实际错误为 `saving changed the draft or omitted save confirmation`，当前回执无法定位具体失败分支。写出的 `$replay/editor/project/scenes/CPC-U07.mscene.ron` SHA-256 为 `76c42e1f45f95e9d4e94baed860037c998f29af7890a1a9741de146cf60c0644`，保留启用开关、`ConvexPolygon`、顺序 `[(0,-6),(-6,0),(0,6),(6,0)]` 及端点 `[-8,-1]`／`[12,3]`。同目录 BIN 由探针在首个保存前生成。

标准 Release 探针覆盖 CPC-05／U02 的自交、未完成坐标输入及 U08 的 65 点上限门禁。本轮未逐个执行其余非法轮廓作者夹具，也未单独执行 CPC-06 的旧脚本矩形及 `null` 入口。

## 同候选生产 Cook

生产项目复制 Editor 实际保存的启用 RON、标准 CPC06 旧布局 RON，以及仅将约束开关改为停用的对照片。三份输入统一使用项目内 `assets/Textures/FollowMarkers.png`。停用对照片覆盖 Cook 的开关往返，Editor 停用 BIN 保存仍为未执行。

冻结 Player 离屏读取源 RON，实际包内 Player 离屏读取相应 Cook BIN。两端均带 `--nographics --out <目录> --project <工程或包> --scene <RON 或 BIN> --width <宽> --height <高> --camera-polygon-replay <计划> --camera-follow-report <JSON>`。展开后的六条命令均退出 0。每组首帧和后续阶段的报告字段逐项一致，帧文件名按各自输出记录。启用多边形首帧中心 `(2.5,0.5)`，停用首帧 `(4,2)`，旧矩形首帧 `(10,1)`。两组多边形的四点顺序和三组休眠或启用的矩形端点均保留。

| 包内场景 `$proof/cook/package/scenes/` | BIN SHA-256 | 精灵像素数／最大 RGBA8 差 |
| --- | --- | --- |
| `cpc-u07.mscene.bin` | `75493f323da3f9fef8bcf1a7a238510ebde8f0dd90c4115145564cdc358928f9` | 14753／0 |
| `legacy-rectangle.mscene.bin` | `fc02abfde9ecb31fb15f89873bc044ad0f340d9c105d0f5d8161f9d0a2bba30e` | 1257／0 |
| `cpc-u07-disabled.mscene.bin` | `cc7ce8675d12a87fcec3686ba6d4497cf294515329c914fb6c1ed6e97e958a91` | 14753／0 |

包内 Player SHA-256 与冻结 Player 一致，验后移除该重复副本。包内 `build-manifest.ron` SHA-256 为 `6781ae67ef35e496365fdb3c9f2b86afd545410b5090ee400b46dd49d09fa952`。`$proof/cook/reconcile.json` SHA-256 为 `36e51681094f7a6b8e7709efc7eb3a491afa0b023e1112e4b98657e84b1df178`，附实际命令、源档指纹、`.mcook` 路径与指纹、包内 BIN 和三对帧路径。

## 关键帧

- Scene 首帧补抓 `$proof/visual-final/scene-first-output.png`。标准回放逐阶段导引真值见 `$replay/editor/summary.json` 的 `runs[].samples[].scene_guides`。
- 64 点窄栏补抓 `$proof/visual-final/narrow-200-static.png`、`narrow-260-static.png`、`narrow-300-static.png`。PNG 记录静态布局，键盘、删除和取消事件见同一 Editor 报告的 `CPC-U08` 回执。
- 示例 Game／Player 对账帧 `$replay/editor/CPC01-oblique.1.png` 与 `$replay/player/CPC01-oblique.1.png`。逐帧清单见 `$proof/replay/marker-pixels.json`。
