# task_f05eca51 音频混音工程配置与 Cook

## 合入范围

- 工程配置子单提交 `746b5b9`。`crates/me-project/src/audio_mixer.rs` 定义共享 RON 类型、内置稳定 ID、确定性图校验和拓扑、只读加载状态、严格读取及原子保存。`crates/me-project/src/lib.rs` 导出模块，`crates/me-project/Cargo.toml` 和 `Cargo.lock` 接入工作区归档依赖，`crates/me-project/tests/audio_mixer.rs` 覆盖共享契约。
- Cook 子单提交 `6c646f9`。`crates/me-cli/src/audio_mixer_pack.rs` 预检并暂存已校验原文。`main.rs`、`build_cmd.rs`、`package_output.rs` 接入 Windows 生产导出和旧载荷清理，`web_build.rs`、`android_payload.rs` 接入各自的预载和 VFS 索引。三种生产 `build` 使用统一的 `AudioMixerPreflightFailed` 及退出码 `3`。开发 `cook` 保持可用于导入和委托缓存重建。
- CLI 定向用例位于 `crates/me-cli/tests/audio_cook.rs`、`crates/me-cli/src/web_build/animation_tests.rs` 和 `crates/me-cli/src/android_payload/tests.rs`。子单记录为 `docs/test-records/subtask_330a42d7.md` 与 `docs/test-records/subtask_aff69d59.md`。

## 合流校验

| 命令 | 退出码 | 实际结果 |
| --- | --- | --- |
| `git diff --check cd2b297..HEAD -- Cargo.lock crates/me-project crates/me-cli docs/test-records/subtask_330a42d7.md docs/test-records/subtask_aff69d59.md` | `0` | 合流范围内无空白错误。 |
| `git merge-base --is-ancestor 746b5b9 HEAD`、`git merge-base --is-ancestor 6c646f9 HEAD` | 均为 `0` | 两笔实现提交均已合入当前分支。 |
| `python -B scripts/check-arch.py` | `0` | 25 个 crate 通过，37 条既有文件长度提示。 |
| `cargo test --locked -q -p me-project --test audio_mixer audio_mixer_shared_contract -- --exact` | `0` | 1 通过、0 失败。覆盖固定 ID、改名调父、同名重建、16 步短路、环与悬空、深度 8／9、旧工程零写盘和损坏及高版本原件保护。 |
| `cargo test --locked -q -p me-cli audio_mixer` | `0` | 4 通过、0 失败。语法损坏、自环和高版本在 Windows、Web、Android 的 9 次生产构建调用均退出 `3`，未产生 Cook 输出或发布变更。Windows 合法入包、旧工程构建和开发 Cook 均如断言退出 `0`。Web preload 与 Android VFS 载荷索引均匹配通过预检的原文指纹。 |

## 批次验证与风险

- QA 在冻结候选上执行 Release 构建、真实 Web／Android 导出以及 Editor／Player 无头生产采样。运行时回退、日志去重、场景迁移与会话恢复随对应功能合流后验证。
- 配置正常保存前重新读取并校验当前文件，首存采用排他发布。外部程序如果在最后一次读取与原子替换之间改写目标，仍存在竞争窗口。
- 本轮定向用例使用自动回收的临时工作区，未保留截图、包体或原始日志。
