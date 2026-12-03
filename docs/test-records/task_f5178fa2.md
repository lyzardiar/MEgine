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
