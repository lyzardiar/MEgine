# subtask_aff69d59 · 接入生产 Cook 混音预检与配置入包

## 变更范围

- `crates/me-cli/src/audio_mixer_pack.rs` 通过 `me_project::audio_mixer::read_mixer_ron` 预检并保留原始 RON。读取或校验失败映射为 `AudioMixerPreflightFailed`，进程退出码为 `3`。
- `crates/me-cli/src/main.rs`、`build_cmd.rs`、`package_output.rs` 在 Windows 构建修改缓存前完成预检。发布清单记录混音载荷指纹，旧配置移除后重建时清理仍与清单指纹匹配的旧载荷。
- `crates/me-cli/src/web_build.rs` 和 `android_payload.rs` 在生产 Cook 前读取混音配置，并在生成现有索引前将原文写到逻辑包根 `ProjectSettings/AudioMixer.ron`。工程缺文件时不生成混音载荷。
- `crates/me-cli/src/cook.rs` 和 `crates/me-hub/src/cache_tx.rs` 经审查。独立 `cook` 与 Hub 通过 `MENGINE_HUB_LOCK_TX` 委托的 `cook --clean` 仍走开发缓存路径。此次没有修改 Editor 的坏文件降级逻辑。

## 本次快检

| 命令 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 `0`。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <本单 Rust 文件> \| Out-Null` | 退出 `0`，用于解析检查。 |
| `cargo check -p me-cli --tests --message-format=short` | 共享接口仍未合流，结束受管队列中的排队进程，外层命令退出 `1`。编译未启动。 |

## 合流后定向验证

当前隔离分支缺少 `crates/me-project/src/audio_mixer.rs`，由主程序合入共享接口后使用共享 `target/` 执行：

```powershell
cargo test -q -p me-cli --bin me-cli --test audio_cook audio_mixer
```

- `crates/me-cli/tests/audio_cook.rs` 校验损坏 RON、自环路由和未来 schema 在 Windows、Web、Android 上均退出 `3`，保全已有输出、不发布新包、不写资产侧车或 `Library`。同时覆盖 Windows 合法文本按原字节入包、重建清理旧配置、旧工程独立 Cook 和构建均退出 `0`，以及坏配置不阻塞开发 Cook。上述数字是断言期望，尚未实测。
- `crates/me-cli/src/web_build/animation_tests.rs` 和 `crates/me-cli/src/android_payload/tests.rs` 校验索引中的包根路径与指纹。在预检后改坏源文件，确认暂存使用此前通过校验的文本。Web 使用替身绑定生成器，Android 覆盖原生 APK 打包前的 VFS 暂存。
- 冻结候选、真实 Web 和 APK 产物及 Editor／Player 双端无头运行留给 QA。当前无运行产物。测试执行时由 `StagingDir` 管理系统临时目录及 `tmp/docs-artifacts/` 下的临时产物。
