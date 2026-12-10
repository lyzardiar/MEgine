# task_eb85095c Canvas 脚本布局刷新补齐

## 变更与核查

- 核对 `task_4fc622a8` 归档与 `docs/designs/canvas-script-layout-flush.md`。原始功能提交 `0863a81` 和合入提交 `abcd4a3` 已包含调用方。两棵 Git 树均缺少 `crates/me-ui-bridge/src/canvas_script_layout.rs` 以及 `lib.rs` 的模块注册。`git check-ignore -v` 未找到适用规则。缺口已存在于原始交付提交，历史没有记录该文件如何被漏入暂存区。
- 候选 `8dfb126` 补齐 `crates/me-ui-bridge/src/canvas_script_layout.rs`、`lib.rs` 与 `canvas_input.rs` 的主 Game 视图接线。临时候选复用 `CanvasFrame` 的根筛选、布局求解和坐标输出，使用已提交输入、回调内暂存文本和滚动副本。整个候选成功后才返回回调私有几何。
- `canvas.rs`、`canvas_projection.rs`、`canvas_fit_scroll.rs`、`canvas_font.rs`、`canvas_input_field.rs` 与 `me-render/src/frame_camera.rs`、`me-script/src/localization_api.rs`、`me-ui/src/{text,text_edit}.rs` 支持几何版本比较、控件文字、本地化和滚动输入。原有 SDK 签名与指针拾取入口继续使用。
- `35a94ed` 在 `crates/me-scene/src/format/legacy/v14/particle_v17.rs` 补上 V17 粒子的 `ring_buffer` 默认值。首轮检查因该依赖的 `E0063` 停止。旧数据使用与其他迁移一致的 `Disabled`。
- `37660ec` 在 `crates/me-ui-bridge/src/canvas.rs` 使用已导出的 `CanvasLayoutRects` 类型，并将 `canvas_group.rs` 的继承查询接到只读世界。首轮 CLF 编译报告了原接线的 `E0422` 与 `E0308`。
- CRA 回放使用 `37660ec` 与独立候选 `9617214`。临时源码合并 `canvas.rs` 的正式拾取发布与 `canvas_input.rs` 的主视图登记。合并预检在这两个文件产生冲突，回放副本保留共享登记与正式帧拾取快照。回放副本位于本地证据目录。
- `crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 与 `crates/me-ui-bridge/tests/fixtures/canvas_script_layout_flush.rs` 使用 `despawn_no_free` 和 `spawn_at` 显式复用实体槽位，稳定覆盖相同索引下的旧代际句柄。`cceaefa` 保留新句柄供坐标回放清理。
- `ece34ff` 合入基线 `3b914cd`，保留基线已经补齐的 V17 粒子迁移字段。`449b43a` 删除 `crates/me-script/src/physics_3d.rs` 重复导入的 `ScriptHostAdapter`，修复合入后 CLF 编译的 `E0252`。
- `32eb751` 为 `crates/me-ui-bridge/tests/fixtures/canvas_script_layout_flush_world.rs` 的两个根显式设置常量像素缩放，使 320 × 240 视口与 CLF 夹具的固定像素断言一致。
- `d3df163` 合入 `95288de`。保留 ScrollRect 的 `with_scroll`、`PendingScriptScrolls` 和正式帧滚动快照。布局预览使用现有的 `LocalizationRuntime::snapshot()` 读取语言和目录。此前两次重测引用已在源码中定义的 `layout_locale()`，仍收到共享构建产物的 E0599，均退出 101。
- `8a65290` 补回合入后 `crates/me-script/src/physics_3d.rs` 唯一需要的 `ScriptHostAdapter` 导入。上一轮类型检查在该文件退出 101。同期 CLF 编译读取到旧的共享 `me-script` 产物，报告 `with_scrolls` 和 `with_scroll` 缺失，尚未执行回放，退出 101。
- `63fa533` 让 CLF-06 使用独立故障槽位执行抛错，再用健康槽位检查同一世界的回滚结果。宿主在 `crates/me-script/src/lifecycle.rs` 停止调度已故障槽位，原夹具在阶段 64 等待该槽位提交标记。

## 校验命令与结果

证据目录 `tmp/docs-artifacts/task_eb85095c/`。

| 校验命令 | 结果 | 证据 |
| --- | --- | --- |
| `git cat-file -e <提交>:crates/me-ui-bridge/src/canvas_script_layout.rs` 和 `git show <提交>:crates/me-ui-bridge/src/lib.rs` | 两个历史提交源文件退出 128、注册匹配退出 1。候选两项均退出 0。 | `static.log` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <候选提交的 12 个 Rust 文件>` | 12 个文件语法解析通过，退出 0。 | `static.log` |
| `git diff --check 046953c 8dfb126` | 退出 0。 | `static.log` |
| `node` 用 `new Function('return (' + source + ')')` 解析 CLF 与 CRA JS 夹具 | 2 个夹具通过，退出 0。 | `static.log` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout` 与 `git diff --check 046953c 37660ec` | 最终代码候选 14 个 Rust 文件和 CRA 合并副本的 4 个入口文件均通过语法解析，差异检查退出 0。 | `final-static.log` |
| `cargo check -p me-ui-bridge --message-format=short` | 首轮在 `particle_v17.rs:64` 编译失败，退出 101。补齐迁移默认值后退出 0。合入基线并修复重复导入后再次退出 0。编译有现有的弃用和未使用导入警告。 | `cargo-check-first.log`、`cargo-check.log`、`cargo-check-baseline.log` |
| `git merge-tree --write-tree f7d3b22 32eb751` | 对远端基线预检无冲突，退出 0。最终候选 17 个 Rust 文件语法解析通过，差异检查退出 0。 | `merge-ready-static.log` |
| `cargo test -q -p me-ui-bridge --test canvas_script_coordinates -- --nocapture` | 早期编译与实体槽位断言失败均退出 101。修复后 CSC 45 个回调阶段通过。CLF-01 通过，CLF-02 在第 20 阶段因默认缩放得出错误局部坐标，1 项失败，6 项未执行，退出 101。显式设置夹具缩放后提交复测。 | `clf-first.log`、`clf-cache-mismatch.log`、`clf-slot-reuse.log`、`clf-baseline-duplicate.log`、`clf-fixture-compile.log`、`clf-fixture-scale.log`、`clf.log` |
| `python -B tmp/docs-artifacts/task_eb85095c/prepare-cra.py` | 临时源码准备和复跑均退出 0。准备脚本提取工作区源码、清单与编译时嵌入的插值和像素对齐资产。 | `cra-input.log`、`cra-reproduce-input.log` |
| `cargo test -q --manifest-path tmp/docs-artifacts/task_eb85095c/cra-source/Cargo.toml -p me-ui-bridge --test canvas_raycast_all -- --nocapture` | 先修复副本缺少清单和资产的问题，再刷新 `me-vfx/src/config.rs`、`me-script/src/lib.rs` 和 `canvas_coordinates.rs` 修改时间，使共享增量产物按副本源码重编译。最终运行 CRA-01，`canvas_raycast_replay.rs:77` 实际返回空栈，预期 3 个命中。0 项通过，1 项失败，9 项未执行，退出 101。 | `cra-first.log`、`cra-retry.log`、`cra-cache-mismatch.log`、`cra.log` |
| `python -B tmp/docs-artifacts/task_eb85095c/prepare-cra.py --fixed-scaler` 加同一 CRA 测试命令 | 副本准备退出 0。将缩放系数设为 0.5 以补偿 2 倍 DPI。CRA-01、CRA-02 通过。CRA-03 在 `canvas_raycast_replay.rs:77` 多返回滚动视口子项 `15v0`。2 项通过，1 项失败，7 项未执行，退出 101。测试使用独立 CRA 候选 `9617214`，临时副本未提交。 | `cra-fixed-input.log`、`cra-fixed-scaler.log` |
| `cargo check -p me-ui-bridge --message-format=short` | `8a65290` 退出 0。后续代码候选只修改测试夹具。 | `cargo-check-delivery.log` |
| `cargo test -q -p me-ui-bridge --test canvas_script_coordinates -- --nocapture` | `8a65290` 的 CSC 45 个回调阶段通过。CLF 5 项通过、1 项失败、2 项未执行，退出 101。CLF-06 阶段 64 的故障槽位未调度。 | `clf-delivery.log` |
| `cargo test -q -p me-ui-bridge --test canvas_script_coordinates -- --nocapture` | 最终代码候选 `63fa533`。QuickJS CSC-01 至 CSC-15 的 45 个回调阶段通过，CLF-01 至 CLF-08 的 8 项全部通过，退出 0。 | `clf-rollback.log` |
| 最终候选静态复查与合入预检 | `63fa533` 相对 `95288de` 的 5 个 Rust 文件通过语法解析。源文件、模块注册和 Game 视图登记存在。差异检查与 `rewrite/v2` 的 `62c13c8`、`874d231` 合入预检均退出 0。 | `delivery-static.log` |

`static.log` SHA-256 `3e0ded70d90e307a05ceeb229e41edb75b3f17f2d8f51f025c394785ae85e0cc`。

`final-static.log` SHA-256 `8915ff589177b844d7cfa1fae0fbf04c0c6faa4d514d12ce718a80d0ba3ccbb5`。

`cargo-check.log` SHA-256 `4c44f07d95b52134965fafe58d7f642d08d4d0853bf595917e71d2ed349f6d37`。

`cargo-check-baseline.log` SHA-256 `db26d35e51fbb69b6a4e4f56ae473d11a28e182a970ea097365abee4912fbcf1`。

`merge-ready-static.log` SHA-256 `d886406293fc376f15f2ec6437efeec8dec286dd7455f42bab291553eff1c084`。

`clf-fixture-scale.log` SHA-256 `99f37fe3f366bbee1a0f0e3a2243cb555f80ceb95ab1d8868c1ae8a21a82bec6`。

`cra.log` SHA-256 `1dba17f3bde793b66155d8a98a8831cc5c015bb4e57f5dd5d3d76ab723064884`。

`cra-fixed-scaler.log` SHA-256 `ff872a7f83809dc1cf55911b95b347f977cab96c73495a2c0f086ebb420fde5e`。

`cargo-check-delivery.log` SHA-256 `1075fd34db811216862aab38936152c20ac536a4dc48d044461b35815da44a9e`。

`clf-delivery.log` SHA-256 `37d45fe9867ce7d2d4c34d956310056f2b02d690651b9f89bee3c63614b811e6`。

`clf-rollback.log` SHA-256 `e3605498610ba3f0c04bfb16782a3a1dd729e0b0aec6510ecc21080441347a7c`。

`delivery-static.log` SHA-256 `844f61541ee1b3d728cb8bdeaa116d08182d7eb55edc1805356b4f03613e6e5a`。

静态校验可在仓库根目录的 PowerShell 复跑。

```powershell
$range = '95288de...63fa533'
foreach ($file in (git diff --name-only $range -- ':(glob)**/*.rs')) {
    rustfmt --edition 2024 --config skip_children=true --emit stdout $file > $null
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
git -c core.whitespace=cr-at-eol diff --check $range
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
git cat-file -e '63fa533:crates/me-ui-bridge/src/canvas_script_layout.rs'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if (!(git show '63fa533:crates/me-ui-bridge/src/lib.rs' | Select-String '^mod canvas_script_layout;$')) { exit 1 }
if (!(git show '63fa533:crates/me-ui-bridge/src/canvas_input.rs' | Select-String 'canvas_script_layout::layout_source')) { exit 1 }
git merge-tree --write-tree 874d231 63fa533
exit $LASTEXITCODE
```

## 待批次验证

- Editor Play、Native Player 的无头主视图回放与实际 Web WASM 回放纳入批次验收。现有 CLF-05 夹具分别验证脚本返回 `reentrant` 与测量阶段无法再次取得守卫。完整的同测量阶段嵌套脚本回放仍需覆盖。
- CRA-03 交给命中栈任务定位滚动视口对后代的裁剪，随后复跑 CRA-01 至 CRA-10。
