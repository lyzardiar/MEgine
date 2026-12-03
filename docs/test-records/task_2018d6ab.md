# Canvas Image 源 Alpha 命中集成回执

任务 `task_2018d6ab`，依据 [源 Alpha 命中规格 §1–5](../designs/canvas-image-alpha-hit.md)。六个子单的提交已进入当前任务分支，汇合基点为 `db7f4b4`。

## 集成范围

| 路径 | 行为 |
| --- | --- |
| `crates/me-scene/src/canvas.rs`、`crates/me-scene/src/format/`、`crates/me-scene/src/prefab_diff/` | `Option<f32>` 阈值、MSCENE44～46 冻结迁移、MSCENE47 写入和 Prefab 单键覆盖。旧档缺字段使用矩形。 |
| `crates/me-render/src/sprite_assets.rs`、`crates/me-ui/src/image_mask.rs`、`crates/me-ui-bridge/src/canvas_mask.rs` | 共享源 Alpha 快照以源导入滤波求值。优先使用等价 Cook 页，缺页或页布局不兼容时回退源图。 |
| `crates/me-ui-bridge/src/canvas_image_alpha_hit.rs`、`crates/me-ui-bridge/src/canvas_input.rs`、`crates/me-ui-bridge/src/canvas_nodes.rs` | 复用绘制分区，在裁剪链通过后单独过滤图像贡献。Alpha 等于阈值时命中，纯透明穿透。采样变化刷新按压外观并保留捕获，失靶松手零点击。 |
| `crates/me-editor/src/inspector_image_fill/`、`crates/me-editor/src/inspector_image_fill_actions/`、`crates/me-editor/src/inspector_prefab.rs` | 200 px Hit Shape 和 Alpha Threshold、缺图提示、锁定与编辑事务。 |
| `crates/me-editor/src/headless_canvas_alpha_hit.rs`、`crates/me-player/src/headless_canvas_alpha_hit.rs`、`crates/me-ui-bridge/src/canvas_alpha_hit_replay.rs` | 以同一夹具走 Editor Game 和 Player 生产输入，记录采样、接收者、捕获、Cancel 和点击。 |
| `assets/canvas-image-alpha-hit/`、`scripts/generate-canvas-image-alpha-hit-fixture.py` | 两份图集页上限改为生产支持的 2048 px，保留零 padding 与右邻图。7 个用例、46 个变体、559 步、31 对资产和 sidecar。清单 SHA-256 `59c4686edf61e2d67dca8300a0f57c8acb460f33a90d00f430bb09fa29a55401`。 |

## 快检与复用证据

| 命令或证据 | 结果 |
| --- | --- |
| `python scripts/generate-canvas-image-alpha-hit-fixture.py --stage-check` | 退出 0，磁盘与暂存区逐文件匹配，旧档原件指纹通过。 |
| `npm run check:asset-meta` | 退出 0，缺失、未跟踪和错误均为 0。 |
| `npm run check:arch` | 退出 0，检查 25 个 crate，33 条文件长度软限制提示。 |
| `rustfmt --emit stdout --edition 2024 --config skip_children=true <文件>` | 8 个集成入口及测试文件语法解析通过，退出 0。 |
| [输入定向](subtask_ccbdb658.md) `cargo test -q -p me-ui-bridge --lib canvas_image_alpha_hit` | 子单退出 0，12 通过。覆盖 AH-01 阈值等号、AH-04 尾片和超限回退、AH-05 独立控件与遮罩、AH-06 捕获变化。 |
| [快照定向](subtask_d68cf295.md) `cargo test -q -p me-ui -p me-ui-bridge --lib source_alpha` | 子单退出 0，2 通过，覆盖 AH-02 缺页回退、滤波和失效恢复。既有 Mask sampler 另有 5 通过。 |
| [归档定向](subtask_dce5d014.md) `cargo test --locked --offline -q -p me-scene --lib --message-format=short format::` | 子单退出 0，202 通过，含 AH-07 旧档默认与 Cook／Prefab 往返。 |

## 候选交接

按同一集成候选运行下列命令。`me-editor`、`me-player`、`me-cli` 均解析到冻结候选，`$cook` 使用新的私有输出目录。Editor 保存重开后产出的场景替换 Cook 输入的 RON，保留该场景的原 `.meta`。

```powershell
$fixture = 'assets/canvas-image-alpha-hit'
$evidence = 'tmp/docs-artifacts/canvas-image-alpha-hit/task_2018d6ab'
$source = "$evidence/cook-input"
$cook = "$evidence/cooked"
me-editor --nographics --verify-canvas-image-alpha-hit "$evidence/editor" --project $fixture
me-editor --nographics --verify-canvas-image-alpha-hit-authoring "$evidence/authoring"
New-Item -ItemType Directory -Force $source | Out-Null
Copy-Item -LiteralPath "$fixture/meproject.ron","$fixture/assets" -Destination $source -Recurse
Copy-Item -LiteralPath "$evidence/editor/ah07-reopened.mscene.ron" -Destination "$source/assets/scenes/Authoring.mscene.ron"
crew-build -- me-cli build $source --target windows --out $cook
me-player --nographics --project $cook --canvas-image-alpha-hit-report "$evidence/player"
```

`task_3291335a` 汇总 AH-01～07、两个图集实际页布局、两端报告与二进制／Cook 指纹，继续 Image Mask、Image Fill 和捕获跨包回归。`task_afa97b4f` 消费同一候选做 AH-05／07 的离屏视觉走查。子单的旧 Debug Editor 曾完成 AH-01 的 90 步及 AH-07 恢复场景的 10 步，随后遭遇 wgpu OOM。候选已经复用 Editor Compositor 并在两端场景切换前等待 GPU 工作完成，完整双端仍需以新产物判定。历史复现见 [双端回执](subtask_7f72c5ac.md)，200 px 的实测与焦点修复见 [作者回执](subtask_835bc6c6.md)。

## 返工合入与旧版归档证据

`git merge -X ignore-cr-at-eol rewrite/v2` 合入 QuickJS 执行优先级后出现 17 处冲突。保留主干旧槽及刚体版本转换、RectMask 作者入口、文本溢出与输入跟踪，再接入 Alpha 生产入口。QuickJS 的旧 RON 用例固定使用未写入优先级的 45 版。`MSCENE46` 的 70 个实体字段、5 个场景字段、4 个 Prefab 链接字段、2 个 Prefab 来源字段和跳过归档属性已逐项对照主线 `15ed2ed`，新写入使用 `MSCENE47`。

- `crates/me-scene/src/format/fixtures/image_alpha_hit_v44.{bin,ron}` 是原始 44 版写入产物。45 版使用旧 Debug Editor 的 `--nographics --verify-canvas-rect-mask-softness-authoring <目录> --authoring-only` 生成。旧程序保存后因仍断言基准归档头退出 1，BIN SHA-256 为 `e6261e151d71dabbc6e28958850835038424025ad2291211f2d4d6b5719cfdf1`。未改动的原始证据在 `rework-old-writer-v45/`，RON 测试副本仅将换行统一为 LF。
- 共享 Debug Editor 的 46 版产物来自并行的粒子验证构建，使用该文件的首轮归档测试退出 101，207 通过、1 失败，读取器报告非法 bool。原样保留 `scene-format-first-failed.log` 及 `rework-old-writer-v46/`。主干 `rewrite/v2` 的 `me-cli` 以 45 版 RON 为输入，执行 `crew-build -- <主干 me-cli> build <单场景工程> --target windows --out <输出>` 退出 0。原 `MSCENE46` BIN 位于 `rework-mainline-v46-output/assets/scenes/Overlay.mscene.bin`，以 `image_alpha_hit_v46.bin` 纳入测试，SHA-256 `f28cdbc0a988b99a7a70a165ef3b646c50f90d162413c50df280bb0acdb38338`。首轮 Editor AH-02 在编译时命中无 `execution_priority` 的旧 `me-script` 元数据，退出 101，日志为 `editor-ah02-cache-failure.log`。受管重跑刷新了相关依赖入口文件的时间戳。
- `crates/me-scene/src/format/legacy/v45.rs` 的冻布局写入测试覆盖旧槽优先级归零、插值、软边和图像。`v46.rs` 的冻布局写入测试覆盖非零正负脚本优先级、插值、软边、带覆盖键的 Prefab 链接和缺字段图像。新 RON、BIN、Prefab 和 Cook 物化测试继续覆盖 `None` 与具体阈值。
- 两端可附 `--canvas-image-alpha-hit-case AH-02` 单独生成该用例报告，也可替换为 `AH-04`、`AH-06` 或 `AH-07`。完整矩阵使用上节原命令。历史 OOM 报告 SHA-256 `66bb55fd2f43b94b7af440a92bf2b012675b49c278d6ca626cfc2c812c651c15`，旧焦点失败报告 BLAKE3 `1b52e93a2b87385bde42307b5ed577aa2cd89b1ea1e38108d08731c46faa4cd2`，原回执路径保持在对应子单记录。返工证据统一存放于 `tmp/docs-artifacts/canvas-image-alpha-hit/task_2018d6ab/`。

返工首轮 Editor Game 已覆盖 AH-02、AH-04、AH-07，分别退出 0。AH-06 初跑退出 1，`InvalidAncestor` 两步的共享真值缺少诊断保留的阈值。补齐真值后使用同一 Debug 二进制重跑，6 个变体、27 步退出 0，报告为 `rework-editor-ah06-fixed/editor-alpha-hit.json`。原始失败报告保留于 `rework-editor-ah06/editor-alpha-hit.json`。Cook 首轮拒绝夹具场景的无效切片 `999`，退出 1，见 `rework-cook-v46.log`。坏切片现在由 AH-02 的回放 setup 注入，Editor 复跑 11 个变体、305 步退出 0，报告为 `rework-editor-ah02-cookable/editor-alpha-hit.json`。

`--verify-canvas-image-alpha-hit-authoring` 首轮通过开启、Tab／Shift+Tab、阈值提交、锁定和恢复源图，随后在 Prefab 恢复步骤退出 1。原报告为 `rework-authoring/editor-authoring-report.json`，SHA-256 为 `11a48c88b4bbec935f47ae66bbde60079c64a78f80c22984fdb14837e8ffd4f5`。保存的夹具混用了 ECS ID 和文档 ID。`crates/me-editor/src/headless_canvas/image_alpha_hit_authoring.rs` 改用正式文档捕获，并断言重开后的 Prefab 根和记录 ID 一致。

### 返工实测

| 命令或入口 | 退出码与实际结果 | 证据 |
| --- | --- | --- |
| `cargo test -q -p me-ui-bridge --lib alpha -- --test-threads=1` | 0，14 通过，0 失败 | `bridge-alpha-rework.log` |
| `cargo test -q -p me-scene --lib format::` | 0，208 通过，0 失败。包含真实 44／45 版档案、46 版冻结布局写入、新 RON／BIN、Prefab 和 Cook 物化 | `scene-format-refresh.log` |
| `cargo test -q -p me-scene --lib format::image_alpha_tests::image_alpha_reads_prior_writer_archives_and_legacy_prefab_records -- --exact` | 0，1 通过。真实 MSCENE44／45／46 均与对应 RON 内容一致，保留图像矩形默认和各自软边 | `scene-v46-witness.log` |
| `me-player --nographics --project <主干 Cook 输出> --scene assets/scenes/Overlay.mscene.bin --frames 1 --out <目录>` | 0，新 Player 实际读取主干的 `MSCENE46` 二进制并执行一帧 | `rework-v46-native-open.stdout` |
| `cargo build -q -p me-player --message-format=short` 和 `cargo build -q -p me-cli --message-format=short` | 各退出 0 | `player-build-rework.log` 和 `cli-build-rework.log` |
| `crew-build -- <候选 me-cli> build <重开 RON 的夹具副本> --target windows --out <输出>` | 0，六个场景均写入 `MSCENE47`。Point 和 Bilinear 各生成 10×5 页，源切片和右邻图同在 page 0，矩形分别为 `(0,0,5,5)` 和 `(5,0,5,5)` | `rework-cook.log`，`rework-cooked/Library/Cache/sprite-atlas/` |
| Editor Game `--verify-canvas-image-alpha-hit` 加 `--canvas-image-alpha-hit-case` | AH-02／04／06／07 各退出 0，真实输入及运行时修改观测分别为 305／24／27／10 步 | `rework-editor-ah02-cookable/`、`rework-editor-ah04/`、`rework-editor-ah06-fixed/`、`rework-editor-ah07/` |
| `cargo run -q -p me-editor -- --nographics --verify-canvas-image-alpha-hit-authoring <目录>` | 0。实测 Inspector 200 px，Tab 与 Shift+Tab 焦点、数值事务、锁定、缺图恢复、Prefab 恢复、撤销／重做及保存重开全部通过 | `rework-authoring-detail/editor-authoring-report.json`，BLAKE3 `1ba1b254558fc675641233fa3d645b28498e7bf7342967cf65b18e008d05743b` |
| Player `--canvas-image-alpha-hit-report` 加 `--canvas-image-alpha-hit-case` | AH-01／02／04／06／07 各退出 0，分别观测 90／305／24／27／10 步。AH-07 从 Cook 读取阈值 `0.501960814` | `rework-player-ah01/`、`rework-player-ah02/`、`rework-player-ah04/`、`rework-player-ah06/`、`rework-player-ah07/` |

AH-07 的 Cook 场景 BLAKE3 为 `d240181b0008bcbf9b31a96c10f005ef3f850e43733f0ec5db6e9aae8065578b`，Player 报告 SHA-256 为 `245e5b8cd068b4569645f3950ef9c21dd1cec2ac7e665ca850c4dded379da2a2`。以 `rewrite/v2` 的 `d924e22` 执行 `git merge -X ignore-cr-at-eol rewrite/v2` 和 `git merge-tree --write-tree rewrite/v2 HEAD`，均退出 0，预检树与候选一致。正式共享 Release 完整矩阵继续交 `task_3291335a`。
