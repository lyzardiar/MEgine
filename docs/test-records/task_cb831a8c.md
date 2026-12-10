# task_cb831a8c · 2D 相对关节与粒子环形缓冲共享 Release 验收

## 集成范围

- 本单独立记录 `docs/test-records/task_cb831a8c.md`。验收源码为主干 `a5bea29fff5486ce564e518b7f486231d0fd7975`，Git 树 `7bc538235268d97a35a776ee27b3425b6cca003f`，Cargo.lock SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- 四项前置 `adea179`、`8352b6d`、`458811d`、`d8d7e2c` 均为 `94ebec8` 祖先。`94ebec8..aaf6eef` 合入 Canvas 验收记录与 CT2 集成测试夹具。`aaf6eef..a5bea29` 增加 Canvas 运行时回放入口，快进发生在 Editor 作者测试与 Release 编译前。粒子模拟、归档、资产、锁文件和本单回放脚本保持同一输入。18 份既有清单的构建输入至少有一项不匹配。
- 覆盖规格 `docs/designs/relative-joint-2d.md` §5、`docs/designs/relative-joint-2d-ue.md` §6、`docs/designs/particle-ring-buffer-2d.md` §5、`docs/designs/particle-ring-buffer-2d-ue.md` §4、`docs/designs/particles-2d-script-emit.md` §5。

共享证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_cb831a8c/`。以下日志路径以此为基准。

## 定向检查

| 命令或入口 | 退出码 | 通过 | 失败 | 未执行 | 结果及证据 |
| --- | ---: | ---: | ---: | ---: | --- |
| `cargo test -q -p me-vfx --lib simulation::tests::ring_buffer::prb_` | 0 | 7 | 0 | 0 | PRB-01～08、10。PRB-08 的零步帧不消费请求，F1 按 Burst／Rate／Explicit 产生 ID 0／1／2，替换 `0→1、1→2`。`94ebec8/prb-vfx.log`。 |
| `crew-build -- pwsh -NoProfile -NonInteractive -File <证据目录>/run-extreme.ps1` | 0 | 1 | 0 | 0 | 内部执行 `cargo test -q --locked -p me-vfx --test prb_qa_extreme -- --nocapture`。16 次容量准入，实际出生 `2,5,6,8,12,14`，替换 `2→6、5→8、6→12、8→14`。末步存量 `12:1、14:1`。`fc5dba9/prb-extreme.log`。 |
| `cargo test -q -p me-scene --lib prb_` | 101 | 0 | 0 | 3 | 测试目标编译失败。首错 E0432，`crates/me-scene/src/format/drag_drop_tests.rs:1` 导入 `super::upgrade_scene`，随后有四处 E0425。`crates/me-scene/src/format.rs:112` 在 `d5f817a` 改用带诊断的升级入口。`94ebec8/prb-archive.log`。 |
| `crew-build -- pwsh -NoProfile -NonInteractive -File <证据目录>/run-archive.ps1` | 0 | 3 | 0 | 0 | 以公开加载 API 执行原 PRB-09 与 PRB-UE-09 断言。缺字段 RON／Prefab、v69／v17 BIN、显式禁用五组均匹配 F0～F7。三模式往返、Prefab 覆盖展开、非法区间拒绝及修复通过。`aaf6eef/prb-archive-public.log` 及 `aaf6eef/prb_qa_archive.rs`。 |
| `cargo test -q -p me-editor particle_ring_buffer_` | 0 | 3 | 0 | 0 | 360／200 px 布局与键盘、循环区间事务与 Undo／Redo、Scene 预览与工具栏恢复。`94ebec8/prb-author.log`。 |
| `python scripts/verify-particles-2d-script-emit.py --self-test` | 0 | 1 | 0 | 0 | 20 个 PCG 真值匹配，7 组变异回执均被拒绝。`fc5dba9/pse-oracle.log`。 |
| `python scripts/verify-relative-joint-2d.py --stage-only --out tmp/docs-artifacts/task_cb831a8c/94ebec8/rj-fixture-smoke` | 0 | 1 | 0 | 0 | 成功校验并布置冻结 RON 和 MSCENE69 夹具。此行产物在本任务工作树的 `tmp/` 下。 |

`crates/me-scene/tests/fixtures/particle-ring-buffer-v69.bin` SHA-256 为 `2aae1a44d5ea98541e90a1b39d446bb9080291238fc185cff77b4a1b7cda5fcf`，与任务 `task_4d014f2d` 回执一致。

## 冻结候选

`crew-build -- pwsh -NoProfile -NonInteractive -File <证据目录>/freeze-release.ps1` 内调用 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`。受管队列使用共享 `target/`，Windows MSVC x64，Release 默认特性。Cargo 退出 0，耗时 13 分 17 秒。

候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/`。复核工作树提交、Git 树、锁文件及三个文件的 SHA-256 均与清单一致。

| 文件 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `01e2e0860f45b170751340e6f7c003b5aaeef7fbaa0a21c424858bcc2512adb0` |
| `me-player.exe` | `b4ab8577b91c117bfaa30cbec1fc0cfff92207f2c8d5d0d0aaefe58eba2cb564` |
| `me-cli.exe` | `b189533e44d4994007c33a4ae97e48e8b6ecae8cf5064d241f86a451f92f1729` |
| `candidate.json` | `b294d5ef0be8c529e08256fa9e14b2561321d6807d7bee1c79ac2dff74bb317a` |
| `a5bea29/release.log` | `134138a6f8fafdb209d419daa537242056951224b794c8fb398cbaca286011cc` |

## 最新主干候选 `2746eca`

远端 `rewrite/v2` 指向 `2746ecaffd53a66f3393b556f2eac771065cee79`。Git 树为 `57ca8d539875fcb12566946fdda63dbdeb4188ec`，锁文件 SHA-256 与上节一致。当前分支验收输入与主干一致，分支差异为 QA 分片记录。使用 Windows MSVC x64 Release 默认特性。

复用 `tmp/shared-release-candidates/2746eca/candidate.json` 的 Editor 和 Player。原清单 SHA-256 为 `3cc5da236d66529427cfd0d86970c68e35d71bc18d154b4c5af9b9c3c626dde0`。使用共享 `target/` 仅补建生产 Cook 所需的 CLI。命令为 `cargo build --release --locked --offline -p me-cli --bin me-cli --message-format=short`，经受管队列执行，退出 0，编译耗时 3 分 51 秒。日志 `2746eca/cli-release.log` 的 SHA-256 为 `a9a61e41a48dc456f1d38e3442e79dd6b26048cab0a88c89558f1c35b76668ca`。

三件候选位于 `G:/work/github/MEgine/tmp/shared-release-candidates/2746eca/task_cb831a8c/`。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `86b75e28d8b5b0d82f1bb840807cb15a87b2de85a0b1497bb6e208ab11efff57` |
| `me-editor.exe` | `a003c09a82cd90abd2565e6d7ea8d72d80a3ed5d489c9ad3667acc84359cc677` |
| `me-player.exe` | `d508e45c92c9c69ce0e5fe0e310287d324c49a5fd02087ca45f667cdc138b900` |
| `me-cli.exe` | `32887ec2ec6ee7dbf8e13656b0776e27c771033dbe58d7dd7e4b25e980d1f111` |

本节的受管编译及测试日志仍以共享证据目录为基准。候选回放及抓帧位于本任务工作树的 `tmp/docs-artifacts/task_cb831a8c/2746eca/`。PSE 双端逐步回执位于同工作树的 `tmp/docs-artifacts/particles-2d-script-emit-zozxdh6a/`。

### 已判定的生产入口与离屏走查

| 命令或入口 | 退出码 | 实际结果 |
| --- | ---: | --- |
| `python scripts/verify-particles-2d-script-emit.py --editor <候选>/me-editor.exe --player <候选>/me-player.exe` | 0 | 两端各退出 0。PSE-02、PSE-05 Fixed、PSE-05 RandomOnPlay 三组对账均通过。覆盖零步帧、物理事件入队、多固定子步、发射器重启及全局重进。`verdict.json` SHA-256 为 `13b89493a1792ae4f21685200a568bd46dea63ce20fce9c6cdf05d176e3984bb`。 |
| `me-editor.exe --nographics --verify-relative-joint-2d <结果.json> --relative-joint-project <夹具>` | 0 | 原始轨迹 25 条、104 个采样。独立真值检查通过 24 条、失败 1 条。`rj/editor.json`、`rj/editor-truth.json`。 |
| `me-editor.exe --nographics --verify-relative-joint-2d-ui <结果.json> --relative-joint-project <夹具>` | -1073741571 | 主线程栈溢出，Windows 异常 `0xC00000FD`。RJ-UE-01～07 两档共 14 项未执行到断言。`rj/editor-ui.log`。 |
| `me-editor.exe --nographics --capture-editor` | 0 | 两张离屏帧可供走查。`rj-inspector-selected.png` 显示 Relative Joint 2D、Connected Body 与 Connect To World，SHA-256 `2e718a62f3a71be7cbc50d8dd503db59ce626b38dad30b2cd20c659d9c55cd3c`。`prb-inspector.png` 显示 Loop Until Replaced、Start 0.25 和 End 0.75，SHA-256 `49f5e84dfb16fe52e2e2a7c8cc21e342c1c1de66566c3435f289f3fb02afdaec`。静态抓帧与双宽交互分开计数。 |

RJ-06-disabled 在 F1 首次偏离真值。A 位置为 `[-0.04509246349334717, 0.0]`，预期为 `[0.0, 0.0]`。F1、F2 关节冲量均为零，每步有两处实体接触。同源 Canvas 特性候选的单变量对照将夹具 B 碰撞体设为传感器，原失败轨迹的 5 个检查点全部通过。原夹具失败保留，修复入口为 `scripts/relative_joint_2d_fixture.py` 的 RJ-06-disabled 配置。对照证据位于本工作树 `tmp/docs-artifacts/task_cb831a8c/2746eca-feature-pilot/rj-sensor-control/`。

### 主干定向测试

| 命令 | 退出码 | 通过／失败／未执行 | 覆盖及日志 |
| --- | ---: | ---: | --- |
| `cargo test -q --locked -p me-vfx --lib simulation::tests::ring_buffer::prb_` | 0 | 7／0／0 | PRB-01～08、10。`2746eca/prb-vfx.log`。 |
| `cargo test -q --locked -p me-vfx --test prb_qa_extreme -- --nocapture` | 0 | 1／0／0 | 极端变换下 16 个请求进入容量准入，出生 ID 为 `2,5,6,8,12,14`。替换 `2→6、5→8、6→12、8→14`，终态 `12:1、14:1`。`2746eca/prb-extreme.log`。 |
| `cargo test -q --locked -p me-scene --lib prb_` | 0 | 3／0／0 | PRB-09 旧档 F0～F7、三模式 RON 与 BIN 往返、Prefab 展开、无效区间可修复且 Cook 拒绝未修值。`2746eca/prb-archive.log`。 |
| `cargo test -q --locked -p me-editor particle_ring_buffer_` | 0 | 3／0／0 | 360／200 px 布局与键盘、区间校验、修复与 Undo／Redo、独立预览在 Play／Pause／Step／Stop 后恢复。`2746eca/prb-author.log`。 |
| `cargo test -q --locked -p me-vfx --lib pse_` | 0 | 8／0／0 | PSE-01、03～06、08～10。覆盖无请求基线、容量丢弃、父级失活、组件重挂、销毁、重启和队列上限。`2746eca/pse-vfx.log`。 |
| `cargo test -q --locked -p me-script --lib pse` | 0 | 4／0／0 | Native QuickJS 回调提交顺序、PSE-07 GPU 路由替身与 CPU 提交、PSE-10 回调异常与热重载回滚。`2746eca/pse-native.log`。 |
| `cargo test -q --locked -p me-physics --lib world2d::relative_joint::tests::` | 0 | 15／0／0 | 相对关节固定步求解。`2746eca/rj-physics.log`。 |
| `cargo test -q --locked -p me-scene --test relative_joint_archive` | 0 | 3／0／0 | 相对关节原始归档、默认字段、Prefab 与 Variant。`2746eca/rj-archive.log`。 |
| `cargo test -q --locked -p me-editor relative_joint_ -- --nocapture` | 0 | 4／0／0 | 作者入口和旧 RON Inspector 归一提示。单异常仅提示 Max Force，多异常仅列实际变化的四项，有效值 3 且无提示。`2746eca/rj-editor.log`。 |
| `cargo test -q --locked -p me-scene --lib particle_frozen_v17_and_v18_keep_their_original_layouts` | 0 | 1／0／0 | v17／v18 冻结文件的原字段及 Disabled 默认值。`2746eca/prb-frozen-v17-v18.log`。 |
| `cargo test -q --locked -p me-scene --test rj_qa_binary_diagnostics` | 0 | 1／0／0 | 通过公开加载 API 读取 MSCENE72。仅将有效夹具的 Max Force 字节改为 `-3.0`，装载归一到 0，只列 Max Force，输入字节保持一致。有效 BIN 无提示。关联 RJ-08 的原始 MSCENE69 加载与迁移另由归档和生产回放覆盖。重跑日志 `2746eca/retry/rj-binary-diagnostics.log`，源探针同目录。 |
| `cargo build --locked --offline -p me-script --example pse_qa_web --target wasm32-unknown-unknown --message-format=short`、`wasm-bindgen --target nodejs`、Node 回放 | 0／0／0 | 两组真实 Web WASM 脚本回调通过。第一组验证 0、五个非法数值、字符串、GPU 替身，CPU 容量 2 请求 3 得 ID 0、1 并丢弃 1。第二组的异常回调零提交，另一回调随后仍从 ID 0 出生。日志 `2746eca/retry/pse-web-{build,bindgen,replay}.log`。热重载的事务回滚以 Native QuickJS 用例覆盖。 |

首轮临时 BIN 探针引用了私有函数，编译退出 101。首轮 Web 探针在启动回调抛错，Web Player 会话按启动故障返回，Node 退出 1。重跑以公开加载 API 生成 BIN，在正常 Update 回调验证 Web 事务，并由独立脚本提交后续合法请求。原始日志留在 `2746eca/`，重跑由 `crew-build -- pwsh -NoProfile -NonInteractive -File <证据>/2746eca/retry-probes.ps1` 执行。

冻结 Editor 使用 `--nographics --capture-editor <输出> --mscene <BIN> --select Host --width 1600 --height 960 --inspector-scroll 135` 核对两份 BIN，均退出 0。异常 BIN 的 Inspector 提示只列 Max Force，有效 BIN 无提示。两份 BIN、捕获日志与 OCR 位于 `2746eca/rj-binary-diagnostics/`。异常 BIN SHA-256 `9339930eab13b4f6d88219234e9d5c112a413d1aa18a35a96da6eb1705ba914e`，有效 BIN SHA-256 `51f78a78182a4bf676e64bcb94e353d155fede30d0e366966a43288dbfce2449`。

共享目录 `2746eca/replay/` 保留两张业务状态帧、PSE 双端原始逐步 JSON 与判定，以及生产 Cook 验证辅助脚本。子项历史分片为 `docs/test-records/subtask_5bbf36a3.md`、`docs/test-records/subtask_4e9f4aa3.md`、`docs/test-records/subtask_60f93be6.md`。

### 生产 Cook 与隔离回放

令 `<候选>` 为上节三件候选目录，`<证据>` 为共享证据目录。在仓库根执行以下命令，使用新输出目录重放。两条命令的 Cook 均调用 `crew-build -- <候选>/me-cli.exe build <源项目> --target windows --out <隔离包>`。

```powershell
python <证据>/2746eca/replay/verify-candidate-followup.py joints <候选> tmp/docs-artifacts/task_cb831a8c/replay-rj
python <证据>/2746eca/replay/verify-candidate-followup.py particles <候选> tmp/docs-artifacts/task_cb831a8c/replay-prb --witness G:/work/github/MEgine/tmp/docs-artifacts/task_4e9f4aa3/project
```

| 模块 | 命令退出码 | 实测与证据 |
| --- | --- | --- |
| 相对关节 | Cook 0，Player 0，移除 BIN 后 1，真值总判定 1 | 包内 Player 指纹与候选一致，25 条轨迹、104 个采样全部通过双端对账。两端分别为独立真值 24 通过、1 失败，均为 RJ-06-disabled，未执行 0。包内保留同名 RON，移除启动 BIN 后明确报缺少 `RJ-01.mscene.bin`，无回放报告。 `2746eca/replay/rj/supplement.json` SHA-256 `60219ff125a500b19624959f617dba14e43a03e9f0efa4ab55c4e38cb05f34c7`。 |
| 粒子环形缓冲 | Cook 0，源 Player 0，隔离 Player 0，移除 BIN 后 1，总判定 0 | 包内 Player 指纹与候选一致。包中去除源 RON 后，50 个 ID／年龄采样与源场景一致，32 个规格检查点全部通过。对三种模式逐步检查，用两组拆步发射单独见证 F7 连续替换。原本的同一步替换全序由内核跟踪断言覆盖。缺启动 BIN 时返回 `StartupSceneMissing`。Cooked BIN SHA-256 `d990c57d27f8c9cd71e7e98d57969a926f566bc01bfe723936d1a02e8ae0765c`。 `2746eca/replay/prb/verdict.json` SHA-256 `2d7ab1b6ea947ab29c24a87bdaccea6907091e68945ace4bcd5dbd82807769e6`。 |

隔离包实际路径为本任务工作树 `tmp/docs-artifacts/task_cb831a8c/2746eca/{rj,prb}/cooked/`。共享日志与回放 JSON 位于 `2746eca/replay/{rj,prb}/`，含命令和逐条退出码。

### 批次判定

PRB-01～10 和 PSE-01～10 按上述分层覆盖通过。PSE-07 按规格使用 GPU 路由替身并执行实际 CPU 提交。当前候选的生产 2D 粒子模拟入口为 CPU，真实 GPU Compute 和硬件回退未执行。

相对关节验收存在两项缺陷。修正 RJ-06-disabled 夹具的实体接触后重跑两端真值。修复 `--verify-relative-joint-2d-ui` 主线程栈溢出后重跑两个宽度的 14 项交互。旧档归一与已完成的隔离包对账有独立通过证据。

交付时复核远端已前进至 `18e394edb643fb111784473a347aadf606733dc0`。增量 `0ec67d1` 只修改 Canvas 布局无头入口 `crates/me-editor/src/headless_canvas_layout_flush.rs` 与其测试记录。该修复使用独立线程为 Canvas 回放增加栈空间，关节回放入口没有相应改动。本单实测仍归属 `2746eca`。与新主干的 Git 合入预检通过。

## 返工复验 · `d71eb17`

**RJ-06-disabled 双端独立真值通过，RJ-UE-01～07 两档全部通过。** 固定候选为开工时的主干 `d71eb17d7ca71e762818ac0d84e91c5239b16b0f`，包含修复 `5e14d20eee3753873adfbf25f74f7058e485d859`。核对 `scripts/relative_joint_2d_fixture.py` 的传感器夹具和 `crates/me-editor/src/headless_relative_joint_2d/ui.rs` 的无头回放。工作树构建提交为 `66e7b9979130687081eeeb44488f4b9b0db0cfb3`，与固定主干的差异均在 `docs/test-records/`。构建期间主干前进至 `a72559f`，该 Canvas 探针增量未纳入本次固定候选。

共享目录没有匹配候选。使用共享 `target/` 执行一次受管增量构建，Cargo 退出 `0`，耗时 11 分 36 秒。目标为 `x86_64-pc-windows-msvc`，Release 默认特性。Git 源树为 `d0e13c65b9930e1251a1edf02da44cf56d2ad913`，`Cargo.lock` 的 SHA-256 为 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。

冻结目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/d71eb17/`。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `b417e314a912df5032524f247f6ac4de54348aadf701e8a3cf1990380204a8f8` |
| `me-editor.exe` | `f1f599ebd4ca2f8ea05a2b0147e5bdbfe815c60492d5bb02b575b25397da8695` |
| `me-player.exe` | `65a69efc2cecc01af0932a218b599126638c287caf9b3b1209f2c9efb08318bf` |
| `me-cli.exe` | `8bcb8525b4499d12eb4975727d761bfa3ecde23a38c0ee26dfd50bff5c8c5903` |

证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_cb831a8c/`。下列命令在任务工作树根目录执行。复跑应使用新的输出位置。冻结脚本内调用 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`。

```powershell
$evidence = 'G:/work/github/MEgine/tmp/docs-artifacts/task_cb831a8c'
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/d71eb17'
$scripts = "$evidence/d71eb17"
$out = $scripts # 复跑时将 $out 指向新的证据目录。
$uiOracle = 'G:/work/github/MEgine/tmp/docs-artifacts/task_f98b5a2f/validate-ui.py'
crew-build -- pwsh -NoProfile -NonInteractive -File "$scripts/freeze-release.ps1"
python -B "$scripts/stage-fixture.py" "$out/rj"
python -B "$evidence/2746eca/replay/verify-candidate-followup.py" joints $candidate "$out/rj"
python -B "$scripts/verify-ui.py" $candidate "$out/rj/author" "$out/ui" $uiOracle
```

| 步骤 | 退出码 | 实测 |
| --- | ---: | --- |
| 构建及冻结 | 0 | `d71eb17/release.log`、`release.exit`。构建日志 SHA-256 `1e396ddcbb78bb62f1a59a147e31691d029c7cfb158cdab656bc0470ee6b1423`。 |
| 布置夹具 | 0 | 校验两份 RJ-08 原档的指纹，`d71eb17/stage.log`。 |
| Editor 作者 RON 固定步 | 0 | 独立真值 25 通过、0 失败、0 未执行，共 104 个采样。`d71eb17/rj/editor.json`。 |
| 生产 Cook 与隔离 Player 固定步 | 0／0 | Cook 采用 `crew-build -- <冻结 CLI> build <作者项目> --target windows --out <隔离包>`。包内 Player SHA-256 与冻结文件一致。隔离 Player 独立真值 25 通过、0 失败、0 未执行，共 104 个采样。逐场景核对已加载 BIN 指纹。`d71eb17/rj/cooked/`、`player.json`。 |
| 双端对账及启动 BIN 缺失对照 | 0／1（预期） | 25 条轨迹、104 对采样全部一致。移走 `RJ-01.mscene.bin` 后，Player 在同名 RON 仍在包内时退出 `1`，日志明确指出缺失 BIN，且未生成回放报告。随后恢复 BIN。`d71eb17/rj/commands.jsonl`、`missing-supplement.log`。 |
| Editor `--nographics --verify-relative-joint-2d-ui` 及独立校验 | 0／0 | 实测 360 px 和 200 px，RJ-UE-01～07 各 7 通过、0 失败、0 未执行。抽查 RJ-UE-01 中宽栏 X／Y 同行、窄栏分行。完整命令、报告和原帧见 `d71eb17/ui/`。 |

RJ-06-disabled 两端各通过 F0～F4 的 5 个真值检查点。F0～F2 绑定状态均为 `TargetBodyDisabled`，A 位置为 `(0, 0) m`，线冲量为 `(0, 0) N·s`，角冲量为 `0 N·m·s`。F3 恢复到 `Entity`，A 位置为 `(0.5, -0.5) m`。两端 5 个检查点的实心接触数均为 0。

| 复验证据（相对证据根目录） | SHA-256 |
| --- | --- |
| `d71eb17/rj/supplement.json` | `b8d7f8b3bf6de9a12a63858cb77c5d606dae2c22a6e48068327a90146ce6ddf7` |
| `d71eb17/rj/editor.json` | `3acfde69b133b38145445e8e4fac27ecc8f0a0c2922cbade30acafcf9076fbd5` |
| `d71eb17/rj/player.json` | `26eed89e6546735091f4ca2caaed285496a2f4927b1047e1e3c54f90808154e8` |
| `d71eb17/rj/cooked/assets/scenes/RJ-06-disabled.mscene.bin` | `3a15840600d9abf86409941a6f800eea647852c0d9622717910217b563d8f777` |
| `d71eb17/ui/editor-ui.json` | `6b50782050721c9996e1cf114b9a38cc3a349a5352bd90bced7e7ac15737293d` |

相对关节视觉走查可复用 `d71eb17` 的冻结 Editor 和 `d71eb17/ui/relative-joint-ui-frames/` 中的 14 组原帧。粒子环形缓冲视觉走查可使用同一冻结 Editor，并查阅 `2746eca/replay/prb-inspector.png`、`2746eca/replay/prb/verdict.json` 及原作者回放。PRB-01～10、PSE-01～10、旧 RON／BIN 数值归一提示和原关节回执保留在 `2746eca` 名下。此次返工复验重跑了关节固定步、生产 Cook 和双宽无头回放。
