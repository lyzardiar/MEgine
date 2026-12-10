# task_a7a77bce 表面效应器双端验收

候选：`71bcbdde3b31c468c9f19034010b547403ce791a`，Windows x64 Release。开工时 `origin/rewrite/v2` 为 `dff1be3d46c21e042c8cf94fb0b6a47567439b45`；候选与其有 3 个 Canvas EventTrigger 编辑器文件差异。交接中的 `G:/work/github/MEgine/tmp/shared-release-candidates/e3eab38/candidate.json` 不存在；候选的源码也与开工主干不同，因此未冒称复用。`CARGO_TARGET_DIR=G:/work/github/MEgine/target` 下执行 `crew-build -- cargo build --release -p me-editor -p me-player -p me-cli --message-format=short`，退出 0。冻结路径 `G:/work/github/MEgine/tmp/shared-release-candidates/71bcbdde/task_a7a77bce/`，清单 SHA-256 `529c5c5e0db42fced3b3c995e34d0120dee48433a7c00efbbe181ed974ba0757`。

- Editor SHA-256 `dfc0896e78b5dc45bd445567d28e9b55efecdd96556267c35a3030f61fa471ff`
- Player SHA-256 `3684308dbc53711a1ae1e58a42fcc4387ac1e7fbece2a0ee7de554a31cc4e1b1`
- CLI SHA-256 `03ce10e63f26f8d17b8e37ab3c2f3874fdb744f2a3e1fdc5afe3df42c4566ef6`

证据根目录 `tmp/docs-artifacts/task_a7a77bce/`，下列命令中的可执行文件均取冻结路径。

- 生产 Cook：`crew-build -- <me-cli.exe> build assets/physics-2d-surface-effector --target windows --out tmp/docs-artifacts/task_a7a77bce/cooked`，退出 0，见 `cook.log`；包内 Player SHA-256 与冻结 Player 一致。
- Editor：`<me-editor.exe> --nographics --verify-surface-effector-2d tmp/docs-artifacts/task_a7a77bce/editor.json --surface-effector-project assets/physics-2d-surface-effector`，退出 0。
- Player：`<me-player.exe> --nographics --verify-surface-effector-2d tmp/docs-artifacts/task_a7a77bce/player.json --surface-effector-project tmp/docs-artifacts/task_a7a77bce/cooked`，退出 0。
- `python scripts/verify-surface-effector-2d.py --editor tmp/docs-artifacts/task_a7a77bce/editor.json --player tmp/docs-artifacts/task_a7a77bce/player.json`，退出 0：SFE-01～07 两端各 26 个变体的独立真值及每固定步对比通过，见 `compare.log`。
- 原帧：`<me-editor.exe> --capture-editor tmp/docs-artifacts/task_a7a77bce/editor-platform.png --mscene assets/physics-2d-surface-effector/assets/scenes/Main.mscene.ron --select Platform`，退出 0；SHA-256 `676e1f2bf8be07a5fbf8a66b655e4572fdf29834320c380f25489bc11d94ff53`。另用临时 `positive.mscene.ron` 将速度改为 1.2 抓取 `editor-positive.png`，退出 0，SHA-256 `44f86ffedaa6ff2e7344d66cc9dbd0129494e6735baeed61a6797edb8e930db6`。两帧显示 Inspector；Scene 方向预览仍需补充有效状态核验。

待验证：SFE-08 当前候选 2D 物理定向跨包回归；SFE-09 本候选旧档与事务复验；SFE-10 Game／Player 同态 RGBA 差异和方向预览。上游 `docs/test-records/task_d11feff4.md` 有旧提交的归档和事务通过记录，不能视作本候选复验。定向 `cargo test -q -p me-physics surface_effector --message-format=short` 在共享队列等待，未进入测试，等待后主动中断，外层退出 1，日志 `physics-test.log`。

## 返工复验（当前工作树 e4b2ac9761968b75b262c96143c540a160b941b3）

重新核对冻结三程序指纹与清单一致。当前源码相对 `71bcbdde` 的 Cargo.toml、Cargo.lock 及全部 crates 只有 `crates/me-editor/src/headless_canvas_event_trigger_authoring.rs`、`inspector_canvas_controls/appearance.rs`、`inspector_event_trigger.rs` 三个 Canvas EventTrigger 文件有差异。以下 Cargo 测试针对当前工作树，并非冻结二进制内置测试；SFE-01～07 冻结候选双端结果见上文。没有重编 Release。

- SFE-08：`CARGO_TARGET_DIR=G:/work/github/MEgine/target cargo test -q -p me-physics surface_effector --message-format=short`，退出 0，11 通过、0 失败。包含 `sfe_08_platform_qualification_and_normalization`、`sfe_08_projection_and_zero_friction`、`sfe_08_curved_contact_uses_manifold_tangent`、`sfe_08_two_platforms_write_each_contact_in_either_creation_order`。日志 `tmp/docs-artifacts/task_a7a77bce/physics-rework.log`。
- SFE-09：`cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' --config 'profile.dev.package.me-anim.debug=1' test -q -p me-scene --lib surface_effector_archive --message-format=short`，同上 target，退出 0，4 通过、0 失败。覆盖真实旧 RON／BIN、旧档及 meta 保持、生产写入器往返、字段和子树事务；日志 `scene-rework.log`。生产 Cook 和冻结 Player 载入见上文。
- SFE-09／10 编辑器：上述三个 `--config` 参数下执行 `cargo test -q -p me-editor surface_effector_ --message-format=short`，同上 target，退出 0，3 通过、0 失败。覆盖作者事务、Play／Stop 恢复、预览几何和可见性（正负速度、零速、镜像、选中、开关、空掩码、缺件和单向叠加）；日志 `editor-rework.log`。这里是 UI 树断言，不是 RGBA 对账。
- Editor Game 对照：冻结 Editor 对 `positive-visual.mscene.ron` 添加临时相机和精灵，分别以 `--capture-editor <png> --mscene tmp/docs-artifacts/task_a7a77bce/positive-visual.mscene.ron --select Platform --game-tab` 和 `--select "Dynamic Target"` 抓帧，均退出 0。`game-visual-platform.png` 与 `game-visual-target.png` 的 `(286,70,1230,600)` 区域 RGBA 差异像素数 0、最大通道差 0。该方法通过更换选中实体间接切换预览，不证明原始场景中的 Scene overlay 开关，也未独立核实精灵实际绘制。较早 `game-platform.png`／`game-target.png` 使用无相机夹具，差异 0 不作为有效通过证据。
- Player 辅助对照：用冻结 CLI 对临时 `disabled-project` 执行 `crew-build -- <me-cli.exe> build tmp/docs-artifacts/task_a7a77bce/disabled-project --target windows --out tmp/docs-artifacts/task_a7a77bce/disabled-cooked`，退出 0；包内 Player SHA-256 与冻结程序一致。冻结 Player 分别对原 Cook 与禁用组件的 Cook 执行 `--headless-capture <png> --frames 0 --width 944 --height 530`，均退出 0，`player-frame.png`／`player-disabled.png` 的 RGBA 差异像素数 0。但两端均报告 `draws=0`，且更改的是组件 enabled 而不是 Scene overlay，故不能作为 SFE-10 Player 有可见场景的 overlay 同态对照通过证据。

**SFE-10 验收门禁未通过：** 尚缺可见场景、只切 Scene overlay 的 Editor Game／Player 同态 RGBA 基线和完整方向状态原帧。复现上述抓帧命令及查看 `player-disabled.log` 可见无绘制。请制作人安排补齐可见夹具及 overlay 对照探针；不能据空白帧放行。原帧和日志均在 `tmp/docs-artifacts/task_a7a77bce/`。

## 5ce493a 返工复验

最新主干 `5ce493a5a7f0e5371bb3aaeba19c952619beb489`；本工作树 `88ce171fbc67165ca5419608df9dc04665fd4219` 的 Cargo 清单、锁文件、crates、夹具及比较脚本与该主干一致。现有候选不含抓帧探针，使用共享缓存执行 `crew-build -- cargo build --release -p me-editor -p me-player -p me-cli --message-format=short`，退出 0，日志 `tmp/docs-artifacts/task_a7a77bce/retest-5ce493a/build.log`。冻结 `G:/work/github/MEgine/tmp/shared-release-candidates/5ce493a/task_a7a77bce/`，`candidate.json` SHA-256 `815d960f70064b70f9daa8f96a5bf2adb94ca1f9b3522e4f6f9b1a6d23e74b2b`，Windows x64 Release 默认特性：

- Editor `502698c3742ce9e1baaefe387d3e0d8824cffc8e28aae9bcad3c142815b6fe42`
- Player `b288d7f314c8a22e2b7986992e3e26cff2813d7e3e4c49c381ed48e38ddd1725`
- CLI `b2ee13d396fc8f73848e78c8604d495d5d8cbff4f4e64ce8cf8b853564220e53`

本节证据根 `tmp/docs-artifacts/task_a7a77bce/retest-5ce493a/`；`<candidate>` 指上述冻结目录。

- 生产 Cook：`crew-build -- python scripts/verify-surface-effector-2d-overlay.py --editor <candidate>/me-editor.exe --cli <candidate>/me-cli.exe --out <证据根>/overlay`；Cook 子命令退出 0，生成 `overlay/cooked/assets/scenes/Main.mscene.bin`，SHA-256 `fea91a10507e91d834b934b186fa5106d799f94a3eafe3265e930c7172991e93`；打包 Player 指纹与候选一致。完整命令和各退出码见 `overlay/report.json`。
- SFE-01～07：冻结 Editor `--nographics --verify-surface-effector-2d <证据根>/editor.json --surface-effector-project assets/physics-2d-surface-effector`、冻结 Player 同参数输出 `player.json` 并指定 `overlay/cooked`，各退出 0。`python scripts/verify-surface-effector-2d.py --editor <证据根>/editor.json --player <证据根>/player.json` 退出 0，两端各 26 个变体的独立真值及逐固定步比较通过，日志 `compare.log`。
- SFE-08：共享 target 下 `crew-build -- cargo test -q -p me-physics surface_effector --message-format=short`，退出 0，11 通过，日志 `physics-test.log`。测试运行当前源码；不是冻结程序内置测试。
- SFE-09 归档：共享 target 下 `crew-build -- cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' --config 'profile.dev.package.me-anim.debug=1' test -q -p me-scene --lib surface_effector_archive --message-format=short`，退出 0，4 通过，日志 `scene-test.log`。测试运行当前源码。新档生产 Cook 和两端正向轨迹见上；旧档双端实跑及事件原版比较未单独完成。
- SFE-10 Player：生产 Player 对同一 Cook 场景分别抓帧，均退出 0；两帧有 2 个 world batch、24 个 quad、2184 个非背景像素，RGBA 差异像素 0、最大通道差 0，固定步及新增事件均为 0。原帧与细节见 `overlay/player-overlay-{on,off}.png` 和 `overlay/report.json`。
- **SFE-10 Editor 失败**：上面的 overlay 脚本退出 1。首个失败为 `me-editor.exe --nographics --capture-surface-effector-2d <证据根>/overlay --surface-effector-project assets/physics-2d-surface-effector` 退出 1，输出 `Surface Effector 2D verification failed: unexpected surface effector argument "--capture-surface-effector-2d"`，见 `overlay/editor.log`。`crates/me-editor/src/headless_surface_effector_2d.rs:11` 先调用 `probe::arguments`，其对共享 `--surface-effector-project` 提前触发并拒绝抓帧参数，抓帧分支未执行。需修复入口后在同源候选重跑脚本；Editor Game 对照和 Scene 方向状态尚未取得，不能放行 SFE-10 或视觉单。

- SFE-09／10 编辑器源码测试：`crew-build -- cargo --config 'profile.dev.package.me-physics.debug=1' --config 'profile.dev.package.me-script.debug=1' --config 'profile.dev.package.me-anim.debug=1' test -q -p me-editor surface_effector_ --message-format=short`，退出 0，3 通过，日志 `editor-test.log`；覆盖事务、Play／Stop 和预览树断言，不替代像素对照。
- 同候选 Inspector：`<candidate>/me-editor.exe --capture-editor <证据根>/inspector.png --mscene assets/physics-2d-surface-effector/assets/scenes/Main.mscene.ron --select Platform`，退出 0，SHA-256 `1f1f34ddfbcf1836280a248801cf02c42be147fe50ab3f2f4dd8bf6cb84900b8`，日志 `inspector.log`。方向状态需待抓帧入口修复。
