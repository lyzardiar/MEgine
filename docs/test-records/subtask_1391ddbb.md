# subtask_1391ddbb · 3D CPU 粒子 Cook 纹理依赖

## 变更

- `crates/me-cli/src/sprite_normals/authored.rs` 在场景 Sprite 收集中校验 `ParticleSystem3D` 并收集其区域。复用 GUID 优先的源解析、区域校验和必需依赖入包。空引用不登记资源，供运行时使用白纹理。
- `crates/me-cli/tests/particle_3d_cook.rs` 通过真实 `me-cli cook --clean` 和 `me-cli build --target windows` 检查空引用、仅 3D 发射器使用的切片与图集页、旧路径提示、缺失资产和无效切片。两种失败都需报告场景、实体编号、实体名和组件，并在原路径保留已成功输出的清单、场景归档、Sprite 源及 sidecar、图集目录与页面。

## 本次快速检查

- 对两份 Rust 变更文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 并丢弃格式化输出。两次语法解析退出码均为 0。
- `cargo metadata --no-deps --format-version 1` 退出码 0，确认 `me-cli` 注册了 `particle_3d_cook` 测试目标，并使用主工作区共享 `target/`。
- `git diff --cached --check` 退出码 0。`git diff --cached --name-status -- docs` 退出码 0，暂存文档仅含本任务记录。

## 合流后定向验证

当前分支与检查时的 `agentcrew/task_c882ac4c` 均尚未提供 `EntityRecord::particle_system_3d`。由主程序合流组件及归档后运行以下无头检查。本次未执行该测试，尚无退出码。风险集中在字段类型、组件校验接口与二进制归档往返。

```powershell
cargo test -q -p me-cli --test particle_3d_cook
```

测试夹具位于 `tmp/docs-artifacts/subtask_1391ddbb/`，测试结束后清理。本次快速检查无原始产物。
