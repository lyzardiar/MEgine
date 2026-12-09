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
