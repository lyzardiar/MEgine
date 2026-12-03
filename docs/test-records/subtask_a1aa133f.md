# subtask_a1aa133f · ME.audio 与 ctx.audio 脚本事务

- 变更路径为 `crates/me-script/src/host_api/`、`host_api.js`、`runtime_api.rs`、`sdk_behavior.d.ts`、`audio_mixer_tests.rs` 及关联模块入口，场景接线和无设备后端用例位于 `crates/me-scene/src/script_host.rs` 与 `crates/me-scene/src/script_host/audio_tests.rs`。
- QuickJS 两个命名空间共享 `Invocation`。非法请求返回 `false`，读取已提交状态，组名与路径由 `AudioEngine` 解析。音源显式路由读写稳定 ID，清除后由运行时按原 `AudioBus` 路由。

| 验证 | 命令 | 实际结果 |
| --- | --- | --- |
| 补丁完整性 | `git diff --check` | 退出码 0 |
| 架构和依赖边界 | `python scripts/check-arch.py` | 退出码 0。25 个 crate，37 条既有行数警告 |
| JavaScript 桥接 | `node --check crates/me-script/src/host_api.js` | 退出码 0。另用 Node 调用桥接工厂，核对两个命名空间、默认目标、`null` 分组和可选参数转发，退出码 0 |
| QuickJS 宿主事务 | `cargo test -q -p me-script --lib audio_api_ -- --test-threads=1` | 退出码 0，2 通过、0 失败、73 被过滤 |
| 共享运行时、场景接线和无设备后端 | `cargo test -q -p me-scene --lib script_audio_scene_commits_and_rolls_back_with_headless_engine -- --test-threads=1` | 待 `subtask_0a914b25`、`subtask_3bf5b2fb` 合流后执行 |

合流缺口为共享运行时分片尚未提供只读 `AudioEngine::mixer_snapshot(&str) -> Option<(MixerSnapshotId, &str)>`（接受名称或稳定 ID）。由运行时分片补齐接口并合流 `AudioSource::output_group` 后执行场景命令。场景适配层用已暂存的稳定 ID 取得名称并调用现有 `transition_to_snapshot`。场景用例在真实 QuickJS 回调中覆盖合法快照之后的未知请求、异常整次回滚以及下一次合法调用提交。无持久化运行产物。
