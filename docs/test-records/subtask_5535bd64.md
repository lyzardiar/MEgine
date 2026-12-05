# subtask_5535bd64 脚本场景请求与附加实体生命周期

## 变更范围

- `crates/me-script/src/host_api.js`、`sdk_behavior.d.ts`、`host_api/{dispatch,staging,web_dispatch}.rs` 接入附加场景加载、卸载和查询。Single 和 Additive 请求共用回调事务与挂起队列。
- `crates/me-script/src/{scene_switch,lib,session,lifecycle}.rs` 独立保存主场景和附加场景元数据，并在既有脚本会话中激活或析构指定实体的脚本槽位。调用方须在析构回调结束后立即移除对应实体。
- `crates/me-script/src/lifecycle_tests.rs` 覆盖首次 tick 前初始化、一次性析构、切换请求覆盖与异常丢弃、主场景实例与全局入口连续性。

## 单包定向验证

- `cargo test -q -p me-script --lib lifecycle_tests::` 退出码 0，44 通过、0 失败、31 筛除。A1、A3、A5 均包含脚本层断言。
- `cargo check -p me-script --target wasm32-unknown-unknown --message-format=short` 退出码 0。`me-project/src/active_lock.rs` 的 `options` 未使用警告来自依赖包的既有代码。
- `node --check crates/me-script/src/host_api.js` 和 `git diff --check` 均退出 0。

## 待批次验证

- Editor 和 Player 运行时宿主须在帧边界处理新增的三个 `SceneSwitchTarget` 变体，并更新附加场景元数据及调用实体生命周期入口。当前基线的 `crates/me-scene/src/scene_switch.rs` 仍只匹配原有三个变体，须与运行时宿主子单合并后执行双端 A1、A3、A5 和 Single 回归。
- WASM 脚本 API 的浏览器运行随集成验证。本次后台单包检查无新增本地产物留档。
