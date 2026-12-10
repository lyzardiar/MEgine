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
