# task_444b5bbe Sprite Renderer 自适应平铺

## 实现范围

- `crates/me-base/src/sprite_geometry.rs` 按局部 X/Y 中心尺寸独立切换拉伸与平铺。共用尾块裁切、翻转与 4096 Quad 上限。超限回退到 Sliced。
- `crates/me-render/src/sprite_pass.rs` 和 `extract.rs` 将作者字段与拖动草稿送入世界 Sprite 提取。图集、源图和法线沿用统一的分块 UV 与采样范围。
- `crates/me-asset/src/meta.rs` 和 `crates/me-render/src/sprite_assets/` 将旧整图的原始 Border 交给世界 Sprite 几何求值，以便在零边框回退时显示诊断。
- `crates/me-scene/src/format/` 保存 `MSCENE74`。旧二进制读取器使用冻结的 Sprite 布局。RON 缺省值为 `Continuous` 和 `0.5`，保存时规范化阈值。Prefab 覆盖保留两个字段。
- `crates/me-editor/src/inspector_2d/adaptive.rs` 提供条件字段、窄栏布局、键盘及指针编辑。草稿即时预览，释放时提交一笔整组件事务。Scene 显示逐轴结果或零尺寸和上限读数。
- `crates/me-editor/src/headless_sprite_adaptive_tiling.rs` 提供作者回放与离屏 Game 输出，生成独立夹具和 SAT-U01～07 报告。

## 本次定向校验

| 命令 | 验证范围 | 实际结果 |
| --- | --- | --- |
| `git diff --check` | 变更空白检查 | 退出 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动的 Rust 文件>` | 78 个改动的 Rust 文件语法 | 78/78 通过，退出 0 |
| `python scripts/check-arch.py` | 架构与文件长度门禁 | 初次提交触发两处 1000 行上限。将回放错误处理和历史草稿清理移到对应模块后，复测退出 0 |
| `cargo test -q -p me-base --lib sprite_geometry` | SAT 共享分块、裁尾、翻转、边界、上限 | 已进入受管队列 |
| `cargo test -q -p me-render --test canvas_2d` | 图集与源图 UV、预览作用域和画家序、旧绘制回归 | 已进入受管队列 |
| `cargo test -q -p me-scene sprite_adaptive_archive` | 生产归档入口、旧版默认值、RON/BIN 往返、Prefab 覆盖 | 已进入受管队列 |
| `cargo test -q -p me-scene --lib relative_joint_migrates_mscene71_with_ring_and_force` | 含 Tiled Sprite 的 `MSCENE71` 共享布局迁移 | 待批次执行 |
| `cargo run -q -p me-editor -- --verify-sprite-adaptive-tiling tmp/docs-artifacts/task_444b5bbe/editor --nographics` | SAT-U01～07 回放与离屏出帧 | 已进入受管队列 |

回放使用新输出目录。报告目标为 `tmp/docs-artifacts/task_444b5bbe/editor/summary.json`，同目录保存关键帧和生成的测试工程。

## 归档证据与风险

- `crates/me-scene/tests/fixtures/sprite-adaptive-v72.bin` 由旧版 Editor 的生产保存入口写出，含 Tiled、31×21 和 Flip X。SHA-256 为 `3e753f7d50ce7e75e10c0895c4de57893fbea6cfe941a3cd4b1be2558e782549`。生成命令使用旧版 Editor 的 `--nographics --verify-sprite-normal-2d <新输出目录> --sprite-normal-2d-probe ui`。旧版探针的保存重开子项通过，另一个图集 Inspector 子项失败，整体退出 1。
- `MSCENE04` 使用仓库已有生产夹具。`MSCENE71` 和 `MSCENE73` 使用冻结布局构造定向测试输入。原生产写入器样本仍需补核对。
- 静态对照基线 `84ec4b3` 的 `crates/me-scene/src/format.rs` 和 `crates/me-render/src/sprite_pass.rs`，确认冻结 `MSCENE73` 的 Entity 92 项、Scene 6 项以及旧 Sprite 14 项字段顺序和类型一致。
- Atlas 与源图回退使用同一局部几何。GPU 对比覆盖 Nearest、Linear、翻转与裁切重叠区，需以 Editor 回放和 Player 批次结果判定。

## 待批次验证

桌面 Player 离屏覆盖 SAT-03、06、07、12。回放生成 `editor/project/assets/AdaptiveTail.mscene.ron` 和 `AdaptiveMirrored.mscene.ron`。从仓库根目录执行以下桌面首帧探针，用对应场景复跑镜像样本。

```powershell
cargo run -q -p me-player -- --project tmp/docs-artifacts/task_444b5bbe/editor/project --scene assets/AdaptiveTail.mscene.ron --width 640 --height 360 --frames 0 --headless-capture tmp/docs-artifacts/task_444b5bbe/player-tail.png
```

Web Player 无头覆盖 SAT-03、07，并提供与桌面候选同版本的 Nearest、Linear、源图回退及裁切重叠区证据。Web 构建和无头浏览器入口见 `docs/designs/webgpu-player-build.md`。
