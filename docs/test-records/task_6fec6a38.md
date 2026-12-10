# task_6fec6a38 Canvas 脚本坐标转换批次验收

## 验收输入

- 集成提交 `7a0182831766030e4e4ec7401eeee6afc4899eda`。查询时远端 `rewrite/v2` 指向该提交，远端 `main` 指向初始提交 `35136de2abb3e12b8db41807f030dd4621dd4684`。上游修正提交 `ea2371a1e00516fcbedfc6f10242be9d8c5b40e7` 与本批的 Cargo 配置、锁文件、脚本宿主、UI 桥和双播放器文件一致。
- 用例以 `docs/designs/canvas-script-coordinates.md` 的 CSC-01～15 为准。回放入口来自 `docs/test-records/task_cdb5abd1.md`，使用 `crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 和 `crates/me-ui-bridge/tests/fixtures/canvas_script_coordinates.js`。每端覆盖 A、B 两档各 22 个阶段及重启后的 1 个阶段。实际运行视口与浏览器尺寸变化单独登记。
- 比较 `G:/work/github/MEgine/tmp/shared-release-candidates/` 中 14 份现有清单。`3851378`、`d3eace0` 分别有 27、30 个构建输入路径有差异，两者的锁文件指纹均不同。其余清单也未命中。详细结果见 `tmp/docs-artifacts/task_6fec6a38/candidate-scan.json`，SHA-256 为 `c402af0caf6dd58cdf10492b0c5b6dad64fdf4ca11f458170529e70b6dff4880`。
- 上游 QuickJS 首轮 Cargo 退出 `101`，测试入口退出 `1`。回调名修正后提交的队列条目 `102172-51196-a1053d02-fdf3-4015-8994-86e9d6eff86c` 起初处于排队状态，条目从活动队列移除后未找到历史退出码。本批补投同一入口。
- Web 使用官方 Windows x86_64 `wasm-bindgen 0.2.130`。发行压缩包 SHA-256 与同版发布校验文件一致，为 `844d23f1b56097549b936dd2e0d561fadebc1e8c9e985d5068b6b919654104ad`，`wasm-bindgen --version` 退出 `0`。

证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/`。下文的相对证据路径均以该目录为基准。

## 回放命令与构建证据

| 阶段 | 命令 | 退出码 | 证据 |
| --- | --- | --- | --- |
| Web 测试入口编译 | `cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json` | `0` | `wasm-build.log`、`wasm-cargo.jsonl`、`web-replay/inputs.json` |
| Windows Release | `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` | `0` | `release-build.log`，用时 15 分 52 秒 |
| QuickJS 首次补投 | `cargo test -q --locked --offline -p me-ui-bridge --test canvas_script_coordinates` | `101` | `quickjs.log`。编译 `equivalent` 的 `.d` 时共享缓存路径不存在，系统错误 3。回放未启动 |
| 原生 Player 视口 | `pwsh -File <证据根>/verify-native-viewport.ps1 -Evidence <证据根> -Candidate <候选根>` | Player `0`，断言 `0` | `native-viewport.run.json`、`native-viewport.json`、`native-viewport.log` |

Web 测试入口编译用时 2 分钟，共享目标下的产物为 `target/wasm32-unknown-unknown/debug/build/me-ui-bridge/0ed425528942fa1a/out/canvas_script_coordinates-0ed425528942fa1a.wasm`，SHA-256 为 `950372853c32cba052f6c7ad36ab38d736c722bf82d6dd22273290b235ef48eb`。绑定工具文件 SHA-256 为 `7260ba9be5cc80e09d72a61160bc52849327c3fb54b64b5ecdf4cf9fb522b38`，回放宿主为 Node `v26.13.1`。

## Windows 冻结候选

候选根为 `G:/work/github/MEgine/tmp/shared-release-candidates/7a01828/`。`candidate.json` 的 SHA-256 为 `2206fae853c82addad9d7086923a2269e84ca304b280dabae2a9c447b379ec60`。配置为 Windows x86_64 MSVC、Release、默认特性，锁文件 SHA-256 为 `8058b2d888b7585794bacd5c28341a6b77ae3f45660bbd2a73c02ffd81be609c`。

| 二进制 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `755755ac21b4fb46ad38c001f7515b9a1936b496c5dd27c5baca83602380d855` |
| `me-player.exe` | `9b4e1fa1d3125e233ff100ed48172d7c300786d94c9d3b35dba1623b44dff2d2` |
| `me-cli.exe` | `cdaf2edf643fb9717b7659395eb9ad9145bdddb4d7d8b670a4c48ece4374fa9d` |

## 实际 Game 视口

原生回放复用冻结 Player，通过 `--nographics --canvas-screen-reader-script --canvas-screen-reader-report --canvas-screen-reader-evidence` 运行临时工程 `viewport-probe/` 和输入 `player-viewport.ron`。每档在真实布局发布后，通过 Canvas 拖拽回调读取物理输入位置，校验 `ctx` 和 `ME` 的局部坐标及矩形包含值，再将结果写入可访问性标签。证据 `native-viewport.run.json` 包含完整参数与退出码，SHA-256 为 `94c5f7fab4e4c3484ee5f728ec66f6697d537952765e2bb67ba5064291c7c1b3`。

| 档位 | 实测 Game 视口 `(x,y,w,h)` | DPR | 回调屏幕点 | 实测局部点 | 矩形内 |
| --- | --- | --- | --- | --- | --- |
| A | `(11,7,400,225)` | `1.25` | `(87.25,62.625)` | `(41,-24.5)` | `true` |
| B | `(36,24,639,351)` | `1.5` | `(150.75,99.375)` | `(56.5,-30.25)` | `true` |

## 后续复核（当前集成树）

- 当前 HEAD `58a80a93df384ff307875bbde42e5bd6eebe6ae5`；本地 `origin/rewrite/v2` 为 `9cda5c9a0a56fa1087538404d0ee47c1d0421b85`。相对上述候选，Cargo.lock、脚本宿主、播放器和坐标回放 Rust 文件均有变化；旧候选与回放不能代表当前版本。
- 旧候选 `7a01828` 的双端回放复核见 `docs/test-records/subtask_3f84ccef.md`：Web 45 阶段中 4 通过、0 回调中止、41 未执行；夹具在回调之间因实体索引复用假设失败，当前对应断言为 `crates/me-ui-bridge/tests/canvas_script_coordinates.rs:148`。QuickJS 45 阶段均未确认，复投日志只有队列等待，缺少退出码。上述结论仅适用于旧候选。
- 旧版 Web Player 实际视口回放见 `G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/web-viewport.json`：A 档 CSS 320×180、backing 400×225、DPR 1.25；B 档 CSS 426×234、backing 639×351、DPR 1.5。两档均记录完整指针事件，浏览器退出 0。包与当前候选的一致性未建立。
- 本次命令 `cargo test -q --locked --offline -p me-ui-bridge --test canvas_script_coordinates` 进入受管队列，等待约 8 分钟仍无编译或回放输出，随后取消，进程退出 1；该退出码不代表测试失败。当前版本 QuickJS 和 Web 各 45 阶段、当前候选的播放器集成均未完成；需队列可用后重跑，Web 使用 wasm-bindgen 0.2.130。未重新构建 Release。

## 返工复测（2026-12-10）

- 测试提交 `324d93844fd76a68f248e6b941986e0c0927580d`；其代码及锁文件与本地 `origin/rewrite/v2` 的 `9cda5c9a0a56fa1087538404d0ee47c1d0421b85` 一致。扫描共享候选的提交与当前 `Cargo.toml`、`Cargo.lock`、`crates/`，无完全匹配项，未复用旧版本冒充当前候选。
- QuickJS：`cargo test -q --locked --offline -p me-ui-bridge --test canvas_script_coordinates -- --nocapture`，受管命令退出 1，编译阶段报 E0252：`crates/me-script/src/physics_3d.rs:1` 与 `:4` 重复导入 `ScriptHostAdapter`。回放未启动，45 阶段均未执行。
- Web：`cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json`，退出 101。除上述 E0252 外，`crates/me-script/src/host_api/particle_emit.rs:4`、`host_api.rs:47`、`host_api/staging.rs:131` 引用的粒子脚本类型无法解析，共 11 条错误。回放未启动，45 阶段均未执行，故未进入 wasm-bindgen 0.2.130 阶段。诊断证据 `G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/current/wasm-cargo.jsonl` 和 `wasm-build.log`。
- 当前 Release：`cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 101，同样因 `physics_3d.rs:4` 的 E0252 失败。日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/current/release-build.log`。未生成或冻结当前候选，当前版本原生和 Web Player 实际视口验收未执行。
- 判定：本批不放行。修复上述编译错误后，重跑两端 45 阶段并重新构建或复用匹配候选，补测原生视口及 Web CSS、backing 和 DPR 变化；旧候选的结果仅作历史参考。

## 依赖修复后复验（2026-12-10）

- 集成提交 `506a59cd1c3158dc65b1c60abba5cfa66e587abe`；代码、锁文件与本地 `origin/rewrite/v2` `a71c3afabadc6f853907c0882e590cf5e2fcf796` 一致。逐候选比较 `Cargo.toml`、`Cargo.lock`、`crates/`、`third_party/`，无完全匹配的共享 Release。`physics_3d.rs` 重复导入已消除。
- `cargo test -q --locked --offline -p me-ui-bridge --test canvas_script_coordinates -- --nocapture`：首轮退出 101，报告 10 条粒子类型解析错误；源码中对应类型已导出，可能是共享缓存不一致。仅刷新本工作树 `crates/me-vfx/src/lib.rs` 修改时间、未更改文件内容后复投，同命令退出 101，越过粒子错误，在 `me-ui-bridge` 报 5 条错误。两次日志分别为 `recheck/quickjs.log`、`recheck/quickjs-retry.log`，退出码文件同名 `.exit`。QuickJS 45 阶段均未执行。
- `cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json` 退出 101，7 条 `me-ui-bridge` 错误。证据 `recheck/wasm-cargo.jsonl` SHA-256 `40df66c7df272657c50a5145fa132e0ee248a31fcebad7423171c9dbf4833513`，以及 `recheck/wasm-build.log`、`wasm-build.exit`。Web 45 阶段均未执行，未进入 wasm-bindgen 阶段。
- `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 退出 101，5 条 `me-ui-bridge` 错误。`recheck/release-build.log` SHA-256 `07b9d66fa534bee1558a81ed2d178c248bca9736fcc5660b33c17685bae0778a`。证据路径均相对于 `G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/`。本次无新候选、无候选指纹，当前原生与 Web Player 视口未执行。
- 共同缺陷：`crates/me-ui-bridge/src/canvas.rs:21` 及 `canvas_font.rs:317`、`canvas_content_fit.rs:205` 引用未接入的 `canvas_script_layout`；`canvas.rs:262` 引用不存在的 `me_script::ScriptCanvasLayoutRects`；`canvas.rs:511` 传入 `&World`，而 `canvas_group.rs:10` 要求 `&mut World`。WASM 另在 `canvas_pixel_snap_replay.rs:2`、`:253` 无法解析 `image`。
- 历史 Web 在 `canvas_script_coordinates.rs` 的实体索引复用断言失败；该断言现位于 `:148`，仍要求 despawn 后立即复用同一索引。当前版本因编译失败未执行，不能判定此缺陷已修复。修复编译后需重跑双端各 45 阶段，并以 wasm-bindgen 0.2.130 和同提交候选补齐两端实际视口验收。

## 本轮返工复核（集成提交 575beb0）

- 输入提交 `575beb04adb0b9afcfd1b37b6dcd66d80d7d974d`；本地 `origin/rewrite/v2` 为 `f7d3b22bba8b39e7b4ffb5db9357d542d478d756`，两者在 Cargo 配置、锁文件、`crates/` 和 `third_party/` 无差异。上游 `d17fa99f7f575bec62db615d77a336ae4d7b911b` 是当前提交祖先。源码检查确认 `physics_3d.rs` 仅一次导入 `ScriptHostAdapter`，`me-vfx` 已导出粒子脚本类型；未能通过编译验证。
- 共享候选清单无上述提交；旧 `7a01828` 的锁文件和源码与当前版本不同，不可复用。当前锁文件 SHA-256 `a0514c2051fe8dd32f25f0f68f4c6cf57e0be482fd1b5ed4f24f6c37ee7af210`。本轮没有新候选或二进制指纹。
- 夹具 `crates/me-ui-bridge/tests/canvas_script_coordinates.rs:141` 发布正交视图后执行阶段 20；JS 中 CSC-04/05 的输入和期望与规格一致，B 档 CSC-04 要求 `true`，尽管被实际表面裁剪。第 148 行假定销毁后下一实体立即复用同一索引；规格要求测试已复用索引的陈旧代次，但不保证分配顺序，旧 Web 回放曾在此中止。当前版本未执行，不能判定当前是否重现。
- 受管队列分别提交 `cargo test -q -p me-ui-bridge --test canvas_script_coordinates`、`cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json`、`cargo build --release --locked --offline -p me-player --bin me-player --message-format=short`。等待超过 8 分钟后均仍排队，手动中断；三个命令的外层退出码均为 1，仅表示中断，未产生编译或测试判定。QuickJS 和 Web 分别为 0 阶段已验证、45 阶段未执行；原生及 Web Player 视口、CSS、backing 和指针回调均未执行。
- 已核验 `wasm-bindgen 0.2.130`，工具 SHA-256 `7260ba9be5cc80e09d72a61160bc52849327c3fb54b64b5ecdf4cf9fb522b38`，本轮尚未运行绑定生成。证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/rework-575beb0/`；`quickjs.log` 和 `release.log` SHA-256 均为 `2c121be089c858d14d37a183375e135ad6d40b6cbc67dcd4fa762abe836c7733`，Web 输出为空。
- 判定：本轮不放行。需要队列执行上述命令，使用锁定绑定工具跑 Web 45 阶段，并冻结同输入候选，复测两端实际视口；按实测结果处理夹具的索引复用断言。

## 夹具先决检查（集成提交 a12261d）

- 输入提交 `a12261d020721def4c86e7b8f4514daad039ec21`；`git diff --quiet HEAD origin/rewrite/v2 -- Cargo.toml Cargo.lock crates third_party` 退出 0，本地 `origin/rewrite/v2` 为 `f7d3b22bba8b39e7b4ffb5db9357d542d478d756`。`git merge-base --is-ancestor d17fa99f7f575bec62db615d77a336ae4d7b911b HEAD` 退出 0。锁文件 SHA-256 `a0514c2051fe8dd32f25f0f68f4c6cf57e0be482fd1b5ed4f24f6c37ee7af210`。
- 失败项：`crates/me-ui-bridge/tests/canvas_script_coordinates.rs:146` 销毁 `stale`，第 147 行立即创建 `replacement`，第 148 行断言两者索引相同。CSC-11 要求覆盖同索引新代次，但不保证实体分配器下一次分配必然复用该索引。历史 Web 回放已在该断言中止（见本记录历史结果）；当前源码仍有相同假设。最小复现为在存在其他可复用实体索引的 World 中先 `despawn(stale)`，随后 `spawn` 一个实体并断言新旧索引相等。修正夹具应可靠构造同索引新代次，再验证陈旧实体行为。
- 按本任务明确的先决条件中止回放，未执行当前提交 QuickJS、Web 各 45 个阶段；两端各阶段结果均为未执行，非通过。未执行当前候选原生 Player 两档视口、Web Player 两档 CSS、backing 和真实指针回调；无本轮测试退出码或新产物指纹。请主程序修正夹具后重新安排同一集成版本验收。
- `git diff --quiet da694ab HEAD -- Cargo.toml Cargo.lock crates third_party` 和对应 `3851378` 命令均退出 1。两候选的 Cargo.lock 指纹均为 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`，不匹配当前输入；前者仅含 Editor。清单路径 `G:/work/github/MEgine/tmp/shared-release-candidates/da694ab/candidate.json`、`G:/work/github/MEgine/tmp/shared-release-candidates/3851378/candidate.json`，清单 SHA-256 分别为 `8942fa50a3767316f2b3265ceff07a8a4cedd565afd1364e19a7308759202d37`、`f1afeea552b58e3c6d18f51c9eeb9c91d35e59f7e3d7e8484aa44ac81e35dd62`。未复用或新建候选。

## 夹具修复后复验（集成提交 1e88bc4）

- 输入 `1e88bc45a295e7f46df34a9b57ed3e12db76555b`；本地 `origin/rewrite/v2` 为 `ab751fe0b6f09707ffa8addf4a8c3d30067cabaf`，`git diff --quiet HEAD origin/rewrite/v2 -- Cargo.toml Cargo.lock crates third_party` 退出 0。`Cargo.lock` SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- `crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 的 `replace_child` 使用 `despawn_no_free` 和 `spawn_at` 构造同索引新代次，明确断言索引相同和代次不同；阶段 20 发布正交视图后执行。静态检查不代替实际回放。
- 未找到当前输入匹配的冻结候选。`git diff --quiet 7a01828 HEAD -- Cargo.toml Cargo.lock crates third_party` 退出 1；旧候选不可复用。提交受管构建 `cargo build --release --locked --offline -p me-player --bin me-player --message-format=short`，截至记录时仍在排队，无退出码、产物或指纹，日志 `tmp/docs-artifacts/task_6fec6a38/run-1e88bc4/release.log`。
- QuickJS：`cargo test -q -p me-ui-bridge --test canvas_script_coordinates` 仍在受管队列中，无退出码；CSC-01～15 的 45 阶段均未执行，队列日志快照 `tmp/docs-artifacts/task_6fec6a38/run-1e88bc4/quickjs-queue.log`。`5c134a6` 的通过结果不能复用：`git diff --quiet 5c134a6 HEAD -- Cargo.toml Cargo.lock crates third_party` 退出 1。
- Web：`cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json` 仍在受管队列中，无退出码；45 阶段均未执行，输出 `tmp/docs-artifacts/task_6fec6a38/run-1e88bc4/wasm.jsonl`、`wasm.log`。`G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/tools/wasm-bindgen-0.2.130-x86_64-pc-windows-msvc/wasm-bindgen.exe --version` 退出 0，版本 0.2.130，SHA-256 `7260ba9be5cc80e09d72a61160bc52849327c3fb54b64b5ecdf4cf9fb522b38`；绑定和回放尚未执行。
- 原生 Player 两档视口、Web Player 两档 CSS 和 backing 尺寸及真实指针回调均未执行。风险：当前集成版本的双端行为和播放器输入尚无运行证据；待上述作业完成后取得退出码，冻结匹配候选并补齐逐阶段及播放器回执。本轮不放行。

## 2026-12-10 当前集成复核 cb46ff2

- 集成提交 `cb46ff27874a792e5c5600279e40eee93d16e888`；主干 `90c8e17bf470c00fa49c675da6cdb86adeb94899`。`git diff --quiet rewrite/v2 HEAD -- Cargo.toml Cargo.lock crates third_party` 退出 0；Cargo.lock SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`，Cargo.toml SHA-256 `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3`。
- 夹具 `crates/me-ui-bridge/tests/canvas_script_coordinates.rs:65` 使用 `despawn_no_free` 和 `spawn_at` 指定同索引新代次，不再假定下一次普通分配立即复用。第 141 行附近 Web 夹具需通过实际回放判定；本轮未取得运行结果。
- 共享目录 `G:/work/github/MEgine/tmp/shared-release-candidates/` 的 candidate.json 无当前集成提交或主干提交；旧候选不能证明输入匹配。另一受管 Release 作业 PID 82484，命令 `cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`，输入工作树及终态未确认，未重复提交 Release。当前无匹配候选指纹。
- QuickJS：`cargo test -q --locked --offline -p me-ui-bridge --test canvas_script_coordinates -- --nocapture`，队列进程 PID 11528，尚无退出码；日志 `tmp/docs-artifacts/task_6fec6a38/cb46ff2/quickjs.log` 显示等待构建锁。CSC-01～15 的 45 个阶段均未执行，不能判定通过。
- Web：`cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json`，队列进程 PID 66628，尚无退出码；输出 `tmp/docs-artifacts/task_6fec6a38/cb46ff2/wasm.jsonl`、`wasm.log`。编译和绑定未完成，CSC-01～15 的 45 个阶段均未执行。`wasm-bindgen --version` 退出 0，版本 0.2.130，工具 SHA-256 `7260ba9be5cc80e09d72a61160bc52849327c3fb54b64b5ecdf4cf9fb522b38`。
- 原生 Player 两档视口，以及 Web Player 两档 CSS、backing 和真实指针回调均未执行。等待上述作业终态、核对 Release 构建输入后，使用匹配候选补跑；旧版播放器证据不可视为当前版本通过。本轮不放行。

## 2026-12-10 固定 cb46ff2 完整复验

- 基准 `cb46ff27874a792e5c5600279e40eee93d16e888`。工作树已向前推进，使用 `git archive cb46ff27874a792e5c5600279e40eee93d16e888 | tar -xf - -C tmp/docs-artifacts/task_6fec6a38/baseline-cb46ff2/source` 建立临时源码快照，保持原工作目录并通过 `--manifest-path` 指向快照。锁文件 SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。之前 PID 11528、66628 已结束，未产生退出码；本轮重新入队且取得终态。
- 下文证据根 `tmp/docs-artifacts/task_6fec6a38/baseline-cb46ff2/`。QuickJS 命令 `cargo test --manifest-path tmp/docs-artifacts/task_6fec6a38/baseline-cb46ff2/source/Cargo.toml -q --locked --offline -p me-ui-bridge --test canvas_script_coordinates -- --nocapture`，退出 0。CSC-01～15 两档各 22 阶段及重启 1 阶段，合计 **45/45 通过**；CSC-11 两档明确输出陈旧句柄、替代实体查询与暂存写入通过。`quickjs.log` SHA-256 `ed442f42afce9257789bed869aa68ad3f641373806da52ca22b8474b6d3790e0`。附带 CLF-01～08 通过。
- Web 测试编译命令 `cargo test --manifest-path tmp/docs-artifacts/task_6fec6a38/baseline-cb46ff2/source/Cargo.toml --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json`，退出 0，`wasm-cargo.jsonl` SHA-256 `3b4ba7be7bf4c88ceadd428535898b3dfef26c0ead4bc4bab40fd169f75cce52`；WASM 输入 SHA-256 `d8f65bec2cd45a585915ee7a9816845cdfb3705a6255cd1ba0ea911f25fa64f1`。`crew-build -- <wasm-bindgen 0.2.130> --target nodejs --out-dir <证据根>/web-replay --out-name canvas_script_coordinates <WASM输入>` 退出 0；`node -e 'require(process.env.NODE_CSC_MODULE).run_canvas_script_coordinates(); ...'` 退出 0。CSC-01～15 两档各 22 阶段及重启 1 阶段，合计 **45/45 通过**；证据 `bindgen.log`、`node.log`，后者 SHA-256 `5009a46972bb67659c38af8cb688c9d48dc517287dcf5c81a432991e7472c826`。每阶段断言在夹具内执行，日志为汇总而非逐阶段独立打印。
- 同基准受管 Release 构建 `cargo build --manifest-path <证据根>/source/Cargo.toml --release --locked --offline -p me-player --bin me-player --message-format=short` 与同参数 `-p me-cli --bin me-cli` 均退出 0。冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/cb46ff2/candidate.json` SHA-256 `bbec70b34665f37af05517166f012e3484a542b3f60d577e90bbea420ff7d71b`；Player SHA-256 `cb7ad8cf7cf926011369231aa24c6360528198163192324c4a46f8c10a293c50`，CLI SHA-256 `157e17948fe1ad87400ee8f0cab405e3e64d6d5a8b1a65a347203818aef5d9a2`；日志 `release.log`、`cli.log`。
- 原生：`pwsh -File G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/verify-native-viewport.ps1 -Evidence G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38 -Candidate G:/work/github/MEgine/tmp/shared-release-candidates/cb46ff2`，Player 及断言均退出 0。A slot `(11,7,400,225)`、目标 `400×225`、DPI 1.25，回调标签 `CSC A 87.25,62.625 41,-24.5`；B slot `(36,24,639,351)`、目标 `639×351`、DPI 1.5，标签 `CSC B 150.75,99.375 56.5,-30.25`。证据 `native-viewport.run.json` SHA-256 `909d9145bdbfcfb0a8de75977a1616b2cb1d0bcd9af2c9f9330b3f0a9586f3a2`，及 `native-viewport.json`、`native-viewport.log`。
- Web Player：以冻结 CLI、`ME_ENGINE_ROOT=<证据根>/source`、`ME_WASM_BINDGEN_BIN=<0.2.130工具>` 执行 `crew-build -- <冻结CLI> build G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/viewport-probe --target web-wasm --release --out <证据根>/web-viewport-bundle`，退出 0；包内 `pkg/me_web_player_bg.wasm` SHA-256 `55d75d47977ffe1239a3239aec5d09b69e8fe8aeb9a1edf21cdc3e673f059d52`。执行 `python G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/verify-web-viewport.py <证据根>/web-viewport-bundle <证据根>`，浏览器及断言均退出 0。A CSS `320×180`、backing `400×225`、DPR 1.25，B CSS `426×234`、backing `639×351`、DPR 1.5；两档均记录 pointerdown、pointermove、pointerup，脚本回调验证像素分别为 `[0,255,0,255]`、`[255,255,0,255]`。证据 `web-viewport.json` SHA-256 `dc85dfd5c2dd32ae3612a8b0b756b27669b4aa52d6799b48c747799a40cffa40`、`web-viewport.log`、`web-package.log`。本轮指定范围通过。
