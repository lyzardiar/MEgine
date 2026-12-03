# 区域定向力｜Editor Game 共用回放与 Stop 恢复

## 变更范围

- `crates/me-editor/src/main.rs` 分发 `--nographics --verify-physics-2d-area-force <输出目录>`，可用 `--area-force-project <夹具根目录>` 覆盖默认的 `assets/physics-2d-area-force`。
- `crates/me-editor/src/headless_area_force_2d.rs` 通过生产场景打开和 Game Play/Stop 接入 `ProbeHost`。共用驱动调度固定步，保存与 Player 同结构的 `trace.json` 并校验共同真值。
- `crates/me-editor/src/headless_area_force_2d/authoring.rs` 在临时副本验证删除、添加、角度及掩码事务。运行期间删除组件后推进固定步，Stop 后通过稳定 ID 检查配置、脏标记、两栈的记录 ID 与顺序，并执行恢复后的撤销重做。保存重开验证配置落盘。旧 RON 在打开前、打开后和无编辑 Play/Stop 后分别核对 SHA-256，并检查组件缺省和干净状态。

## 定向检查

```powershell
cargo run -q -p me-editor --message-format=short -- --nographics --verify-physics-2d-area-force tmp/docs-artifacts/subtask_6c989feb/editor
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-physics-2d-area-force tmp/docs-artifacts/subtask_6c989feb/editor-override --area-force-project 'tmp/docs-artifacts/subtask_6c989feb/fixture with spaces'
& $editor --nographics --verify-physics-2d-area-force
```

| 检查 | 实际结果 |
| --- | --- |
| 默认夹具、带空格路径的无清单覆盖夹具 | 两次运行均退出 0。每次 23 条轨道、127 个固定步采样，通过共享真值。覆盖夹具为原始 Box 和凹多边形两份 RON 的副本。 |
| 缺少输出目录 | 退出 1，提示缺少路径。 |
| Editor Game 和上游 Player Debug 报告对账 | 默认夹具、覆盖夹具及 `task_b870ed93` Player 的 `trace.json` SHA-256 均为 `34f972141feba7d07494b6d7ad33ed591bfc0c5a12198de4adc113b91991fa7a`。逐轨逐步字段一致，速度逐轴最大误差 0 m/s。 |
| AF-04 作者链路 | 两次均通过。Stop 恢复脏标记、3 笔撤销和 1 笔重做，恢复后的撤销重做可执行。保存重开得到 135°、45 N、作用层 2 和 31。 |
| AF-04 旧 RON | 打开前、打开后及无编辑 Play 6 步再 Stop 后，SHA-256 均为 `2f7abf5aea146189f57a6b0416739ccebe1117d4c53c3af9be442d714490981d`。脏标记为假、事务栈为空、组件缺省。 |

主工作区 `tmp/docs-artifacts/subtask_6c989feb/` 保留 `editor/` 与 `editor-override/` 下的 `trace.json`、`af04-authoring.json` 及覆盖夹具。默认 AF-04 回执 SHA-256 为 `42b585e432a447784a18d28035894424fba06eadf89eba2d33cdae7fc14fffbf`。两个临时运行目录已自动清理。仓库内三个输入 RON 的运行前后指纹一致。

首轮编译退出 1，Stop 后查询组件时与事务日志借用冲突（E0502），已调整取值顺序。第二轮退出 1，共享缓存中的 `unicode-ident` 依赖文件写入失败（os error 3），受管队列复跑通过。新模块 Rust 语法解析、暂存差异检查和提交门禁均退出 0。

## 待批次验证

- 冻结 Release 候选的双端逐步对账以及基线可执行程序旧场景对照交给 `task_bf15c973`。Inspector 窄栏、键盘链路和 Scene 箭头由并行作者链路和冻结候选视觉走查验证。
- v49 旧二进制解码与固定步对照沿用上游定向测试记录。临时项目采用仓库旧 RON 和区域力共用夹具，运行不依赖窗口或 GPU。 [上游归档与 Player 验证](task_b870ed93.md)
