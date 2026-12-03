# task_f5178fa2 · RigidBody2D 固定步显示插值候选验收

规格见 [RigidBody2D 固定步显示插值 §4–5](../designs/rigidbody-2d-interpolation.md)。本单只维护验证记录。被测源码为集成提交 abeccee25392194bdbf9bdd0b12f3f842fc64dca，已包含 task_7a690698。夹具源为 assets/rigidbody-2d-interpolation/，取证入口位于 crates/me-editor/src/headless_rigidbody_2d_interpolation.rs、crates/me-player/src/rigidbody_2d_interpolation_report.rs 与 crates/me-scene/src/rigidbody_2d_interpolation_probe.rs。

## Windows x64 Release 候选

复用同提交的受管双端构建，共享 target 保留增量缓存。构建命令退出 0，双端 --engine-info 分别退出 0。

~~~powershell
cargo build --locked --offline --release -p me-editor -p me-player --message-format=json-render-diagnostics
cargo build --locked --offline --release -p me-cli --bin me-cli --message-format=short
~~~

共享的 candidate.json 位于主工作区 tmp/shared-release-candidates/abeccee/，该文件 SHA-256 为 f67978624e7559b84e9ead47515545ae198f12a0e5f00471fc84d36c0399f8e3。

| 文件 | SHA-256 |
| --- | --- |
| Cargo.lock | f1fb6359d1d5cb4cdab41ee90ee44503d601c63fbef9291640d0a1a03de49801 |
| me-editor.exe | fd571744e54df668f24434a1ac9be9dea2ebba768b88ce866381a33a6ad08e5e |
| me-player.exe | 7971503d3b549b4270f0bdc16048324b32cd6a1ad6218ff7cf64f63a0fc5ab11 |
| assets/rigidbody-2d-interpolation/assets/scenes/Main.mscene.ron | 5618ef594cd941792a372eee21807608308b1e39e86308b97c7a50f0d28d4c2f |

下文的证明目录为主工作区 tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-abeccee/。source-inventory.json 记录夹具原始五文件，均与隔离输入的 SHA-256 相同。Cook 工具构建退出 0，日志为 cook-tool-build.log。

## 已实测

| 范围 | 实际结果 | 证明目录内文件 |
| --- | --- | --- |
| RI-01～06 Editor | 入口退出 0。26 组运行、124 帧、98 个固定步、68 条事件。精确半圈为 −90°；2.5H 抖动补两步，α=0.5；10.5H 超限截为八步，α=0；2.5H 阻尼显示中心为 (4.75, −1.125)。 | ri-editor-command.json、editor/trace.json、editor/editor-game-{None,Interpolate}-1.5H.png |
| RI-07 Editor | 会话报告 passed=true。 | editor/editor-ri07.json、editor/editor-game-ri07-step.png |
| RI-08 Editor | 作者态报告退出 0，10 个检查点。抽检 880×640 离屏弹层，可见 None 选中勾和 Interpolate 键盘高亮。 | editor/ri-08-authoring.json、editor/ri-08-*.png、editor/ri-08-project/assets/RI08.mscene.ron |
| 既有 2D 物理 | Editor 验证退出 0，Player 第 0／36／90 帧离屏抓取各退出 0。 | physics-commands.json、physics-editor/、physics-player-{0,36,90}.png |
| 既有跟随相机 | 固定候选驱动退出 0，35 条检查，0 条失败。 | camera-regression.exit、camera-regression/summary.json |

~~~powershell
& $editor --nographics --project "$proof/source" --verify-rigidbody-2d-interpolation "$proof/editor"
& $editor --nographics --verify-physics-2d "$proof/physics-editor"
python -B scripts/verify-camera-follow-2d.py --candidate . --editor $editor --player $player --run-id task_f5178fa2-abeccee
~~~

## Cook 与双端逐项核验

单次 Cook 退出 0。fixture.json SHA-256 为 3e573593dea336df7c6554d020e33d0196e419e4e92730314ed2776e4c246396，记录 7 个输入文件、13 个输出文件、Cook 工具指纹和命令。主场景头为 MSCENE45。发布包 Player 的 SHA-256 与冻结 EXE 一致。共享候选清单由构建发起单补齐构建配置后重新核验，源码、锁文件、目标和双端 EXE 指纹均一致。

| Cook 产物 | SHA-256 |
| --- | --- |
| cooked/assets/scenes/Main.mscene.bin | 0e748368ef4086f1ac973fd2787ebd4903f949e6905beb06f2ae50a7f317ba9f |
| cooked/assets/scenes/RI08.mscene.bin | c7eef1f26c1ca3abb5748f36575d5d5e4e7095d11922b2c210480079676f4961 |

| 用例 | 双端实测 |
| --- | --- |
| RI-01 | 32／64／128 Hz 的两模式轨迹通过；1.5H 的 α 为 0.5，Interpolate 显示 XY 为 (1, 0.5)，Rapier XY 为 (2, 1)。 |
| RI-02 | 抖动 2.5H 补两步；10.5H 受八步上限截断，α 清零。 |
| RI-03 | 比对 98 个固定步及 68 条事件，含实体接触、触发和同帧缓冲；1.5H 从显示列发射未命中，权威射线 toi=1.75。 |
| RI-04 | S3 瞬移后显示与权威同为 (40, 20, 90°)，目的地 toi=1.75，旧位置未命中。常规运动学目标与显式重置分支均通过。 |
| RI-05 | 睡眠、唤醒与射线实测通过。 |
| RI-06 | 层级、独立运动学子节点、镜像仿射、阻尼和像素边界对账通过。两种模式各一对 320×180 同帧的双端 PNG，像素差均为 0。 |
| RI-07 | Editor 暂停／单步／恢复／Stop 和 Player 重载均通过。 |
| RI-08 | Editor 作者态 10 个检查点通过；Player Cook 保存件的 F0 离屏加载退出 0。旧二进制字段默认值和完整归档等值留给子 QA 定向复核。 |

Player 探针、保存件抓帧、轨迹对账和同帧像素检查均退出 0，详见 rigidbody-commands.json。Editor／Player 的 trace.json SHA-256 分别为 5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4 和 6595cc014be62686d7b96298e4926cb6a7c49779aa78af2c44ae8ae6b40d5135。RI-06 图像对账见 ri-06-frames.json；RI-08 Player 离屏图见 player/ri-08-authored-archive-f0.png。

~~~powershell
crew-build -- "$proof/me-cli.exe" build "$proof/source" --target windows --out "$proof/cooked"
& $player --nographics --project "$proof/cooked" --rigidbody-2d-interpolation-report "$proof/player"
& $player --project "$proof/cooked" --scene assets/scenes/RI08.mscene.bin --frames 0 --width 640 --height 360 --headless-capture "$proof/player/ri-08-authored-archive-f0.png"
python -B "$proof/compare-traces.py" $proof
python -B "$proof/compare-frames.py" $proof
~~~

## 签收前复核

首轮无头回放、Cook 与既有原生回归无失败。独立 QA 复核和定向 Rust 跨包测试待回执。复核沿用冻结候选和单次 Cook 工件。风险集中在旧档的完整字段保持和每项规格与取证断言的对应关系。

## 返工复验 · Windows x64 Release 7c1ab50

规格 §4–5。执行宿主恢复后，比对 `git ls-remote origin refs/heads/rewrite/v2`、本地主干与集成分支。构建时远端主干刚由 `4bb9aa8f19f8f8664614f77855d14965efb85cf4` 更新至 `fff4dcbf4d6e621c54eaeca7e8b457111eb9f5b0`，二者均为候选祖先。集成提交 `7c1ab50aa7845833edd78a054cb095927a82b131`、源码 tree `6844ada77f3638fec37f828c9d6c42d46cbd311e`。任务分支相对该主干仅增加 QA 分片。旧共享候选 `8da7653`、`abeccee` 与当前候选的源码不同，未复用旧二进制作本轮判定。使用主工作区共享 `target/`，执行一次受管 Release 构建，未改业务源码和夹具。

~~~powershell
cargo build --release --locked --offline --message-format=json-render-diagnostics -p me-editor -p me-player -p me-cli --bins
~~~

构建和双端 `--engine-info` 退出均为 `0`。配置为 Windows MSVC x86_64、Release、thin LTO、16 codegen units，清单含实际 Rust/Cargo、环境、构建日志与冻结路径。以下路径以主工作区 `G:/work/github/MEgine/` 为根。P 为 `tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-7c1ab50/`。

| 文件 | SHA-256 |
| --- | --- |
| `Cargo.lock` | `f1fb6359d1d5cb4cdab41ee90ee44503d601c63fbef9291640d0a1a03de49801` |
| `tmp/shared-release-candidates/7c1ab50/candidate.json` | `178d29d5e6d023e2590f2ff6ef3213ff233bf3c7f8fbf856cab91e6716cb24c9` |
| 同目录 `me-editor.exe` | `228de1d3e1010b094cf61cd50d2a956046d357957075521ccd958f1151012a7a` |
| 同目录 `me-player.exe` | `f7ef896df0f05b163a3ade42a8f1e3b966653dd708f43423b6842acf9ce507ec` |
| 同目录 `me-cli.exe` | `cda9a75328e37b08dc510a98de994bc223d87612abac1c79cc8518548184822f` |
| P `source/assets/scenes/Main.mscene.ron` | `5618ef594cd941792a372eee21807608308b1e39e86308b97c7a50f0d28d4c2f` |
| P `fixture.json` | `00d8e718ed385e2fb94e187c3decbd0cbba9d622b9028dd407e98745bc4478c8` |
| P `cooked/assets/scenes/Main.mscene.bin` | `268a72598b6319c1beda29e81a4a9ccfd216f4455a193581a38ad8e5fa71074c` |
| P `cooked/assets/scenes/RI08.mscene.bin` | `ca51df6384064d09f11128b2cc9eebe7846a06bf05f9c79784f18df733c1dcb7` |
| P `editor/trace.json` | `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4` |
| P `player/trace.json` | `6595cc014be62686d7b96298e4926cb6a7c49779aa78af2c44ae8ae6b40d5135` |
| P `camera-regression/summary.json` | `3ec49a91f9a6da1e51f24bfee0eebd4f603e039fef28c54193043b003b0df4bf` |

从 `assets/rigidbody-2d-interpolation/` 隔离复制夹具，由 Editor 生成 RI-08 保存件，再同时 Cook 两场景。Cook 退出 `0`，两场景实际归档头为 `MSCENE47`。清单 8 个输入和 13 个输出的 SHA-256 全部复核相符，含 Editor 导入生成的一个输入缓存。Cook 包内 Player 与冻结 Player 的 SHA-256 一致。双端原生探针、轨迹比较和 Game 像素对账均退出 `0`。

| 用例 | 7c1ab50 结果 |
| --- | --- |
| RI-01 | 通过。32／64／128 Hz、两模式、零步和精确半圈 `−90°`。128 Hz 的 1.5H 显示坐标 `(1,0.5)`，Rapier `(2,1)`。 |
| RI-02 | 通过。2.5H 抖动补两步、α 为 0.5。10.5H 截为八步、α 清零。 |
| RI-03 | 通过。双端 26 组、124 帧，逐步对齐 98 个固定步、68 条事件。两模式及帧率对比含射线 `toi=1.75`、显示列未命中、实体接触和触发顺序及同帧缓冲。 |
| RI-04 | 通过。瞬移 S3 显示和权威均为 `(40,20,90°)`，目的地射线 `toi=1.75`，旧位未命中。普通运动学目标与显式重置均通过。 |
| RI-05 | 通过。睡眠／唤醒、位姿、射线和事件通过。 |
| RI-06 | 层级、镜像仿射、独立刚体及相机数值通过。1.5H 相机显示 `(4,-1.5)`，权威 `(5,-1)`；2.5H 阻尼显示 `(4.75,-1.125)`，权威 `(5.5,-0.75)`。两模式各一对 320×180 Game 同帧图，双端差异均为 0 像素。Scene 同帧碰撞线框图为签收缺口。 |
| RI-07 | 通过。Editor Pause／Step／Resume／Stop、再 Play、停启刚体和父链断点，Player 两模式重载通过。 |
| RI-08 | Editor 10 个检查点通过。抽检 `ri-08-02-keyboard-popup.png` 可见 None 选中勾、Interpolate 键盘高亮及焦点边框。Player 加载 Cook 保存件抓帧退出 `0`，日志 `draws=0`，此帧仅用于加载取证。归档字段和旧档轨迹见本节补充对账。 |
| 既有 2D 物理 | Editor 验证及 Player 的第 0／36／90 帧抓取均退出 `0`。 |
| 既有跟随相机 | 驱动退出 `0`，35 条检查、0 失败，58 次原生命令全部退出 `0`。 |

复现命令在 `7c1ab50` 的任务工作树根目录执行。以下为本轮使用的目录，重新生成时为 P 选用新的输出目录。命令、工作目录、日志与退出码见 P 下 `ri-commands.json`、`physics-commands.json`、`physics-player-retry.json`、`ri-08-player-archive-retry.json`、`camera-commands.json`。首轮给四条 Player 抓帧命令加了额外的 `--nographics`，触发 `--nographics requires --out DIR`，各退出 1。以独立的 `--headless-capture` 入口重跑四条命令，均退出 0。复跑复用同一 Cook 夹具。未重复运行双端探针或重新 Cook。

~~~powershell
$P = 'G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-7c1ab50'
$B = 'G:/work/github/MEgine/tmp/shared-release-candidates/7c1ab50'
& "$B/me-editor.exe" --nographics --project "$P/source" --verify-rigidbody-2d-interpolation "$P/editor"
crew-build -- "$B/me-cli.exe" build "$P/source" --target windows --out "$P/cooked"
& "$B/me-player.exe" --nographics --project "$P/cooked" --rigidbody-2d-interpolation-report "$P/player"
& "$B/me-player.exe" --project "$P/cooked" --scene assets/scenes/RI08.mscene.bin --frames 0 --width 640 --height 360 --headless-capture "$P/player/ri-08-authored-archive-f0.png"
& "$B/me-editor.exe" --nographics --verify-physics-2d "$P/physics-editor"
foreach ($frame in 0,36,90) {
    & "$B/me-player.exe" --project "$P/physics-editor/project" --scene assets/physics-2d-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames "$frame" --headless-capture "$P/physics-player-$frame.png"
}
python -B scripts/verify-camera-follow-2d.py --candidate . --editor "$B/me-editor.exe" --player "$B/me-player.exe" --run-id task_f5178fa2-7c1ab50
python -B "$P/compare-traces.py" $P
python -B "$P/compare-frames.py" $P
python -B "$P/check-receipts.py" $P
~~~

RI-06 的指定入口仅输出 `*-game-*-1.5H.png`，RI-07 另有单步 Game 图。重跑上述 Editor 探针后在输出目录执行 `Get-ChildItem "$P/editor" -Filter "*.png" -Name` 可复现缺口。待程序补同一场景、同一帧的 Scene 碰撞线框与 Game 成对抓帧，并提供 F0、2.5H 和瞬移关键帧证据。当前技术签收保留此项。

### 旧档、Cook 全字段与 Scene 线框输入补验

使用同一 Release 构建日志中记录的 `me-app`、`me-base`、`me-ecs`、`me-physics`、`me-render`、`me-scene` 库，通过 `& "$P/run-archive.ps1" $P` 编译并运行独立 QA 探针。命令、编译和运行退出码见 `archive-probe-commands.json`，SHA-256 `5361a140b7bcd0d9652da578b8d9810ce1e6b18bcd9e83409e95d640805cb518`。最终编译和运行均退出 `0`，`archive-probe.log` SHA-256 `52b0a09fce4635bf7ac7348560f48eaf4343a9966a9db323cce43bb6e03759c9`。探针首轮依赖检索退出 1，第二轮用默认链接配置退出 1，恢复与候选一致的缓存依赖路径和 thin LTO 后通过。两次试运行日志位于 P 下。

- RI-08 通过。冻结 `MSCENE44` 与缺字段 RON 解码结果相等，动态体均默认为 None，独立 Collider 仍无刚体。旧档按 32／64／128 Hz 分别对齐 3／5／7 帧，显示位姿每帧等于权威位姿。初始夹具与 Editor 保存件的完整解码对象仅目标枚举不同。Main 的 9 个实体、RI08 的 2 个实体及两场景的全部场景字段在 Cook 前后相等。
- RI-06 线框输入数值通过。复用 Scene 线框用的 `effective_collider_2d`，在 1.5H 检查半径 `0.25` 的碰撞圆心为权威 `(2,1)`，Game 显示为 `(1,0.5)`。本项是几何输入验证，仍须补 Scene 实际离屏图才能签收完整视觉项。
- 本次分片结论为交付实测，整批签收保留 RI-06 同帧 Scene 视觉缺口。业务源码和正式夹具未改动，原始报告及快照保存在 P。


---

# task_f5178fa2 · RigidBody2D 共享候选与跨包回归

## 候选与范围

集成源码 `cc7d8385937aa70a385b6f382617af89dfc5efb6`，包含 `5b33c9e`，源码与本地 `rewrite/v2` 在非文档文件上相同；`assets/rigidbody-2d-interpolation` 树 `c59cbe0aea49c8e32d5f0027d72ccdd9442625e3` 与 `7c1ab50` 相同。Windows x86_64 MSVC Release，`cargo build --release --locked --offline --message-format=json-render-diagnostics -p me-editor -p me-player -p me-cli --bins` 退出 0，日志 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-cc7d838/build.stderr.log`。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/cc7d838/candidate.json` SHA-256 `c2ac2555d83d8fd3690b51d89f898da11f32727be64f21efc744956f0379b59a`；Editor `c719568421c2915dba786d60252042bf3f341ee66a62eccd94a3e88d40fbf32e`，Player `4e4212d862d99201163f5546337b2b8df700c66f75e94f69852ec1fe044d493b`，CLI `62777563123589356ab895ac9554bc674b0c0d9ca5356e270868dff2a8b03b68`。

以下 `$p` 为 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-cc7d838`，`$c` 为上述候选目录。共享源夹具复制后加入 Editor 生成的 RI-08 场景；`crew-build -- $c/me-cli.exe build $p/source --target windows --out $p/cooked` 退出 0。Cook 内 Player SHA-256 与候选一致；主场景 BIN `dd98b90c8f743e1c032eb70bd66d4253be270d29cc54e8c04215ed3e3eb8b578`，RI08 BIN `ce6633f05256028ec21ae710d24df3b88c2c34091643cdbee9a571bfe26d0adf`；输入输出逐文件清单 `$p/fixture-inventory.json` SHA-256 `cd3e6c7974e3de9cc98b46697e58788135559c75854c5d49ed5357fda3a10a4e`。

## 实测

- `$c/me-editor.exe --nographics --project $p/source --verify-rigidbody-2d-interpolation $p/editor` 退出 0；RI-06 12 对 24 张图。`python G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py $p/editor` 退出 0；26 轨迹用例，帧 ID 和 BLAKE3 对齐，线框四象限最少各 10 像素。帧报告 SHA-256 `a40191fb730c65c2ef210422212f2130b6b63ae9d7f5f8a8a9b6006ffb845564`、轨迹 `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4`，均与前置报告一致。原图和审计日志在 `$p/editor`、`$p/audit-ri06.log`。
- `$c/me-player.exe --nographics --project $p/cooked --rigidbody-2d-interpolation-report $p/player-cooked` 退出 0；对账 `python G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-7c1ab50/compare-traces.py $p/cooked-compare` 退出 0，26 会话、124 帧、98 步、68 事件一致，覆盖 32/64/128 Hz、抖动和超限，RI-07 双端及 RI-08 10 个作者检查点通过。详见 `$p/compare-cooked.log`。
- `$c/me-editor.exe --nographics --verify-physics-2d $p/physics-editor` 退出 0；`$c/me-editor.exe --nographics --verify-camera-follow-2d tmp/docs-artifacts/testing-batches/camera-follow-2d/task_f5178fa2-cc7d838` 退出 0。相机首次使用 `$p/camera-editor` 退出 1，原因是输出路径不在工具指定目录，改正后通过。

## 未通过签收的范围及风险

`7c1ab50` 的 Cook、双端轨迹、RI-08、2D 物理和相机回执保留在 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-7c1ab50/`；夹具树一致、RI-06 报告与轨迹指纹一致支持复用对应历史证据，但期间 Player 入口和场景序列化源码有变化，不能据此声称全部新候选跨包物理和相机验证通过。新候选尚缺 Player 2D 物理及跟随相机跨包回放、Play 独立碰撞体与复合碰撞体独立回退线框的定向像素证据，需补验后交 `task_2f63ff5f`。本次未修改业务源码。

## f54cc054 候选补验（2026-12-03）

集成提交 `f54cc0548332e60a655454d6fa8494398160f088`，与本地 `rewrite/v2` (`7fa61fc965887c4889a10c49312cefe4d711eccb`) 非文档输入一致；与 `cc7d838` 存在源码及锁文件差异，未发现输入完全一致的共享候选。使用共享缓存执行 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player -p me-cli --bins`，退出 0，日志 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/build-f54cc054.log`。

候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/f54cc054/`：candidate.json SHA-256 `49ec76869182f75bd1fff57c29d47cf0f9d55891310f256af8582f3e64c29143`；Editor `982e29e0127c2bc4c16de643ec94779fd8e169faff8fe5e3f872aaccc9b6895a`；Player `3750ebaee65572011b49a984fe45e30b916c0cdf69df3e26d7eafad9993a649c`；CLI `faee1cd9c42ab4602c2c8d8352b9eb4fbc9674a4adaab24e60cefbc921cd6b7c`。以下 `$c` 指此目录，`$p` 指 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-f54cc054/`。夹具树 `c59cbe0aea49c8e32d5f0027d72ccdd9442625e3` 与 `7c1ab50` 一致，复制前轮含 RI-08 保存件的源项目并 Cook。

- `crew-build -- $c/me-cli.exe build $p/source --target windows --out $p/cooked` 退出 0；Main BIN SHA-256 `698a04a4002fe76e03443bb576523076c58aee23825019263bc1c52aec3b75bf`，RI08 BIN `6798ee67df79f49d6a41a95b729b0373ca0dc6e0ed57377de88005666abd5524`。
- `$c/me-editor.exe --nographics --project $p/source --verify-rigidbody-2d-interpolation $p/editor` 和 `$c/me-player.exe --nographics --project $p/cooked --rigidbody-2d-interpolation-report $p/player` 均退出 0。`crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-7c1ab50/compare-traces.py $p` 退出 0：26 会话、124 帧、98 步、68 事件；RI-07 双端通过，RI-08 作者态 10 检查点通过。Editor 与 Player trace SHA-256 分别为 `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4`、`6595cc014be62686d7b96298e4926cb6a7c49779aa78af2c44ae8ae6b40d5135`，与 `7c1ab50` 回执相同。
- `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py $p/editor` 退出 0：12 对、24 PNG，26 轨迹用例，四象限各至少 10 线框像素，帧报告 SHA-256 `a40191fb730c65c2ef210422212f2130b6b63ae9d7f5f8a8a9b6006ffb845564`，与已签收报告一致。原图 `$p/editor/`。
- `$c/me-player.exe --project $p/cooked --scene assets/scenes/RI08.mscene.bin --frames 0 --width 640 --height 360 --headless-capture $p/ri08.png` 退出 0，但 draws=0，只证明加载。旧档与 Cook 字段等值沿用上节证据，不能代称本轮重新审计。
- `$c/me-editor.exe --nographics --verify-physics-2d $p/physics-editor` 退出 0；Player 对源项目 F0、36、90 离屏抓帧均退出 0。`crew-build -- python -B scripts/verify-camera-follow-2d.py --candidate . --editor $c/me-editor.exe --player $c/me-player.exe --run-id task_f5178fa2-f54cc054` 退出 0，35 项、0 失败，58 条宿主命令均退出 0；报告位于本工作树 `tmp/docs-artifacts/testing-batches/camera-follow-2d/task_f5178fa2-f54cc054/summary.json`。
- `$c/me-editor.exe --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/task_f5178fa2-f54cc054 --composite-collider-scene-only` 退出 0，5 项通过。首次输出到 `$p/composite-scene` 因输出路径限制退出 1，改为指定目录后通过。该探针是 Edit 态（`crates/me-editor/src/headless_composite_collider_2d/scene.rs:198`），不能证明 Play 下复合独立回退线框像素。
- 物理项目首次 Cook 命令退出 0，但项目没有 meproject.ron，包内无场景；按 `assets/physics-2d-mvp/scenes/Main.mscene.bin` 加载的 F0、36、90 均退出 1（路径不存在）。已为临时项目补配置，重试结果另记。

缺口：Play 复合碰撞体独立回退线框缺定向像素验证；现有 Scene 探针为 Edit 态。RI-06 现有独立碰撞体线框图审计通过，但不覆盖复合回退。不能将整批标记为完整通过，需程序补 Play 定向探针后复验。未修改业务源码。

物理项目补上临时 `meproject.ron` 指向 `assets/physics-2d-mvp/scenes/Main.mscene.ron` 后，`crew-build -- $c/me-cli.exe build $p/physics-editor/project --target windows --out $p/physics-cooked-retry` 退出 0，场景 BIN 已生成。对该 Cook 包以 `$c/me-player.exe --project $p/physics-cooked-retry --scene assets/physics-2d-mvp/scenes/Main.mscene.bin --width 1280 --height 720 --frames <0|36|90> --headless-capture $p/physics-cooked-retry-<帧>.png` 三次均退出 0，但三次日志均为 `draws=0`；只能证明加载和运行到指定帧，未提供跨包物理事件或位姿真值，Player 2D 物理跨包完整回归仍缺，需补具备物理状态断言的探针。

## 2026-12-03 主干复核

当前集成提交 `467ade196d1cf1dfbbeca03d625cc395d65bb47d`，本地 `rewrite/v2` 为 `d83427a404f3c5793690cfb65ce265bafaf575e9`。`git diff --name-only f54cc054 HEAD -- Cargo.toml Cargo.lock crates assets .cargo` 无输出；全部非文档差异仅为三个 animator 验证脚本。夹具树 `c59cbe0aea49c8e32d5f0027d72ccdd9442625e3`，因此沿用上节相同 Release 构建输入、Cook 和回执，不再全量编译。实测 candidate.json、Editor、Player 的 SHA-256 与上节一致；双端 trace 文件 SHA-256 亦分别为 `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4` 和 `6595cc014be62686d7b96298e4926cb6a7c49779aa78af2c44ae8ae6b40d5135`。

本轮提交了 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-f54cc054/editor`，受管队列提示等待前置编译释放锁，本次未取得退出码；不计为新通过。上节已记录该命令先前退出 0 及 24 张原图审计结果。

仍不满足完整签收：Player 的普通 2D 物理 Cook 回放只有 `draws=0` 的退出 0 抓帧，无位姿、碰撞和触发真值断言；应补跨包状态探针。Play 下独立碰撞体及复合碰撞体独立回退线框仍缺针对状态的像素断言：`crates/me-editor/src/headless_composite_collider_2d/scene.rs:198` 的现有复合 Scene 探针明确排除 Play，`crates/me-editor/src/physics_2d/wireframe.rs:28` 存在 Play 分支，现有 Edit 态结果不能覆盖。请程序补充探针后定向复测，再交 task_2f63ff5f。既有 RI-06 图的审计通过不等同于这两项 Play 状态均通过。

## 2026-12-03 新候选复验进度

本次工作树 `8b58943d21a068f795b1687c24cbcaa1c0ae19bb`，本地 `rewrite/v2` 和 `origin/rewrite/v2` 均为 `57029e43e0c4cd0fd14abc9501f22777f5234936`（实际完整值以 `git rev-parse rewrite/v2` 为准）。共享候选 `7fa61fc` 与当前树相比，新增 Player 物理报告和 Editor Play 复合回退探针等 Rust 变更，不可作为新候选。夹具树仍为 `c59cbe0aea49c8e32d5f0027d72ccdd9442625e3`。

`cargo build --release --locked --offline --message-format=short -p me-editor -p me-player -p me-cli` 进入受管队列，约十分钟仍等待前置编译释放锁；本次中止等待，进程退出 1，日志 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/build-8b58943.log`。未生成或冻结新候选，不将队列等待记作构建失败或构建通过。

旧 Release 证据独立复审：`python -B G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-f54cc054/editor` 退出 0；12 对、24 张原图，26 条轨迹运行，每象限至少 10 个线框像素。报告 SHA-256 `a40191fb730c65c2ef210422212f2130b6b63ae9d7f5f8a8a9b6006ffb845564`，轨迹 SHA-256 `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4`。这些只证明旧候选 RI-06，不覆盖新候选新增探针。

仍需在队列可用时冻结同源 Release Editor／Player／CLI、记录指纹并重跑 RI-06、Player Cook 物理与跟随相机跨包回放、Play 独立与复合回退线框像素；然后交 `task_2f63ff5f`。复合回退入口：`me-editor --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/task_f5178fa2-new --composite-collider-play-scene-only`。Player 物理入口：`me-player --nographics --project <Cook目录> --physics-2d-mvp-report <报告JSON>`。RI-08 旧档和保存件跨包缺口仍按先前记录处理，不能判完整通过。

## 2026-12-03 集成候选再复核（1fb018dc）

- 当前集成提交 `1fb018dc624282211adac8efaeadd63c6cfcc402`，本地及远端 `rewrite/v2` 均为 `a4148ece3fd18ea07ae6779a36eb61e95a029707`；前置 `5b33c9e`、`6d6f177` 均为当前提交祖先。工作树最初干净。
- 检索 `G:/work/github/MEgine/tmp/shared-release-candidates/*/candidate.json`，没有候选在 `Cargo.toml`、`Cargo.lock`、`crates`、`assets`、`.cargo` 的输入与当前提交一致。`7fa61fc` 有锁文件、Editor Play 探针及 Player 物理探针等差异，不能用作当前候选。
- `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player -p me-cli` 在受管队列等待锁超过六分钟，未开始编译；停止等待后退出 1。没有新构建、候选指纹或新回放结果。复现需在队列释放后执行上述命令并冻结同源产物。
- `python -B G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-f54cc054/editor` 退出 0：12 对、24 张图，26 条轨迹，每象限最少 10 像素；报告 SHA-256 `a40191fb730c65c2ef210422212f2130b6b63ae9d7f5f8a8a9b6006ffb845564`，轨迹 SHA-256 `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4`。`git diff --name-only 7c1ab50 HEAD -- assets/rigidbody-2d-interpolation` 无差异。该审计仅证明旧候选，不证明新增探针。
- 未完成：新候选同源构建和 Cook，RI-06 新图与 Play 独立／复合回退线框像素、Player 2D 物理及相机跨包回放、RI-08 旧档及保存件完整真值。不能签收 RI-01～08 全通过，也不能交付视觉签收。已有 7c1ab50 Cook、轨迹和回归证据见上文；仅在核对相应源码和夹具差异后复用。
