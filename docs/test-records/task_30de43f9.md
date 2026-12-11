# task_30de43f9 2D 浮力效应器

规格基线 `4ba8857`。实现依据 [固定步、归档与 Cook](../designs/buoyancy-effector-2d.md) 和 [Inspector 与液面辅助线](../designs/buoyancy-effector-2d-ue.md)。

## 变更范围

| 范围 | 路径与行为 |
| --- | --- |
| 共享固定步 | `crates/me-physics/src/buoyancy_effector2d.rs`、`world2d/buoyancy_effector*`、`world2d/step.rs`。按液体半平面求圆和旋转盒的浸没面积与形心，按刚体聚合浮力、力矩与阻尼。诊断按固定步采样。 |
| 归档与 Cook | `crates/me-scene/src/format*`、`canvas_transaction.rs`、`prefab_diff*`。保存 schema 73／`MSCENE73`，保留 `MSCENE72` 及更早版本读入，保存组件存在性、作者字段和 Prefab 覆盖。`crates/me-cli/tests/buoyancy_effector_cook.rs` 走生产 Cook。 |
| Inspector 与 Scene | `crates/me-editor/src/physics_2d*`、`controls.rs`、`keyboard.rs`、`scene_document.rs`、`scene_ops.rs`、`scene_2d_gizmo_input.rs`、`inspector_prefab_fields.rs`、`viewport_tabs.rs`。支持添加、键盘、诊断、撤销重做。Scene 单独绘制水平液面与液体侧刻线。 |
| 双端验证入口 | `crates/me-editor/src/headless_buoyancy_effector_2d.rs`、`crates/me-player/src/buoyancy_effector_2d_replay.rs`、`crates/me-scene/src/buoyancy_effector_2d_probe.rs` 和 `assets/physics-2d-buoyancy/`。按稳定 ID 查找夹具并报告首步与作者行为。 |

## 本次检查

| 命令 | 范围 | 结果 |
| --- | --- | --- |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` | 本任务改动的 92 个 Rust 文件 | 退出 `0` |
| `npm run check:asset-meta` | 暂存区支持的资产和 `.meta` 配对 | 退出 `0`，错误 `0` |
| `git diff --cached --check` | 提交差异的空白错误 | 退出 `0` |
| `git diff --cached --name-status -- docs` | 文档暂存范围 | 退出 `0`，仅新增本记录 |
| `git commit` 的架构与资产门禁 | 提交候选 `5566cc3` | 退出 `0`，架构检查覆盖 26 个包，有 56 项软门槛提示 |
| `cargo check --locked -p me-editor --message-format=short` | Editor 与共享归档类型检查 | 首轮退出 `1`，复用的 `me-physics` 元数据缺少本候选的浮力接口（`E0432`、`E0433`、`E0599`） |
| `cargo check --locked -p me-editor --message-format=short --config profile.dev.package.me-physics.debug=1` | 在共享目录内生成单独的 `me-physics` 检查元数据后复查 | 受管队列已接收，待退出码 |
| `cargo check --locked -p me-player --message-format=short` | Player 与共享归档类型检查 | 候选 `5566cc3` 退出 `0` |
| `cargo test --locked -q -p me-physics --lib buoyancy_effector` | `BE2-01`～`BE2-06` 定向用例 | 候选 `5566cc3` 退出 `0`，6 项通过、0 项失败、190 项过滤 |
| `cargo test --locked -q -p me-scene --lib buoyancy_effector_archive_tests` | `BE2-07` 归档与 Prefab | 首轮退出 `1`。共享 `target/debug/build` 中依赖输出路径缺失（Windows `os error 3`），用例未启动。受管重试已排队 |

真实 `MSCENE72` 夹具由 `d71eb17` 的生产 Cook 生成。`crates/me-scene/src/format/fixtures/buoyancy_effector_v72.mscene.bin` 的 SHA-256 为 `78192C532B875CF2158AE413C81B73940D7E88448CEAB5AE3720B0BAE709B0E5`。

## 待批次验证

用同一批冻结的 Windows Editor、Player 和 CLI。将源码提交、候选二进制 SHA-256、实际命令、退出码和用例结果登记到批次台账。报告、抓帧和临时 Cook 包写入 `tmp/docs-artifacts/task_30de43f9/`。

```powershell
$out = 'tmp/docs-artifacts/task_30de43f9'
$fixture = 'assets/physics-2d-buoyancy'
cargo test --locked -q -p me-scene --lib buoyancy_effector_archive_tests
cargo test --locked -q -p me-cli --test buoyancy_effector_cook
& "$candidate/me-editor.exe" --nographics --verify-buoyancy-effector-2d "$out/editor.json" --buoyancy-effector-project $fixture
crew-build -- "$candidate/me-cli.exe" build $fixture --target windows --out "$out/cooked"
& "$out/cooked/me-player.exe" --nographics --verify-buoyancy-effector-2d "$out/player.json" --buoyancy-effector-project "$out/cooked"
& "$candidate/me-editor.exe" --capture-editor "$out/editor.png" --mscene "$fixture/assets/scenes/Main.mscene.ron" --select Liquid
& "$out/cooked/me-player.exe" --project "$out/cooked" --headless-capture "$out/player.png" --frames 0
```

- `BE2-01`～`BE2-06` 已核对解析真值、离水休眠、排除与恢复、多形状、多液面、固定子步以及 Rapier 碰撞和触发事件。同一验证输入可复用本次结果。
- `BE2-07` 核对旧档、字段缺省、关闭和 Prefab 覆盖。Cook 集成用例覆盖七种场景，双端回放核对夹具 `Liquid` 稳定 ID `41` 与 `Circular Float` 稳定 ID `42` 的首步。对照值为 `v=(2.5,-5/3)`、`ω=10/7`。
- `BE2-U01`～`BE2-U06` 核对字段边界、双向 Tab、反馈、提交和撤销重做、图元投影与可见性、Play／Pause／Step 与 Stop、保存重开和 Prefab 还原。150% 实际渲染缩放和独立 Player 的图元隔离由批次离屏取证。当前选择模型只有 `Option<Entity>`，空选进入自动回放，多实体选择场景没有对应的编辑器操作。
