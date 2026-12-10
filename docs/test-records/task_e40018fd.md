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
