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
