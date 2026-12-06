# subtask_bdeec929 · LineRenderer2D 实体归档与迁移

- 规格为 `docs/designs/line-renderer-2d-round3.md` §1、§4、§5 LR-06。场景写入升为 schema 62 / `MSCENE62`。实体记录中的 `line_renderer_2d: Option<LineRenderer2D>` 缺省为空，保存作者字段和原始点序。场景读取、写入、世界恢复、Prefab 实例化与剪贴板粘贴复用组件的 `validate()`，错误包含实体 ID、名称和字段路径。
- `crates/me-scene/src/{format.rs,lib.rs,hierarchy.rs,scene_copy.rs,transaction/dry_run.rs}` 接入 ECS 注册、层级排序与通用实体快照。复制、删除恢复和 Prefab 基础保存／实例化沿用现有实体记录与实例化路径。
- `crates/me-scene/src/format/{binary.rs,legacy.rs,legacy/v61.rs,legacy/*.rs,spawn.rs,upgrade.rs}` 增加冻结的 v61 二进制读取布局，旧解码器转换后默认折线为空。保留原解码分派及次序。迁移测试位于 `crates/me-scene/src/format/line_renderer_archive_tests.rs`。
- 固定输入 `crates/me-scene/src/format/fixtures/line-renderer-legacy-v61.ron` 和 `crates/me-scene/src/format/fixtures/line-renderer-legacy-v61.bin` 来自提交 `6bf8a3eece9a5ed891de11951177e576213c6b72` 的 DD-06 离屏归档回放。来源为主工作区 `tmp/docs-artifacts/task_d4f324bc/6bf8a3e/editor/full-author-input/` 的 `roundtrip-b.mscene.ron` 和 `roundtrip.mscene.bin`。该版本的 `headless_canvas/drag_drop.rs::archive_and_stop` 先用 `save_scene_ron` 写档并重开，确认与原始 16 实体等价且再次保存的字节一致，再将同一重开场景通过 `save_scene_bin` 的 rkyv 写入器编码为 `MSCENE61`。源回放 `editor.log` 记录 DD-06 PASS。固定文件保留原始字节，夹具目录的 .gitattributes 为该 RON 保留原始 CRLF。
    - RON SHA-256 `8f0aa0ed42f8c3644ccb3055b76d7102b43b41ecf268995f5c2fcb898919acbf`
    - BIN SHA-256 `a9e0b74c0242fbd1317e36ba12e501e129513f90f086bb97e9e8156cad3425b7`

## 本次验证

- `git diff --check` 退出 `0`。使用 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 对 64 个改动 Rust 文件作解析检查，退出 `0`。通过 Python 对照基线 `06dd102`，冻结布局的 82 个实体字段和 6 个场景字段的顺序及类型一致，跳过标记一致，62 条旧解码调用保留原顺序。
- 定向测试 `cargo test -q -p me-scene --lib format::` 复用主工作区共享 `target/`，最终 258 通过、2 失败，退出 `101`。本任务新增 4 例全部通过，覆盖旧 RON 与真实 MSCENE61 的 16 个实体逐项等价、迁移后 ECS 无折线、新 RON/BIN 作者数据及点序往返与世界 Z、复制／删除撤销／Prefab，以及非法值原子拒绝。首次编译修正了 `SceneFormatError` 引用路径，第二轮修正了原子失败测试对 Bevy 内部实体的计数假设。
- 两条失败是 `prefab_links_roundtrip_copy_and_restore_without_sources` 和 `prefab_registry_tracks_four_states_and_rename_read_only`。两者均在 `crates/me-scene/src/format/prefab_instance_tests.rs:63` 对缺失的绑定执行 `unwrap()`。静态核对基线 `06dd102` 确认夹具缺少 `CanvasBindingSlot::ALL` 已包含的 Virtual List 绑定，未重跑基线测试。制作人可安排修复，复现命令 `cargo test -q -p me-scene --lib format::prefab_instance_tests`。
- 联测临时引入渲染子单实现，未纳入提交，文件 SHA-256 清单指纹为 `7ef937e740e2cac79a11485a8075ee258da539d4e5cfd2ad8429ae946beecb91`。最终日志为 `tmp/docs-artifacts/subtask_bdeec929/me-scene-format.log`，SHA-256 为 `382dc740ed4a453299b5ad68e1672b21c189497117600e3f2b0b0fde82d865c9`。

## 待批次验证

- 同一集成候选的 Editor 保存／重开、Player BIN 载入、世界轮廓与像素、旧场景折线图元数，由 LR-06 / LR-07 无头双端回放验证。集成时包含渲染组件提供方 `subtask_05e760b1` 与作者事务提供方 `subtask_70438860`。
