# task_b87a4e42 等距 Tilemap 运行时

## 变更路径

- `crates/me-ecs/src/tilemap.rs`、`tilemap/{grid,isometric}.rs` 提供等距布局、格心、多边形、块包络和双精度拾取，沿用 16×16 槽位。
- `crates/me-render/src/tilemap.rs`、`tilemap/{bands,pass}.rs`、`tilemap/pass/` 按 `(-(x+y), x)` 归并可见斜行，缓存包含高立面的块包络，并让表面查询沿用同一格序。`sprite_assets.rs`、`sprite_assets/inline.rs`、`tile_assets.rs` 从源切片取得视觉比例，使用既有源图与 Cook 图集绑定。Render 和 Editor 的 `ReadyTile` 测试夹具同步补齐源切片尺寸。
- `crates/me-physics/src/tilemap_contract.rs`、`crates/me-scene/src/tilemap_physics.rs`、`tilemap_physics/` 使默认 `MergedRects` 等距层生成菱形折线，跨块消去共享边，按最小贡献块归属，阴影复用其轮廓及晶格填充。作者碰撞模式继续参与归档。
- `crates/me-scene/src/format.rs`、`format/{binary,legacy,tilemap,tilemap_tests,upgrade}.rs`、`format/legacy/` 将合入后的等距场景写为 v51，冻结旧版矩形网格编码，保留旧 RON 的矩形缺省值。非法尺寸 RON 可读取，运行时停用其派生几何，显式保存继续校验尺寸。

## 本次检查

| 命令 | 范围与实际结果 | 退出码 |
| --- | --- | --- |
| `git diff --check` | 工作树差异空白检查通过 | 0 |
| `python scripts/check-arch.py` | 25 个 crate 通过，35 条既有文件行数软警告 | 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动文件>` | 初始 48 个 Rust 文件和补充修复的 `sprite_assets/inline.rs` 解析通过，格式化输出丢弃 | 0 |
| Python 对照 `git show 57029e4:crates/me-scene/src/format.rs` | 核对 `EntityV49` 72 项及 `SceneV49` 5 项字段顺序与类型，44 个历史模块均未把当前 `SerializedGrid2D` 用作冻结网格字段 | 0 |
| `cargo check -p me-scene --message-format=short` | 初次检查发现 `sprite_assets/inline.rs:46` 的返回值解构漏接源尺寸，报 `E0308`；调用点已修复 | 1 |
| `cargo check -q -p me-scene --message-format=short` | 第二次检查发现 `GridV9` 在 v31 的导入误限于测试，历史迁移也需要常规构建的序列化实现，报 `E0425`、`E0277`。两处已修复并重新排队 | 101 |
| `cargo check -q -p me-scene --message-format=short` | 归档适配修复后通过，覆盖场景及其运行时依赖 | 0 |
| `cargo test -q -p me-ecs --lib isometric --message-format=short` | 2 通过，0 失败。覆盖 A1 正负格、斜边、共顶点、非单位 TRS、镜像及块包络 | 0 |
| `cargo test -q -p me-scene --lib isometric --message-format=short` | 测试编译发现 v42 历史 RON 夹具要求 `GridV9` 实现 `serde::Deserialize`，报 `E0277`。已补齐夹具反序列化及矩形缺省值 | 101 |
| `cargo test -q -p me-scene --lib isometric --message-format=short` | 修复后，编译复用了共享缓存中的旧 `me-ecs` 接口，报 `E0599`、`E0277`。刷新当前工作树各变更 crate 的源码时间戳后重试 | 101 |
| `cargo test -q -p me-scene --lib isometric --message-format=short` | 合入前 4 通过，0 失败。覆盖 v49 与初始等距候选归档、旧 RON 缺省值、跨块坡面、碰撞模式和矩形／等距各 511 种轮廓占用组合 | 0 |
| `cargo test -q -p me-render --lib isometric_bands_sort_across_chunks_cull_by_overhang_and_reuse_on_camera_move --message-format=short` | 1 通过，0 失败。覆盖跨块像素遮挡、帧调试格序、同页 1 次 Draw、高立面裁剪、纯相机移动 0 块上传和非法尺寸恢复 | 0 |

## 合入返工复验

基线为 `rewrite/v2@8bb590685296042046b7ae282a6d4a32f18979c9`，已在合并提交 `034fdea80d3f9c440ba4ff8b5f6b53f28264c8cb` 中纳入任务分支。该基线的 `MSCENE50` 包含区域定向力及矩形网格。合入候选通过 `format/legacy/v50.rs` 读取该布局，再以 `MSCENE51` 保存等距场景。沿用 `format/legacy/v49.rs` 的冻结矩形网格和测试编码入口。下游 Cook 与 QA 使用 v51 候选重新生成二进制归档。

| 命令或操作 | 范围与实际结果 | 退出码 |
| --- | --- | --- |
| `git merge -X ignore-cr-at-eol rewrite/v2` | 当前工作树已包含该基线，无待解冲突 | 0 |
| `git merge-tree --write-tree rewrite/v2 HEAD` | 合入预检成功，生成树与候选提交树一致 | 0 |
| Python 字段审查，对照 `git show rewrite/v2:crates/me-scene/src/format.rs` | v50 冻结布局的 73 个实体字段、5 个场景字段顺序及类型与上游一致，矩形网格使用冻结类型 `GridV9` | 0 |
| `python scripts/check-arch.py` | 25 个 crate 通过，36 条文件行数软警告 | 0 |
| `cargo test -q -p me-scene --lib --message-format=short -- isometric area_force` | 8 通过，0 失败。覆盖 v49、上游 v50 矩形与定向力归档迁移、v51 往返、旧 RON 缺省值、跨块轮廓与作者碰撞模式 | 0 |

合入复验日志位于 `tmp/docs-artifacts/task_b87a4e42/me-scene-merge.txt`，SHA-256 为 `57137b2b93df8d2582ef728d1e5ea91afae5896d5d52be90224896728a17baff`。

## 待批次验证

- 在 `task_a866d6c9` 的共享 Release 上，使用 `task_7032225a` 夹具验证 Cook 图集和 Editor／Player 双端像素、跨块动态坡面碰撞事件，以及既有矩形 Tilemap 回归。
- 单包定向用例构造源图采样并检查块上传计数。Cook 图集页像素及提交流动态上传由共享候选验证。
- A1 和块包络的本地测试摘要在 `tmp/docs-artifacts/task_b87a4e42/me-ecs-isometric.txt`，SHA-256 为 `13138adc7cfdbc6c3af408923b12d3788e4f96a721db10f59dc11ece6bba5f59`。无头渲染用例在内存中读回。
