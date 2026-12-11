# task_f08146db · 2D CPU 粒子限速双端补验

## 范围与候选

- 集成提交 `69a6e39087f542fc0b8ea35e24ad2e6383779f98` 与任务启动时的远端 `rewrite/v2` 一致。`git merge-base --is-ancestor bd28d47 HEAD` 退出 `0`。排队期间主干推进到 `3ccf9521998d3512361d565dfbac28e83b5eb8bc`，该提交包含粒子拖尾和相关运行时代码变更，本轮覆盖固定快照 `69a6e39`。
- Windows x86_64 MSVC，Release，默认特性，`--locked`。共享 Release 目录内已有双端候选的构建输入与固定快照均有差异，使用平台共享 `G:/work/github/MEgine/target/` 执行一次双包增量构建。
- 规格 `docs/designs/particles-2d-limit-velocity.md` §2–4 与 `docs/designs/particles-2d-limit-velocity-ue.md` 的 PLV-U01～08。视觉交接参照 `task_5a3946cc` 的独立记录。
- 核对入口 `crates/me-editor/src/headless_particles_2d/limit_velocity.rs`、`crates/me-editor/src/headless_particles_2d/narrow/limit_velocity.rs`、`crates/me-player/src/particle_limit_velocity_replay.rs`、`crates/me-scene/src/particle_limit_velocity_evidence.rs`、`crates/me-scene/src/format/particle_2d_tests.rs`。

冻结目录 `G:/work/github/MEgine/tmp/shared-release-candidates/69a6e39/`。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `fa28af56fecd6238b85eaf2f145a3a8f9d077f17bef78938b8b4a1f624ab0ae8` |
| `me-editor.exe` | `eb2df85360053e7a6773150b083094915c014b596e6dd3aa77c5562279ec28c7` |
| `me-player.exe` | `39b5ee470ead25ccf0fceedf68604631f530887dba09ede6dab1d9aa6733971b` |
| `Cargo.lock` | `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3` |

## 实测结果

限速运动回放退出 `0 / 0`。Editor Scene、Editor Game 和 Native Player 在 `0.125 s` 固定步下各返回 14 组夹具的 F0～F4。70 个样本的粒子序号、年龄、位置、速度、种子、碰撞查询、命中和预热步数完全相等。Game 与 Player 的逐步事件数均为 0，三子步状态和零步检查一致。

| 用例 | 实测判定 |
| --- | --- |
| PLV-01 低于上限 | 通过。速度 3，F4 x 为 1.125。 |
| PLV-02 等于上限 | 通过。速度 5，F4 x 为 1.875。两分支零符号位的内核比较未执行。 |
| PLV-03 超限与批步进 | 通过。F1～F4 速率为 10、7.5、6.25、5.625，方向保持。Game 与 Player 的一帧三子步等于三次单步，零步不改变快照。Scene Restart、Scrub 和零步通过。 |
| PLV-04a、04b 零速与零上限 | 通过。零速粒子保持有效，零上限全阻尼使速度归零，半阻尼使 F1～F3 的速度为 4、2、1。 |
| PLV-05 关闭与零阻尼 | 两种双端运动旁路通过，速度均为 7，F4 x 均为 2.625。两种旁路与 PLV-09 的 5 份可观察快照一致。与旧内核在噪声、碰撞夹具上的位模式、查询和事件对比未执行。 |
| PLV-06 预热与播控 | 通过已执行探针。F0 预热 4 步、速度 5.625、x 为 2.421875、年龄 3、查询 0。F1 速度 5.3125、查询 1，ordinal 1 以速度 10 和年龄 0 出生。Scene Restart、Scrub、零步以及全局 Play／Pause／Stop 暂停和恢复快照通过。关闭预热并以同输入核对 F4 的独立基线未执行。 |
| PLV-07 碰撞与余时 | 通过。F2 限速到 8 后查询 1 次。F3 查询 2 次、命中 1 次，命中 x 为 1.25，法线 (-1,0)，余时后 x 约为 0.7499，速度 -6。F4 x 约为 0.1249，速度 -5。 |
| PLV-08 力与噪声 | 通过。F2 速度约为 (4.772647,1.490583)，F3～F4 符合先加力和噪声、再限速的固定步真值。 |
| PLV-09 旧档 | 双端默认值运动通过，速度 7，F4 x 为 2.625。升级前可执行文件的同端按位对照未执行。归档定向测试见下方。 |
| PLV-10 模拟空间 | 通过。缩放 (2,1) 时，Local／World 的 F2 世界速率分别为 10／5，x 分别为 1.25／0.625。 |
| PLV-11 校验与回写 | 归档定向测试见下方。候选交互中，Enable 的 Space 单事务通过，后续编辑在键盘焦点断言后未执行。 |

### 窄栏作者回放

Editor 无头窄栏退出 `1`。AMD Radeon RX 6800 XT／Vulkan 实际执行 29 项通过、4 项失败。整体探针独立执行了其他用例。

| 用例 | 实测判定 |
| --- | --- |
| PLV-U01 布局和键盘 | P1，失败。窗口 `1600×900`、`1024×720`、`880×640` 的三个窄栏组都先通过复选框 Tab 和 Space，随后报告 `Tab did not reach Speed Limit`。探针在组内依次设置 360／200 px，失败记录未输出实际宽度和焦点 ID，两个宽度不能分别签收。后续 Dampen Tab、反向 Tab、错误换行和滚动可见性未执行。 |
| PLV-U02 禁用与锁定 | 前置禁用显示和 Space 单事务检查通过。关闭保值、重开、全局 Play／Pause 锁定等后续断言未执行。 |
| PLV-U03 输入与草稿 | 因组内提前退出，未执行。 |
| PLV-U04 端点和空间 | 端点交互未执行。PLV-10 的实际运动通过。 |
| PLV-U05 固定步与预览 | 窄栏的提交重置和过期 Scrub 断言未执行。独立运动入口的固定步和 Scene 预览通过。 |
| PLV-U06 历史 | 因组内提前退出，四次 Undo／Redo 未执行。 |
| PLV-U07 保存重开与覆盖 | 候选 Editor 的保存重开和菜单 Apply／Revert 未执行。归档定向测试见下方。 |
| PLV-U08 播控 | 独立运动入口实际完成 Play／Pause 挂起和 Stop 恢复 F4，历史和脏标保持。挂起文案及用于 UI 的后端分支未执行。 |
| `t5-warning-and-recovery` | P2，另有 200 px／`880×640` 的 F2 警告条裁切失败。F3 恢复通过。 |

请程序优先修复或定位 PLV-U01 的焦点路由，并给各宽度和各用例分别输出断言及当前焦点，避免一个断言遮蔽后续结果。视觉复验使用本记录的同一冻结 Editor 和下方两条 Editor 命令。

### 归档与事务定向测试

`cargo test --locked -p me-scene --lib -q plv_` 首次退出 `101`，共享缓存下 `wgpu-hal/.../fingerprint/invoked.timestamp` 写入报 Windows 路径错误 3，单测未启动。使用同一受管命令重试，退出 `0`，4 项通过、0 项失败、511 项过滤。

| 测试 | 实测覆盖 |
| --- | --- |
| `plv_old_archives_and_disabled_author_values_roundtrip` | 旧 RON Scene／Prefab 和 MSCENE72／73 BIN 默认值，部分 RON 默认填充，禁用值 `false / 4 / 0.25` 的 RON／BIN 往返，Prefab Apply／Revert／Undo。 |
| `plv_variant_override_materializes_for_cook` | Variant 覆盖落入 Cook，并保持禁用值。 |
| `plv_invalid_disabled_values_reject_writes_without_changing_history` | 拒绝非法作者值，保持事务历史。 |
| `plv_fixed_step_motion_matches_in_ron_and_bin` | 用 MSCENE72 迁移记录替换 PLV-09 的 RON 记录，逐步运动报告与当前 Cook BIN 完全相等。 |

## 复现命令

在候选提交的工作树根目录执行。`$out` 使用独立路径。Editor 限速回放先生成 RON 与 Cook BIN，Player 使用同一次生成的 Cook 工程。窄栏回放可独立执行。

```powershell
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/69a6e39'
$out = Join-Path (Get-Location) 'tmp/docs-artifacts/task_f08146db-repro'
$m = Get-Content "$candidate/candidate.json" -Raw | ConvertFrom-Json
git merge-base --is-ancestor bd28d47 $m.commit
Get-FileHash "$candidate/me-editor.exe", "$candidate/me-player.exe" -Algorithm SHA256
& "$candidate/me-editor.exe" --nographics --verify-particles-2d-limit-velocity "$out/replay"
& "$candidate/me-player.exe" --nographics --project "$out/replay/project" --particle-2d-limit-velocity-report "$out/replay/player-limit-velocity.json"
& "$candidate/me-editor.exe" --nographics --verify-particles-2d-narrow "$out/narrow"
cargo test --locked -p me-scene --lib -q plv_
```

构建执行命令为 `cargo build --locked --release -p me-editor -p me-player --bin me-editor --bin me-player --message-format=short`。

## 证据路径和指纹

原始证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_f08146db/`。原始报告含实际命令路径、日志、退出码和取样结果。

| 相对证据路径 | 结果或 SHA-256 |
| --- | --- |
| `release-build.log` | Release 双包退出 `0`。Cargo 报告编译耗时 14 分 05 秒。 |
| `replay-exits.json` | `78c51a32a52ecdea204b1f5484c197a69cf0f0d17275a69631edaaeb31a8ec13` |
| `replay/editor-limit-velocity.json` | `23c82c3ae406ecb02b028dfb33a767cae34b7cc02efb4710c93296ba25e10fd3` |
| `replay/player-limit-velocity.json` | `d5cb304c1a8d3a6e469b6d1dc912aa53fac21221a92ec5ebb0d43bd1945d37fb` |
| `replay/project/assets/LimitVelocity.mscene.ron` | `79c3c08d8a9c820c3431c7255a4f626a36c7ee6fbc257db4c008968ec0f69fde` |
| `replay/project/assets/LimitVelocity.mscene.bin` | `333bd38645ffa0217d0a737dac15569e43760841fa5a064ddac860471aac2900` |
| `narrow/summary.json` | `2a232e7fa066f729d3c19a4652f9ece38ddc302af3ae49e02ae3e05f8e954c2f` |
| `editor-replay.log`、`player-replay.log`、`editor-narrow.log` | 双端回放与窄栏日志。窄栏另有 48 张离屏证据，可按 `narrow/summary.json` 查找。 |
| `scene-plv.log` | 首轮退出 `101`。SHA-256 `24c9c0f483ad9ec37c4c5125873a40cd849859657e15bd01c37d1c0e07466a91`。 |
| `scene-plv-retry.log` | 重试退出 `0`。SHA-256 `35ab2ca3d73ec591af046257512aaa07beeba4e18d7e106494c7fe0b7443bb35`。 |
