# task_edfa4982 Canvas 脚本强制布局刷新验收

- 检查提交：`abcd4a34215897c8aef97564b4e8f42439857ab6`；检查时主工作区 `rewrite/v2` 为 `bd338c0c218b972e95b1453f3b79db9cb2c12868`，前者是后者祖先。`git diff --stat HEAD bd338c0 -- crates Cargo.lock Cargo.toml` 无输出。
- 目标：Windows x86_64 MSVC Release、默认 features；Editor、Native Player、Web WASM、QuickJS。未生成本次候选或指纹。已检查共享候选 `da694ab`，其源码和 Cargo.lock 与本任务不同，且仅有 Editor，不能复用。共享目录中无对应提交候选。
- 检查文件：`docs/designs/canvas-script-layout-flush.md`、`crates/me-ui-bridge/tests/canvas_script_coordinates.rs`、`crates/me-ui-bridge/tests/fixtures/canvas_script_layout_flush.rs`、`canvas_script_layout_flush.js`、`canvas_script_layout_flush_world.rs`。
- 静态检查：`git diff --check` 退出 0。以 Node `new Function('return (' + source + ')')` 解析 JS 夹具对象表达式退出 0。直接 `node --check` 不适用：文件是对象表达式而不是独立脚本，退出 1；首次错误包装也退出 1，改正包装后通过。
- 执行：`cargo test -p me-ui-bridge --test canvas_script_coordinates -q -- --nocapture` 进入受管队列；等待期间无测试输出，取消后退出 1，未开始测试，不能认定通过。错误测试目标 `--test canvas_script_layout_flush` 在队列中取消，退出 1，未实际运行。
- CLF-01～08：夹具包含各用例及正常帧命中断言，但 QuickJS、Web WASM、Editor Play、Native Player 均无本次实测逐帧回执，全部未验收。ScrollRect 定向回放及渲染、输入、脚本嵌套次数亦未验证。
- 缺陷：`crates/me-ui-bridge/tests/fixtures/canvas_script_layout_flush.rs:142` 的 CLF-05 脚本重入在外层调用前单独持锁执行；`:45` 测量钩子仅调用 `source.try_enter()` 并检查事先复制的快照，未在外层测量期间执行脚本刷新及即时查询。因此不满足规格的实际嵌套重入及零额外回调验证。
- 测试入口缺口：`crates/me-ui-bridge/tests/canvas_script_coordinates.rs:229` 的 native main 只运行组件夹具；尚未发现将 CLF 夹具接入 Editor Play 或 Native Player 的回放入口。不能以组件夹具代替双端运行回执。
- 待补：同一集成提交受管 Release 冻结 Editor、Player 和 Web WASM 指纹；实现真实重入及双端回放探针；重跑 CLF-01～08、ScrollRect、Canvas 命中和正常帧绘制并记录逐帧结果。

## 返工复验（集成提交 9caa015）

- 本工作树 `a984109d6ecfdcf7f2109cc6289c8be6d6589177` 的 `crates/`、`Cargo.toml`、`Cargo.lock` 与主工作区 `9caa015cd35918a580c6e225e45dba14b25bcabf` 一致。新候选 `7a01828` 不含布局刷新源码，不可复用。
- `cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates -q -- --nocapture`：退出 1。`crates/me-scene/src/format/legacy/v14/particle_v17.rs:64:9`：E0063，`ParticleSystem2D` 初始化缺少 `ring_buffer`。CLF 回放未运行。
- `cargo test --locked --offline -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=short`：退出 1，同一 E0063。没有 WASM 产物或指纹，Web 回放未运行。
- `cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`：退出 1，`me-scene` 16 项编译错误。包括 `crates/me-scene/src/format.rs:24:106` 未解析 `me_physics::ConstantForce2D`、`crates/me-scene/src/prefab_diff/fields.rs:133:119` 无 `ring_buffer` 字段、`crates/me-scene/src/constant_force_2d_probe.rs:236:15` 无 `center_of_mass` 字段。构建依赖接口不一致；需先修复并以同一源码提交重试。
- 实测结论：候选未生成；Editor／Player 指纹不存在。四端 CLF-01～08、逐帧回执、ScrollRect 和 Canvas 命中均未执行。不能用旧候选认定通过。此前 CLF-05 测试夹具的真实嵌套重入覆盖缺口仍存在。

## 返工核查（集成提交 676cfc48）

- 当前 `676cfc48e03633ee75b64cd1166b626137dbaf0a` 的业务源码与远端 `rewrite/v2` 的 `3a1e8ab7f4d48d33b3a962499cfcbc7d644eac64` 一致，差异仅为本任务旧记录。两个前置提交 `42bf6c2`、`bc72a65` 均为当前提交的祖先。`Cargo.lock` SHA-256：`3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- 检查主工作区共享候选清单，未发现与当前 `crates/`、根清单及锁文件相同的候选。`da694ab` 仅有 Editor，且源码及锁文件不同。未冻结本次候选，Editor、Player 和 Web WASM 指纹不存在。
- `cargo check --locked --message-format=short -p me-scene -p me-script -p me-ui-bridge`：受管队列报告等待前置编译释放锁，本单没有开始编译。等待后终止本单排队进程，退出码 -1；日志 `tmp/docs-artifacts/task_edfa4982/check-676cfc48.log`。不能判断三包编译通过或失败。
- 上游 `docs/test-records/task_698e615a.md` 报告 QuickJS CLF 8/8，CLF-05 在外层垂直测量时实际嵌套调用，返回 `reentrant`，外层 `fresh`，随后 `unchanged`。当前源码中 `crates/me-ui-bridge/tests/fixtures/canvas_script_layout_flush.rs:45` 已调用脚本续体；本记录早期关于该夹具没有真实嵌套的缺陷结论不再适用。该上游回执不等于当前候选四端验证。
- 未执行：本次 CLF-01～08 四端逐帧回放、ScrollRect 和 Canvas 命中回归、CSO 绘制与点击顺序/活动捕获/Stop 恢复，以及 Release 构建。未找到 Editor 或 Player 的 CLF 专用回放入口；`crates/me-ui-bridge/tests/canvas_script_coordinates.rs:247` 目前运行组件夹具。需补齐或提供双端逐帧入口，并在定向编译通过后冻结候选执行。

## 本轮集成检查（a5bea29）

- 集成基线 `a5bea29fff5486ce564e518b7f486231d0fd7975`；本分支 `d1a86916f1f8c805bd61ed5eb08217dd7ec03d5b` 与基线只差本记录，业务源码和锁文件一致。
- `cargo check --locked --message-format=short -p me-scene -p me-script -p me-ui-bridge`：退出 0。日志 `tmp/docs-artifacts/task_edfa4982/check-a5bea29.log`。`me-physics` 的 `fetch_update` 弃用和 `me-ui-bridge` 的未使用导入各产生警告。
- 同基线默认候选 `G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/candidate.json`：构建退出 0，Editor SHA-256 `01e2e0860f45b170751340e6f7c003b5aaeef7fbaa0a21c424858bcc2512adb0`，Player SHA-256 `b4ab8577b91c117bfaa30cbec1fc0cfff92207f2c8d5d0d0aaefe58eba2cb564`。配置为 default，未启用 `canvas-layout-replay`，不满足 CLF 逐帧入口，不能当作本批回放候选。
- `cargo build --locked --release -p me-editor -p me-player --features me-editor/canvas-layout-replay,me-player/canvas-layout-replay --message-format=short`：受管队列排队中，尚无退出码，日志 `tmp/docs-artifacts/task_edfa4982/release-a5bea29.log`。不得判定成功或失败；不得覆盖默认候选。需追踪终态并按特性单独冻结。
- 未执行：带特性 Editor／Player 候选冻结、Web WASM 构建与指纹、CLF-01～08 四端逐帧回放、ScrollRect 与 Canvas 命中、同候选 CSO 顺序／捕获／Stop。上游 CLF-05 实际嵌套刷新通过回执见 `docs/test-records/task_698e615a.md`，不代替本批四端结果。

## 最新集成验收（2746eca）

- 集成提交 `2746ecaffd53a66f3393b556f2eac771065cee79`，实际构建工作树提交 `66f301f7c64d89586495db7921e275a2019da1a5`。`git diff --name-only HEAD rewrite/v2 -- . ':!docs'` 无输出。CLF-05 夹具提交 `42bf6c2` 和 CSO 合入提交 `9958d18` 均为祖先。Cargo.lock SHA-256 为 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- 既有清单无匹配当前源码及 `canvas-layout-replay` 的 Release 产物。此前 `a5bea29` 带特性日志已进入编译，末尾停在 Player 警告，无终态或候选指纹。两个提交的 Cargo 构建输入有 18 个文件差异。旧记录中的退出 `-1` 为排队取消，编译未执行。
- `cargo check --locked --message-format=short -p me-scene -p me-script -p me-ui-bridge` 退出 `0`。三包定向类型检查通过。`check-2746eca.log` SHA-256 `6ac9d2b176d633039a6f73872d387ad51bd06492233e7f0e2a5b98fdd806580b`。日志和逐帧证据目录为 `tmp/docs-artifacts/task_edfa4982/`。

### 复现命令

在仓库根目录运行。`$out` 为本任务证据目录的绝对路径。`$candidate` 指向共享清单所在目录。`$bindgen` 指向版本 0.2.130 的可执行文件。

```powershell
cargo build --locked --release -p me-editor -p me-player --features me-editor/canvas-layout-replay,me-player/canvas-layout-replay --message-format=short
cargo build --locked --release -p me-web-player --lib --target wasm32-unknown-unknown --features canvas-layout-replay --message-format=short
crew-build -- $bindgen --target nodejs --out-dir "$candidate/web-node" --out-name clf-web "$candidate/me_web_player.wasm"
cargo test --locked -q -p me-ui-bridge --features canvas-layout-replay --test canvas_script_coordinates -- --clf-jsonl "$out/component.jsonl"
& "$candidate/me-editor.exe" --nographics --verify-canvas-layout-flush "$out/editor-play.jsonl"
& "$candidate/me-player.exe" --nographics --verify-canvas-layout-flush "$out/native-player.jsonl"
node scripts/replay-canvas-layout-flush-web.mjs "$candidate/web-node/clf-web.js" "$out/web-wasm.jsonl"
python "$out/compare-clf.py" $out

cargo test --locked -q -p me-ui-bridge --features canvas-layout-replay --test canvas_script_coordinates -- --cspos
cargo test --locked -q -p me-ui-bridge --features canvas-layout-replay --test canvas_scrollbar_runtime --test canvas_raycast_all
& "$candidate/me-editor.exe" --nographics --verify-canvas-raycast-all
& "$candidate/me-player.exe" --nographics --verify-canvas-raycast-all

cargo run -q --locked -p me-ui-bridge --example canvas_sibling_order_replay -- --write-project "$out/cso-project"
& "$candidate/me-editor.exe" --nographics --verify-canvas-sibling-order "$out/cso-project"
& "$candidate/me-player.exe" --project "$out/cso-project" --headless-capture "$out/cso-player.png" --width 320 --height 200 --frames 0 --canvas-event-script "$out/cso-project/player-replay.ron"
```

### Windows Release 与原生回放

- Windows x64 MSVC Release 构建退出 `0`，耗时 9m 47s，日志 `release-native-2746eca.log`。两份程序冻结在 `G:/work/github/MEgine/tmp/shared-release-candidates/2746eca/canvas-layout-replay/`。Editor SHA-256 `5422822414a8a6db9a3254d2e02fc1f59e08ec7410bafd0572e7252a7c953393`，Player SHA-256 `b41c195a2289763092fbb8ba2fb85c063602bd3a6b5f54f69dd83b42f8a020fd`。
- Native Player CLF-01～08 退出 `0`，8/8 通过，50 条 JSONL、48 个检查点。`native-player.jsonl` SHA-256 `0f4a86eac57c48704f9cbe9f599200b37eee409ced80e43da2ade15c29cd64ad`。独立断言核对 CLF-02 两种文本路径的命中与绘制高度，以及 CLF-05 垂直测量宽 76、深度 1 实际刷新保留 R1、外层发布 R3 和后续 `unchanged`。
- **Editor Play CLF 入口失败。** 同一冻结 Editor 两次均退出 `-1073741571`（Windows `0xC00000FD`）。日志 `editor-play-2746eca.log` 和 `editor-play-retry-2746eca.log` 均为 `thread 'main' has overflowed its stack`。`editor-play.jsonl` 仅有 `stage=start`，SHA-256 `372dd9ded7d8096a006929bc2fc788d48fd190ccc9f6f89eb3fab680d97cc2a4`。CLF-01～08 在此端均未取得判定，四端对账门禁失败。`crates/me-editor/src/headless.rs` 的 CLF 分派在主线程执行。可参考 `crates/me-editor/src/headless_canvas/sibling_order.rs` 现有 8 MiB 后台线程入口修复，再重跑冻结 Editor 的无头命令。
- Canvas 命中：冻结 Editor 和 Native Player 各执行 `--nographics --verify-canvas-raycast-all`，均退出 `0`，各通过 CRA-01～10。日志 `cra-editor-2746eca.log`、`cra-player-2746eca.log`。

### QuickJS、ScrollRect 与 CSO

- 三个定向测试目标使用 `cargo test --locked -q -p me-ui-bridge --features canvas-layout-replay --test canvas_script_coordinates --test canvas_scrollbar_runtime --test canvas_raycast_all --no-run --message-format=json` 一次编译，退出 `0`。随后直接运行 Cargo 返回的可执行文件。各文件路径和 SHA-256 见 `test-binaries-2746eca.json`。
- QuickJS CLF-01～08 退出 `0`，8/8 通过，50 条 JSONL、48 个检查点。`component.jsonl` SHA-256 `1802c8f8a790bd19209fc1e49f434850db9ac9c106ca9a0d6d4dd177fb2fe4a9`。`compare-clf.py` 对 QuickJS 和 Native Player 的检查点逐字段对账，退出 `0`，见 `compare-component-native-2746eca.json`。
- QuickJS ScrollRect `--cspos` 退出 `0`，CSPOS-01～10 通过。Scrollbar 10 通过、0 失败，退出 `0`，含旧版滚轮与拖拽、捕获取消、裁剪和尺寸变更。QuickJS CRA-01～10 通过，退出 `0`。日志分别为 `scroll-script-2746eca.log`、`scrollbar-2746eca.log` 和 `canvas-hit-2746eca.log`。
- CSO 夹具生成退出 `0`。冻结 Player 的 CSO-01、06、02 各通过。GPU 点 `(80,80)` 依次为蓝、红、红，A/B 累计点击依次为 `0/1`、`0/1`、`1/1`。冻结 Editor 的 CSO-08 退出 `0`。Stop 前确认捕获 A，Stop 恢复同级稀疏键、父引用、dirty 和 Undo/Redo。作者场景 BLAKE3 保持 `7a26b3dc1086cc02d72d53a25f3d636f97d1cef36ba07c5ab3d63581124fe0dc`。重新进入 Play 的孤立抬起无点击，新点击命中 B。日志 `cso-editor-2746eca.log`、`cso-player-2746eca.log`，原帧 `cso-player-CSO-{01,06,02}.png`。CSO 的 QuickJS 和 Web 见证引用 `docs/test-records/task_e4bd92aa.md`。
- 原始回执也存于主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_edfa4982/`，供任务工作树回收后复核。

### Web WASM 和门禁结论

- Web WASM Release 构建和 `wasm-bindgen 0.2.130` 均退出 `0`。共享 `tmp/shared-release-candidates/2746eca/canvas-layout-replay/candidate.json` SHA-256 `195469eb3c330efa9b0727c2b1dc8c9fa9e4504c4460971a09287006bb0d72bd`。清单 7 个产物的大小和 SHA-256 复核通过。原始 `me_web_player.wasm` SHA-256 `b20322448f2ab28a73266b742af52f93c51b804e6284fe32939b5caedb023ac3`。Node 载入的 `web-node/clf-web_bg.wasm` SHA-256 `4517ed0f31d730fd39d8d3d2e52713da13eb70b20f07537a6560610387136ec6`。
- Web 回放退出 `0`，CLF-01～08 全通过，50 条 JSONL。`web-wasm.jsonl` SHA-256 `9c8ca977b7f21add662b4da977557570ad8925548e156410cd88dda6e29739be`。日志 `release-web-2746eca.log`、`bindgen-2746eca.log`、`web-wasm-2746eca.log`。
- `python "$out/compare-clf.py" $out component native-player web-wasm` 退出 `0`，三端 48 个检查点逐条一致。对日志中的预期 CLF-06 回滚诊断仅比较出现次数和消息正文。CLF-02 换行及折行均从未命中切换到命中 T，绘制矩形高度由 20 变为 40。CLF-05 均记录外层测量宽 76，测量期间实际调用脚本续体，深度 1 返回 `reentrant` 并保留 R1，外层返回 `fresh` 并得 R3，随后 `unchanged`。正常帧只在后续发布点切到 R3。现有 JSONL 无同步刷新期间的独立渲染提交和输入分发计数。
- **四端验收失败。** `python "$out/compare-clf.py" $out` 退出 `1`，缺失 Editor 完成回执，见 `compare-four-hosts-2746eca.log`。本单结案判定为共享候选已冻结、三个宿主各 8/8、Editor 启动失败、ScrollRect／Canvas 命中和定向 CSO 通过。请修复 Editor 无头入口并在包含修复的候选上复验四端。

## 复验：18e394e（2026-12-10）

- 集成 `18e394edb643fb111784473a347aadf606733dc0`；执行工作树 `9cfe55962242b9799c2fd6445790abbb2e6a1410`，与集成提交的非文档源码一致。与 `2746eca` 的非文档差异仅为 `crates/me-editor/src/headless_canvas_layout_flush.rs`。Cargo.lock SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- `cargo check --locked --message-format=short -p me-scene -p me-script -p me-ui-bridge`：退出 0；`tmp/docs-artifacts/task_edfa4982/check-18e394e.log` SHA-256 `5f74d26fd1d292fb46cadd87af50c404534272f282f69f5a9acd943e1136c7a9`。有未使用导入警告。
- `cargo build --locked --release -p me-editor -p me-player --features me-editor/canvas-layout-replay,me-player/canvas-layout-replay --message-format=short`：退出 0，日志 `tmp/docs-artifacts/task_edfa4982/release-18e394e.log`。Windows x64 MSVC Release 清单 `G:/work/github/MEgine/tmp/shared-release-candidates/18e394e/canvas-layout-replay/candidate.json` SHA-256 `e2db68dda4e8f3b6c7a6f20db7ec191c5fbd82a9bd6733ba87f0e345385b0025`。Editor SHA-256 `04544d2329e02c8b031341eb8ef6ecf2780769358c542b8d089d75567ef0fd64`；Player SHA-256 `fffeca0ad715f40ea773ed7269a7f9e7c65dba11546e0b3dbe845920442a67ff`。Web 源码和锁文件未变，复用 `2746eca` 构建的 WASM，SHA-256 `b20322448f2ab28a73266b742af52f93c51b804e6284fe32939b5caedb023ac3`；清单中 7 个产物的 SHA-256 全部复核通过，Web 各文件指纹与旧清单一致。
- 下列命令中 `$d` 为上述候选目录，`$o` 为 `tmp/docs-artifacts/task_edfa4982` 的绝对路径。Editor `& "$d/me-editor.exe" --nographics --verify-canvas-layout-flush "$o/editor-play.jsonl"`、Player `& "$d/me-player.exe" --nographics --verify-canvas-layout-flush "$o/native-player.jsonl"`、Web `node scripts/replay-canvas-layout-flush-web.mjs "$d/web-node/clf-web.js" "$o/web-wasm.jsonl"` 均退出 0。QuickJS 复用源码未变的 `component.jsonl`。`python "$o/compare-clf.py" $o` 退出 0：四端各 CLF-01～08 为 8/8，48 个检查点逐字段一致，报告 `compare-four-hosts-18e394e.json`。CLF-05 在垂直测量宽 76 时脚本实际重入，内层 `reentrant` 保留 R1，外层 `fresh` 发布 R3，后续 `unchanged`。
- 规格证据缺口：`crates/me-ui-bridge/src/canvas_layout_flush_replay.rs:154` 至 `:158` 只记录刷新事件、宽度、标记和诊断；`:243` 至 `:267` 未计数同步刷新期间的渲染提交、输入分发及额外脚本回调，却输出 `extra callbacks=0`。故不能证实 `docs/designs/canvas-script-layout-flush.md:80`、`:85` 的零额外回调和零渲染／输入次数，CLF-05 完整验收未通过；需加实际计数探针后同候选复验。四端 8/8 是现有夹具断言结果，不代表该缺口已通过。
- Canvas 命中：同候选 Editor 和 Player 分别执行 `--nographics --verify-canvas-raycast-all`，各退出 0、CRA-01～10 通过，日志 `cra-editor-18e394e.log`、`cra-player-18e394e.log`。ScrollRect 复用 `2746eca` 未变源码回执：CSPOS-01～10 与 scrollbar 10/10，均退出 0，日志 `scroll-script-2746eca.log`、`scrollbar-2746eca.log`。
- CSO：`& "$d/me-editor.exe" --nographics --verify-canvas-sibling-order "$o/cso-project"` 与 `& "$d/me-player.exe" --project "$o/cso-project" --headless-capture "$o/cso-player-18e394e.png" --width 320 --height 200 --frames 0 --canvas-event-script "$o/cso-project/player-replay.ron"` 均退出 0。Player CSO-01、06、02 像素和点击检查通过；Editor CSO-08 活动捕获、Stop 恢复和重新进入 Play 点击通过。日志 `cso-editor-18e394e.log`、`cso-player-18e394e.log`。QuickJS／Web 见证沿用 `docs/test-records/task_e4bd92aa.md`。
- 所有相对日志和原帧均在 `tmp/docs-artifacts/task_edfa4982/`。历史 `2746eca` 三端证据保留。除上述计数缺口外，本批已执行项目无失败。

## 复核：2a9fb0b（2026-12-10）

- 集成提交 `2a9fb0b7260c133486943d9423ef419d012dfbbc`，同步工作树提交 `43cadfb8f6751eef66f474ea69c9e73943056546`。与 `18e394e` 相比，构建输入已有物理等源码变动；共享目录仅 `18e394e` 和 `2746eca` 的候选启用 `canvas-layout-replay`，不能作为本集成提交的候选。`90c8e17` 为默认 features，亦不可用。未生成新候选或新二进制指纹。
- 计数探针尚未合入：`crates/me-ui-bridge/src/canvas_layout_flush_replay.rs` 的 `invoke` 回执只记录 phase、flushes、vertical_widths、marker、diagnostics；CLF-05 断言没有渲染提交、输入分发和额外脚本回调的实际计数及正对照，末尾 `extra callbacks=0` 为固定字符串。该文件相对 `18e394e` 未变。文件 SHA-256 `0f3a45b541e353351910a692dafe775bcb0b4324dc8846f93b0d3f7c8d71dca`。因此 CLF-05 计数门禁失败，须由程序补齐测量窗口、三项实际计数和正对照。
- `cargo check --locked --message-format=short -p me-scene -p me-script -p me-ui-bridge`：在 `cb34884` 和同步后的 `2a9fb0b` 各尝试一次，均仅输出受管队列等待提示；因主干更新和队列持续等待分别取消，外层进程退出 1，编译未执行，不能视为编译失败或通过。日志 `tmp/docs-artifacts/task_edfa4982/check-cb34884.log`、`tmp/docs-artifacts/task_edfa4982/check-2a9fb0b.log`。
- 保留 `18e394e` 的四端各 8/8、48 检查点一致和 ScrollRect、Canvas 命中、CSO 证据，见上节；其清单 SHA-256 再次核对为 `e2db68dda4e8f3b6c7a6f20db7ec191c5fbd82a9bd6733ba87f0e345385b0025`。这些结果不证明新集成提交或计数要求通过。
- 未执行：本集成提交的 Release 冻结、Web WASM 指纹、四端回放和受影响回归。探针合入后，在一致源码上先完成三包检查，复用指纹匹配的带特性共享候选或按上节命令构建一次，再验证 CLF-05 三项计数、测量窗口、正对照及受影响回归。

## 探针合入前复核（2026-12-10）

- 主干 `2a9fb0b7260c133486943d9423ef419d012dfbbc`；`agentcrew/task_331a361d` 当前指向 `cb34884fe81ab9fb1b47fd88124114431faed58b`，未包含探针交付提交。主干 `canvas_layout_flush_replay.rs:267` 仍输出固定 `extra callbacks=0`。本次未执行探针复验，按要求须待该任务合入后执行。
- 新出现的 `G:/work/github/MEgine/tmp/shared-release-candidates/cb34884/candidate.json` 记载 Release 构建退出 0，但 features 为 `default`，而且该源码与当前主干存在 `crates/me-scene/src/overlap_point_2d_probe.rs` 差异；不能用于本单带 `canvas-layout-replay` 的当前集成候选。未新建候选，也未新增构建或测试结果。既有 `18e394e` 证据保持不变。
- 检查命令：`git log -1 --format='%H %s' agentcrew/task_331a361d`、`git diff --name-only cb34884 rewrite/v2 -- crates Cargo.toml Cargo.lock`、`git diff --check`，均退出 0。后续按上节复验命令和计数要求执行。

## 探针合入复验：a72559f（2026-12-10）

- 固定集成提交 `a72559fc02ca311c2aaf99e015fda2fcf22ed852`，构建工作树 `79e9d0c2d4522bba207bfca32cec854dce8c5b0a`；构建输入与该集成提交一致，包含探针 `7d501d8`。验收期间主干前进至 `a713f29`，其三处物理相关源码与本候选不同，不能将本候选标记为新主干产物。
- `cargo check --locked --message-format=short -p me-scene -p me-script -p me-ui-bridge`：退出 0；日志 `tmp/docs-artifacts/task_edfa4982/check-a72559f.log` SHA-256 `69054729cb2a2a46c9b0e57c1c8cffc33c82ac68296963ab41f1b49de3aeca1f`。
- `cargo build --locked --release -p me-editor -p me-player --features me-editor/canvas-layout-replay,me-player/canvas-layout-replay --message-format=short` 及 `cargo build --locked --release -p me-web-player --lib --target wasm32-unknown-unknown --features canvas-layout-replay --message-format=short`：均退出 0；`crew-build -- <wasm-bindgen-0.2.130> --target nodejs --out-dir <candidate>/web-node --out-name clf-web <candidate>/me_web_player.wasm` 退出 0。日志分别为 `release-a72559f.log`、`web-build-a72559f.log`、`bindgen-a72559f.log`。
- 共享候选 `G:/work/github/MEgine/tmp/shared-release-candidates/a72559f/canvas-layout-replay/`；`candidate.json` SHA-256 `a31f4118218e94a93667f5fe4d567d62d3a7b163afe229753036268225551007`。Editor `8e7186a91ca658c2c6c54d3d383f44f020391d8f1b204504e848ef33001ea588`；Player `f949a6577c7c8a57bbf8a32bc04f63be902b54170812985802f60bdb0e4c7cb5`；原始 WASM `969c0be70865cc7081c0112283d3447b2fcc9689e38419f3fd071fc835d8c985`；Node WASM `c70b30064f969b301e8f52fe68400cc0eba5853386048e9acefe50d2d2441417`。
- 沿用上节四端命令，将输出名改为 `component-a72559f.jsonl`、`me-editor-a72559f.jsonl`、`me-player-a72559f.jsonl`、`web-wasm-a72559f.jsonl`。四端进程均退出 0，CLF-01～08 各 8/8，51 条回执；`python tmp/docs-artifacts/task_edfa4982/compare-clf.py tmp/docs-artifacts/task_edfa4982 component-a72559f me-editor-a72559f me-player-a72559f web-wasm-a72559f` 退出 0，49 检查点逐字段一致，报告 `compare-four-a72559f.json`。
- `python tmp/docs-artifacts/task_edfa4982/verify-counts-a72559f.py` 退出 0，四端各三个测量窗口的 before/after 一致，渲染提交、输入分发、脚本回调增量均为 0；驱动回调、离屏渲染和指针分发正对照分别仅使对应计数增加 1。CLF-05 垂直测量宽 76 期间实际重入，内层保留 R1、外层发布 R3，重复刷新 unchanged。日志 `verify-counts-a72559f.log`。
- 同候选 Editor／Player `--nographics --verify-canvas-raycast-all` 均退出 0，CRA-01～10 通过。Editor `--nographics --verify-canvas-sibling-order <cso-project>` 和 Player `--project <cso-project> --headless-capture <cso-player-a72559f.png> --width 320 --height 200 --frames 0 --canvas-event-script <cso-project>/player-replay.ron` 均退出 0；CSO-01、06、02 通过，采样点颜色蓝、红、红；Editor CSO-08 捕获、Stop 恢复及重新进入 Play 点击通过。日志和原帧均位于 `tmp/docs-artifacts/task_edfa4982/`。
- ScrollRect `cargo test --locked -q -p me-ui-bridge --features canvas-layout-replay --test canvas_script_coordinates -- --cspos` 退出 0，CSPOS-01～10 通过；`cargo test --locked -q -p me-ui-bridge --features canvas-layout-replay --test canvas_scrollbar_runtime --test canvas_raycast_all` 退出 0，Scrollbar 10 通过、0 失败，QuickJS CRA-01～10 通过。日志 `scroll-script-a72559f.log`、`scroll-hit-a72559f.log`。
- 候选清单 7 个文件的大小和 SHA-256 均复核通过。本次固定候选验收无失败和未执行项；`18e394e` 的原有证据保持不变。
