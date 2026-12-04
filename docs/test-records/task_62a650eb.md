# task_62a650eb · 共享骨架、部件换装与双端夹具

## 集成范围

以 [共享骨架与部件换装 §1–5](../designs/sprite-skinning-2d-part-swap.md)（`adb00b9`）和 [Inspector 状态图例](../designs/sprite-skinning-2d-part-swap-ue.md)（`7d85226`）为准。集成树 `46c9f75bbac4dca326206ebe09c224bffcc88c03` 已包含以下子单候选，历史归档冲突已处理。

| 候选 | 变更范围 |
| --- | --- |
| `dabefff` | `crates/me-asset/src/sprite_parts.rs`、`crates/me-scene/src/format/`、`crates/me-cli/src/sprite_normals/authored/shared_sprite_parts.rs`。以 GUID 解析共享骨架，持久化稳定类别与部件 ID，Cook 收齐库、骨架及全部备选 Sprite 源。子单归档为 `MSCENE50`，父分支合入主线后升至 `MSCENE51`。 |
| `5f872de` | `crates/me-scene/src/sprite_parts_2d.rs`、`crates/me-scene/src/animation_2d/`、`crates/me-render/src/sprite_skin.rs`、`crates/me-player/src/presentation.rs`。固定步截取请求，完成动画采样后提交整套网格和切片选择，同组复用一份矩阵。无效请求保留上次有效选择，Player 启动预检查作者绑定。 |
| `fcab337` | `crates/me-editor/src/inspector_skin2d/`、`crates/me-editor/src/headless_skinning_2d/part_swap.rs`。组根及成员 Inspector、两档栏宽及键盘选择、原子作者事务、Play／Pause 状态显示和 Stop 恢复。 |
| `cfea322` | `assets/sprite-skinning-2d-swap/` 和 `scripts/check-sprite-skinning-2d-swap-fixture.py`。双部件场景、骨架、动画、部件库、三张 Sprite 及配对 `.meta`。 |
| `23b7db7` | `crates/me-scene/src/sprite_swap_replay.rs`、`crates/me-editor/src/headless_skinning_2d/swap.rs`、`crates/me-player/src/sprite_swap_replay.rs`、`scripts/verify-sprite-skinning-2d-swap.py`。F0～F30 逐步日志、六帧取证、无效变体、作者会话与 Inspector 离屏入口。 |

集成快检发现换装 Inspector 的祖先查询引用了旧模块路径。`b3a8a7f6d909a29d2f5e7ade8141d6c99273eadf` 将 `crates/me-editor/src/inspector_skin2d/{swap,swap_view}.rs` 的三处调用接到 `inspector_2d` 下的现有祖先迭代器并移除未使用导入。

`2907ea9bdc05fa002b9bd82a87615f3d6cdfee65` 合入主线 `176ad4d`，解决场景归档版本和 Inspector 焦点接线冲突。`122c79629c25f9bf5115c06f1d013b8992218681` 再合入主线 `a0bd5b8`，兼容等距网格和区域定向力 Inspector 菜单接线。`crates/me-scene/src/format/legacy/{v50,v51}.rs` 保留正式区域定向力 `MSCENE50` 和等距网格 `MSCENE51` 的冻结布局。当前写出 `MSCENE52`，保留 `MSCENE49` 和更早历史 RON／二进制。早期换装候选的同号二进制由 RON 或项目源码重新 Cook，正式 QA 使用 `MSCENE52` 候选。

## 集成定向检查

Cargo 使用受管队列与主工作区共享 `target/`，运行使用 `--nographics`。本地原始证据路径为 `tmp/docs-artifacts/task_62a650eb/`。

| 实际命令 | 实际结果 |
| --- | --- |
| `git diff --check origin/rewrite/v2...HEAD`；`git ls-files -u` | 退出 0，差异检查无输出，无未合并条目。 |
| `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` | 退出 0，7 对资产、3 组网格、6 帧探针。夹具 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。 |
| `npm run check:asset-meta` | 退出 0，检查 79 项受支持资产，0 错误。 |
| `cargo check -q -p me-editor --message-format=short`（`46c9f75`） | 退出 101，三处 E0433。已在 `b3a8a7f` 修复模块路径。 |
| `cargo run -q -p me-editor -- --nographics --verify-sprite-part-swap-inspector tmp/docs-artifacts/task_62a650eb/author-smoke`（首轮） | 退出 101。共享缓存的 `me-asset` 产物缺少 `SpritePart2D` / `SpritePartsAssetIndex`，`me-scene` 报 E0432。日志 `tmp/docs-artifacts/task_62a650eb/author-smoke.log`。已刷新本工作树涉及的依赖源码时间戳，继续使用共享 `target/`。 |
| `git commit` 门禁（`b3a8a7f`） | 退出 0。架构 25 包检查通过，36 条文件行数软限制提示，资产配对 79 项、0 错误。 |
| `cargo check -q -p me-editor --message-format=short`（修复后） | 退出 0，保留多边形顶点未读字段和既有 Rig 刷新函数未使用的提示。 |
| `cargo test -q -p me-scene --lib sprite_parts_2d::tests --message-format=short` | 退出 0，4 通过、0 失败。覆盖 Pause／Step、同组矩阵、原子网格与切片切换、无效请求去重、固定回调入队延迟、成员回退和轨道过滤。 |
| `cargo test -q -p me-scene --lib sprite_skin_2d --message-format=short`（主线归档冲突处理前） | 退出 0，9 通过、0 失败。覆盖历史 RON、冻结蒙皮归档、`MSCENE49` 解码、当时的 `MSCENE50` 往返及场景事务。 |
| `cargo run -q -p me-editor -- --nographics --verify-sprite-part-swap-inspector tmp/docs-artifacts/task_62a650eb/author-smoke`（复跑） | 退出 101，仍在编译 `me-scene` 时遇到 E0432，进程未进入 Editor 回放。`tmp/docs-artifacts/task_62a650eb/author-smoke-retry.log` SHA-256 `bff33cacceaa22d2ebf35d6981d0dfc8219a1675a2c4f89228517a2dd2451d13`。集成 SHA 的正式三程序构建需要核对 `me-asset` 产物包含共享部件符号，再运行 SW-03 会话和 SW-05 交互。 |

子单 [资产与 Cook](subtask_74f56238.md) 在其候选树验证过归档 9 项和 Cook 1 项，均退出 0。子单 [运行时与 Player](subtask_447e4945.md) 的启动预检为 1 通过、退出 0，覆盖缺失组根时在渲染初始化前返回 `GroupMissing`。

## 主线同步快检

| 实际命令或操作 | 实际结果 |
| --- | --- |
| 以 `git show` 读取 `176ad4d` 原始归档结构，用 Python 逐字段比较 `EntityV50`、`SceneV50` 和 `SpriteSkinV49` | 退出 0。73 个实体字段、5 个场景字段和 3 个独立蒙皮字段的顺序与类型一致。 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true` 解析历史 v49、v50、区域力归档测试和 Inspector 焦点模块 | 退出 0。 |
| `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` | 退出 0，夹具 SHA-256 同上。 |
| `git diff --cached --check`；`git ls-files -u`；`git merge-tree --write-tree --name-only 8bb5906 2907ea9` | 均退出 0，暂存差异通过，无未合并条目，最新主线合入预检无冲突。 |
| `git commit` 门禁（`2907ea9`） | 退出 0。架构 25 包检查通过，38 条文件行数软限制提示，资产配对 79 项、0 错误。 |
| `cargo test -q -p me-cli shared_sprite_parts_cook_rejects_unused_bad_parts_and_stages_valid_backup --message-format=short` | 退出 0，1 通过、0 失败。覆盖无效依赖阻断、未激活备选部件入包及移动后重打包。 |
| `cargo test -q -p me-scene --lib area_force_archive_tests --message-format=short` | 退出 0，3 通过、0 失败。覆盖 `MSCENE49` 区域力缺省、`MSCENE50` 区域力与独立 Rig 同读、`MSCENE51` 往返及区域力事务。 |
| `cargo check -q -p me-editor --message-format=short`（主线同步后） | 退出 0，原有两处未读字段／未用函数提示。 |

## 等距网格同步快检

| 实际命令或操作 | 实际结果 |
| --- | --- |
| 以 `git show` 和 Python 逐字段核对主线 `176ad4d` 和 `a0bd5b8` 归档 | 退出 0，`MSCENE50` 和 `MSCENE51` 分别与主线 73 项实体字段对应。`MSCENE50` 使用冻结矩形网格类型，`MSCENE51` 保留等距网格。 |
| `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` | 退出 0，7 对资产、3 组网格、6 帧探针，夹具指纹同上。 |
| `git diff --check a0bd5b8...HEAD`；`git merge-tree --write-tree --name-only a0bd5b8 HEAD` | 退出 0，差异检查通过，主线合入预检无冲突。 |
| `git merge-tree --write-tree --name-only 56ac36a 122c796` | 退出 0，对随后更新的主线合入预检无冲突。 |
| `git commit` 门禁（`122c796`） | 退出 0，架构 25 包、38 条文件行数软限制提示，资产配对 79 项、0 错误。 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true` 解析 v49～v51、区域力归档测试和 Editor 控件 | 退出 0。 |
| `cargo test -q -p me-scene --lib --message-format=short -- sprite_skin_2d area_force_archive_tests isometric_schema sprite_parts_2d::tests`（首轮） | 退出 101。共享依赖编译阶段，`me-jobs` 报缺少 `bevy_tasks`（E0463），`wgpu-hal` 报 `naga_types` 依赖的 `hashbrown` 版本不一致（E0460）。未进入测试。 |
| 同一命令复跑 | 退出 0，19 通过、0 失败。覆盖现行归档、历史蒙皮与网格、区域力以及共享换装固定步。日志 `tmp/docs-artifacts/task_62a650eb/final-scene-retry.log`，SHA-256 `fe6553476e7bb75eb0577771b96db2bec4e4a19128cdfa1a02d34ba3e22b132c`。 |

## 权重笔刷同步快检

合入主线 `cd2b297`（含权重笔刷 `b0d93dd`）。`crates/me-editor/src/headless_skinning_2d.rs` 保留三种无头命令，`crates/me-editor/src/inspector_skin2d.rs` 和 `inspector_skin2d/actions.rs` 保留换装与笔刷各自的入口、菜单和草稿处理。独立 Rig 保留权重笔刷，切换绑定时取消当前笔刷笔划。`crates/me-render/src/sprite_skin.rs` 复用笔刷与渲染通用的绑定坐标转换，共享部件仍使用自己的纹理尺寸和绑定原点。

四个冲突文件经 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 解析，退出 0。`python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 退出 0，7 对资产、3 组网格、6 帧探针，夹具指纹同上。

`cargo run -q -p me-editor -- --nographics --verify-sprite-part-swap-inspector tmp/docs-artifacts/task_62a650eb/author-final`（`3d08fed`）退出 101。编译发现 `me-render` 的共享部件分支残留已移除的局部变量 `uv`（E0425），未进入回放。日志 `tmp/docs-artifacts/task_62a650eb/author-final.log`，SHA-256 `4adc426d076e6cad43ee0e3acdb387656e259ebde3ffc93d05517083e12670eb`。补充修复按当前切片分辨率计算共享部件 UV，独立 Rig 继续使用带可选作者 UV 的 `local_uv`。修复后该文件 Rust 语法解析和 `git diff --check` 均退出 0。

`cargo run -q -p me-editor -- --nographics --verify-sprite-part-swap-inspector tmp/docs-artifacts/task_62a650eb/author-fixed`（`57ad980`）退出 101。编译在 `me-scene` 遇到此前的 E0432，`me-asset/src/lib.rs` 已公开导出 `SpritePart2D` 和 `SpritePartsAssetIndex`，此次编译读到的共享产物缺少两个符号。回放未启动，保存重开、Undo/Redo、Stop 恢复及 Inspector 交互仍待实测。日志 `tmp/docs-artifacts/task_62a650eb/author-fixed.log`，SHA-256 `bff33cacceaa22d2ebf35d6981d0dfc8219a1675a2c4f89228517a2dd2451d13`，与此前 E0432 的复跑日志一致。交制作人处理共享构建产物后复跑该入口。

`git merge-tree --write-tree --name-only 86299a4 57ad980` 退出 0，最新主线合入预检无冲突。修复提交门禁架构检查覆盖 25 包，38 条文件行数软限制提示，79 项资产配对、0 错误。

## 打包冲突预检复核

合并提交 `46125996e66ec07925741b1b69d000cb39e40edf` 只手动解决 `crates/me-cli/src/package_output.rs` 中的冲突。共享 Sprite 和音频混音器旧产物继续按各自的清单字段及哈希校验清理，待删除路径去重。该提交的 `cargo check -p me-cli --message-format=short` 和暂存区 `git diff --cached --check` 均退出 0。

平台同步提交 `82e885103b9abf90fd9ac3a7330acb3677dc0124` 已包含远端基线 `027a58a90270c50469ac2357e63498ec1b84f94a`。重新执行 `git merge -X ignore-cr-at-eol rewrite/v2`，返回 `Already up to date.`，退出 0。五个子单提交的祖先检查均退出 0。相对已通过快检的合并提交，平台同步仅新增基线的测试记录，复用原编译结果。

`python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 退出 0，校验 7 对资产、3 组网格和 6 帧探针。夹具 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。本次复核未生成原始验证产物，冻结候选运行验证仍按下节交接。

## 冻结候选交接

`task_3ea5fbda` 在合入 SHA 冻结同一套 Release 三程序，并运行 SW-01～05。`task_b8c3769e` 复用该候选的两档 Inspector 日志和离屏帧。驱动使用 Python 3.11+ 与 Pillow，将命令、退出码、二进制与夹具指纹、适配器与回放结果写到 `tmp/docs-artifacts/sprite-skinning-2d-swap/<runId>/report.json`。

```powershell
crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --binary-dir 'tmp/shared-release-candidates/<shortSha>' --commit '<sha>' --baseline-dir '<baselineDir>' --baseline-commit '<baselineSha>'
& '<candidateDir>/me-editor.exe' --nographics --verify-sprite-skinning-2d-swap replay '<sourceProject>' assets/sprite-skinning-2d-swap/scenes/Swap.mscene.ron '<newEditorOutput>'
& '<candidateDir>/me-player.exe' --nographics --verify-sprite-skinning-2d-swap replay '<cookedProject>' assets/sprite-skinning-2d-swap/scenes/Swap.mscene.bin '<newPlayerOutput>'
```

待批次验证包括双端各 31 步真值、F15 原子切换、F16 拒绝后继续显示 202、Badge 全程 101、六帧像素对照、坏项目的 Editor 回退与 Player／Cook 退出、Cook 后作者归档、SW-04 同适配器旧基线像素和 SW-05 两档视觉走查。缺少旧基线时驱动将 SW-04 标为未执行。
