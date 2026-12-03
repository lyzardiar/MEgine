# task_3bb5a493 QuickJS 脚本槽共享双端验收

**Release 复验通过。** 冻结候选 `7fa61fc` 的 SP-01～05、生产 Cook、旧档迁移、跨包运行和两条原始 Prefab 回归通过。

## 两项修复合入后的 Release 复验

以 `docs/designs/script-slot-execution-priority.md` §4～5 为准。修复提交 `0e5418b8` 和 `b06ddc4b` 在 `7fa61fc` 上的祖先检查均退出 0。开始时远端主干为 `7fa61fc965887c4889a10c49312cefe4d711eccb`，复核时为 `0bcaebd738bb2a49fe6a73e743b0051de8c84c3e`。两者和验证工作树 `3fc25f0` 的非文档文件一致，相关 `git diff --exit-code ... -- . ':(exclude)docs'` 均退出 0。

`B=G:/work/github/MEgine/tmp/shared-release-candidates/7fa61fc`，`O=G:/work/github/MEgine/tmp/docs-artifacts/script-execution-priority/task_3bb5a493/retest-7fa61fc`。履历中的 `64f1cde` 缺两项修复，`c2aff3a` 与主干有源码及锁文件差异。Windows x64 MSVC Release 沿用 `G:/work/github/MEgine/target`。最初的受管构建进程随会话中断，原输出在 `O/build-interrupted.log`，未产出退出码。原命令 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player -p me-cli` 续跑退出 0。复核发现缓存命中的 Editor 与另含两处动画探针改动的 `85f2bec` 同哈希，撤下该清单并保留于 `O/candidate-rejected-cache.json`。刷新本单工作树对应两文件的时间戳，以 `cargo build --release --locked --offline --message-format=short -p me-editor` 增量重编，退出 0、3m59s。Player／CLI 输入与 `85f2bec` 一致，两端复用共享缓存。详情见 `O/build-cache-hit.log`、`O/build-editor-refresh.log`。文件内容经 Git 核对一致。

| 文件 | SHA-256 |
| --- | --- |
| `B/candidate.json` | `630b5d55230f0050bef2166679a7aaabb00bc9bd89227c599fe440bc5ab23420` |
| `B/me-editor.exe` | `df5cbb3bf850a855940c695c42e22c0bc98e03a3e3a8ff4a8ffd88f5bed71263` |
| `B/me-player.exe` | `3750ebaee65572011b49a984fe45e30b916c0cdf69df3e26d7eafad9993a649c` |
| `B/me-cli.exe` | `faee1cd9c42ab4602c2c8d8352b9eb4fbc9674a4adaab24e60cefbc921cd6b7c` |
| `Cargo.lock` | `e0ca98fa1bea82013e0c2b907b9ed0eb54c242034be7c8f99fed2de114d95f25` |
| `O/fixture-hashes.json` | `26f2bf47e9e29ad0a21aedf1146e0459aabddef334aac4f82a6b7646389f6233` |
| `O/package-rev1/build-manifest.ron` | `de3caa50043790adee3fda6141ba5728d797d4c509c085ff8a85f12798ff4bcf` |
| Rev1 Cook 的 `Main.mscene.bin` | `b5c00ed49b0cece92a302191fa6bbfc754bbeb580d9b587dea0be17d4dfbb640` |
| 仓库及 Rev1 Cook 的 `Legacy.mscene.bin` | `f100cb949bd0c8c2d194b33ac5d257681acddc9e22ab0bcfe277e2952902d160` |

### SP、旧档和 Cook

- 从仓库根直接执行 `B/me-editor.exe --nographics --verify-script-execution-priority O/editor --capture-script-execution-priority`，退出 0，150 个回调检查点。含 SP-01 至 SP-05、缺字段旧 RON 两轮、禁用／重启用、作者 Undo／Redo／Stop、热重载成功／失败／暂停和 Pending Stop。报告为 `O/editor/run-e1730032e8eb07d3fa04e3452ba18e62/editor.jsonl`，SHA-256 `86aa4e72423c5bec693e6ff818fceb054951b0313a2bba354bf1ce88bc77c481`。
- Rev1 源取仓库原样 `assets/script-execution-priority/`，原样复制项目清单到隔离工程根。Rev2 与作者输入取 Editor 探针各自生成的 `cooked-rev2` 和 `author`。更早的真实 MSCENE44 在独立输入替换 Legacy 二进制。各变体使用 `crew-build -- B/me-cli.exe build O/input-<变体> --target windows --out O/package-<变体>`，日志及退出码见 `O/cook-<变体>.{log,exit}`。
- `B/me-editor.exe --nographics --project O/package-rev1 --verify-script-execution-priority O/editor-production` 退出 0，144 个检查点。 `B/me-player.exe --nographics --project O/package-<变体> --script-execution-priority-report O/player-<变体>` 用于 Rev1、Rev2 与作者包。Rev1 退出 0、72 个检查点和 696 条回调逐字段一致。真实 MSCENE45 的 `LegacyBin-1/2` 共 6 个检查点、58 条回调，固定和帧更新均为 A/B/C/D。包内旧二进制与仓库逐字节相同，报告 BLAKE3 为 `52fc5949f2a58f0845a924aa81cfa46ab93c2e953472a7845b4f94525cbaa3ef`。新写 Main 的魔数为 `MSCENE49`。
- MSCENE44 Cook 退出 0，旧写入器产物 SHA-256 `36a82da1da12629ace3ec116cc626c078b559ea292c207dd6d1322be61145e9f` 保持。Player 两次执行 `B/me-player.exe --nographics --project O/package-legacy44 --scene assets/script-execution-priority/scenes/Legacy.mscene.bin --frames 4 --out O/player-legacy44[-repeat]`，Editor 两次从包根执行 `B/me-editor.exe --capture-editor O/editor-legacy44[-repeat].png --mscene assets/script-execution-priority/scenes/Legacy.mscene.bin --select P --playing --width 880 --height 640`，均退出 0。双端各自两次日志序列完全一致，Editor 抓帧验启动，Player 验首四帧同优先级 A/B/C/D 和批回调。见 `O/legacy44-identity.log`、`O/legacy44-sequence.log`。SP 逐回调入口固定验证真实 MSCENE45。

### 跨包与已保留的回执

| 命令 | 实测 |
| --- | --- |
| `B/me-editor.exe --nographics --verify-script-lifecycle O/lifecycle`；分别换成 `--verify-script-ui O/ui`、`--verify-script-hot-reload O/hot-reload --capture-hr02`、`--verify-script-debugger O/debugger` | 四条退出 0，生命周期／重复 Play 和旧 Canvas、三档 UI、热重载、调试器 S1～S9 通过。 |
| `B/me-player.exe --project O/lifecycle/project --scene assets/script-lifecycle-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 0 --headless-capture O/player-f00.png`；F30 改为 `--frames 30 --simulate-click 440,650 --simulate-click 840,650 --headless-capture O/player-f30.png` | 各退出 0，旧 Canvas 和组件按钮各触发一次。 |
| 同 F0 入口把工程改为 `O/input-player-missing`，场景仍为 Main RON，抓到 `O/player-missing-script.png` | 预期退出 1，明确报脚本预检失败，实体 `Mover_Actor`、槽 2 和 `AbsentCounterMover.js`。该隔离副本将 CounterMover 路径改为不存在的文件并清除 GUID。首个命令引用未生成的 `BrokenMissingScript.mscene.ron`，也退出 1，实际报场景缺失，见 `O/player-missing.log`。 |
| `B/me-player.exe --project O/debugger/project --scene assets/script-debugger-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 4 --headless-capture O/player-debugger.png` | 退出 0。 |
| `python -B scripts/run-animation-event-verification.py --editor B/me-editor.exe --player B/me-player.exe --out-dir O/animation` | 退出 0，13 个双端检查点与 1 个 Edit 零派发检查通过。 `O/animation/verification.json` SHA-256 `11534638d97e8ef0d6e06ef7d629ea4199e4fdbd520dc904105f463f07d483d9`。 |
| `python -B assets/physics-3d-events-layers/verify.py --editor B/me-editor.exe --player B/me-player.exe --proof tmp/docs-artifacts/testing-batches/physics-3d-events-layers/task_3bb5a493-retest-7fa61fc` | 退出 0，6 项通过。首试 `--proof O/physics` 被脚本的输出目录检查拒绝、退出 1。按脚本要求重跑后，将原始回执保存在 `O/physics/`。 `comparison.json` SHA-256 `df5c02669ada1ba59cc5fcee8c0197449ceaea3b8cf338698ba9c2eeb4c70bd2`。 |
| `crew-build -- python -B scripts/verify-canvas-platformer-sample.py --binary-dir B --output O/platformer --skip-benchmark` | 退出 0。Editor 43/43，Player 键盘及手柄均通过独立输入回放并到达 `STAGE CLEAR · 2/2`。F0／F75／F115／F210 四帧状态、位姿、RGB 差异均为 0。汇总三端 SHA-256 与冻结清单一致。 `O/platformer/summary.json` SHA-256 `0f2aafd3901814d693ddfe980e9ff776e87c1c846ec15a5abc530c4a8f67a56e`。 |

### 双端总对账与 SP-04 交接

`python -B O/audit.py O B` 退出 0。首轮 Rev1 审计因 Windows 扩展路径前缀与常规路径的字符串比较退出 1，改为文件身份比较后 Rev1、Rev2 及完整审计均退出 0，先前回执保留。三个包内 Player 指纹均与冻结 EXE 一致，旧档字节一致。完整夹具、Cook 与逐回调 SHA-256 索引 `O/audit.json` 为 `8947e21641fdcd91bd8558373ce901c49f360e5297b0d8242120229721d1a405`。

| 用例 | Release 判定 |
| --- | --- |
| SP-01 | 双端两轮。零／单步／多步、固定步先行、C 缺少固定回调通过。 |
| SP-02 | 等值、槽序、同层实体键、边界、旧 RON 和真实 MSCENE45 通过。另有真实 MSCENE44 两端加载与迁移回执。 |
| SP-03 | 禁用、重启用、始终禁用与 Stop 计数两轮通过。 |
| SP-04 | Editor 保存重开、撤销重做、Play/Pause 锁定与 Stop 通过。作者生产 Cook 与 Player 均退出 0，两轮 6 个检查点、58 条回调，固定步与帧更新均 A/C/B/D。 |
| SP-05 | Editor 共 18 条热重载记录，成功、语法／初始化失败、暂停恢复与 Pending Stop 均通过。Rev2 生产 Cook 与 Player 均退出 0，66 个检查点、640 条回调，与 Rev1 Editor 的同名检查点逐字段对账，仅 A/C 修订预期为 2。 |

`O/handoff-task_6b1c049a.json` SHA-256 `3525d8f646dd8de8e56d133d5764f99be69842f17a002b7f3264f8f5cddcc808`。交 `task_6b1c049a` 使用同一个 `B/me-editor.exe` 及原始 Editor 报告。原帧在 `O/editor/run-e1730032e8eb07d3fa04e3452ba18e62/`，三张 `inspector-200-{edit,error,play}.png` 均为 200×500。机器核验输入宽 179 px、标签在输入框上方，Play 和 Pause 锁定，独立视觉走查由下游签收。

四条场景定向单测实际执行 `cargo test --locked --offline -q -p me-scene --lib <过滤词> -- --nocapture`，退出码见各同名 `O/<过滤词>.exit`。

| 过滤词 | 实测 |
| --- | --- |
| `script_priority_migrates` | 退出 0，MSCENE28／44／45 三项通过。 |
| `script_priority_prefab` | 退出 0，Prefab 整槽覆盖保存、刷新与恢复 1 项通过。 |
| `prefab_links_roundtrip_copy_and_restore_without_sources` | 退出 0，`task_e564dd69` 原回归 1 项通过。 |
| `prefab_registry_tracks_four_states_and_rename_read_only` | 退出 0，`task_e564dd69` 原回归 1 项通过。 |

派发阶段快照执行 `cargo test --locked --offline -q -p me-script --lib script_priority_changes_from_a_host_write_take_effect_at_the_next_phase -- --nocapture`，退出 0，1 项通过。验证宿主写入后的优先级从下一派发阶段开始生效。原始回执见 `O/script-priority-phase-snapshot.{log,exit}`。

推送后复核远端主干 `60878c0f4a02e7431a7f3f667a2c9b20093a8d20`。`git diff --name-status 7fa61fc 60878c0 -- . ' :(exclude)docs'` 退出 0。列出的四项均为新增的独立验收输入，分别是 `scripts/animator-blend-tree-1d-identities.json`、`scripts/test-verify-animator-blend-tree-1d.py`、`scripts/verify-animator-blend-tree-1d.py` 和 `scripts/verify-sprite-skin-weight-brush.py`。本单编译和回放输入一致，结果仍归属冻结候选 `7fa61fc`。

## 历史验收回执（64f1cde）

**验收未通过。** 指定 Release 候选的隔离 SP 回放和五个生产 Cook 包通过，含补验的真实 MSCENE45。原夹具触发版本标记断言，Canvas／2D 物理平台示例仍失败。Editor 已直接读开 MSCENE45，逐回调对账使用 Editor 的同场景旧 RON 基线。规格见 `docs/designs/script-slot-execution-priority.md` §4～5。本单只提交此记录。

## 冻结候选与输入

- `task_3291335a` 交付的固定候选 `64f1cde3b9083f72240e9759e9064bd6d65b021b`，源码树 `ad8191ecebe222e2cac616141ec7a77cf58fd71a`。`B=G:/work/github/MEgine/tmp/shared-release-candidates/64f1cde`，Windows x64 MSVC Release。原受管命令 `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli` 退出 0，复用共享 `target/`。本轮复算全部指纹并直接复用候选。远端主干 `0ca51841ff928a50a1dcea75dad4a1125841931f` 有 Alpha 回放和 Inspector 等源码差异。本轮结论归属于固定候选，定向单测另归当前集成树 `f07bd3d`。
- 签收前 `git fetch origin rewrite/v2` 退出 0，远端推进到 `a5c6ed55e2e0370061abe449b7e53792ed3868dd`。较本轮开始增加四处粒子离屏入口源码改动，QuickJS 的固定候选和结果归属保持上述版本。
- `B/candidate.json` SHA-256 `0568fd7c8dd3227acc4bb97b9deb269442b9b88809927102fc377b85e949b732`。Editor `2dbf730e54577085c2018e8e1eedd497904a272fd12ff399bff5955fd62a1329`，Player `bbc82eeb66ecf47e750b85323b8d281171cef5a0ac80beaffc7db9d8eb127054`，CLI `f9c223a0f748248a901659f0e6a51164bce38976fbc91d2ef4fcb35ef014930d`，Cargo.lock `f1fb6359d1d5cb4cdab41ee90ee44503d601c63fbef9291640d0a1a03de49801`。
- `E=G:/work/github/MEgine/tmp/docs-artifacts/script-execution-priority/task_3bb5a493`，`O=E/final-64f1cde`，`R=O/editor/run-38d1ad6981cd3bda53035f675dab6389`。夹具 `assets/script-execution-priority/` 的 Main RON、隔离 Main RON、四个 Cook 的 Main／Legacy／Shared.js／build-manifest 与逐回调 SHA-256 均在 `O/audit.json`，其 SHA-256 为 `078a74f8ca44ce7e2629363e711dfd0286b4025bd0e9b5541c202916237eeacb`。分项原始结果 `docs/test-records/subtask_2afb680a.md`、`subtask_1312ca63.md`、`subtask_1b78c8dc.md` 使用候选 `5651798`，保留原失败及诊断回执。

## SP-01～05、Cook 和迁移

1. 仓库根运行 `B/me-editor.exe --nographics --verify-script-execution-priority O/editor-original --capture-script-execution-priority`，退出 101。 `editor-original.log` 记录 `crates/me-editor/src/headless_script_execution_priority.rs:65` 断言。源 Main 标为 schema 47，探针期待当前的 48。仅在 `E/staged` 的副本把该标记改为 48，从其根目录运行同命令并改输出为 `O/editor`，退出 0。 `R/editor.jsonl` 含 144 个回调检查点及 18 条热重载记录。
2. 将 `R/cooked-rev1`、`R/cooked-rev2`、`R/author` 各自复制到 `O/input-<变体>`。在各自 `meproject.ron` 的 `scenes: Some([...])` 声明启用 `assets/script-execution-priority/scenes/Legacy.mscene.bin`，让 CLI 正式打入非默认场景。执行 `crew-build -- B/me-cli.exe build O/input-<变体> --target windows --out O/package-<变体>`，三次均退出 0。随后执行 `B/me-player.exe --nographics --project O/package-<变体> --script-execution-priority-report O/player-<变体>`，三次均退出 0，包内 Player 与冻结 Player 哈希一致。产物未在 Cook 后补拷。子单先前未声明 Legacy 场景时，生产包探针退出 1。
3. 真旧档补验。用 `4e0b94b` 的冻结 `me-cli.exe` 对 `O/input-legacy44-writer` 运行 `build --target windows --out O/legacy44-writer`，受管执行退出 0。该工程取自 Rev1，启动 Main RON 来自去除优先级字段的旧夹具并标为 schema 44。旧写入器实际产出 MSCENE44，SHA-256 `36a82da1da12629ace3ec116cc626c078b559ea292c207dd6d1322be61145e9f`。用它替换 `O/input-legacy44-replay` 的 Legacy 二进制，按上一步重新正式 Cook 到 `O/package-legacy44`，旧档指纹保持，Cook 与冻结 Player 回放均退出 0。MSCENE45 迁移单测覆盖非空槽、插值、遮罩与重新保存。没有把当前写入的 MSCENE48 或 MSCENE44 回放当作 MSCENE45 全场景双端回放。
4. `python -B O/audit.py O` 退出 0。对账字段包括稳定 ID、槽 ID、钩子、帧号、固定步、序号、修订、退役状态与脚本路径。

| 用例 | 判定 |
| --- | --- |
| SP-01 | 两轮通过，涵盖零／一／多固定步、固定步先行、缺失固定回调。Rev1 的 72 个检查点、696 条回调与 Editor 对应记录一致。 |
| SP-02 | 同值顺序、向量换序、实体键、i32 边界、缺字段 RON 与真实 MSCENE44 通过。MSCENE44 的 72 个检查点、696 条回调与对应 Editor 记录一致。真实 MSCENE45 的读取及对账见补验。 |
| SP-03 | 两轮禁用／重启用、始终禁用和 Stop 生命周期计数通过。 |
| SP-04 | 隔离 Editor 作者事务、Play 锁定／Stop 和三张离屏图通过。生产作者包两轮固定步及帧更新均为 A/C/B/D，6 个检查点、58 条回调。快照派发及 Prefab 整槽覆盖有定向单测。 |
| SP-05 | Editor 成功／语法失败／初始化失败／暂停恢复／Pending Stop 两轮通过。Rev2 生产包 66 个检查点、640 条回调与 Editor 对应顺序一致，A/C 为 Rev2，B/D/E 为 Rev1。 |

## 跨包回归与失败复现

| 命令 | 实测 |
| --- | --- |
| `B/me-editor.exe --nographics --verify-script-lifecycle O/lifecycle`；同入口分别改为 `--verify-script-ui O/ui`、`--verify-script-hot-reload O/hot-reload --capture-hr02`、`--verify-script-debugger O/debugger` | 四条均退出 0。生命周期 6 组，UI 三档，热重载验证暂停／恢复与 Stop，调试器 S1～S9 及三档暂停几何。 |
| `B/me-player.exe --project O/lifecycle/project --scene assets/script-lifecycle-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 0 --headless-capture O/player-f00.png`；第二轮改为 `--frames 30 --simulate-click 440,650 --simulate-click 840,650 --headless-capture O/player-f30.png` | 均退出 0。F30 旧 Canvas 和组件按钮各触发一次。缺失脚本负例改用 `BrokenMissingScript.mscene.ron`，退出 1 并报脚本资产预检失败，见 `O/player-missing.log`。 |
| `B/me-player.exe --project O/debugger/project --scene assets/script-debugger-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 4 --headless-capture O/player-debugger.png` | 退出 0，加载及抓帧通过。 |
| `crew-build -- python -B scripts/run-animation-event-verification.py --editor B/me-editor.exe --player B/me-player.exe --out-dir O/animation` | 退出 0，13 个双端检查点及 1 个 Edit 零派发检查通过。 |
| `crew-build -- python -B assets/physics-3d-events-layers/verify.py --editor B/me-editor.exe --player B/me-player.exe --proof tmp/docs-artifacts/testing-batches/physics-3d-events-layers/task_3bb5a493-final` | 退出 0，6 项跨端真值通过。 |
| `crew-build -- python -B scripts/verify-canvas-platformer-sample.py --binary-dir B --output O/platformer --skip-benchmark` | 退出 1。Editor 的 PS-02～09、PS-10 均触发 `Save did not persist the changed edit transform`，双端仅 0/4 帧可对账。Cook 和 6 次 Player 回放退出 0，但键盘、手柄均未达到通关真值。详见 `O/platformer/summary.json` 与 Editor 子报告。候选确认同一问题也出现在 `5651798`。当前证据尚不能定位到脚本槽优先级。 |

按原命令复跑 `task_e564dd69` 的两条 Prefab 回归。以下命令模板为 `cargo test --locked --offline -q -p me-scene --lib <过滤词> -- --nocapture`。输出与退出码在 `O/<过滤词>.log` 和 `.exit`。

| 过滤词 | 实测 |
| --- | --- |
| `script_priority_migrates` | 退出 0，MSCENE28、44、45 三项通过。 |
| `script_priority_prefab` | 退出 0，整槽覆盖保存／刷新／恢复 1 项通过。 |
| `prefab_links_roundtrip_copy_and_restore_without_sources` | 退出 0，1 项通过。 |
| `prefab_registry_tracks_four_states_and_rename_read_only` | 退出 0，1 项通过。 |

派发阶段快照由子单的 `cargo test --locked --offline -q -p me-script --lib script_priority_changes_from_a_host_write_take_effect_at_the_next_phase -- --nocapture` 验证，退出 0、1 项通过，参见 `docs/test-records/subtask_1b78c8dc.md`。

## SP-04 视觉交接

`O/handoff-task_6b1c049a.json` SHA-256 `ae63ca31a22eab3dd32e5c212e730b8cdc6f9ccbbab5c0866fb0225db0db5757`，记录同一冻结 Editor、逐回调报告及 `R/inspector-200-edit.png`、`R/inspector-200-error.png`、`R/inspector-200-play.png` 的路径和指纹。已复核三张均为 200×500。供 `task_6b1c049a` 独立视觉走查。

## 真实 MSCENE45 补验

远端主干仍为 `a5c6ed55e2e0370061abe449b7e53792ed3868dd`。相对上轮记录提交 `b9a74ae`，非文档变化只有四处粒子离屏入口。锁文件、SP 与平台示例的夹具和入口未变。已有通过项、失败复现及 SP-04 交接沿用原回执，双端仍使用 `task_3291335a` 指定候选。以下 `S=E/supplement-mscene45`。

1. 将 `assets/canvas-focus-navigation` 复制到 `S/writer-input`，以 `R/cooked-rev1` 内同一缺字段旧 RON 替换隔离副本的 `scenes/LegacyWake.mscene.ron`。从隔离目录运行 `G:/work/github/MEgine/tmp/shared-release-candidates/abeccee/me-editor.exe --nographics --verify-canvas-focus S/writer-output`。旧 Editor（SHA-256 `fd571744e54df668f24434a1ac9be9dea2ebba768b88ce866381a33a6ad08e5e`）产出 `LegacyWake-roundtrip.mscene.bin` 并通过档案回读断言，其后替换场景引发原焦点用例断言，进程退出 101（`S/legacy45-writer.log`）。档案实测魔数 `MSCENE45`，SHA-256 `f100cb949bd0c8c2d194b33ac5d257681acddc9e22ab0bcfe277e2952902d160`。
2. 复制 `O/input-cooked-rev1` 到 `S/cook-input`，在 Cook 前以旧写入器档案替换 `Legacy.mscene.bin`。执行 `crew-build -- B/me-cli.exe build S/cook-input --target windows --out S/package`，退出 0。包内 Legacy 与旧写入器产物哈希一致。执行 `B/me-player.exe --nographics --project S/package --script-execution-priority-report S/player45`，退出 0。
3. 从 `S/package` 运行 `B/me-editor.exe --nographics --mscene assets/script-execution-priority/scenes/Legacy.mscene.bin`，退出 0。项目启动入口 `B/me-editor.exe --nographics --project S/package --scene assets/script-execution-priority/scenes/Legacy.mscene.bin --hub-result S/editor45-startup.json` 退出 1，返回 `UnsupportedSceneForTarget`。现有 Editor SP 探针在 `headless_script_execution_priority.rs:33` 把 Legacy 二进制映射为旧 RON，现有逐回调报告基线的输入因此仍是 RON。
4. `SP_QA_45=S python -B S/audit45.py` 退出 0。Player 含 72 个检查点、696 条回调，逐字段等于 Editor 对应记录。仅取实际运行 MSCENE45 的两轮，6 个检查点、58 条回调均一致。 `S/comparison45.json` SHA-256 `c59a9efeca1ada37fc97bb0892aab00cb0062e58a50846b1654241c220bc0e7c`。 `S/player45/player.jsonl` SHA-256 `0bf65bbcfaab9f983d65da96f4a3d73a1481b2609a7265708a17f2df8661e60e`。 `S/package/build-manifest.ron` SHA-256 `ac2f70e3a56a3908eacf38b2d0d53e9bfcd1a46ee8c1f24394f976fe15a7a278`。
