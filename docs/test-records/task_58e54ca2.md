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
