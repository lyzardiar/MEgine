# subtask_cc086385｜2D 相对关节归档、Prefab 与生产 Cook

## 变更范围

- `crates/me-scene/src/format.rs`、`format/{binary,upgrade,spawn,relative_joint_2d}.rs` 与 `format/legacy/` 增加可选作者组件、`MSCENE70` 和冻结的 `MSCENE69` 解码。
- `crates/me-scene/src/{prefab_instance/references,prefab_diff/fields,format/prefab_edit,joint_bindings,scene_copy}.rs` 接入 Prefab 引用映射、字段覆盖、缺失 ID 保留和删除恢复。Cook 复用 `crates/me-cli/src/package_scenes.rs` 的场景预检、Prefab 展开与归档路径。
- `crates/me-scene/tests/relative_joint_archive.rs` 与 `crates/me-cli/tests/relative_joint_cook.rs` 覆盖旧 RON/BIN 重存、场景与 Prefab 引用往返、数值归一、两实例、变体和实例覆盖以及 Windows 生产 Cook 偏移。

## RJ-08 原版见证

见证提交 `d757aac33cb7c6f2f21f403b331df5ec2a1a254f`，早于归档编码改动。基线源码 `7a2642d1ee83f1c341a05e3931b858ba64d95c11`。以旧版 69 RON 编写见证体 81，位姿为原点与单位旋转，线速度为 `(1,0)`，重力比例为 0，另带 Box Collider。旧版 Editor 的 `save_scene_bin` 写入二进制并通过该入口的即时读回相等检查。Editor 路径为共享 `target/release/me-editor.exe`，当时的 SHA-256 为 `d4a151d0b4e568e874c077563dfbc184cf47676873762354e4b229fadcbb2f17`。

| 文件 | SHA-256 |
| --- | --- |
| `crates/me-scene/tests/fixtures/relative-joint-rj08-v69.mscene.ron` | `4825c2cbb99c33f9814686e27012f289fa00f9195fc52d620b63d574195d8e86` |
| `crates/me-scene/tests/fixtures/relative-joint-rj08-v69.mscene.bin` | `8623dd48d5cff84b58493b7a2f59e7e4301a86acaddad802f199bcf2617618ca` |

从 `tmp/docs-artifacts/subtask_cc086385/legacy-encoder` 执行旧版 `me-editor.exe --nographics --verify-particles-2d-noise tmp/docs-artifacts/rj08`。探针先读取 `assets/particles-2d-noise/assets/scenes/Noise.mscene.ron`，写出并复读 `tmp/docs-artifacts/rj08/project/assets/scenes/Noise.mscene.bin`。探针随后因该项目缺少粒子专用 `LegacyRon` 退出 1。生成步骤的文件头及 SHA-256 检查退出 0，文件头为 `MSCENE69`。

## 定向检查

| 命令或操作 | 实际结果 |
| --- | --- |
| 按字段比对 `git show 7a2642d:crates/me-scene/src/format.rs` 与 `format/legacy/{v57,v69}.rs` | 退出 0，89 个实体字段、6 个场景字段以及快照字段的归档跳过标记一致 |
| `git diff --check` | 退出 0 |
| `cargo test -q -p me-scene --test relative_joint_archive --message-format=short` | 复测退出 0，3 个通过、0 个失败。覆盖旧 RON 和真实 MSCENE69 解码与重存、场景和 Prefab 往返、引用恢复、数值归一 |
| `cargo test -q -p me-cli --test relative_joint_cook --message-format=short` | solver 重编译后退出 0，1 个通过、0 个失败。Windows 生产 Cook 保留已提交偏移、实例目标、缺失 ID 和旧档组件 |

定向检查使用 solver 子单 `subtask_2ded5534` 的源码快照。10 个文件的 Git 对象与 solver 提交 `5812663e7f40216b2af696c4b7dc9cdc4fb0e9ee` 一致。场景测试首次退出 101，共享缓存中的 solver 库缺少相对关节类型。复测在 `crew-build` 队列内执行 `(Get-Item -LiteralPath crates/me-physics/src/lib.rs).LastWriteTimeUtc = [DateTime]::UtcNow` 后运行表中命令，复用共享 `target/`。快照清单保存在 `tmp/docs-artifacts/subtask_cc086385/solver-snapshot.sha256`。两项测试完成后已清理临时源码，solver 由对应子单独立交付。

## 待批次验证

- 在同一集成候选上完成 RJ-08 的 F0～F4、RJ-09 的 Editor／Windows Player 逐步真值和二进制缺失时的 Player 非零退出。
- 本地产物目录为 `tmp/docs-artifacts/subtask_cc086385/`。固定见证是测试输入。原始日志、导出包和抓帧使用本地产物目录。
