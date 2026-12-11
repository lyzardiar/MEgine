# subtask_3159fc39 · SpriteShape2D 资产引用与显式保存

- `crates/me-scene/src/sprite_shape_references.rs` 从 `EntityRecord.sprite_shape_2d` 提取 Fill 与 Edge 引用。组件排序位为 21，按字段名稳定排序，包含禁用槽位及仅有非零切片 ID 的槽位。
- `crates/me-asset/src/sprite_index.rs` 复用 Sprite 索引和切片区域解析，为显式保存补充路径边界、跨导入器含孤立侧车判重、侧车类型、图像头及切片模式检查。
- Editor 在场景或 Prefab 显式保存时，将序列化前快照的 `&mut snapshot.entities` 传入 `me_scene::sprite_shape_references::normalize_sprite_shape_references_for_save(project: &Path, records: &mut [EntityRecord]) -> Result<usize, AssetError>`。成功解析的槽位刷新 GUID 和相对路径，返回实际修改的槽位数。索引扫描失败时返回错误并保留全部槽位。
- 定向命令为 `cargo test -q -p me-scene --test sprite_shape_references`。用例覆盖四种字段名、禁用层级、路径补齐、资产移动、空槽、缺资产、缺侧车、缺切片、错误切片模式、越界裁切、重复身份、损坏侧车和图像头、非法路径及身份冲突。旧格式夹具验证有效 Sprite 侧车正常保存，并验证错误导入类型和截断侧车保留作者数据。
- 候选 `82ddffa` 的最终定向复测 1 通过、0 失败，退出码 0。前一次复跑共享缓存中的 `me-asset` 产物缺少本分支 API，触发 `E0599`。刷新本工作树源文件时间戳后，同一命令复测通过。`rustfmt --edition 2024 --config skip_children=true --emit stdout <Rust 文件>` 对四个修改的 Rust 文件完成语法解析，`git diff --cached --check` 与提交门禁通过，均退出 0。
- 本地结果为 `tmp/docs-artifacts/subtask_3159fc39/sprite-shape-references.log`，共享缓存失败诊断为同目录 `shared-cache-attempt.log`。夹具写入进程子目录，用例退出时清理。
- 待批次验证包括 Editor 显式保存调用接线、场景与 Prefab 落盘回读、图查看器消费类型化引用边。
