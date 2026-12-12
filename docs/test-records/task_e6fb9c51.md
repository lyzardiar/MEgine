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


## 返工复验：18fe4b2

冻结提交 `18fe4b26014b92f16fe22e87bfb3d54e83883b3a`；与同期主干 `c54358336d01b99c4c1873ac31bc955f34a0bba6` 的 Cargo 配置、锁文件、crates 和 assets 无差异。旧候选源码不匹配，使用共享 target 排队执行 `cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short`，退出 0。目标 `x86_64-pc-windows-msvc`、Release、默认 features；清单 `G:/work/github/MEgine/tmp/shared-release-candidates/18fe4b2/candidate.json`。Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。

| 程序 | SHA-256 |
| --- | --- |
| me-editor.exe | `cca46bc1eea14f60f5d4dfa0a8a9ec49de70d077914299329dc887d9b5866c5c` |
| me-player.exe | `54356552b88f5ff3dce78a4631de044959c19f473b30b3c4879b815be789c106` |
| me-cli.exe | `1f71d12062c7798fd289daf3e243db3333270e35f4b0c8967e9929bc00a4028a` |

证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/`。实际命令与输入见 `replays.ps1`、`visual.ps1`、`area-package.ps1`，退出码见 `results.txt`；构建日志位于上一级 `rework-build.log`。

- 区域：冻结 Editor／Player 分别执行 `--nographics --verify-physics-2d-area-force`，均退出 0；报告完全一致，30 条轨迹共 159 步，包含接触事件。
- 区域生产 Cook 定向回归：同盘输入设置 `ME_AE2_COOK_INPUT` 后执行 `cargo test -q --locked --offline -p me-cli --test area_force_cook -- --nocapture`，退出 0，1 项通过；覆盖 9 场景、25 个源 SHA-256 和 7 组作者／BIN 固定步对账，日志 `area-cook-test.log`。
- 多点触控：冻结 Editor／Player 执行 `--verify-canvas-multi-touch`，均退出 0，CMT-01～10 各 10 通过、0 失败，报告完全一致。`cargo test -q --locked -p me-ui-bridge --test canvas_multi_touch_replay` 退出 0，7 通过，日志 `cmt-test.log`。
- 浮力：Editor `--nographics --verify-buoyancy-effector-2d` 退出 1，6/7 通过；BE2-U01 失败，报告 `Apply did not commit exactly Layer 31`，断言位于 `crates/me-editor/src/physics_2d/buoyancy_effector/verification.rs:194`；BE2-07、U02～U06 通过。此结果不能确定是实现还是驱动缺陷。
- 离屏采样：区域 ready、零力、缺 Sensor、Concave、Game，Player Box／Concave，以及浮力 150% Scene／Game 共 9 次抓帧均退出 0。区域缺失态、Game 和 Player 未见区域编辑箭头；浮力 Scene 可见液面，Game 未见液面线。Player Box／Concave 仅含背景及目标两色。图像 `area-montage.jpg`、`buoyancy-montage.jpg` 和各原始帧可供视觉复核；这些采样不等于完整 AE2-U01～U07、BE2-U01～U06 像素矩阵。

- 区域生产启动：`crew-build -- <候选 me-cli.exe> build <同盘 area-cook-input> --target windows --out <area-cooked>` 退出 0；包内 `me-player.exe` SHA-256 与上表一致。九个 BIN（Enabled、Disabled、Absent、PrefabInherited、PrefabOverride、PrefabReenabled、PrefabVariant、LegacyRon、LegacyV49）分别以 `--nographics --project <area-cooked> --scene assets/scenes/<名称>.mscene.bin --frames 6 --out <目录> --hub-result <回执>` 启动（Enabled 使用默认场景），均退出 0，回执为 Ready 且场景路径正确。原脚本将 RON 双反斜杠逐个替换导致误报 `receipt=False`；重新按转义路径读取九份回执，结果 `area-receipt-recheck.txt` 均为 True。此项是启动和路径核对；逐步对账来自上面的 Cook 测试，不声称九个包内场景均逐步对账。
- 浮力生产 Cook：`crew-build -- <候选 me-cli.exe> build assets/physics-2d-buoyancy --target windows --out <buoyancy-cooked>` 退出 0；包内 Player SHA-256 与上表一致，离屏抓帧退出 0。包内 Player 浮力回放退出 1。冻结 Player 直接复现：`--nographics --verify-buoyancy-effector-2d <报告> --buoyancy-effector-project assets/physics-2d-buoyancy` 提示 `--nographics requires --out DIR`；增加 `--out <目录>` 后提示 `unexpected buoyancy option "--out"`，两次均退出 1。涉及 `crates/me-player/src/buoyancy_effector_2d_replay.rs:12`、`crates/me-player/src/args.rs:456`、`crates/me-scene/src/buoyancy_effector_2d_probe.rs:26`。日志 `buoyancy-player*.log`；双端浮力逐步对账未完成。
- 区域 Editor 定向回归：`cargo test -q --locked -p me-editor --bin me-editor --message-format=short -- physics_2d::area_force::tests physics_2d::wireframe::area_tests composite_scene::tests --show-output` 退出 101，12 通过、1 失败。`physics_2d::area_force::tests::af04_layout_keyboard_and_mask` 在 `crates/me-editor/src/physics_2d/area_force.rs:152` 查找 `P2FoldAreaForce::lbl` 后对 None 调用 unwrap，窄栏布局失败。日志 `area-editor-tests.log`。完整 AE2-U01～U07 视觉矩阵未通过，需修复后重测。
- 浮力 Prefab Cook 回归：`cargo test --locked -q -p me-cli --test buoyancy_effector_cook` 首次退出 101，因共享缓存 `target/debug/build/unicode-ident/016187c8ef6d8211/out` 缺失而未执行用例，日志 `buoyancy-cook-test.log`。只补建该目录后相同命令重跑，退出 101，0 通过、1 失败：`production_cook_preserves_buoyancy_presence_and_prefab_overrides` 的 Inherited 读回 None，预期 Some 浮力组件，断言 `crates/me-cli/tests/buoyancy_effector_cook.rs:96`；日志 `buoyancy-cook-retry.log`。

## 主干核对与返工交接（2026-12-12）

`git fetch origin rewrite/v2` 退出 0，`FETCH_HEAD` 为 `f8804b75430efe8c97ebdcf951a02432df107694`；本任务 HEAD `f5a246bebd8f7c5f6112c02bf68f042d50216cf9` 与 `2c8ab23` 的 Cargo 配置、锁文件、crates、assets 无差异。`git diff --stat 18fe4b2 FETCH_HEAD -- Cargo.toml Cargo.lock .cargo crates assets` 仅有 `crates/me-editor/src/external_project_ui/view/dialogs.rs`，区域窄栏、浮力 Layer 31、Player 回放和 Prefab Cook 的相关文件均无改动。当前主干未包含这些失败项的修复，本轮没有修复后候选或重跑结论。

`2c8ab23/candidate.json` 只登记 Editor，不是三程序候选；实测其 Editor SHA-256 `dd505448fd45ed26db873883158d41e5b547038391e5999916b1db10e012deae` 与清单一致。`18fe4b2` 的三个 exe SHA-256 均与上表一致。因主干源码与 `18fe4b2` 不同且修复尚未合入，本轮未将旧三程序冒充同一主干候选，也未重复构建。既有 30 轨迹、9 个 BIN、触控和浮力生产启动证据仍以上节为准。

复现入口：区域窄栏 `cargo test -q --locked -p me-editor --bin me-editor --message-format=short -- physics_2d::area_force::tests physics_2d::wireframe::area_tests composite_scene::tests --show-output`；浮力 Prefab Cook `cargo test --locked -q -p me-cli --test buoyancy_effector_cook`；Layer 31 与 Player 参数冲突的具体命令和退出码见本节上一部分及 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/replays.ps1`、`buoyancy-player-direct*.log`。修复合入后须统一冻结含修复的 Editor、Player、CLI，定向补验四项及完整视觉矩阵。

三个走查入口：区域 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/area-montage.jpg`；浮力 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/buoyancy-montage.jpg`；触控 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/cmt-editor/` 与 `cmt-player/` 为双端回放报告，尚无完整触控视觉矩阵。上述区域和浮力拼图只是已有采样，不能视为完整视觉验收。

## 再次核对主干（2026-12-12）

再次执行 `git fetch origin rewrite/v2`，退出 0，`FETCH_HEAD` 仍为 `f8804b75430efe8c97ebdcf951a02432df107694`。与 `18fe4b2` 比较 Cargo 配置、锁文件、crates 和 assets，仅外部工程目录提示文件变化；上述四项失败相关文件没有变化。没有含修复的同提交三程序候选，本次未重复运行无变化的失败用例，未构建或声称完成修复后复验。区域及浮力拼图文件存在；触控目录含 `canvas-multi-touch.json`，属于回放证据，不能作为触控视觉矩阵通过证据。

## 修复合入后共享候选 `92eb1e2`

主干 `92eb1e2438db988e2845f73c0702ff175ed62099` 包含 `a22689a` 和 `e8c4a92`。构建工作树 `7136fb19d4f0a418d2937d6abb8c5c9d1cfa536c` 与主干 Cargo 配置、锁文件、crates、assets 无差异。原 SHA 无共享候选，设置 `CARGO_TARGET_DIR=G:/work/github/MEgine/target` 后执行 `cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short`，受管队列退出 0；日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/build-92eb1e2.log`。清单 `G:/work/github/MEgine/tmp/shared-release-candidates/92eb1e2/candidate.json`，Windows x86_64 MSVC、Release、默认 features，Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。

| 程序 | SHA-256 |
| --- | --- |
| Editor | `05513f1c1cdc871d26a80c430f3c5d0ef34a0d7ea6486a36c66c49f69c96a138` |
| Player | `85dfa61a15d34cfe4d656dda7d92157eec56fd2190abbf7414b37d6d58c7b2d7` |
| CLI | `7f56585a48903bd04a320cd8d6042b154da821172f042eb5fbe4c95751571d8d` |

证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/92eb1e2/`（下称 `$out`），候选目录下称 `$c`。以上 `18fe4b2` 的证据和版本归属不变。

- 区域：`$c/me-editor.exe --nographics --verify-physics-2d-area-force $out/area-editor --area-force-project assets/physics-2d-area-force` 和同参数的 Player 均退出 0，30 轨迹报告逐项相同；AF-04 作者回放通过。原窄栏命令 `cargo test -q --locked -p me-editor --bin me-editor --message-format=short -- physics_2d::area_force::tests physics_2d::wireframe::area_tests composite_scene::tests --show-output` 首次因共享缓存 `target/debug/build/wgpu-hal/c29b5811a75ce983/out` 缺失退出 101、用例未运行；补建该目录后重试退出 0，13 通过，日志 `area-test-retry.log`。
- 区域生产包：`crew-build -- $c/me-cli.exe build <工作树>/tmp/task_e6fb9c51-area-cook-input --target windows --out $out/area-cooked` 退出 0。九个 BIN 的包内 Player 均退出 0；原 `area-package.ps1` 的路径转义判断误报 False，直接按 RON 双反斜杠复核九份回执均 Ready 且路径正确，见 `area-recheck.txt`。包内 Player 指纹与候选一致。此前 18fe4b2 的 Cook 逐步测试不归属于新候选。
- 浮力：`$c/me-editor.exe --nographics --verify-buoyancy-effector-2d $out/editor.json --buoyancy-effector-project assets/physics-2d-buoyancy` 退出 0，7/7，Layer 31 的值 `0x80000000`，事务数 1。`crew-build -- $c/me-cli.exe build assets/physics-2d-buoyancy --target windows --out $out/cooked` 退出 0，包内 Player 指纹与候选一致。`$out/cooked/me-player.exe --nographics --verify-buoyancy-effector-2d $out/player.json --buoyancy-effector-project $out/cooked` 和 `python G:/work/github/MEgine/tmp/docs-artifacts/task_697b4429/compare.py $out` 均退出 0，BE2-07 首步逐字段一致。探针只报告首步，完整多步对账未执行。
- `--out` 兼容仍失败：包内 Player 在上一命令末尾追加 `--out $out/player-cooked-out` 退出 1，`unexpected buoyancy option "--out"`，日志 `player-cooked-out.log`。不传 `--out` 的修复后路径可运行；请程序确认该参数兼容要求并修复。
- `cargo test --locked -q -p me-cli --test buoyancy_effector_cook` 退出 0，1/1；`cargo test --locked -q -p me-scene prefab_diff` 退出 0，10/10。后者是 Prefab 差异回归，不能代替普通、变体和嵌套 Prefab 的完整生产场景矩阵。
- 触控：同候选 Editor／Player `--verify-canvas-multi-touch` 使用 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/cmt-fixture.json` 各退出 0，CMT-01～10 各 10/10、报告相同。报告目录 `$out/cmt-editor/`、`$out/cmt-player/`。
- 同候选走查入口：区域 `$out/area-ready-review.jpg` 及 `$out/area-*.png`；浮力 `$out/buoyancy-editor-150-review.jpg`、`$out/buoyancy-game.png`；触控 `$out/cmt-editor/` 与 `$out/cmt-player/` 为状态回放报告，未生成并发触控视觉帧。区域箭头与浮力液面抽样可见；完整 AE2／BE2／触控视觉矩阵未完成，不能以采样或报告冒充通过。原始帧命令见 `$out/visual.ps1`，零力及缺 Sensor 场景输入补齐后重抓的文件以 `-verified.png` 结尾。

## 多步探针共享候选 `d7b2d47`

主干 `d7b2d4758fc3a67354c20ec9c2b52da3983cac39` 包含 `aa490ec`、`a22689a`、`e8c4a92`。构建工作树 `a0a08175d86ca7e019d2fad0c39ed79c87151038` 与该主干 Cargo 配置、锁文件、crates、assets 无差异；本 QA 的新测试在候选构建后单独加入，不属于候选源码。未发现同输入的既有三程序，使用共享目标执行 `cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short`，退出 0。Windows x86_64 MSVC、Release、默认 features；清单 `G:/work/github/MEgine/tmp/shared-release-candidates/d7b2d47/candidate.json`，清单 SHA-256 `c067bde3297822d26e6ca2f32818cd34e53ad074b441e7741547e74fb4c77ddf`。证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/d7b2d47/`（下称 `$out`），候选目录下称 `$c`。

| 程序 | SHA-256 |
| --- | --- |
| Editor | `bc68b728d7421c9b7ef38a56a49218211f3380d23d83b357d162a0f367b82df7` |
| Player | `ee2a6fcbe643c7d09353ee98e6ae3e641d360e32cb5606baa447bf2b294fdec9` |
| CLI | `5192f6e9d438c92b741f2e587d4f49a07873b8e06e431f9ad9c376acde841b31` |

- 浮力：`$c/me-editor.exe --nographics --verify-buoyancy-effector-2d $out/editor.json --buoyancy-effector-project assets/physics-2d-buoyancy` 退出 0，7/7；`crew-build -- $c/me-cli.exe build assets/physics-2d-buoyancy --target windows --out $out/cooked` 退出 0，包内 Player SHA-256 与候选一致。`$out/cooked/me-player.exe --nographics --verify-buoyancy-effector-2d $out/player.json --buoyancy-effector-project $out/cooked` 退出 0；`python G:/work/github/MEgine/tmp/docs-artifacts/task_32e25236/compare.py $out` 退出 0，BE2-07 八步线速度、角速度逐字段一致，首步真值通过。Editor 报告 SHA-256 `8d35a44d27d0705c9ea85fdd641ad25964c3e20f3c4144ae94da811e81300e19`，Player 报告 `de180570a51880e287d0113b11259a53279306c82c8326f4999ea7422b58d60d`。
- 参数检查单列：在上述 Player 命令末尾追加 `--out $out/player-out`，退出 1，提示 `unexpected buoyancy option "--out"`，见 `player-out.log`。专项使用报告路径写输出，不影响上述通过结果。
- 新增 `crates/me-cli/tests/qa_buoyancy_prefab_cook.rs`，设置 `ME_QA_FROZEN_CLI=$c/me-cli.exe` 和共享 `CARGO_TARGET_DIR` 后运行 `cargo test --locked -q -p me-cli --test qa_buoyancy_prefab_cook`，最终退出 0，2/2。测试用冻结 CLI 生产 Cook 并从包内 BIN 读回普通、变体和嵌套 Prefab 的浮力密度（普通／变体 2.5，嵌套 3.5）；嵌套缺失与循环负例也通过。原始测试首次因夹具重复场景 GUID 退出 101；去除重复条目后第二轮因旧日志排除断言不适配警告退出 101；第三轮因无关的旧错误消息断言退出 101；中间一次脚本编码名拼写失败，第四轮仍失败；移除与本专项无关的旧消息断言后通过。日志 `prefab-matrix*.log`。
- 区域 Editor／Player `--nographics --verify-physics-2d-area-force` 各退出 0，30 轨迹报告相同。触控 Editor／Player `--verify-canvas-multi-touch` 使用既有夹具各退出 0，CMT-01～10 各 10/10，报告相同。`18fe4b2`、`92eb1e2` 既有启动、窄栏和 Cook 证据仍归属各自候选，不重新归属 `d7b2d47`。
- 同候选走查入口：区域 `$c/me-editor.exe --capture-editor $out/area.png --mscene assets/physics-2d-area-force/assets/scenes/Main.mscene.ron --select 'Directional Sensor' --width 1600 --height 900 --dpi-scale 1`；浮力 `$c/me-editor.exe --capture-editor $out/buoyancy.png --mscene assets/physics-2d-buoyancy/assets/scenes/Main.mscene.ron --select Liquid --width 1600 --height 900 --dpi-scale 1.5`；两条均退出 0。触控 `$c/me-editor.exe --nographics --verify-canvas-multi-touch G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/cmt-fixture.json $out/cmt-editor` 可执行且退出 0，但仅生成状态报告，不能观察并发触控画面；满足视觉走查要求的第三入口仍缺，需补充实际离屏绘制驱动。完整视觉矩阵由三个走查单执行。

## 触控绘制入口合入后的复验准备

本地 `origin/rewrite/v2` 为 `f24768fc8eaec8c7795f2d241e1a3c6a5a11c1c2`，包含触控入口提交 `91f48d5`。工作树 HEAD `4bcefc9ab042455cc79100688b5648e4c6a45c27` 与该主干在 Cargo 配置、锁文件、crates、assets 的差异仅为 QA 测试 `crates/me-cli/tests/qa_buoyancy_prefab_cook.rs`。检查现有候选目录，未发现与主干这些输入一致且包含三个 exe 的候选。

设置 `CARGO_TARGET_DIR=G:/work/github/MEgine/target` 后执行 `cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short`。受管队列持续等待前置编译释放锁，本次撤回排队，未进入编译，无构建退出码。日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/build-f24768f.log`，SHA-256 `35a92dadf51ac4dc2e0d3fe0a82d894f037dfe52a90ebb306660f1c5b4a8292d`。未冻结新候选，未执行新候选的 Editor／Player 触控画面与宿主比对，也未生成三个同候选走查入口。继续复验需重跑上述构建或复用输入一致的三程序候选，再按 `docs/test-records/task_b2837718.md` 的夹具命令运行双宿主并核验报告和 PNG。区域、浮力走查命令见本记录上一节。完整视觉矩阵仍由对应走查单执行。

`18fe4b2`、`92eb1e2`、`d7b2d47` 的已通过及失败项仍归属各自候选；不得转记为 `f24768f` 结果。

## 触控绘制入口共享候选 `f24768f`

主干 `f24768fc8eaec8c7795f2d241e1a3c6a5a11c1c2` 含 `91f48d5`；构建工作树 `1983f9c511d476c737cb3362906ed60a6c19dfd6` 与主干的 Cargo 配置、锁文件、crates 和 assets 仅差 QA 测试 `crates/me-cli/tests/qa_buoyancy_prefab_cook.rs`。未发现输入匹配的三程序候选。受管队列先后运行 Editor 构建和检查后，本单命令 `cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short` 退出 0；设置 `CARGO_TARGET_DIR=G:/work/github/MEgine/target`。日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/build-f24768f-retry.log`。Windows x86_64 MSVC、Release、默认 features；候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/f24768f/candidate.json`，SHA-256 `aa66f585be3dfa224744e3df9df31623fbf43857d5f7d4b2c9e9a68ae8d33c32`，Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。

| 程序 | SHA-256 |
| --- | --- |
| me-editor.exe | `e5c671e83967d66a7af52d48b32f62ae08932c9278811a3239a2d4b040f34913` |
| me-player.exe | `b8bf0e72128d35e5fb72b4be6301776272004f61801a1a2014c2115efe6bb76c` |
| me-cli.exe | `2610ff62cb5e8adfb2bb9f0a9b747ac08bae5f86d74e46b797b972bc3d8d710f` |

证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/f24768f/`，候选目录下称 `$c`，证据根下称 `$o`。双宿主使用 `crates/me-ui-bridge/tests/fixtures/canvas-multi-touch-ue.json`：`$c/me-editor.exe --nographics --verify-canvas-multi-touch <夹具> $o/touch-editor`、`$c/me-player.exe --verify-canvas-multi-touch <夹具> $o/touch-player` 均退出 0，各 15 通过、0 失败；状态报告完全一致，SHA-256 均为 `6c4719faf5cbef0e5ff9bb13acbe43f50cc966386400c3d60f6893db81103cdb`。两端各 72 张 PNG，按相对路径逐张 SHA-256 比较全部一致。原 CMT-01～10 夹具 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/cmt-fixture.json` 使用相同宿主命令分别写入 `$o/base-editor`、`$o/base-player`，均退出 0，各 10 通过、0 失败，报告 SHA-256 均为 `054bbb10070ed7aadb523a9b11fdb57419c57c843aeb343e5716d4a42be68140`。

三个同候选走查入口（均已执行且退出 0；命令及输出见 `$o/run.ps1`、`$o/results.txt`）：

- 区域：`$c/me-editor.exe --capture-editor $o/area.png --mscene assets/physics-2d-area-force/assets/scenes/Main.mscene.ron --select 'Directional Sensor' --width 1600 --height 900 --dpi-scale 1`。
- 浮力：`$c/me-editor.exe --capture-editor $o/buoyancy.png --mscene assets/physics-2d-buoyancy/assets/scenes/Main.mscene.ron --select Liquid --width 1600 --height 900 --dpi-scale 1.5`。
- 触控：上述 UE 夹具双宿主命令生成 `$o/touch-editor/frames/` 和 `$o/touch-player/frames/`；`case-CMT-U01-U02` 帧 002–005、008 为并发按压与取消／释放，`case-CMT-U11` 帧 004–007 为双 Slider 拖拽与取消，`case-CMT-U04` 帧 002、005–006、012 为失焦。完整帧索引见 `docs/test-records/task_b2837718.md`，报告 `cases[].boundaries[].capture.path` 给出对应文件。

此次仅复验触控入口影响范围。`18fe4b2` 的区域 30 轨迹和九个 BIN、`92eb1e2` 的修复后窄栏与 Layer 31、`d7b2d47` 的八步浮力对账与 Prefab Cook 结果保留各自版本归属。完整视觉矩阵由三个既有走查单执行，上述入口与双端帧一致性不替代视觉验收结论。
