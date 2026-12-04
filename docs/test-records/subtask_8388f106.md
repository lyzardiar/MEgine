# subtask_8388f106 · 一维混合树可达依赖与严格 Cook 预检

按 `docs/designs/animator-blend-tree-1d.md` 第 1、5 节，依赖闭包从 Animator 默认状态沿普通转移和 Any State 转移展开，收集每棵可达树的全部子 Clip、已配置的 `motion_2d` 回退 Clip 以及这些 Clip 的 Sprite 帧。严格路径复用共享 `BlendTree1D::validate` 校验树结构，资源错误定位 Controller、状态与子行或回退字段。松散资产加载保留依赖故障，由共享运行时决定回退姿态。

## 变更路径

- `crates/me-scene/src/animation_2d/assets.rs` 提供可达依赖遍历、已打包 Motion 预检和 Sprite 来源诊断。
- `crates/me-cli/src/sprite_normals/authored.rs`、`crates/me-cli/src/sprite_normals/authored/motions.rs` 将可达 Motion 与 Sprite 帧纳入 Cook 和打包收集。`crates/me-cli/src/web_build/animation_tests.rs` 从生产 Cook 暂存结果构建 VFS 验证依赖。`crates/me-cli/Cargo.toml` 和 `Cargo.lock` 声明测试使用的工作区 `me-platform`。
- `crates/me-web-player/src/runner/frame.rs`、`crates/me-web-player/src/runner/sprites.rs` 在 Web VFS 启动时执行严格 Motion 检查并附加未来帧 Sprite 来源。Android 已调用共享 Motion 预检。
- `crates/me-anim/src/controller.rs`、`crates/me-anim/src/controller/blend_tree_1d.rs` 采用共享运行时子单 `37f484e` 的模型与校验实现。`crates/me-editor/src/tool_actions.rs` 和 `crates/me-editor/src/inspector_skinned_3d/tests.rs` 同步初始化可选字段，使候选可独立检查。

## 定向验证

- `cargo test --locked -q -p me-cli web_animation -- --nocapture` 退出码 0，2 通过、0 失败。确认零权重子 Clip 和回退 Clip 的源文件、sidecar、独有 Sprite 及 Cook 纹理可通过包清单和 VFS 读取，且不可达无效树仍被过滤。缺失的 VFS 子 Clip 被严格预检拒绝。重复阈值、缺失子 Clip、Sprite 或回退 Clip 均由普通 Cook 和 Web 打包预检拒绝，Web 退出码为 3。
- `cargo check --locked -p me-web-player --target wasm32-unknown-unknown --message-format=short` 退出码 0，Web Player 的 VFS 启动代码通过目标平台类型检查。
- `cargo check --locked -p me-web-player --target wasm32-unknown-unknown --message-format=short` 检查 Web VFS 启动入口。
- `git diff --check` 检查补丁空白。

## 待批次验证

共享 Release 候选的 Editor／Player 逐步对账与跨端回归由 QA 执行。定向用例以测试替身提供 Web bindings，执行真实依赖收集、Cook、暂存、清单和 VFS 解码。测试临时项目位于 `tmp/docs-artifacts/testing-batches/animation-clip-events/`，由暂存目录守卫回收。无原始产物入仓。
