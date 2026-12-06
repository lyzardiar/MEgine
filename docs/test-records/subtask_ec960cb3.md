# subtask_ec960cb3 · Mixer v2 模型迁移与 Cook 预检

依据 `e3e688d` 中的 `docs/designs/audio-mixer-group-reverb.md` §1、§4。本单覆盖 RV-01 的配置兼容与只读检查，以及 RV-07 的生产打包预检与包根配置。

## 变更路径

- `crates/me-project/src/audio_mixer.rs` 定义分组混响、v1 只读升级和 v2 校验。显式保存使用 v2，空插入省略字段，沿用原子写入和受阻文件保护。
- `crates/me-cli/src/audio_mixer_pack.rs` 的生产预检复用模型校验，保留源 RON 的字节。桌面与 Web、Android 共用该入口。开发缓存 `me-cli cook` 沿用既有导入行为。
- `crates/me-editor/src/audio_mixer_actions.rs`、`crates/me-editor/src/headless_audio_mixer_ui.rs` 的旧构造填入 `reverb: None`。
- `crates/me-project/tests/audio_mixer.rs`、`crates/me-cli/tests/audio_cook.rs` 增加迁移、保存、旧格式与打包回归断言。

## 定向校验

- `git diff --check`、`git diff --cached --check` 退出 `0`。文档暂存区仅含本分片。
- `cargo test -q -p me-project --test audio_mixer` 退出 `0`，3 通过、0 失败。覆盖旧别名、显式／隐式 v1、v1 插入字段拒绝、读后磁盘字节、v2 保存省略字段、v2 参数边界与非有限值、Master 插入、高版本分类及写保护。
- `cargo test -q -p me-cli --test audio_cook audio_mixer_` 退出 `0`，2 通过、0 失败、3 过滤。Windows 打包对显式／隐式 v1、无插入／有插入 v2 均退出 `0`，逐字节比对源 RON 与包根 RON（含 BOM、注释和 CRLF），删除源文件后重建验证包内仍缺失。语法损坏、路由非法、高版本、非法 Wet、非法 Decay、Master 插入及 v1 插入共 7 类输入在 Windows、Web、Android 上均退出 `3`（21 次），无新包、无导入副作用，且 Windows 的既有包保持原样。

## 集成待测与风险

- 运行时子单负责 `crates/me-audio/src/mixer_tests.rs` 中的构造字面量和实际混响处理。Editor 作者子单需将 `crates/me-editor/src/headless_audio_mixer.rs` 中高版本夹具硬编码的 `schema_version: 1` 替换目标适配 v2，否则该用例会把合法配置误当成未来版本夹具。
- 待共享候选执行 RV-01 的 Editor／Cooked Player 干声逐位比对、RV-07 的作者交互及 Player 从包根读取。相关实测产物按 QA 验收任务 ID 存入 `tmp/docs-artifacts/`。
- 定向 Rust 测试生成的源工程与包位于各用例的临时暂存目录，用例结束后自动清理。本单无持久本地产物。
