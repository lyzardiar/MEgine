# task_e40018fd：2D 物理脚本读取验收

- 集成提交：`ab751fe0b6f09707ffa8addf4a8c3d30067cabaf`。执行 `git fetch origin rewrite/v2` 后，`FETCH_HEAD` 与其一致。
- 前置关系：`git merge-base --is-ancestor 62c13c8 HEAD` 和 `git merge-base --is-ancestor 18a761a HEAD` 均退出 0；`git merge-base --is-ancestor f0eb9da0 HEAD` 退出 1。
- 共享候选：`G:/work/github/MEgine/tmp/shared-release-candidates/da694ab/candidate.json` 属于另一源码提交，仅有 Editor，不能用于本次验收。未发现 `ab751fe0` 候选。当前尚未取得本次 Editor、Player 产物及指纹。
- 缺陷：集成版本未包含质量属性脚本 API。`rg -n 'getBodyMassProperties2D|body_mass_properties' crates/me-script/src crates/me-scene/src crates/me-web-player/src` 无匹配，退出 1。MP2-01～08 不能通过。
- 缺陷：`crates/me-web-player/src/runner/frame.rs:75` 在 `:85` 的物理同步前调用 `begin_play_session`；`crates/me-script/src/session.rs:126` 说明该调用执行初始 Awake/Enable，不满足 MP2-08 启动前发布要求。
- 测试缺口：`crates/me-physics/src/world2d/contacts/replay.rs` 有 CT2-01～09，未找到 CT2-10 配对忽略、退出与恢复回放。不得将前置合入当作 CT2-10 通过。
- 已入受管队列，尚无终态及退出码：`cargo build --release -p me-editor -p me-player --message-format=short`；`cargo test -q -p me-physics ct2_`；`cargo check -p me-web-player --target wasm32-unknown-unknown --message-format=short`；`cargo test -q -p me-scene point_velocity`。
- 未执行：PV2-01～10、CT2-01～10、MP2-01～08 的本次完整数值和时序对账；Editor Play、Cooked Player、浏览器 Web Player 同候选回放与 Web 启动发布验收。无原始运行回执。风险：缺少质量属性实现与启动同步，不能放行。
