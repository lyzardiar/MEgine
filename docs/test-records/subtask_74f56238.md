# subtask_74f56238 · 共享骨架资产、场景归档与 Cook

## 变更路径

- `crates/me-asset/src/sprite_parts.rs`、`crates/me-asset/src/sprite_rig.rs` 与 `crates/me-asset/src/sprite_rig/io.rs` 提供共享资产、单调分配、GUID 解析及逐部件校验。
- `crates/me-render/src/sprite_skin.rs` 与 `crates/me-scene/src/format*` 保存并恢复组根、成员和作者选择，当前归档为 `MSCENE50`，历史归档沿用冻结布局。
- `crates/me-cli/src/sprite_normals/`、`crates/me-cli/src/package_scenes.rs`、`crates/me-cli/src/build_cmd.rs`、`crates/me-cli/src/package_output.rs` 严格校验引用库的所有部件，归档场景并随包发布资产、Sprite 源和各自侧车。桌面包重建追踪已移动的资源。
- `scripts/check-frost-asset-meta.py` 识别两种原生资产侧车。接线字段及样例见 [换装 RON](../designs/sprite-skinning-2d-part-swap-ron.md)。

## 定向检查回执

| 验证范围 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 提交差异 | `git diff --check` | 通过，退出码 0 |
| 新 Rust 源及定向测试语法 | `rustfmt --edition 2024 --emit stdout --config skip_children=true`，逐文件输出丢弃 | 4 个新源文件均可解析，退出码 0 |
| v49 字段布局 | 逐项比对基线 `15f52c6` 的 `EntityRecord` 与 `EntityV49` | 72 个字段的顺序和类型一致，旧蒙皮字段使用冻结类型，退出码 0 |
| 侧车分类 | Python 导入检查 `.spriteskeleton.ron`、`.spriteparts.ron` 的 importer 映射 | 两项通过，退出码 0 |
| 单包类型检查 | `cargo check -p me-cli --message-format=short` | 首轮退出码 1，定位到独立 Rig 加载器仍调用迁移前的权重方法，已改为复用同一网格方法。复查 `cargo check -p me-cli --tests --message-format=short` 退出码 1，定位到诊断结构误加成员字段，已移除此字段；后续定向测试包含重新编译 |

提交门禁通过，检查 25 个 crate 和 77 个资产侧车，侧车缺失、未跟踪与格式错误均为 0。

## 待测与风险

- 执行 `cargo test -q -p me-scene sprite_skin_2d`，覆盖旧 RON、旧冻结归档、v50 RON／二进制往返和场景实体 ID 恢复。
- 执行 `cargo test -q -p me-cli shared_sprite_parts_cook`，覆盖不同骨架 GUID、未选择项的缺失切片和非法权重、未知类别／部件、重复成员、备用 Sprite 入包和资源移动后重打包。
- 运行时换装时序、Inspector Undo／Redo 及 Editor／Player 离屏帧属于集成批次。定向夹具临时目录为 `tmp/docs-artifacts/subtask_74f56238/`。
