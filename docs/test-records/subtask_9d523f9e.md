# subtask_9d523f9e · 2D 粒子拖尾归档与 Prefab

## 变更范围

- `crates/me-scene/src/format.rs`、`format/binary.rs` 和 `format/legacy/` 将新场景写为 schema `73`／`MSCENE73`。保留上一 writer 的实体和粒子布局。旧二进制粒子补 `trails: None`，旧 RON 由 `me-vfx` 的共享字段提供同一缺省值。
- `crates/me-scene/src/prefab_particle_fields.rs`、`prefab_diff/fields.rs` 注册 `PrefabParticleField::Trails` 与 `particle_system_2d.trails`。字段整体参与比较、Apply、Revert 和已链接实例的覆盖记录。事务和显式保存复用粒子的首错校验。加载保留非法数值供修复。
- `crates/me-scene/src/format/particle_2d_tests/trails.rs` 覆盖 PT2-06 的归档部分和 PT2-U05 的场景／Prefab 往返。两份 v72 固定输入位于 `crates/me-scene/src/format/fixtures/`。

## 证据与复现

| 命令或检查 | 退出码 | 实际结果 |
| --- | ---: | --- |
| `me-editor.exe --nographics --verify-particles-2d-prewarm tmp/docs-artifacts/subtask_9d523f9e/v72-writer/replay` | 0 | 使用旧候选 `d71eb17`。5 条预热回放完成，旧 writer 生成 v72 粒子夹具。该候选的粒子配置和场景格式源码与任务基线一致。 |
| 对照基线和冻结结构字段顺序 | 0 | 粒子 33 个字段和实体 91 个字段顺序一致。 |
| `cargo test --locked -q -p me-scene --lib particle_2d_tests` | 101 | 首轮编译引用的共享 `me-vfx` 产物缺少 `ParticleTrails2D`。实际源码与上游提交的 blob 一致。 |
| `cargo test --locked -q --config 'profile.dev.package.me-vfx.codegen-units=127' -p me-scene --lib particle_2d_tests` | 0 | 20 项通过，0 项失败，441 项按过滤条件未运行。4 项新增拖尾用例全部通过。使用不同的 `me-vfx` 构建指纹并复用共享 `target/`。 |
| `npm run check:asset-meta` 与 `git diff --cached --check` | 0 | 暂存资产配对与差异格式检查通过。 |
| `git merge-tree --write-tree 765e776 7c5a4f9` | 0 | 拖尾父分支合流无冲突。合流树同时包含 `MSCENE73` 和共享 `trails` 字段。 |

- `particle-trails-v72.bin` 来源为旧候选生成的 `ParticlePrewarmV69Control.mscene.bin`，SHA-256 `caebea35a4c824bacf9a90d050ca878c39d4a980fc37cf78e4244f4ff6e6bcd6`。
- `relative-joint-no-particles-v72.bin` 来源为 `task_cb831a8c` 的 `d71eb17/rj/cooked/assets/scenes/RJ-06-disabled.mscene.bin`，SHA-256 `3a15840600d9abf86409941a6f800eea647852c0d9622717910217b563d8f777`。
- 本地产物位于主工作区的 `tmp/docs-artifacts/subtask_9d523f9e/`，含旧 writer 日志和单包测试回执。
- `me-scene-particle-2d-retry.log` SHA-256 `3ab9b7e81d95bc2d1557aa8b771731f82b0d8379de6cc34b4bca8dcc11c8864b`。
- 定向测试使用 `pt2-sim` 提交 `8cc4004` 的共享实现。测试工作树中的 6 个依赖文件已逐个核对 Git blob 指纹。

## 待批次验证

- 与 `pt2-sim` 和 `pt2-author` 合流。拖尾父分支 `765e776` 与主工作区 `11f4245` 均使用 schema `72`／`MSCENE72`。SpriteShape2D（`5bcd1b7`）、Platform Effector 2D（`7358d42`）和 Wheel Joint 2D（`f4de14d`）的并行候选也提出了 `73`。主干合流时按实际先后冻结最后一个已采用的 writer，重分配后续 schema 和魔数。`pt2-author` 使用 `PrefabParticleField::Trails` 接入 Inspector 的 Override／Apply／Revert 操作。
- 同候选验证 PT2-06 固定步 Quad 与像素对照，以及 PT2-U05 的 Inspector、重开 `Ready · F0` 和固定 seed 重播。
