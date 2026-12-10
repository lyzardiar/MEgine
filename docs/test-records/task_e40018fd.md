# task_e40018fd：2D 物理脚本读取验收

- 集成提交：`ab751fe0b6f09707ffa8addf4a8c3d30067cabaf`。执行 `git fetch origin rewrite/v2` 后，`FETCH_HEAD` 与其一致。
- 前置关系：`git merge-base --is-ancestor 62c13c8 HEAD` 和 `git merge-base --is-ancestor 18a761a HEAD` 均退出 0；`git merge-base --is-ancestor f0eb9da0 HEAD` 退出 1。
- 共享候选：`G:/work/github/MEgine/tmp/shared-release-candidates/da694ab/candidate.json` 属于另一源码提交，仅有 Editor，不能用于本次验收。未发现 `ab751fe0` 候选。当前尚未取得本次 Editor、Player 产物及指纹。
- 缺陷：集成版本未包含质量属性脚本 API。`rg -n 'getBodyMassProperties2D|body_mass_properties' crates/me-script/src crates/me-scene/src crates/me-web-player/src` 无匹配，退出 1。MP2-01～08 不能通过。
- 缺陷：`crates/me-web-player/src/runner/frame.rs:75` 在 `:85` 的物理同步前调用 `begin_play_session`；`crates/me-script/src/session.rs:126` 说明该调用执行初始 Awake/Enable，不满足 MP2-08 启动前发布要求。
- 测试缺口：`crates/me-physics/src/world2d/contacts/replay.rs` 有 CT2-01～09，未找到 CT2-10 配对忽略、退出与恢复回放。不得将前置合入当作 CT2-10 通过。
- 已入受管队列，尚无终态及退出码：`cargo build --release -p me-editor -p me-player --message-format=short`；`cargo test -q -p me-physics ct2_`；`cargo check -p me-web-player --target wasm32-unknown-unknown --message-format=short`；`cargo test -q -p me-scene point_velocity`。
- 未执行：PV2-01～10、CT2-01～10、MP2-01～08 的本次完整数值和时序对账；Editor Play、Cooked Player、浏览器 Web Player 同候选回放与 Web 启动发布验收。无原始运行回执。风险：缺少质量属性实现与启动同步，不能放行。

## 返工复核

- `git fetch origin rewrite/v2` 后主干为 `90c8e17bf470c00fa49c675da6cdb86adeb94899`；本任务工作树 `f15a30dc3f5aa234b780ed3a9d17742bdc15fe1c` 与该主干仅相差本记录。质量属性提交仍非祖先，接口搜索仍无匹配，退出 1；Web 启动顺序缺陷仍在。
- 对 `d3eace0` 执行 `git diff --quiet d3eace0 FETCH_HEAD -- crates Cargo.lock Cargo.toml` 及单独锁文件对比，均退出 1；该候选不匹配，不能复用。未发现 `90c8e17` 候选。
- `node crates/me-script/tests/ignore_collision_sdk.mjs`：1 通过、0 失败，退出 0。该测试验证浏览器 SDK 的碰撞对引用身份，不覆盖 CT2-10 快照。
- `cargo test -q -p me-physics ct2_`：8 通过、0 失败，退出 0，覆盖 CT2-01～09；不含 CT2-10。
- `cargo test -q -p me-scene point_velocity`：1 通过、0 失败，退出 0；为脚本宿主会话测试，不等同于实际 Editor 和 Cooked Player 进程回放。
- `cargo check -p me-web-player --target wasm32-unknown-unknown --message-format=short`：退出 0，仅验证编译。
- `cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`：退出 0。候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/90c8e17/candidate.json`；Editor SHA-256 `4d53891bf620bb649f3914ad8b6bf8e3a13889c6308c6eb5fa0356ffde66f107`，Player SHA-256 `d4f2b2e5c29fca3fe06597e8c3f2ee13d89d560bb359411df776409afb29a6c6`。目标 `x86_64-pc-windows-msvc`，默认特性，Cargo.lock SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- `cargo test -q -p me-physics point_velocity` 已入队，尚无终态。源码检索未发现三组用例的 Editor／Player 专用无头入口或资产夹具。实际 Editor Play、Cooked Player、浏览器 Web Player 回放未执行；不得将脚本宿主测试与编译检查当作三端运行结果。

## 2026-12-10 集成版本复验

- `git fetch origin rewrite/v2`：退出 0，主干 `2746ecaffd53a66f3393b556f2eac771065cee79`；工作树 `d6dfb3d7e01bb485016132a928202a6ef9b18d35`。`git diff --quiet 2746eca HEAD -- crates Cargo.toml Cargo.lock` 退出 0。`76b8d72`、`4fe17ff`、`origin/agentcrew/task_ff308ceb`、`origin/agentcrew/task_eb85095c` 均为 HEAD 祖先（退出 0）。
- `90c8e17` 的源码与此版本不同，继续保留上节候选及其通过证据。`cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`：退出 0。冻结 `G:/work/github/MEgine/tmp/shared-release-candidates/2746eca/candidate.json`，目标 `x86_64-pc-windows-msvc`、默认特性，Cargo.lock SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。Editor SHA-256 `a003c09a82cd90abd2565e6d7ea8d72d80a3ed5d489c9ad3667acc84359cc677`；Player SHA-256 `d508e45c92c9c69ce0e5fe0e310287d324c49a5fd02087ca45f667cdc138b900`。产物与清单位于该候选目录。
- `cargo test -q -p me-physics point_velocity -- --nocapture`：退出 0，4 通过、0 失败，覆盖数值夹具、发布、只读及显示姿态隔离。上节队列事项已完成本次同版本终态复测；不声称该结果为原先独立进程的回执。
- `cargo test -q -p me-scene --test contacts_2d_replay -- --nocapture`：退出 0，2 通过、0 失败。CT2-10 的 F1、忽略零步、F2、恢复零步、F3 步号依次为 1、1、2、2、3；双侧数量依次为 1、1、0、0、1；事件依次为 Enter、无、Exit、无、Enter，各事件次数为 1。非空点 `(0.875,0)`、法线 `(1,0)` 和 `(-1,0)`、分离量 `-0.25`，`ctx` 和 `ME` 结果冻结且一致。
- `cargo test -q -p me-scene --lib mp2_ --config profile.test.package.me-script.debug=1 --config profile.test.package.me-physics.debug=1 -- --nocapture`：退出 0，4 通过、0 失败。覆盖 MP2-01～08 的共享物理和 QuickJS 宿主断言，包括失效引用、查询隔离、固定步及 Awake／Start。最大实测分量误差 `0.000011444092`，小于 `0.0001`。Awake 实测 `[7.9999990463,1.4999998808,0,10,21.5,23.3333282471]`；启动同步后 Start 实测 `[15.9999980927,0.7499999404,0,10,20.75,37.6666564941]`，步号 0。
- 原缺陷状态：集成后 `getBodyMassProperties2D` 接口已存在；`crates/me-web-player/src/runner/frame.rs:67` 在 `:69` 启动脚本前同步，`:78` 再次同步。源码顺序检查不能代替浏览器实测。
- 未完成／不放行：PV2、CT2、MP2 的同候选 Editor Play、Cooked Player、浏览器 Web Player 数值回放均未执行；未找到三组探针对应的端到端无头场景与驱动入口。尤其 CT2-10 三端五采样与 MP2-08 Web 首次 Awake 尚无运行回执。`crates/me-scene/tests/contacts_2d_replay.rs:72` 是场景宿主测试，`crates/me-scene/src/body_mass_properties_2d_tests.rs:148` 是 QuickJS 宿主测试，不能代替三端。需补齐可自动执行的驱动和逐项回执，再复用本候选完成验收。
- 补充命令 `cargo check -p me-web-player --target wasm32-unknown-unknown --config profile.dev.package.me-physics.debug=1 --message-format=short` 与 `cargo test -q -p me-physics ct2_` 在共享队列等待期间终止，进程退出 1；无编译或测试结论。此前 `90c8e17` 的 Web 编译与 CT2 物理 8 项通过结果见上节，不能视为新版本复测。

## cb34884 集成候选与三端复验

- 基线 `cb34884fe81ab9fb1b47fd88124114431faed58b`，工作树 `4deecb708f579a597a39352dc9f5c8c8d0c2d5b0`。`git diff --quiet cb34884 HEAD -- crates Cargo.toml Cargo.lock` 退出 0；`76b8d72`、`4fe17ff`、`origin/agentcrew/task_ff308ceb` 和 `e53f9fa` 均为基线祖先。期间主干前进到 `2a9fb0b7260c133486943d9423ef419d012dfbbc`，其后修改 `crates/me-scene/src/overlap_point_2d_probe.rs`；以下结果仅适用于 cb34884。
- `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 退出 0。目标 `x86_64-pc-windows-msvc`，默认特性；共享候选 `G:/work/github/MEgine/tmp/shared-release-candidates/cb34884/candidate.json` SHA-256 `9f52c9eaef91089d2a8671db38c61d56e0561d9834d0db84fefd57cf024ef4ea`。Editor `0b95bada6e3b20711814f00c6797318e0de148cf098944b1ec34fb6de3c1abe7`；Player `3937e6c72540c613b6142168f80ef5a36f7d230185acf8d000d7c2d7ab1247e3`；CLI `dba9da2801fe8b119c3c19ccb3fcdc9a7813a52edbd109aded52b000f028aeec`；Cargo.lock `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。构建日志 `tmp/docs-artifacts/task_e40018fd-release.log`。
- `cargo test -q -p me-scene --lib physics_read_2d_replay_receipts -- --nocapture` 退出 0，1 测试通过，28 项、122 采样；`tmp/docs-artifacts/task_e40018fd-quickjs-final.log`。`cargo test -q -p me-physics ct2_` 退出 0，8 通过；`cargo check -p me-web-player --target wasm32-unknown-unknown --config profile.dev.package.me-physics.debug=1 --message-format=short` 退出 0。日志分别为 `tmp/docs-artifacts/task_e40018fd/ct2-physics.log`、`web-check.log`。
- 原生驱动缺陷：`me-editor.exe --nographics --stage-physics-read-2d tmp/docs-artifacts/task_e40018fd/project` 退出 0；用该项目执行 `--verify-physics-read-2d .../editor.json --project .../project` 退出 1，报告 `script_entry: unsupported keyword: export`，PV2 和 CT2 各 10 项无采样。`crates/me-scene/src/physics_read_2d_replay.rs:102` 生成的 entry 为 `export default {};`，第 112 行指定其为 script_entry。原始报告 `tmp/docs-artifacts/task_e40018fd/editor.json`。
- Cook 夹具缺陷：`crew-build -- <候选>/me-cli.exe build <project> --target windows --out <windows>` 退出 3，Web 同命令改 `--target web-wasm --debug` 也退出 3，均为 `SceneMetaMissing`。`crates/me-scene/src/physics_read_2d_replay.rs:100` 保存场景后未生成 `.meta`；原始日志 `cook-windows.log`、`cook-web.log`。这两个缺陷需程序修复后按原始流程复验。
- 为继续隔离功能，在 `tmp/docs-artifacts/task_e40018fd/project-probe/` 复制生成工程，将 `entry.js` 改为空注释并补 `Replay.mscene.ron.meta`，未改业务源码。候选 Editor 的 `--verify-physics-read-2d .../editor-probe.json --project .../project-probe` 退出 0；Windows Cook 退出 0，包内 Player SHA-256 与候选一致，`--nographics --verify-physics-read-2d .../player-probe.json --project .../windows-probe` 退出 0。Web Cook 初次退出 4，缺少 PATH 中的 wasm-bindgen；设置 `ME_WASM_BINDGEN_BIN=G:/work/github/MEgine/target/wasm32-unknown-unknown/tools/wasm-bindgen-0.2.130/wasm-bindgen.exe` 后，`crew-build -- <候选>/me-cli.exe build <project-probe> --target web-wasm --debug --out <web-probe>` 退出 0；`python scripts/replay-physics-read-2d.py web --site <web-probe> --output <browser-probe.json>` 退出 0。各端与 Cook 日志均在 `tmp/docs-artifacts/task_e40018fd/`。
- `python scripts/replay-physics-read-2d.py compare --output <compare-probe.json> <editor-probe.json> <player-probe.json> <browser-probe.json>` 退出 0，三端均 28 项、122 采样，涵盖 PV2-01～10、CT2-01～10、MP2-01～08 的数值、时序、失效引用及只读断言；最大分量误差约 `0.000010173`。对账及各报告位于上述证据目录。
- CT2-05 每端 5 个采样通过。CT2-10 五点固定步 `1,1,2,2,3`，双侧数量 `1,1,0,0,1`，Enter/Exit `1/0,0/0,0/1,0/0,1/0`，非空点 `(0.875,0)`，双侧法线 `(1,0)`、`(-1,0)`，分离量 `-0.25`；冻结与查询无副作用断言通过。Web MP2-08 首次 Awake，步号 0，ctx 和 ME 均为质量 `7.9999990463`、局部质心 `[1.4999998808,0]`、世界质心 `[10,21.5]`、惯量 `23.3333282471`。
- 结论：临时修正夹具的三端功能回放通过；原始交付驱动两处缺陷未修复，原始流程不放行。新主干 `2a9fb0b` 未在本候选验证。
