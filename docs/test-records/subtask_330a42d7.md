# subtask_330a42d7 音频混音共享配置与原子保存

## 变更范围

- `crates/me-project/src/audio_mixer.rs` 公开混音定义、固定 ID、随机 UUIDv4、16 步校验和按深度及 ID 排序的根到叶拓扑。分组兄弟名按小写去重，快照名按完整名称去重。
- `crates/me-project/src/lib.rs` 导出模块。`crates/me-project/Cargo.toml`、`Cargo.lock` 接入工作区已有的 rkyv 版本。
- `crates/me-project/tests/audio_mixer.rs` 验证固定 ID 与 RON 布局、旧工程零写盘、ID 稳定性、路由图校验及原子保存写保护。

## 局部验证

实现候选提交 `746b5b9ba863666d8cb07e27a554a7c1595a0fe1`。

| 命令 | 退出码 | 实际结果 |
| --- | --- | --- |
| `python -B scripts/check-arch.py` | 0 | 25 个 crate 通过架构检查，37 条既有文件长度提示；混音实现 336 行，规格上限 380 行。 |
| `git diff --cached --check` | 0 | 暂存差异无空白错误。 |
| `cargo check --locked -p me-project --message-format=short` | 0 | 通过，实际检查耗时 8.60 秒，使用主工作区共享缓存。 |
| `cargo test --locked -q -p me-project --test audio_mixer audio_mixer_shared_contract -- --exact` | 0 | 1 通过，0 失败，耗时 0.01 秒。覆盖五个内置 ID、改名调父和同名重建、16 步短路、环与悬空、深度 8／9、原始 RON 字节、旧工程零写盘及磁盘写保护。 |
| 实现提交钩子 | 0 | 资产和侧车完整性检查扫描 77 项，0 缺失、0 错误。 |

定向测试使用系统临时目录，运行结束由测试守卫清理。无保留的本地抓帧或验证产物。

## 待批次验证

QA 在同批集成提交上验证 Cook 错误退出码及原始 RON 入包、Editor／Player 降级和会话去重日志、场景与运行时路由、双端离屏采样。保存入口在调用原子发布前重读并校验当前磁盘文件。外部程序在校验与发布间同时替换同一路径仍存在竞争窗口。
