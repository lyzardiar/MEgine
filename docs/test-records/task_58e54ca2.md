# task_58e54ca2：静态 3D 导航集成验收

候选源为 `44f3bf021a538d78fff2bb9bf83b99ee50dc6e6a`（`origin/rewrite/v2` 同 SHA），Windows x64 MSVC、默认特性、Release、locked/offline；源码工作树干净。无匹配冻结产物，使用 `CARGO_TARGET_DIR=G:/work/github/MEgine/target cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 0。共享候选位于 `G:/work/github/MEgine/tmp/shared-release-candidates/44f3bf0/`：

- `candidate.json` SHA-256 `1384086013dd7e3024067462ee442c82b865dce626ab9385cf5a39ea78c5ddc4`
- `me-editor.exe` `99d87441cafe666a45fd34c3aee2d52a437a9c07e9ed7299fdb83bb6d41dcc81`
- `me-player.exe` `59667d7369f0bb93b03a2377b409ae62b3775f7b9a32fb863cdded6f4b117259`
- `me-cli.exe` `4d86a7c8e47e6409107f725ed33a3d5a43dbdd72dea5ac6ff6b8b3f7880eedb7`

原始日志、项目、RON、Cook 包和离屏 PNG：`tmp/docs-artifacts/task_58e54ca2/`。下列二进制均为上述冻结版本；路径 `D` 表示该目录。Editor 执行 `me-editor --nographics --verify-static-navmesh-3d D/editor`，退出 0（`editor.log`）。

| 工位 | 实测 |
| --- | --- |
| N1 | 通过 Editor 回放：11.235487 m、六折点、F183 Arrived；源与 Cook Player 七帧状态报告相同。 |
| N2 | 通过 Editor：A 南门 17.662386 m、北缝 InvalidStart；B 四岛 Unreachable、零折点。Player 源与 Cook 的 A 查询一致；B 封门 Cook 双端未单独实跑。 |
| N3 | Editor：A1、A2 Complete（后者 24.563431 m）；B1 InvalidTarget、B2 Unreachable。四查询源与 Cook Player 报告一致。 |
| N4 | Editor：严格 Unreachable、Partial 终点、B1 实际停在 x=9.299999；Player 的 A/B1/B2 查询源与 Cook 一致。B2 跟随未单独实跑。 |
| N5 | Editor 热删 F90 后 F91 原位零速，缺件、校验和损坏、版本错误可修复，探针退出 0。缺件 CLI 实跑退出 3；运行态修复后自动恢复与各故障 WARN 去重次数未单独量化。 |

`me-editor --nographics --bake-static-navmesh-3d-fixture D/editor/project` 两次均退出 0；每次归档 SHA-256 均 `3effec313cca150584a6889881878341d22f8b5e97af4226d7e06556ce20782f`，sidecar 均 `cc5f434056c932a1ac78b552614369e2385a8b0da435c0d9faba57303c650b2d`。

`crew-build -- me-cli build D/editor/project --target windows --out D/pkg` 退出 0；复制项目删除归档后运行同命令指向 `D/missing` 和 `D/pkg-missing` 退出 3，报 `NavMeshPreflightFailed`（`cook.log`、`missing.log`）。Player 源和 Cook 各以 `--project <项目或包> --width <1280|1024> --height <720|768> --frames <0|30|60|90|150|183|190> --headless-capture <PNG> --nav-state-report <RON>` 执行 14 次均退出 0。报告除 scene 路径外逐字相同，包含 N1 折点、位置及四元数，因而源/Cook 位姿差为 0；N1 Editor 与源 Player 七帧位置最大欧氏差 `5.50e-7 m`（Editor 文本保留六位小数）；Player 与 Editor 的旋转未采集，不能据此宣称两者旋转达标。另加 `--nav-query-plan D/queries.ron`，源和 Cook 各一次退出 0，九项 N1/N2-A/N3-A1/A2/B1/B2/N4-A/B1/B2 的查询及帧报告完全一致。源与 Cook 图像最大归一化 RGB MAE 0.00005555；源 Player 对 Editor Game 的 14 张最大 MAE 0.00005555。Editor 场景与 Game 覆盖层对照两分辨率均 MAE 0，P1/P6 通过；采样帧图片保留于 D。

| 清单 | 结果及边界 |
| --- | --- |
| NVU-01 | `python scripts/check-arch.py` 退出 0，46 条软限制警告；`npm.cmd run check:asset-meta` 退出 0，142 资产零错误。四类坏侧车负例未独立执行。 |
| NVU-02 | Editor 探针入口、参数及 Clear 单事务 Undo/Redo 通过；两个新增按钮未独立核验。 |
| NVU-03 | Editor 探针坡度、台阶和 2048 限制通过；安全体素按钮未独立核验。 |
| NVU-04 | 探针核验失活实体诊断；F-01～F-14 未逐项覆盖。 |
| NVU-05 | 双分辨率 Scene/Game P1/P6 与 Game 隔离通过；Player 对照 MAE 达标，Preview 描述符隔离通过。 |
| NVU-06 | Editor N1/N2-A/N3-A1/A2 路径断言通过；Player 源/Cook 查询一致。 |
| NVU-07 | Editor N2-B/N3-B/N4-A 状态与预览断言通过；N2-B 的 Cook 回放未覆盖。 |
| NVU-08 | Editor 部分路径及 B1 跟随止挡通过；B2 跟随未覆盖。 |
| NVU-09 | Editor 静态变更陈旧、重烘及 sidecar 不变通过；所有零误报触发条件未逐项覆盖。 |
| NVU-10 | F91 急停、三故障修复、保 GUID、缺件退出 3 通过；运行中修复自动恢复及 WARN 去重未独立量化。 |
| NVU-11 | Editor Play/Step/Stop 及源/Cook 七帧通过；Editor/Player 旋转与所有工位跟随未量化。 |
| NVU-12 | Editor 200 px 盒模型、输入焦点屏蔽断言通过。 |

`CARGO_TARGET_DIR=G:/work/github/MEgine/target cargo test --locked --offline -q -p me-cli --bin me-cli navmesh_package` 退出 0，2 通过（`cross-package-tests.log`）；覆盖三端打包载荷、GUID 移动与坏引用预检，非实际 Web/APK 启动。

未完成项：完整跨包平台启动、以上列明的未覆盖子项；不能将本批作为完整 N1～N5／NVU-01～12 放行。业务源码未修改，交付仅本记录。

## 返工核对（2026-12-06）

`origin/rewrite/v2` 当前为 `232dd233d54e5a46aac12187694c50bfd1473d18`，已包含 `44f3bf0`，但两者 Editor、Player、Scene 源码存在差异；上述结果只归属 `44f3bf0`，不能冒充当前主干候选。当前主干尚无匹配冻结候选，本轮未重新构建，不能放行 `task_2ee1321f`。

封门返工旧报告的生成命令和退出码未保存，且 `rework/sealed-pkg/me-player.exe` SHA-256 为 `a8d9ad1097b6b5b8e9e9e63f74f5fa58be5c9cd2b8e19ce980223633fd8e01ad`，不同于 `44f3bf0` 的 Player；旧报告不能归属该候选。本轮直接指定 `G:/work/github/MEgine/tmp/shared-release-candidates/44f3bf0/me-player.exe`，分别以 `--project D/rework/sealed` 和 `--project D/rework/sealed-pkg` 加 `--width 1024 --height 768 --frames 190 --headless-capture D/rework/recheck-<source|cooked>.png --nav-state-report D/rework/recheck-<source|cooked>.ron --nav-query-plan D/rework/sealed-query.ron` 回放，两次退出 0。源和 Cook 查询均为 `Unreachable`、`end_poly: None`、`waypoints: []`。报告中的代理仍是 N1，处于 Moving，不能证明 N2-B 的 setDestination 后 Stopped 和零速度，须补充目标代理回放。

现有 Editor 七帧报告 `D/rework/editor/editor-nav-state.txt` 只有位置和速度，没有四元数，Editor/Player 旋转误差无法计算；N4-B2 只有查询，没有跟随遥测。`crates/me-editor/src/headless_nav3d/replay.rs:285` 验证 F91 零速原位，但第 286 行停止播放后才进行故障修复，第 302 行 Bake 不能证明同会话恢复移动，也未计数去重 WARN。缺件 CLI 退出 3、原记录中的侧车门禁继续有效。NVU 表格其余未覆盖项仍须补验；P2～P5 尚无完整双分辨率判定。此前保留的 me-scene 13 项通过不等于本次候选的运行验收。

平台入口实测发起 `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/44f3bf0/me-cli.exe build D/rework/editor/project --target web-wasm --out D/rework/platform/web`，受管队列等待其他任务，尚无退出码，后取消本次排队；APK 同样入口为 `--target android-apk --out D/rework/platform/apk`，本轮未执行。历史 `D/rework/platform/{web-build,apk-build}.log` 仅有排队提示，不能证明构建或实际启动。WebGPU 与 APK 启动均未通过验收。

## 本轮补验（2026-12-06，当前主干未签收）

`git fetch origin rewrite/v2` 后主干为 `d2d30330ed773b95831e43d25a2607dee3c1aa40`；本工作树 HEAD `76b9f306b8e302c900dd579662018cde9a2ff3e9` 与主干仅有本单记录差异，业务源码、资产、Cargo 配置和锁文件无差异。共享目录没有 `d2d3033` 候选；`994810d` 非匹配版本。尝试复用共享缓存构建：`$env:CARGO_TARGET_DIR='G:/work/github/MEgine/target'; cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，输出 `tmp/docs-artifacts/task_58e54ca2/d2d3033-build.log`。受管队列持续等待其他编译锁超过八分钟，本次主动取消，进程退出 1，没有编译结果或新冻结候选。须重新排队完成构建、生成 candidate.json 并核验三端 SHA-256；不得将下述旧版结果算作当前主干通过。

旧版补验：`44f3bf0/me-player.exe` SHA-256 再次核对为 `59667d7369f0bb93b03a2377b409ae62b3775f7b9a32fb863cdded6f4b117259`。分别执行 `me-player.exe --project D/rework/sealed` 和 `--project D/rework/sealed-pkg`，附 `--width 1024 --height 768 --frames 190 --headless-capture D/rework/current-<sealed|sealed-pkg>.png --nav-state-report D/rework/current-<sealed|sealed-pkg>.ron --nav-query-plan D/rework/sealed-query.ron`，两次退出 0；报告查询均 `Unreachable`、`end_poly: None`、`waypoints: []`。但遥测对象为 N1 且后续速度非零，无法证明 N2-B 代理调用 setDestination 后 Stopped 和零速度。日志、报告、帧位于 `D/rework/current-*`。原有侧车门禁、me-scene 13 项、缺件构建退出 3 均保留为各自原候选的历史回执。

仍需补验：当前主干 N1～N5 与 NVU-01～12 全矩阵；N2-B 目标代理停止；Editor/Player 七帧旋转误差；N4-B2 跟随；N5 同会话 F91、去重 WARN、点击 Bake 保 GUID 后恢复移动；NVU 表中未覆盖负例及 P2～P5 双分辨率；WebGPU 与 APK 实际启动。Web 入口为 `crew-build -- <候选 me-cli.exe> build D/rework/editor/project --target web-wasm --out D/rework/platform/web`，APK 将目标和输出分别改为 `android-apk`、`D/rework/platform/apk`；本轮新候选尚未产生，因此未执行平台入口或启动。现有旧 Web 排队取消及 APK 未执行的事实见上节，均非通过。`task_2ee1321f` 暂不放行。

## 二次返工实测（2026-12-06）

`git fetch origin rewrite/v2` 后主干为 `ac5f320936a6d41874c685ce91569ed517f47b71`；本工作树 HEAD `736345174d8c018c47e1859e7f601f1f05cad384` 与主干只差本单记录。`b4bbc55` 仅冻结 Editor，且相对主干含 Player 等源码差异；没有匹配的三端候选。`$env:CARGO_TARGET_DIR='G:/work/github/MEgine/target'; cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 在受管队列等待后主动取消，进程退出 1，日志 `D/ac5f320-build.log`；未产生候选，不得归属当前主干通过。

使用 `44f3bf0` Player（SHA-256 `59667d7369f0bb93b03a2377b409ae62b3775f7b9a32fb863cdded6f4b117259`），复制封门项目到 `D/rework/sealed-agent`，仅把实体 11 起点设为 `(-15,0,-4)`，脚本目标设为 `(-21,0,-4)`，`allowPartial=false`。运行 `me-player.exe --project D/rework/sealed-agent --width 1024 --height 768 --frames 190 --headless-capture D/rework/sealed-agent.png --nav-state-report D/rework/sealed-agent.ron --nav-query-plan D/rework/sealed-query.ron`，退出 0；源查询及代理路径均为 `Unreachable`、零折点，所有采样帧 `Stopped`、速度 `(0,0,0)`。同夹具 Cook 命令 `crew-build -- <44f3bf0/me-cli.exe> build D/rework/sealed-agent --target windows --out D/rework/sealed-agent-pkg` 等待队列后主动取消，进程退出 1（`D/rework/sealed-agent-cook.log`），尚无 Cook 代理回放；原封门 Cook 查询零折点的旧证据见上节。

N4-B2：复制未封门项目到 `D/rework/n4b2-agent`，保持实体 11 起点 `(-4,0,0)`，将脚本目标设为 `(16,0,0)`、`allowPartial=true`；执行同一 Player `--project D/rework/n4b2-agent --width 1024 --height 768 --frames 360 --headless-capture D/rework/n4b2-agent.png --nav-state-report D/rework/n4b2-agent.ron`，退出 0。F360 为 `Arrived`、`Partial`、零速，位置 `(9.307756, 0.000000015, -0.038614)`；距 NVU-08 指定 `(9.3,0,0)` 约 0.0394 m，**不通过**。最后一段路径按切线保留停止距离，相关代码 `crates/me-nav/src/agent_math.rs:97`、`:101`、`:110`、`:127`；这是旧候选的实测缺陷，当前主干须复现确认。

Web 与 APK 使用旧候选 CLI 分别发起 `crew-build -- <44f3bf0/me-cli.exe> build D/editor/project --target web-wasm --out D/rework/platform/web-wasm-new` 和相同命令的 `--target android-apk --out D/rework/platform/android-apk-new`；均等待队列后主动取消，进程退出 1，日志分别为 `D/rework/platform/web-wasm-new.log`、`android-apk-new.log`。无平台构建产物或实际启动回执。七帧旋转、N5 同会话修复恢复及 WARN 去重、NVU 未覆盖项、当前主干双端矩阵仍未完成；不放行 `task_2ee1321f`。侧车门禁、me-scene 13 项及缺件退出 3 的历史结果继续保留。

## 前置合入核对（2026-12-06）

按制作人“回放入口与 N4-B2 修复均合入后续跑”的要求，执行 `git fetch origin rewrite/v2` 后核对主干 `c619e4c892d0624f07974efc8279acadd2b2f67e`；工作树 HEAD `ffa59a78d3a1ab53d59b9327f257206acb054ea0` 与主干仅有本单记录差异。`git diff --quiet 469d94a origin/rewrite/v2 -- crates/me-nav/src/agent_math.rs` 和 `git diff --quiet d092544 origin/rewrite/v2 -- crates/me-editor/src/headless_nav3d/replay.rs` 均退出 0；运动推进和原 Editor 回放文件与旧版相同，F91 后仍先 Stop 再修复，未能确认指定两项前置修复已合入。共享目录没有 `c619e4c/candidate.json`，本轮未构建或宣称新候选通过。旧候选 N2-B 源工程通过及 N4-B2 失败证据保留在上节。

**判定：前置未满足，不签收。** 待修复合入后，先核对同一集成 SHA 的 Editor／Player／CLI 候选，再执行 N2-B Cook 目标代理、N4-B2、七帧旋转、N5 同会话恢复与 WARN 去重、NVU 缺项及 Web／APK 启动；其中不通过项按命令、退出码与产物记录。暂不放行 `task_2ee1321f`，也没有可交 `task_d77c1f64` 的合格新候选。历史侧车门禁、me-scene 13 项和缺件退出 3 不受本次核对影响。

## a3f0043 集成候选补验（2026-12-07）

`origin/rewrite/v2` 为 `a3f0043f1d4c1fae6a7b0faf5dcd56fd67ed25bd`；本工作树 `276ddfee19c4c52961e14382003d2fa347f83cf2` 与其仅有本单记录差异，前置 `5c791fc`、`4257991` 均为祖先。无匹配候选，`cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 使用继承的 `G:/work/github/MEgine/target`，退出 0。日志 `tmp/docs-artifacts/task_58e54ca2/a3f0043-build.log`。三端冻结于 `G:/work/github/MEgine/tmp/shared-release-candidates/a3f0043/`：

| 文件 | SHA-256 |
| --- | --- |
| candidate.json | `d009fb263980d95087e48b0ddfc985f2e6c0e47ae3b3491df2a7ee0a6b0a7ac4` |
| me-editor.exe | `0f1b71c9c1f8c28bf54e8b7546036640791e8bd94293a4a9ac8c988e36b88e92` |
| me-player.exe | `7211d99acd2192783e2ad572c59347eb1da56c0f4af210f9c7c2d04860c04f92` |
| me-cli.exe | `0fa2eceefcb7b95c6d374e420ac02dfa40da64479098b74dfea69247028211a8` |

以下 `$s` 为本工作树 `tmp/docs-artifacts/task_58e54ca2/a3f0043`，`$e/$p/$c` 分别为该候选 Editor、Player、CLI。`$env:RUST_LOG='me_scene::navigation::registry=warn'; & $e --nographics --verify-static-navmesh-3d $s` 退出 0（`a3f0043-editor.log`）。N1 长 11.235487 m；N2-A 南门 17.662386 m、北缝 InvalidStart；N3 A1 7.543395 m、A2 24.563431 m，B1 InvalidTarget、B2 Unreachable；N4 A Unreachable、B1/B2 Partial。N4-B2 北绕弧长探针断言 15.960768±0.0001 m，F300 `(9.3,1.49e-8,0)` Arrived 零速，F301 零速锁存。N5 四组实际 WARN 每组 1 条；热删 F90、F91 同位置 `(-0.2510785,1.49e-8,-3.6)` Stopped 零速，点击 Bake 同 Play 会话保 GUID `5db822d2-4d13-448e-9b0c-c92d58a0071f` 和侧车，F93 Moving 到 `(-0.24774516,1.49e-8,-3.6)`。其余三种故障也恢复移动。报告 `editor-n5.ron` SHA-256 `db1988bb53cefe2830d7dfcf0e0d66a2ea5e498c85205ef88d3b3b32edda7235`。

- `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/cook-a3.ps1` 对 N1、N2-B、N4-B2 分别运行 `$c build <source> --target windows --out <cooked>`，三次退出 0。各源／Cook 使用 `$p --project <source-or-cooked> --width 128 --height 96 --frames <190-or-300> --headless-capture <png> --nav-query-plan $s/<case>-queries.ron --nav-state-report <ron>`，六次退出 0。`$e --nographics --compare-static-navmesh-3d $s/editor-<case>.ron $s/player-<case>-<source-or-cooked>.ron` 六次退出 0：N1 九查询、N2-B 一查询各七帧，N4-B2 一查询八帧，位置和旋转最大误差均 0。报告与 `compare-*.log` 留在 `$s`。N2-B 源／Cook 均 Unreachable、无终点多边形、零折点，目标代理七帧 Stopped、速度零。Cook 报告 SHA-256 `ed8312bc0743c48e64f7a2be18eb7ee660891351bf128e27b339868e485f3b02`；N4-B2 Cook 报告 SHA-256 `72df5a7907cf3992ff23c2f98f208980cf2cf3eb3eb4e41e127473b921f96621`。
- 两次 `$e --nographics --bake-static-navmesh-3d-fixture $s/project` 均退出 0，归档 SHA-256 均 `3effec313cca150584a6889881878341d22f8b5e97af4226d7e06556ce20782f`，侧车均 `cc5f434056c932a1ac78b552614369e2385a8b0da435c0d9faba57303c650b2d`。缺归档夹具执行 `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/platform-a3.ps1` 的 Windows CLI 构建退出 3，日志 `$s/build-missing-windows.log`。
- 源和 Cook Player 在两种分辨率 F0/F90/F150/F190 各离屏抓帧均退出 0；分别执行 `python scripts/check-static-navmesh-3d-pixels.py $s $s` 均退出 0，92 项像素断言零失败，Game／Player 最大 MAE 0.000056。P1～P6 均通过本脚本；Scene/Game P6 和 Preview 描述符隔离由 Editor 探针通过，原帧在 `$s`。
- `python scripts/check-arch.py` 退出 0，49 软警告；`npm.cmd run check:asset-meta` 退出 0，151 资产、零错误，日志在任务目录。保留先前侧车负例及 me-scene 13 项历史回执，不将旧版算作当前候选运行结果。
- Web：首次默认环境 CLI 退出 4（缺 wasm-bindgen），设置现有 wasm-bindgen 0.2.130、`ME_ENGINE_ROOT`、`MENGINE_BUILD_ID` 后 `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/platform-configured-a3.ps1` 的 Web Release 出包退出 0。`python -B $s/web-start.py` 退出 0，Edge 无头原包加载导航场景、BrowserWebGpu Ready、GPU 错误 0，回执 `$s/web-start/receipt.json`。

NVU 逐项：01 架构和资产正向通过，四类坏侧车／坏魔数负例本次未独立复验；02 面板入口、编辑与 Clear 单事务 Undo/Redo 通过，两个新增按钮未独立核验；03 坡度、台阶、2048 限制通过，安全体素按钮未独立核验；04 失活诊断通过，F-01～F-14 未逐项覆盖；05 双分辨率 P1/P6、Game／Player 隔离及 Preview 描述符通过；06 N1/N2-A/N3-A1/A2 路径通过；07 查询状态通过，阻断虚线及所有界面细项未单独覆盖；08 B1/B2 止挡与双端对账通过，全部颜色和止挡标细项未单独量化；09 静态变更陈旧、重烘、GUID 和移动代理零误报通过，保存重开／相机等零误报未逐项核验；10 N5 四故障、F91、WARN、同会话恢复和缺件退出 3 通过；11 Play/Stop、N1/N2-B/N4-B2 源／Cook 七帧对账通过，其他工位跟随及 Pause/Step 全部遥测未独立量化；12 窄栏盒模型和焦点屏蔽通过。各项未覆盖不记为通过。

Android 首次默认环境构建退出 4：`AndroidJdkMissing`；配置 Android Studio JBR 后退出 4：`AndroidJdkUnsupported`（Java 25）。改用 `C:/Users/Administrator/.jdks/jbr-21.0.11`、既有 SDK、NDK r27c、Gradle 8.10.2 后执行 `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/android-a3.ps1`，受管队列等待超过八分钟后主动取消，退出 1，未产生新 APK 或实际启动回执。该次仅排队，不能计作 APK 构建失败或通过。旧候选 Android 启动不替代当前候选验收。

**结论：不完整，不放行 task_2ee1321f。** 已冻结候选可供 task_d77c1f64 及视觉单按需复用；完整放行仍需本候选 Android 出包与无头启动、上列 NVU 缺项及其余工位双端跟随。遇失败须保留命令、退出码与证据。此前旧候选 N4-B2 不通过、侧车门禁、me-scene 13 项及缺件退出 3 均保留原始归属。

## 定向返工与候选队列（2026-12-07）

本轮按指定版本复验 `a3f0043`。实物复算三个 Release 二进制的字节数及 SHA-256，均与上节清单一致。上节六份 `compare-*.log` 实物核对一致，N1／N2-B 为七帧，N4-B2 为八帧，各报告位置与旋转最大差均为 0。N2-B 的源和 Cook 证据为 `player-n2-b-source.ron`／`player-n2-b-cooked.ron`，Cook 启动场景为 `NavObstacleCourse.mscene.bin`，目标代理稳定 ID 11。历史经办回执与当前证据分别保留。WebGPU 启动回执 `a3f0043/web-start/receipt.json` 显示退出 0、GPU 错误为空。

- **NVU-01 已通过。** `python -B tmp/docs-artifacts/task_58e54ca2/nvu01-staged-matrix.py` 退出 0。检查脚本在 `a3f0043` 与本轮主干间无差异。使用冻结夹具归档和侧车，在五个独立临时 Git 索引运行正式门禁。正常配对退出 0，孤立归档、孤立侧车、`schema_version: 1`、`BADMAGIC` 均退出 1，分别命中缺侧车、无对应资产、期望 schema 2、无效 MENAVM01 诊断。证据 `tmp/docs-artifacts/task_58e54ca2/nvu01-staged-matrix.json`，SHA-256 `8a8e757a98e6c6efbb003f9f5162fc905cbf55a2b19c3357c472fe389b9bbd65`。
- **主干候选。** 开工时远端为 `2658920de3b5647c293e7beef41cc3e1601a8ad4`，工作树 `f8e55ce` 与其仅有本验收分片差异。与 `a3f0043` 的锁文件相同，Editor、Player、Scene 与物理／脚本源码有变更。未找到匹配冻结候选，已用共享 `target/` 提交 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，作业 `82864-51949-26ebc338-edd1-40e6-82f3-d3274ec520e0`，日志 `tmp/docs-artifacts/task_58e54ca2/2658920/build.log`。后续远端 `310bbe6` 对 `2658920` 仅新增 `docs/test-records/task_c6433227.md`，候选源码输入相同。
- **Android。** 从 `a3f0043` Git 归档提取原版工作区输入，`Cargo.lock` SHA-256 与冻结清单一致。以 JBR 21.0.11、NDK r27c、Gradle 8.10.2 及共享 `target/` 提交 `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/android-a3-resume.ps1`，作业 `65064-55317-d61edfbe-ae20-41a1-a6e1-8e317383006c`。内部运行冻结 `me-cli.exe build <project> --target android-apk --abi arm64-v8a,x86_64 --release --out <android-release-retest>`，日志 `a3f0043/android-release-retest.log`。实际启动入口为 `python -B tmp/docs-artifacts/task_58e54ca2/a3f0043/android-navigation-start.py`，其回执将核对 APK SHA-256、Cook 导航资产、设备 Ready 首帧、运行时源码 ID 和启动场景。
- **跨任务参考。** `task_4b006823/candidate-observation.json` 旧档归属 `ba47efd9950393fcdb83a636749be2db49aec15b`。`docs/test-records/task_e42e9571.md` 的渲染纹理平台回执分别归属 WebGPU `f6cff84`、Android `ba47efd`，供 `task_d77c1f64` 汇总时按原身份引用。

复跑 `$e --nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_58e54ca2/a3f0043-nvu-recheck`（`RUST_LOG=me_scene::navigation::registry=warn`）退出 0。日志 SHA-256 `89f36ecfd689f5ff9a2236dbb1b7f2fd4af06eeafb224106b75d32848a091ff2`。N5 文件 SHA-256 与上节一致，四组各 1 条 WARN，热删 F91 停止、F93 恢复移动；N4-B1／B2 均在 x=9.3 m 零速，N2-B F190 原位零速。对源和 Cook 现有报告复计，F0/30/60/90/150/183/190 各 7 次 Stopped、7 次零速度。源报告 SHA-256 `0c73a7e440c30a4ad0fba793d37ec72a7e7566856df61239218ed99827f4520e`，Cook 及 Web 启动报告分别为 `ed8312bc0743c48e64f7a2be18eb7ee660891351bf128e27b339868e485f3b02`、`df2b483f34b83d324efa0581ddec3a3b875555afe55e1298520d2408a6264f31`。

| 项目 | 本轮状态与缺口 |
| --- | --- |
| N1～N5、NVU-05、NVU-10、NVU-12 | 指定候选沿用上节实测，复核 N2-B 双端与 N5 同会话复跑。三个已接入目标代理的用例具有双端位姿回执。全工位跟随覆盖见 NVU-11。 |
| NVU-01 | 四类负例与正向对照通过，原正向架构和资产门禁保留。 |
| NVU-02 | 面板入口、编辑及 Clear 事务通过。代码存在两个新增按钮及命令入口，点击挂载行为尚未实测。 |
| NVU-03 | 参数拦截和轴上限通过。安全体素按钮存在代码入口，点击、值更新及诊断清除尚未实测。 |
| NVU-04 | 失活反馈通过。源码层已有 F-01～F-14 准入测试，逐实体界面反馈尚未实测。 |
| NVU-06 | 路径及数值通过。各工位翠绿折线视觉状态尚需独立对照。 |
| NVU-07 | 查询和 ResultCard 状态已由探针验证。绯红搜索包络、阻断虚线及各负例样式尚需逐项核验。 |
| NVU-08 | B1／B2 止挡与零速通过，B2 弧长、北绕及 Cook 双端回执通过。颜色、断口虚线与止挡标尚需补证。 |
| NVU-09 | 静态修改触发陈旧、保 GUID 重烘和移动代理零误报通过。保存重开、相机及 Play/Stop 零误报分项尚需补证。 |
| NVU-11 | Play/Stop 及 N1、N2-B、N4-B2 源／Cook 对账通过。N2-A、N3 各组、N4-A/B1 的跟随对账及 Pause/Step 遥测尚无完整回执。 |
| WebGPU | 指定候选无头 Edge 启动导航场景通过，上述报告为实物复核。 |
| Android / 主干 Release | 本段记录时两作业均为 `queued`，尚无终态、退出码或新增产物。 |

此阶段复核未满足放行门槛，`task_2ee1321f` 暂缓放行。历史侧车门禁、me-scene 13 项、`0aecca8` 旧封门与 N4-B2 失败、`78e4ae7` 前置核对和 `e9a7c28` 实测保留。

### 受管 Release 冻结与平台续跑

- 主干候选 `2658920` 的受管 Cargo 作业退出 0，日志末尾 `Finished release profile`。构建完成时主干引用已推进到文档提交 `310bbe6`，首次归档检查按旧引用中止。按实际构建工作树 `f8e55ce`、队列成功状态和三件产物写入时间复核后直接完成冻结，未重编。复查 `2658920..310bbe6` 只有验收分片。清单位于 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/candidate.json`，SHA-256 `8f0b8dc53d289bfe345cef3feb7feb9951009c090490e2dd87789d356d69973f`。配置 Windows x64 MSVC、Release、默认特性、locked/offline，使用共享 `target/`。
- 冻结实物 SHA-256 为 Editor `891332d0d8954e44a636290154206fc858d2b41c9e24749063d6f7f0117baec7`、Player `9d3ed3da3c21096de9ff1d7a7f262d52e8f9908f00a72ed80f37f198e012c206`、CLI `36833a3723653b131fc9a1b41ecd16d8d52627dbbe717b7e0bb7e6a1a80b5a70`。
- `powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/2658920/replay-source.ps1` 退出 0。实际执行一个 Editor 全工位回放、三个 Player 源场景回放、三个 Editor 对账，单项均退出 0。N1 和 N2-B 各七帧、N4-B2 八帧，位置和旋转最大误差均为 0。执行状态 `2658920/source-exits.json` SHA-256 `1a718f0bf8e95edf3a68a9454a1fffe467d2025a9d8df2e68e47d36052917a72`，`2658920/editor-n5.ron` SHA-256 与 `a3f0043` 的 N5 回执一致。
- Android 首轮 JBR 21 续跑作业 `65064-55317-d61edfbe-ae20-41a1-a6e1-8e317383006c` 终态 `failed`、退出 5。原始日志 `a3f0043/android-release-retest.log` 显示 `AndroidCargoBuildFailed`，内层 Cargo 退出 101，`rquickjs-sys` 的 bindgen 未找到 `stdbool.h`。已加入既有成功发布配置的 `BINDGEN_EXTRA_CLANG_ARGS`，用 `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/android-a3-bindgen.ps1` 重试。作业 `81988-62963-f2a1f776-516f-4140-9bc9-15757d804232` 已进入 `running`，日志 `a3f0043/android-release-bindgen.log`，构建命令链在退出 0 后启动同一 AVD 探针。当前仍无 APK 指纹或 Android 启动通过回执。
- 本单分片提交钩子执行架构检查，26 crates、49 软警告，退出 0。资产门禁 152 项、零错误，退出 0。`git diff --cached --check` 退出 0，文档暂存只有本单分片。主干候选的生产 Cook、剩余 UI／遥测和平台启动待分项复审，继续暂缓视觉单放行。

## 分项复核与当前主干（2026-12-07）

远端 `rewrite/v2` 为 `82b93250f33e43d10ac0c68986f1f1e8dfe2d449`。对 `5c791fc`（导航回放入口）、`4257991`（N4-B2）执行 `git merge-base --is-ancestor <提交> 82b9325`，均退出 0。对比 `2658920`，现主干变更涉及 `play_scene_switch.rs`、`headless_audio_mixer_sample.rs` 及分片；导航面板、导航回放、Player、me-nav、me-scene 导航源码及 `Cargo.lock` 无差异。Editor 源码已经变化，`2658920` 的二进制继续归属旧候选。现主干 Release 作业 `23648-53339-0e622bf7-ce4a-4332-9b13-5951010b52ea` 使用共享缓存，日志 `tmp/docs-artifacts/task_58e54ca2/82b9325/build.log`。

| 范围 | 分项实测与签收边界 |
| --- | --- |
| N1、N2-B、N4-B2 生产 Cook，`2658920` | 复核 `docs/test-records/subtask_774453e6.md`。三次 CLI Cook 均退出 0，六次 Player 源／Cook 及六次 Editor 对账均退出 0，位置及旋转最大差均为 0。N2-B 源与 Cook 的 F0/30/60/90/150/183/190 均 Unreachable、零折点、Stopped、速度零。N4-B2 弧长 15.960767650 m，Cook F300 在 x=9.3 m 零速，F301 锁存。缺件 Cook 退出 3（NavMeshPreflightFailed）。 |
| P1～P6，`2658920` | 同 Cook 子单。1280×720 和 1024×768 下抓取 F0/F90/F150/F190，源／Cook 共 16 次退出 0；两组各 92 项断言通过，Game／Player 最大 MAE 分别 0.000056／0。原始路径见子单 `tmp/docs-artifacts/subtask_774453e6/run/`。 |
| NVU-01 | 正向架构／资产门禁和四类暂存区负例通过，历史侧车门禁及 me-scene 13 项仍保留。 |
| NVU-02～04、06～09，`a3f0043` | `docs/test-records/subtask_6ba4936d.md` 的冻结 Editor 复跑退出 0。入口、字段编辑及 Clear 事务、参数拦截、失活卡片、完整与负例查询、B1/B2 数值止挡、静态变更陈旧、GUID 与移动代理零误报均有通过证据。两个新增按钮、安全体素按钮、F-01～F-14 逐实体界面、颜色／虚线／止挡柱、保存重开／相机／Play-Stop 零误报仍无相应运行断言。 |
| NVU-05、10、12 | `a3f0043` 原冻结验收通过，`2658920` 重新跑通已有 Editor 探针与 Windows Cook 核心矩阵。两候选 N5 报告 SHA-256 相同。保留 F91 急停、四类 WARN 各一条、同会话 Bake 保 GUID、F93 恢复移动以及缺件退出 3。 |
| NVU-11，补充探针 | `docs/test-records/subtask_229937d5.md` 的补充 Editor SHA-256 `23ee8579c3981d9310877d2b19f0a9f67e7c30e4cf5401a6b8bbabb7e5ba5436`。冻结 `a3f0043` CLI 与 Player 在 N2-A、N3-A1/A2/B1/B2、N4-A/B1 的源／Cook 共 14 项通过，逐项与补充 Editor 对账退出 0，七帧位置、旋转及剩余距离最大差 0。Pause 后执行 Step 正好一步，Stop 恢复位置、旋转、作者参数、scene_dirty、Ready 并销毁运行时组件。证据归属补充 Editor，冻结 Editor 全工位跟随、暂停期间时钟自然流逝与 Inspector 遥测文本仍未覆盖。 |
| WebGPU | `a3f0043` Edge 无头实际启动导航场景通过。渲染纹理 WebGPU `f6cff84`、Android `ba47efd` 与 `task_4b006823` 的 `ba47efd` 分别保留原候选归属。 |
| Android | 历史作业 `81988-62963-f2a1f776-516f-4140-9bc9-15757d804232` 的活跃和历史状态均已不可见，日志为空且没有退出文件或 APK，终态未知。已沿相同 JBR 21 + bindgen 配置续提 `73736-54793-03d202dd-f8df-48c8-95ae-7b14aca55946`，日志 `a3f0043/android-release-resumed.log`。初次检查为 `queued`。 |

### 冻结 82b9325 与续跑

- 受管 Cargo 作业 `23648-53339-0e622bf7-ce4a-4332-9b13-5951010b52ea` 退出 0，按开工时输入冻结于 `G:/work/github/MEgine/tmp/shared-release-candidates/82b9325/`。清单 SHA-256 `8c7ab5023b867abb2fde4b2cbac7f5fc2aed26d9cb30c2b69d9a90b5b632eac2`，Editor `fb7d077633bad6211fcdde007793849a7e469acb87ab615017de65e60e8bcf86`，Player `d4deae600313c5fa67207e5007fc95a2faaa420175054c6322616b0c8f40ac8e`，CLI `46a092521e8aa2497719fb06a21adccc2f5784572fecef7377104d91a0ca3e68`，三个实物复算字节数与 SHA-256 均匹配。验收中主干推进到 `e33ecd4`，包含 Canvas 指针源码变更；本批固定在 `82b9325`，未把其结果归属于 `e33ecd4`。
- 冻结 Editor 执行 `--nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_58e54ca2/82b9325` 退出 0，`editor.log` SHA-256 `819ac51a7db5d1bd5e68c7630f3c8440bc028b3835cd089bf2a15c2c6afd2b13`。N5 报告与 `a3f0043` 同 SHA-256。按 `2658920` 的相同 Player 参数执行冻结 `82b9325` 的源工程 N1、N2-B、N4-B2，三次 Player 及三次 Editor 对账均退出 0，位置／旋转最大差均为 0，退出记录 `current-source-exits.json`，逐用例 `current-source-*.compare.log`。生产 Cook 作业 `89340-51487-5a8061f8-8569-4988-b965-24e25cecf068` 已提交，入口 `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/task_58e54ca2/82b9325/verify-windows.ps1`。
- Android 作业 `73736-54793-03d202dd-f8df-48c8-95ae-7b14aca55946` 退出 5，内层 Cargo 退出 101。已越过 `stdbool.h`，日志 `a3f0043/android-release-resumed.log` 报 QA 源码暂存缺少 `assets/rigidbody-2d-interpolation` 的 `include_bytes!` 输入。已从相同提交 `a3f0043` 使用 `git archive ... a3f0043 assets` 补齐，并用原受管入口重试作业 `82408-55391-09f62321-bb00-4183-a534-77ca69a6dfbf`。重试日志为 `a3f0043/android-release-fixtures.log`。

### 最终实测判定

- **`82b9325` Windows Cook 通过。** 作业 `89340-51487-5a8061f8-8569-4988-b965-24e25cecf068` 在 Cook 前因 Windows PowerShell 缺少 `Get-FileHash` 退出 1，见 `82b9325/windows-run.log`。改用 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/task_58e54ca2/82b9325/verify-windows.ps1`，作业 `89384-57428-489f41c9-ef13-410f-bf18-da1e1d99f3ec` 终态 `succeeded`、退出 0。三个 Windows Cook 各退出 0，包内 Player SHA-256 与冻结 Player 一致。Cook 缺件退出 3。逐项 `82b9325/windows-exits.json` SHA-256 `608c3efca1ab10631786384ae47e9b24d1fbccc94b0b77592f0f56a4d57b3287`。
- **同候选源／Cook 对账通过。** N1、N2-B 各七帧，N4-B2 八帧，位置和旋转最大误差均为 0。N2-B 封门源／Cook 为 `Unreachable`、零折点，目标代理七帧均 `Stopped`、速度零。Cook 报告 SHA-256 `ed8312bc0743c48e64f7a2be18eb7ee660891351bf128e27b339868e485f3b02`。N4-B2 Cook 六折点复算 15.960768359 m，F300 在 x=9.3 m `Arrived` 零速，F301 锁存，报告 SHA-256 `72df5a7907cf3992ff23c2f98f208980cf2cf3eb3eb4e41e127473b921f96621`。复现参数为 Player `--project <source-or-cooked> --width 128 --height 96 --frames <190-or-300> --headless-capture <png> --nav-query-plan <plan> --nav-state-report <ron>` 与 Editor `--nographics --compare-static-navmesh-3d <editor.ron> <player.ron>`，原始报告在 `82b9325/`。
- **重复烘焙、N5、P1～P6 通过。** `--nographics --bake-static-navmesh-3d-fixture <stage/project>` 两次退出 0，归档 SHA-256 均 `3effec313cca150584a6889881878341d22f8b5e97af4226d7e06556ce20782f`，侧车均 `cc5f434056c932a1ac78b552614369e2385a8b0da435c0d9faba57303c650b2d`，见 `82b9325/repeated-bake.json`。N5 的 F91 原位急停、四组各一条 WARN、同会话点击 Bake 保 GUID、F93 恢复运动保持通过。源／Cook 分别在 1280×720、1024×768 抓取 F0/F90/F150/F190，每组 92 项像素断言通过，最大 Game／Player MAE 均为 0.000056。执行 `python -B scripts/check-static-navmesh-3d-pixels.py <stage> <player帧目录>`，源／Cook 均退出 0，分别见 `82b9325/pixels-source-preflight.log` 与 `82b9325/pixels-cooked.log`。
- **`a3f0043` Android 启动通过。** 作业 `82408-55391-09f62321-bb00-4183-a534-77ca69a6dfbf` 终态 `succeeded`、退出 0，见 `a3f0043/android-release-fixtures.log`。`a3f0043/android-release-retest/static-navigation-3d-debug.apk` 实物 SHA-256 `64a93090c6324c5679349cf656b32d1107eb10cd71d3bc067618ec2f50abded9`，97,318,833 B，与发布清单匹配。清单的 `cargo_profile=release`、`debuggable=false`，包内有 arm64-v8a 与 x86_64。执行 `python -B tmp/docs-artifacts/task_58e54ca2/a3f0043/android-navigation-start.py` 退出 0。API 36 x86_64 无窗口 AVD 上 Vulkan 上报 `Ready` 和首帧，Cook 启动场景为 `assets/static-navmesh-3d/NavObstacleCourse.mscene.bin`，运行时源码 ID 与 `a3f0043` 一致。回执 `a3f0043/android-nav-start.json` SHA-256 `8b842fc792c65ec8ec8162cc131b31c4b062b4d76d18327de659545b49858ddc`。WebGPU 的无头实际启动证据仍归属 `a3f0043`。

**放行判定：本轮仍未达到完整验收门槛。** NVU-02～04、06～09、11 的未覆盖子项见上表。复现现有覆盖缺口可执行冻结 Editor 的 `--nographics --verify-static-navmesh-3d <stage>` 并核对 `crates/me-editor/src/headless_nav3d/{replay,reports}.rs` 的断言及生成物。入口仅覆盖已列明的按钮、诊断、预览和部分工位。补充探针结果作为诊断回执保留。平台启动已在指定 `a3f0043` 实测，`82b9325` 的平台运行未执行。`task_2ee1321f` 暂缓放行。供 `task_d77c1f64` 取证的 `82b9325` Windows 候选、`a3f0043` 平台回执、`task_4b006823` 旧档及 `task_e42e9571` 平台回执使用各自候选身份。

## 含 task_917f016d 修复的 Release 复验

2026-12-09，开工时 `git fetch origin rewrite/v2` 得到 `b92cd5bde59582c1f841d37da39958a226a47222`。对 `5c791fc`、`4257991`、`20e02f0` 执行 `git merge-base --is-ancestor <sha> b92cd5b`，均退出 0。共享目录现有 `8cd6831`、`71bcbdde` 的 Editor 源码均与该集成提交有差异，未发现匹配清单。用 `git archive b92cd5b Cargo.toml Cargo.lock crates assets plugins scripts third_party` 固定构建输入。工作树业务源码无改动。

- Windows x64 MSVC，默认特性，Release，locked/offline。使用受管 PATH 中的 Cargo 和继承的共享 `G:/work/github/MEgine/target`，执行 `cargo build --manifest-path tmp/docs-artifacts/task_58e54ca2/b92cd5b/source/Cargo.toml --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`。作业 `78920-57148-97ad4360-6b2b-4bfe-9074-8632fd73c730` 成功，退出 0。构建日志 SHA-256 `272971c5f1b052e7dec0f3722ffdaf6a73c649e0166d7f690cab538c839fabe9`。
- 共享候选 `G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/`。清单 SHA-256 `eeb93b9c42cac864e6369cb7e4d270105fead3375dd64a0f04858348b8d2152d`。冻结 Editor `dbc26b11b004fa14e3aacd0a7d53e28d215f9ddbc525f93aeb9dd8b3a77fa380`，Player `ee6e587b8f61b60a1cb8dcee1a622e3c8640b5ea4bdfe3bc125427e652caf9b2`，CLI `49c95c9b8bc1738512c4ccfdefb26e7bcf2933ac01d3d1765ef06d1e0ee774d7`。实物字节数和 SHA-256 全部复核一致。
- 下文 `D` 为主工作区的 `tmp/docs-artifacts/task_58e54ca2/b92cd5b/`。包含原始 RON、日志、退出码、离屏原帧、Cook 清单和脚本。执行时使用本任务工作树下同名目录，并从 `D/source` 启动二进制以读取固定夹具。证据归档保留 Cook 清单和 Player 指纹，完整包可由冻结 CLI 重建。

### 工位、Cook 与像素

| 工位 | 冻结 Release 实测结果 |
| --- | --- |
| N1 | 源／Cook 北绕通过，9 查询、7 帧对账各退出 0。 |
| N2-A／B | N2-A 绕南门通过。N2-B 封门重烘为四岛。源／Cook 均为 `Unreachable`，零折点，七帧均 `Stopped`、速度零。 |
| N3-A1／A2／B1／B2 | 缓坡贴合、绕陡坡、矮梁包络失效、后院不可达均通过。四工位源／Cook 各 7 帧对账退出 0。 |
| N4-A／B1／B2 | 悬空岛不可达通过。B1 在 F190 为 `x=9.299999 m`，B2 在 F300 为 `x=9.3 m`，源／Cook 均 `Arrived` 零速。Editor 检查停稳后锁存。B2 六折点复算 `15.960768359 m`，界面显示 `15.961 m`、距目标 `6.60 m`，止挡位于 `(9.4000, 0.0000, 0.0000)`。 |
| N5 | 同一 Play 会话 F91 在 `(-0.2510785, 1.4901161e-8, -3.6)` 原位急停，速度零。点击 Bake 后 GUID 恒等、恢复 Ready，F93 重新移动。启动缺件、热删、坏校验和、坏魔数各一条 WARN。报告 `D/editor/editor-n5.ron` 的 SHA-256 为 `db1988bb53cefe2830d7dfcf0e0d66a2ea5e498c85205ef88d3b3b32edda7235`。 |

- Editor `--nographics --verify-static-navmesh-3d <stage>` 退出 0，使用了图形离屏回放。日志 `D/editor.log` 的 SHA-256 为 `69931dd97f5b50b623aa8e79e0da01333d20be287baca2ee5a424e44adccbc77`。
- 执行 `crew-build -- python -B tmp/docs-artifacts/task_58e54ca2/b92cd5b/verify.py cook`，作业 `102456-56149-7d53d689-840f-4d80-88e1-ebd83d86374f` 成功退出 0。内部冻结 CLI `build <project> --target windows --out <package>` 的十次正向 Cook 均退出 0，十个包内 Player 都与冻结 Player 同指纹。内部缺件 Cook 退出 3，见 `D/build-missing.log`。包内 Player 实测指纹见 `D/packaged-player.json`，SHA-256 `183da901cd7fb4ab0f268a6f4d634c2a565ce140ecb94e3f464c7c1c7ff9032d`。
- 运行 `python -B tmp/docs-artifacts/task_58e54ca2/b92cd5b/verify.py replay --kind source` 与 `--kind cooked`，均退出 0。冻结 Player 以 `--project <path> --width 128 --height 96 --frames <190|300> --headless-capture <png> --nav-query-plan <plan> --nav-state-report <ron>` 回放；冻结 Editor 以 `--nographics --compare-static-navmesh-3d <editor.ron> <player.ron>` 对账。十工位源／Cook 共 20 次回放和 20 次对账均退出 0。F0／30／60／90／150／183／190 位置、旋转及剩余距离最大差均为 0，N4-B2 另含 F300。逐工位命令与退出码见 `D/{player,compare}-<case>-{source,cooked}.json`，报告及对账输出同名。独立核对 `python -B D/check-receipts.py D` 退出 0。
- `--nographics --bake-static-navmesh-3d-fixture <隔离项目>` 两次退出 0。归档 SHA-256 均为 `3effec313cca150584a6889881878341d22f8b5e97af4226d7e06556ce20782f`，侧车均为 `cc5f434056c932a1ac78b552614369e2385a8b0da435c0d9faba57303c650b2d`。见 `D/bake.json`。
- 1280×720、1024×768 各取 F0／90／150／190，源／Cook 各 8 张 Player 离屏帧。 `python -B scripts/check-static-navmesh-3d-pixels.py <stage> <frames>` 源／Cook 各 92 项均通过，最大 Game／Player MAE 均为 `0.000056`。见 `D/check-pixels-{source,cooked}.log`、`D/editor/` 与 `D/pixels-{source,cooked}/`。

### NVU 逐项复验

| 编号 | 结果及证据 |
| --- | --- |
| NVU-01 | 候选输入上的 `python -B scripts/check-arch.py` 退出 0，26 crate，49 条软提示，见 `D/check-arch.log`。沿用上文已通过的四类侧车／魔数负例、提交门禁及 me-scene 13 项；本阶段未重跑这些历史用例。 |
| NVU-02 | 通过。Navigation 菜单、Surface 和 Agent 新增按钮、默认参数、修改与 Clear 单事务 Undo／Redo。 |
| NVU-03 | 通过。坡度、台阶和轴上限参数校验；安全体素按钮从 0.2000 m 修正到 0.2049 m，诊断清除，Undo／Redo 成功。 |
| NVU-04 | 通过。F-01～F-14 各卡片的纳入或排除反馈、网格和 Collider 三角形计数。 |
| NVU-05 | 通过。两档 Scene 蓝网、Game／Preview／Player 隔离及 P1～P6 像素断言。 |
| NVU-06 | 通过。N1、N2-A、N3-A1/A2 Complete 结果和翠绿连续路径。 |
| NVU-07 | 通过。N2-B、N3-B2、N4-A 的 Unreachable 绯红虚线，N3-B1 的 InvalidTarget 绯红包络。 |
| NVU-08 | 通过。N4-B1/B2 Partial 琥珀路径和止挡、余段绯红虚线，弧长、位置及双端跟随见工位表。 |
| NVU-09 | 通过。静态输入变更触发陈旧和重烘，保存重开、Scene 相机、移动代理、Play／Stop 保持 Ready。封门重烘侧车字节不变。 |
| NVU-10 | 通过。N5 四故障去重、F91、同会话 Bake 保 GUID、F93 恢复和缺件退出 3。 |
| NVU-11 | 通过。十工位 Inspector 状态、速度、剩余距离，十次推进暂停时钟 500 ms 均保持原固定步，Step 精确推进一步，Stop 恢复作者位姿、参数、dirty、Ready 并移除运行组件。20 次源／Cook 对账通过。 |
| NVU-12 | 通过。200 px 面板布局、控件尺寸与焦点屏蔽。 |

NVU-02～12 的 Editor 入口及退出码见 `D/editor.json`，逐项断言输出见 `D/editor.log`。历史 `82b9325` Windows、N5 和像素结果及 `a3f0043` WebGPU／APK 启动回执均保留原归属；本批未在 `b92cd5b` 重跑平台启动。供 `task_d77c1f64` 取证的候选归属按上述记录，并保留 `task_4b006823` 与 `task_e42e9571` 各自平台回执。主验收已复跑通过，待子 QA 交叉复核后签收 `task_2ee1321f`。
