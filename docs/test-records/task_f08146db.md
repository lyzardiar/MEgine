# task_f08146db · 2D CPU 粒子限速双端补验

## 返工复验 · d2082ce

- 固定集成提交 `d2082ce42d27ad5423ade5af1b9fdb4f8ada6d05`。`git merge-base --is-ancestor` 对 `bd28d47` 和 `49f6f7d` 均退出 `0`。当前工作树除 `docs/test-records/` 外与候选提交一致。构建启动后主干推进，回放沿用已固定的版本。
- 配置为 Windows x64 MSVC、Release、默认特性、`--locked`，Rust `1.100.1`。现有 `ed9c23a` 的构建输入有 17 个路径差异。复用共享 `G:/work/github/MEgine/target/`，执行 `cargo build --locked --release -p me-editor -p me-player --bin me-editor --bin me-player --message-format=short` 一次，退出 `0`，Cargo 耗时 13 分 43 秒。
- 冻结目录 `G:/work/github/MEgine/tmp/shared-release-candidates/d2082ce/`。运行前核对两端 SHA-256，运动报告内的二进制指纹也分别与清单一致。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `40a8328c13c430e2af2fb4ee74408310b7bfd51aeae311fddf159742176e7bc1` |
| `me-editor.exe` | `4392571bbf409eed7e3925f99f7e627a23c85c85c33677e184324e1fbfd963d5` |
| `me-player.exe` | `ad0a00dbc1ad2c8d189216add7492d958eababa10d58f70f54fd569ebbe4aa74` |
| `Cargo.lock` | `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3` |

### 窄栏回放 · 63 通过，0 失败

Windows Release Editor 使用 AMD Radeon RX 6800 XT／Vulkan 离屏运行，退出 `0`。每种窗口 **21 通过、0 失败**。下表中六组通过指 `1600×900`、`1024×720`、`880×640` 各验证 360 px 和 200 px。上游视觉归档 `02-visual/task_5a3946cc.md` 记载当时尚未实测，本节提供固定候选回放。

| 用例 | 实测结果 |
| --- | --- |
| PLV-U01 | 六组通过。标题折叠零事务，复选框命中区至少 20 px，Space 产生一笔事务。Tab 与 Shift+Tab 依次命中字段和相邻折叠组，有可见焦点和滚动定位。此前的 Speed Limit 焦点失败未复现。错误换行见 U03。 |
| PLV-U02 | 六组通过。旧档为 `false / 1 / 1`。禁用字段可读、跳过 Tab，重新开启恢复 `4 / .25`。组件禁用时预览保持 F0。零阻尼可编辑及全局锁定见 U04、U08。 |
| PLV-U03 | 六组通过。每组覆盖两个字段共 24 条非法输入与失焦路径，错误完整可读，保持作者值、历史、脏标和预览代际。Esc、折叠、关闭模块均取消草稿，进入全局 Play 取消草稿见 U08。合法 Tab 失焦提交见 U04。带草稿换选以及从草稿直接 Undo／Redo 未执行。 |
| PLV-U04 | 六组通过。接受 `L=0/1e3` 及 `D=0/1/.5`，同值零事务。合法失焦提交 `L=4`。Local／World 保留作者值且显示正确单位。世界速率见 PLV-10。 |
| PLV-U05 | 六组通过。模拟中从 F1 开始定位 F120，编辑后回到 Ready F0 并更换代际，旧定位结果无法覆盖。软阻尼、预热和固定步对账见下表。 |
| PLV-U06 | 六组通过。从关闭基线执行四次撤销和重做，逐步核对作者三元组、历史、脏标和预览重置。 |
| PLV-U07 | 三种操作各六组通过。File 保存并重开 Scene 保留 `false / 4 / .25`，预览 Ready F0。Prefab Overrides Apply 后重开保留整组，Revert 和 Undo 恢复对应三元组，其余 Noise 覆盖保持。归档验证见下节。 |
| PLV-U08 | 六组通过。Play 取消草稿并锁定作者控件，显示挂起文案，Pause 保持锁定，Stop 恢复 Paused F1 和作者值，历史不变。此轮使用 2D CPU 路径，Compute 三态分支未执行。 |
| T5 警告与恢复 | 三组 200 px 通过。F2 警告完整显示，F3 消失。原失败窗口 `880×640` 的警告分为 3 行，播控及 Details 命中通过。报告记录 6 张离屏帧及各帧 RGBA BLAKE3。 |

### 双端运动与归档

Editor 和 Native Player 均退出 `0`。Editor Scene、Editor Game、Native Player 在 0.125 s 固定步下，对 14 组夹具的 F0～F4 共 **70 个样本**逐项相等。比较包括粒子序号、年龄、位置、速度、种子、预热步数、碰撞查询和命中。Game／Player 的事件计数、三子步和零步状态相等。按端与 `69a6e39` 原始报告比较，固定步、顺序快照、三子步和零步结果也全部相等。

| 用例 | 本轮实测结果 |
| --- | --- |
| PLV-01／02 | 通过。速度 3／5，F4 x 为 1.125／1.875。有限分量带符号零的按位内核分支未执行。 |
| PLV-03 | 通过。F1～F4 速率 10、7.5、6.25、5.625，方向保持，三子步与三次单步相等，零步快照不变。 |
| PLV-04a／04b | 通过。零速粒子保持有效，零上限全阻尼归零，半阻尼 F1～F4 为 4、2、1、0.5。 |
| PLV-05 | 通过已执行旁路。关闭与零阻尼均保持速度 7，F4 x 为 2.625。升级前噪声、碰撞夹具的旁路位模式及事件序列对照未执行。 |
| PLV-06 | 通过已执行预热。F0 预热 4 步、速度 5.625、x 为 2.421875、查询 0。F1 速度 5.3125、查询 1，新粒子 ordinal 1 的出生速度 10、年龄 0。Scene Restart、Scrub、全局挂起与恢复通过。关闭预热的独立 F4 对照未执行。 |
| PLV-07 | 通过。F2 限速到 8 后扫掠 1 次，F3 查询 2 次、命中 1 次，命中 x=1.25，法线 (-1,0)，余时位置 x≈0.7499，速度 -6。F4 x≈0.1249，速度 -5。 |
| PLV-08 | 通过。F2 速度约 (4.772647, 1.490583)，F3～F4 符合先加力、再加噪声、再限速的真值。 |
| PLV-09 | 通过双端默认值运动，速度 7、F4 x 为 2.625。升级前可执行文件的同端按位对照未执行。 |
| PLV-10 | 通过。缩放 (2,1) 时 Local／World 的 F2 世界速率为 10／5，x 为 1.25／0.625。 |
| PLV-11 | 候选交互通过已执行的非法输入、事务、重开及覆盖用例。 |

因旧档加载及 Prefab 字段路径有变更，在源码一致的隔离工作树执行 `cargo test --locked -p me-scene --lib -q plv_`。退出 `0`，**4 通过、0 失败、520 过滤**。四项范围为旧 RON Scene／Prefab、MSCENE72／73 BIN 默认值和禁用值往返，Variant 覆盖落入 Cook，拒绝非法写入且保持事务，以及 MSCENE72 与当前 Cook BIN 的逐步运动相等。对应测试名见历史证据的归档表。原有 `69a6e39` 的 4 项通过记录一并保留。

### 复现与原始证据

回放从 `G:/work/github/MEgine` 启动。已将该目录下的 `assets/particles-2d`、`assets/particles-2d-collision` 与编译工作树逐目录对比，均退出 `0`。首次从隔离工作树使用共享绝对输出路径时，Editor 两条命令均被输出目录校验拒绝，Player 未启动。首次日志保存在 `attempt-1-worktree-output/`，下列命令在共享根目录重跑后均退出 `0`。

```powershell
Set-Location G:/work/github/MEgine
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/d2082ce'
$out = Join-Path (Get-Location) ("tmp/docs-artifacts/task_f08146db-repro-" + (Get-Date -Format yyyyMMdd-HHmmss))
Get-FileHash "$candidate/candidate.json", "$candidate/me-editor.exe", "$candidate/me-player.exe"
& "$candidate/me-editor.exe" --nographics --verify-particles-2d-narrow "$out/narrow" --plv
& "$candidate/me-editor.exe" --nographics --verify-particles-2d-limit-velocity "$out/replay"
& "$candidate/me-player.exe" --nographics --project "$out/replay/project" --particle-2d-limit-velocity-report "$out/replay/player-limit-velocity.json"
```

证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_f08146db/d2082ce/`。使用 `replay.py` 并发跑两条 Editor 入口，Editor 生成 Cook 工程后启动 Player。使用 `narrow-summary.py` 校验窗口矩阵完整性。两个脚本均退出 `0`。

| 相对路径 | SHA-256 |
| --- | --- |
| `release-build.log` | `f0d02bcb62c78b96a7eb152ab9958d09f682a90e1cfc56ecad0b24450ed5060d` |
| `scene-plv.log` | `8cebcf88a93e5bd52ac148b990d5d9601006df584653b757c4218232979b7582` |
| `narrow/summary.json` | `b62e16e26d7c1be1b848a0d9b4e36a47a5c1bfd8d6ffe6bf08ab27c09b000ba9` |
| `replay-exits.json` | `8b26330f3cedb51a8a8bb24fa883ca053c81ccf27b2b47805b9d1398d0e92142` |
| `replay/editor-limit-velocity.json` | `38d689315b866c6ce6f38b6eef80333f2e5ae0528eb64878736e4dc82f4682b0` |
| `replay/player-limit-velocity.json` | `4eda52235e806b9507d8169e6ef42021169882519339502b0ec23e16b24f0306` |
| `replay/project/assets/LimitVelocity.mscene.ron` | `003262ef85bb2eaf25aa263843999192ec3d7ca28365c4ffa0b7919f22d6590f` |
| `replay/project/assets/LimitVelocity.mscene.bin` | `dbddf7dc9fd071d795ffc2d8185c04fbb21ce3842b5809c0e53e214511f347d7` |

## 首轮历史证据 · 69a6e39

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

此处为修复前缺陷记录。修复后视觉复验入口与候选见上节。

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
