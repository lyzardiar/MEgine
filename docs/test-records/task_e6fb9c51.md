# task_e6fb9c51｜共享 Release 验收

基线 `16a675a5605fc88c515db2a3d609269a23afcd6f`，包含 `91ddfda`、`b441c22`、`5a0ced4`。Windows x86_64 MSVC，默认特性，Release。`cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short` 退出 0；复用共享 `target/`。旧候选源码与基线不同。冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/16a675a/candidate.json`，SHA-256 `093abebabdfb1d977265a8415aa40668c0331482bf2093a5b2b4b636d64abeb3`。

| 产物 | SHA-256 |
| --- | --- |
| me-editor.exe | `6370c7c069fdb81d21decc1bc5569c4afe88f6700a3a8b2c2d551dfd468216b3` |
| me-player.exe | `9c74b763ac79470e212b9f630cec402bf4975bb8814a43e768a8bdf926f34cef` |
| me-cli.exe | `730264313b25e92800ea377e249af382edf49428963a796aad2cf53e863f6fba` |
| Cargo.lock | `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3` |

证据根目录 `$out=G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51`；`$candidate=G:/work/github/MEgine/tmp/shared-release-candidates/16a675a`。构建日志为 `G:/work/github/MEgine/tmp/task_e6fb9c51-release-build.log`。`$out/run.ps1` 和 `$out/run-area-cook.ps1` 记录实际命令。

- 区域：Editor 和 Player 分别运行 `--nographics --verify-physics-2d-area-force <out> --area-force-project assets/physics-2d-area-force`，均退出 0。版本 2 报告 JSON 完全一致，30 条轨迹、159 步，包含接触事件。`python $out/compare.py` 退出 0。Editor 作者与旧 RON 探针通过。报告见 `area-editor/`、`area-player/`。
- 触控：从 `docs/designs/canvas-multi-touch.md` 提取夹具，SHA-256 `9bfc9b725ea180a7566d18442c533a81865181d512f3f0a03d61cc5b3358872c`。Editor 使用 `--nographics --verify-canvas-multi-touch`，Player 使用 `--verify-canvas-multi-touch`，均退出 0；CMT-01～10 各 10 通过，报告完全一致，SHA-256 `054bbb10070ed7aadb523a9b11fdb57419c57c843aeb343e5716d4a42be68140`。
- 浮力 Editor 使用 `--nographics --verify-buoyancy-effector-2d $out/buoyancy-editor.json --buoyancy-effector-project assets/physics-2d-buoyancy`，退出 1，6/7 通过。BE2-07 首步速度 `(2.5, -1.6666666269)`、角速度 `1.4285714626`；U02～U06 通过。**U01 失败**：`Apply did not commit exactly Layer 31`，断言位置 `crates/me-editor/src/physics_2d/buoyancy_effector/verification.rs:194`，需排查交互与测试驱动，当前不能确定根因。
- Editor 离屏抓帧选中 `Directional Sensor` 与 `Liquid`，两项退出 0，画面可见区域方向箭头及液面；区域 Player 源项目抓帧退出 0。原件为 `area-editor.png`、`area-player.png`、`buoyancy-editor.png`。这不覆盖 AE2-U01～U07 全状态和 BE2-U01～U06 视觉矩阵。
- 浮力生产 Cook：`crew-build -- "$candidate/me-cli.exe" build assets/physics-2d-buoyancy --target windows --out "$out/buoyancy-cooked"` 退出 0。包内 Player SHA-256 与冻结候选一致。包内 Player `--project ... --headless-capture ... --frames 0` 退出 0，生成 `buoyancy-player.png`。
- **Player 回放失败**：前置记录所列 `--nographics --verify-buoyancy-effector-2d ... --buoyancy-effector-project ...` 退出 1，报 `--nographics requires --out DIR`；加 `--out` 后退出 1，报 `unexpected buoyancy option "--out"`。`crates/me-player/src/buoyancy_effector_2d_replay.rs:12` 内部固定构造不含输出目录的参数；`crates/me-player/src/args.rs:456` 拒绝该组合，`crates/me-scene/src/buoyancy_effector_2d_probe.rs:26` 拒绝外部 `--out`。因此 Player 首步及双端对账未执行，需修复后复验。日志 `buoyancy-player.log`、`buoyancy-player-retry.log`。
- 浮力跨包回归 `cargo test --locked -q -p me-cli --test buoyancy_effector_cook` 退出 101，0/1。`crates/me-cli/tests/buoyancy_effector_cook.rs:96` 的 `Inherited` 断言读取 `None`，预期为启用的浮力组件。日志 `buoyancy-cook-test.log`。需排查 Prefab 继承与 Cook 读回。
- 区域 Cook 首次 `cargo test -q --locked --offline -p me-cli --test area_force_cook -- --nocapture` 退出 101：测试将系统临时目录发布到 G 盘，Windows 返回跨盘移动错误 `os error 17`（`crates/me-cli/tests/area_force_cook.rs:88`）。重试改用工作树同盘临时目录，正在队列等待；生产 BIN 启动尚无结果。首次日志 `area-cook-test.log`。
- 同盘区域 Cook 复跑与 `cargo test --locked -q -p me-ui-bridge --test canvas_multi_touch_replay` 在受管队列等待期间撤回，未产生退出码或测试结论。复跑命令见 `$out/run-area-cook.ps1`。区域生产 BIN、BE2 Player 首步对账、完整 AE2-U01～U07／BE2-U01～U06 视觉矩阵和宿主 Web／Android 检查未完成。区域与触控已有前置回执不得替代本候选尚未执行的项目。
