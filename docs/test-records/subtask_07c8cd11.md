# subtask_07c8cd11 · SpriteShape2D 场景持久化与旧档解码

源版本为 `MSCENE72`，新版本为 `MSCENE73`。新增字段 `EntityRecord::sprite_shape_2d` 在缺省时从 RON 省略。内容未变的 v72 无形状场景保留原文件字节。

## 变更路径

- `crates/me-scene/src/format.rs`、`format/spawn.rs`、`format/prefab_edit.rs` 和 `format/upgrade.rs` 接通场景、Prefab、快照和旧 RON 保存。
- `crates/me-scene/src/lib.rs` 注册组件。`crates/me-scene/src/removed_entity.rs` 通过共享实体记录捕获与恢复组件。
- `crates/me-scene/src/format/binary.rs`、`format/legacy.rs` 和 `format/legacy/` 接入 v72 冻结布局及旧档默认值。
- `crates/me-scene/src/format/sprite_shape_2d_tests.rs` 覆盖旧 RON 字节、v72 迁移、新 RON 与 rkyv 全字段、场景快照、Prefab 实例化及删除撤销。

## 验证

```powershell
cargo test --locked -p me-scene --lib format::sprite_shape_2d_tests -q
git diff --cached --check
git diff --cached --name-status -- docs
```

基线实体定义与 v72 冻结宏展开的 91 个字段名称、类型及顺序一致。生产旧档固定夹具为 `crates/me-scene/src/format/fixtures/sprite_shape_legacy_v72.mscene.bin`，SHA-256 为 `89dcd4db482b39e82e7d02cac8844d4fbbe7637b46c17d0af37105e0983008c3`。它来自候选 `2746eca` 的 `tmp/docs-artifacts/task_cb831a8c/2746eca/replay/rj/cook-witness/RJ-01.mscene.bin`。同目录测试夹具 `sprite_shape_legacy_v72_source.mscene.ron` 保存对应的作者输入。单测使用共享 Debug 缓存，临时 RON 文件由用例删除。

定向测试退出 0，4 通过、0 失败，457 项按筛选条件未执行。生产 MSCENE72 归档迁移结果与作者源记录逐字段一致，含刚体、碰撞体和相对关节绑定。另用冻结布局验证 Prewarm 和 Constant Force 2D。暂存区的差异检查退出 0，`docs/` 只新增本记录。

待批次验证 SS3-09 的编辑器 Play／Stop 保存和双端像素一致性，以及与事务子单合并后的历史重绑路径。
