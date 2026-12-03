# task_8b9d154c 多边形碰撞体 Release 复验

## 集成与候选核对

2026-12-03 在 `b8a0652e998aeb39877d32a28d1cf93efc9db900` 执行 `git fetch origin --prune`，退出 0；`origin/rewrite/v2` 同为该提交。`git merge-base --is-ancestor` 确认包含 PC-03 修复 `c9a7732`、驱动 `19c6f8a`、JU-12 修复 `c2b14ed` 和 Prefab 修复 `04d7e1c`，均退出 0。现有 `fd2f1e9` 候选与当前源码、Cargo.lock 差异显著；相机候选 `3420f5d` 与当前 `crates`、Cargo.toml、Cargo.lock 有 323 个文件差异。共享候选目录无 b8a0652，不能复用旧二进制。

## 实际执行和未完成项

在任务工作树设置 `CARGO_TARGET_DIR=G:\work\github\MEgine\target`，执行受管 `cargo build --locked --offline --release -p me-editor -p me-player --message-format=short`，同时排队执行 `cargo test --locked --offline --release -q -p me-scene --lib prefab_`。两项持续无输出，人工中断，进程退出 1；日志分别为主工作区 `tmp/polygon-b8a0652-build.log`、`tmp/polygon-b8a0652-prefab.log`，均为空。不代表编译或测试失败，也不代表通过。没有冻结候选、二进制哈希、PC-01～08 新回执或两档 PC-03 原帧；Prefab 和 JU-12 未复验，不可交视觉签收。

静态检查 `scripts/verify-polygon-collider-2d.py`：`evaluate` 顺序为两档 Editor 后检查主档 PC-07 保存成功，Player 使用 `--polygon-collider-scene` 显式加载该保存件；旧物理与关节回归包含于驱动。仅为源码核对，非运行验收。

原 `fd2f1e9` 失败回执保留在 `G:/work/github/MEgine/tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/evidence/final-qa.json`，SHA-256 `7ce531e0d3ca9fd73ba8abdc2d117f36f3b5aff7b56dbee46dce78ce71210ccc`。后续应先增量构建并冻结同提交 Release 双端及 candidate.json，再用正式驱动运行 PC-01～08、两档 PC-03 与 JU-12，执行两条 Prefab 回归，记录命令、退出码、文件指纹；全部通过后将同一 Editor、两档原帧和作者事件交 task_a2d4f0f3。未执行全库测试。

## 返工重试（2026-12-03）

再次 `git fetch origin --prune` 退出 0，主干仍为 `b8a0652e998aeb39877d32a28d1cf93efc9db900`，共享候选目录仍无该版本。本工作树 `f505e5d` 相比主干只增加本测试记录。按上节原命令重新提交双端 Release 构建和 Prefab 回归，日志分别为 `G:/work/github/MEgine/tmp/polygon-b8a0652-build-retry.log`、`G:/work/github/MEgine/tmp/polygon-b8a0652-prefab-retry.log`。等待超过 20 分钟，两份日志为空，受管 cargo 进程仍存活，其他队列编译在运行；本次未中断，尚无退出码或验收结果。不得将队列存活视为构建通过。后续完成后仍须核对产物对应源码并冻结清单，再执行上述所有回放与回归。
