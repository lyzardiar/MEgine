# 2D 区域效应器｜共享物理与作者入口

任务 `task_81cb7ffb`。对照[固定步施力规格](../designs/area-effector-2d.md) `2b8191a` 与 [Inspector 和 Scene 规格](../designs/area-effector-2d-ue.md) `8059442`。平台已将三个子提交合入本任务分支。

## 合入范围

| 提交 | 路径 | 行为 |
| --- | --- | --- |
| `3aa67d90db5cc1d6be9433d0688e9890760f6808` | `crates/me-physics/src/world2d/area_force/tests.rs`、`crates/me-scene/src/area_force_2d_probe.rs`、`crates/me-scene/src/area_force_2d_probe/` | 沿用现有固定步施力和 `world_direction`，逐步验证重叠、去重、过滤、生命周期、休眠及 Trigger／Collision。探针报告为版本 `2`。 |
| `a2b9dbea1c9a2708de7c64f178441a3321d99921` | `crates/me-scene/src/format/area_force_archive_tests.rs`、`crates/me-scene/tests/fixtures/area-force-mvp-v49.mscene.bin`、`crates/me-cli/tests/area_force_cook.rs` | 沿用可选字段 `area_directional_force_2d` 和现有归档版本。验证旧档缺省、显式关闭、Prefab 继承和覆盖，以及生产 Cook 的解析、读回和固定步结果。 |
| `b84940f71da3b530d3d1f2d61e4918e2a08b2a5a` | `crates/me-editor/src/physics_2d/`、`crates/me-editor/src/physics_2d.rs`、`crates/me-editor/src/controls.rs`、`crates/me-editor/src/controls/window.rs`、`crates/me-editor/src/composite_scene.rs`、`crates/me-editor/src/viewport_tabs.rs`、`crates/me-editor/src/polygon_vertices/overlay.rs` | 完成 200 px Inspector、区域状态反馈和一次拖动一次事务。区域缺失保留配置和启用值。Scene 从有效 Sensor 轮廓与含 Offset 的中心绘制，方向复用 `world_direction`。播放期间取已发布的物理位姿。 |

## 定向复跑

从任务工作树根目录执行。Cargo 使用主工作区的共享 `target/`。这些检查以后台方式运行。

```powershell
cargo test -q --locked --offline -p me-physics -p me-scene --lib area_force -- --show-output
cargo test -q --locked --offline -p me-cli --test area_force_cook -- --show-output
cargo test -q --locked --offline -p me-editor --bin me-editor --message-format=short -- physics_2d::area_force::tests physics_2d::wireframe::area_tests composite_scene::tests --show-output
git diff --check origin/rewrite/v2...HEAD
git diff --cached --check
git diff --cached --name-status -- docs
Get-FileHash crates/me-scene/tests/fixtures/area-force-mvp-v49.mscene.bin -Algorithm SHA256
```

对集成差异中的 16 个 Rust 文件执行 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 语法解析。差异空白、6 个记录链接和两个获批版本的规格文件核对均退出 `0`。`MSCENE49` 的 SHA-256 为 `1cb682a99385a5fc9241a83b678b05b8ded31d1fd584d00f4f96b5ef002324fe`，与历史生产 Cook 相同。 [历史回执](task_ad1bc98c.md)

子提交已有定向通过记录。固定步回放覆盖 30 条轨迹和三组接触基线，归档 4 项、生产 Cook 1 项、Editor 无窗口检查 13 项通过。集成树的 Cargo 复跑已提交共享队列，退出码待补录。 [物理回执](subtask_13bf61df.md) · [Cook 回执](subtask_7f04c2bc.md) · [Editor 回执](subtask_b52ca5d0.md)

## 待集成批次验证

- 冻结同一提交的 Windows Editor、Player、CLI，记录 Git 提交号、二进制 SHA-256、退出码与报告路径。对 Editor Game 和 Player 运行下列作者夹具，按 AE2-01 至 AE2-05 的容差和精确字段对账两端版本 `2` 的报告。报告新增 Sensor 角度、实心接触状态和 Collision 序列，对账器需读取这些字段。
- 按 Cook 子单的复现命令生成作者项目，用冻结 CLI 生产 Cook。按 AE2-04 验证常规 Player 从包内 BIN 启动，记录实际加载路径、组件配置、逐步真值和旧档基线对照。 [Cook 复现](subtask_7f04c2bc.md#集成候选复现)
- 按 AE2-U01 至 AE2-U07 在冻结候选运行 Editor `--capture-editor` 和 Player `--headless-capture`。记录 200／280／300 逻辑 px、两档相机缩放、停力线型、视图切换和保存重开。UI 树断言用于定向覆盖，实际画面交由批次走查。 [作者入口子单](subtask_b52ca5d0.md#集成批次取证) · [离屏命令样式](task_bf15c973.md#af-04-子单复核与冻结画面)

```powershell
$out = 'tmp/docs-artifacts/task_81cb7ffb/candidate'
$fixture = 'assets/physics-2d-area-force'
& "$candidate/me-editor.exe" --nographics --verify-physics-2d-area-force "$out/editor" --area-force-project $fixture
& "$candidate/me-player.exe" --nographics --verify-physics-2d-area-force "$out/player" --area-force-project $fixture
```

`$candidate` 指同批冻结的候选目录。原始证据存入主工作区 `tmp/docs-artifacts/task_81cb7ffb/`。
