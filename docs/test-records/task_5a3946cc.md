# task_5a3946cc · 2D CPU 粒子速度限制作者走查

## 候选与验收门禁

签收实现 `bd28d47d869023c170ea699209828e41c5ef50f8`。走查源码 `024f77b794033ebf17b6c2ffd0afa6ea1af5cefd`，与查验时主工作区 `rewrite/v2` 一致，包含签收实现。检查主工作区 `tmp/shared-release-candidates/` 和 `target/candidate-validation/` 下以 Git 提交命名的候选目录，未找到可追溯至签收提交的冻结产物。Editor 和 Player SHA-256 尚无。本轮候选门禁失败，以下源码覆盖项均未计为候选实测通过。

## PLV-U01～08

| 用例 | 已核对的无头入口 | 候选待测与整改落点 |
| --- | --- | --- |
| PLV-U01 布局 | 窄栏探针覆盖 360／200 px、标题展开、开关矩形、Space、正反 Tab、速度错误换行 | 未执行。补录折叠与两个输入的矩形、完整焦点路径、滚入可见区及进入下一组的结果。落点 `crates/me-editor/src/headless_particles_2d/narrow/limit_velocity.rs` |
| PLV-U02 禁用与锁定 | 窄栏探针断言禁用显示、关闭保留值、顶栏 Play／Pause 锁定及焦点回折叠项 | 未执行。补旧档经 Inspector 展示、关闭后的键鼠尝试、组件关闭后 Scene 启动与零阻尼编辑，落点同上 |
| PLV-U03 输入与草稿 | 窄栏探针覆盖双字段非法 Enter 及速度非法失焦，并检查部分历史和预览状态 | 未执行。补阻尼非法失焦、合法失焦、Esc、草稿触发关闭／折叠／换选／历史跳转及 Redo 深度和会话代际。落点同上 |
| PLV-U04 端点和空间 | 窄栏探针覆盖五次边界及小数编辑。运动入口有 Local／World 独立夹具 | 候选未执行。补同值提交、实际切换空间时的帮助和数值保持；查 F2 世界速率 10／5。落点同上及 `crates/me-editor/src/headless_particles_2d/limit_velocity.rs` |
| PLV-U05 固定步与预览 | 窄栏探针检查挂起 Scrub 后合法编辑返回 Ready F0，运动入口检查 Restart、Scrub、零步及固定步取样 | 候选未执行。补 Details 和预热步数展示、过期定位结果无法发布的会话代际证据及双端对账。落点 `crates/me-editor/src/headless_particles_2d/limit_velocity.rs` 和窄栏探针 |
| PLV-U06 历史 | 窄栏探针覆盖四次 Undo、返回保存点、四次 Redo 和最终作者值 | 未执行。补逐次 Redo 三值与每次 Undo／Redo 前后的只读态、脏标和 Ready。落点 `crates/me-editor/src/headless_particles_2d/narrow/limit_velocity.rs` |
| PLV-U07 保存重开 | Scene 定向测试覆盖旧档、关闭值往返、Prefab Apply／Revert／Undo 与 Variant／Cook。Editor 菜单动作入口位于 `crates/me-editor/src/particle_prefab.rs` | 本轮归档定向测试已提交构建队列。候选未执行。补 Editor 场景和 Prefab 保存重开、Ready、Apply／Revert 单键三值、其他覆盖保留、Undo Revert。将这些操作接入窄栏无头探针 |
| PLV-U08 播控与后端 | Editor 运动入口的 PLV-06 覆盖 Play／Pause 挂起及 Stop 恢复 F4、历史和脏标 | 未执行。补挂起文案和实际 seed。当前基线未接入粒子 Compute 选择器，按规格此条件分支不适用 |

`crates/me-editor/src/inspector_particle_2d.rs` 与 `crates/me-editor/src/inspector_particle_2d_fields.rs` 已做焦点、提交与草稿取消路由源码走查。现有窄栏报告把两个宽度和多项行为串成一条 `PLV-U01..06`，首个失败会提前返回。请程序按用例和宽度独立记录结论，输出控件矩形、焦点路径、作者三值、历史、脏标和会话代际，便于失败后继续采证。

## 复验命令

共享验证单需提供包含 `bd28d47` 的同一集成提交的 Windows x86_64 MSVC Release 默认特性 Editor／Native Player，记录提交、Cargo.lock 和两个可执行文件的 SHA-256。用以下命令在仓库根目录执行。所有产物保存在任务目录。

```powershell
git merge-base --is-ancestor bd28d47 HEAD
cargo test --locked -p me-scene --lib -q plv_
& $Editor --nographics --verify-particles-2d-narrow tmp/docs-artifacts/task_5a3946cc/narrow
& $Editor --nographics --verify-particles-2d-limit-velocity tmp/docs-artifacts/task_5a3946cc/replay
& $Player --nographics --project tmp/docs-artifacts/task_5a3946cc/replay/project --particle-2d-limit-velocity-report tmp/docs-artifacts/task_5a3946cc/replay/player-limit-velocity.json
```

逐项核对 `narrow/summary.json` 和两端运动报告。PLV-03 的 F1～F4 速率为 10、7.5、6.25、5.625。PLV-06 预热 F0 速率为 5.625，预热 4 步。两端对比逐步粒子序号、位置、速度、年龄、碰撞查询和命中。

## 本次执行

- 候选祖先核对运行 `git merge-base --is-ancestor bd28d47 HEAD`，退出 0。
- Scene 定向测试运行 `cargo test --locked -p me-scene --lib -q plv_`，交付检查时仍在受管队列，暂无退出码、通过数或失败数。日志位于 `tmp/docs-artifacts/task_5a3946cc/scene-plv.log`。
