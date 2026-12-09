# subtask_229937d5 导航双端补验

结论：指定候选的剩余工位双端跟随和 Pause/Step 全遥测未达到验收覆盖；以下查询和单端结果不能替代七帧对账。业务代码未修改。

候选 `a3f0043f1d4c1fae6a7b0faf5dcd56fd67ed25bd`，Windows x64 Release、locked/offline。实测 SHA-256：Editor `0f1b71c9c1f8c28bf54e8b7546036640791e8bd94293a4a9ac8c988e36b88e92`，Player `7211d99acd2192783e2ad572c59347eb1da56c0f4af210f9c7c2d04860c04f92`，CLI `0fa2eceefcb7b95c6d374e420ac02dfa40da64479098b74dfea69247028211a8`；清单位于 `G:/work/github/MEgine/tmp/shared-release-candidates/a3f0043/candidate.json`。

执行：设置 `RUST_LOG=me_scene::navigation::registry=warn`，运行 `G:/work/github/MEgine/tmp/shared-release-candidates/a3f0043/me-editor.exe --nographics --verify-static-navmesh-3d tmp/docs-artifacts/subtask_229937d5 --nav-cpu-only`，退出码 0。日志 `tmp/docs-artifacts/subtask_229937d5/editor.log` SHA-256 `c26575a1578da05163fb1529d4413231b95403be85aaf88faac69aeb36b51ba1`。输出包含夹具、查询和三个已有代理报告。

| 工位 | 实际结果 | 未覆盖 |
|---|---|---|
| N2-A | Editor 查询 Complete，长 17.662386 m；折点 (-15,0,-4), (-17,0,3.4), (-17.4,0,3.8), (-18.6,0,3.8), (-19,0,3.4), (-21,0,-4) | 目标代理源/Cook 七帧及误差 |
| N3-A1 | Editor 查询 Complete，长 7.543395 m；8 个折点详见日志 | 目标代理源/Cook 七帧及误差 |
| N3-A2 | Editor 查询 Complete，长 24.563431 m | 跟随折点、目标代理源/Cook 七帧及误差 |
| N3-B1/B2 | Editor 查询分别 InvalidTarget、Unreachable | 目标代理源/Cook 七帧及误差；B1 自定义 query extents 是否进入代理运行时 |
| N4-A | Editor 查询 Unreachable | 目标代理源/Cook 七帧、零速及误差 |
| N4-B1 | Editor 单端 100 步 Arrived，位置 (9.299999,0,0)，速率 0；查询 Partial | 源/Cook 七帧、折点及误差 |

现有 `crates/me-editor/src/headless_nav3d/reports.rs` 的 `variants` 只创建 N2-B 和 N4-B2，N1 为默认场景；其余工位仅查询，不生成对应 Editor 代理报告。探针执行 Play、Pause、固定步和 Stop，N1 检查 Stop 后初始位置和 scene_dirty 恢复；没有完整采集 Pause 静止、逐步状态/速率/剩余距离及作者参数恢复。故位置 `1e-5 m`、旋转 `1e-4 rad` 的逐工位门槛均未评定，不能按零误差登记。

后续需在授权的探针实现任务扩展独立场景和 Editor 采样（包含 N3-B1 包络），再用同候选源/Cook Player 与 Editor 七帧逐项比对，并补齐 Pause/Step/Stop 遥测。已有 N1、N2-B、N4-B2 结果见 `docs/test-records/task_58e54ca2.md`。本次无构建和全量测试。

## 返工补验

以本工作树临时扩展探针构建 Release Editor，保留探针源码副本 `tmp/docs-artifacts/subtask_229937d5/probe-reports.rs`、`probe-replay.rs`，业务源码已恢复。构建 `cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short` 退出 0；最终探针 Editor SHA-256 `23ee8579c3981d9310877d2b19f0a9f67e7c30e4cf5401a6b8bbabb7e5ba5436`，不同于原冻结 Editor。最终探针 `--nographics --verify-static-navmesh-3d tmp/docs-artifacts/subtask_229937d5/pause --nav-cpu-only` 退出 0，日志 `pause.log` SHA-256 `6a7772d82fb388818d1331378b83ac8f77c4c6b643b4254fc08e2d71ae1e7a5e`。探针源码副本 SHA-256 分别为 `83653da7e7a85c90c712fb5ae2513a349ad5079e5477b9223abc822fe3dbcd8b`、`2c5762eda58329c5d4db232c11fa39266f07549e75866dde88098f95e98fb3e8`。该结果是新增探针 Editor 对原冻结 Player 的比较，不声称冻结 Editor 自身生成了新增工位报告。

执行 `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/subtask_229937d5/run.ps1`：七个工位均由冻结 CLI Cook 退出 0，冻结 Player 源和 Cook 各退出 0；最终探针 Editor 将 `pause/editor-<case>.ron` 与 `extended/player-<case>-<source|cooked>.ron` 对账，14 次均退出 0。每组七帧 F0/30/60/90/150/183/190，状态、路径、折点、速度、位置及旋转通过；最大位置误差 0 m、旋转误差 0 rad。独立逐帧复计剩余距离最大差 0 m。N3-B1 夹具脚本显式传入 `(0.4,0.5,0.4)`。每组完整折点、七帧位姿、速度、状态和剩余距离在上述 RON；精简帧表位于 `tmp/docs-artifacts/subtask_229937d5/telemetry.txt`，各组对账日志在 `pause/compare-*.log`。N2-A、N3-A1/A2 为 Complete，N3-B1 为 InvalidTarget，N3-B2 和 N4-A 为 Unreachable，N4-B1 为 Partial。

按钮探针：Play 后 Pause 标志为真；F0 Moving，速度 0 m/s、剩余 11.23548698 m；执行一次 StepButton 后仍暂停且步数为 1，F1 Moving，速度 0.20000413 m/s、剩余 11.23215389 m。Stop 后检查位置、旋转、全部 NavAgent3D 作者参数、scene_dirty、Ready 状态恢复，运行时组件销毁，均通过。探针未独立驱动暂停期间的时钟流逝，因此长时间 Pause 无推进未覆盖；Inspector 显示文本未逐项核对。此限项不可记作已通过。
