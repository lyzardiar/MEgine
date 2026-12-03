# task_d3bfd352 · CO-06 四帧 Inspector 同屏取证

## 变更范围

- `crates/me-editor/src/headless_composite_collider_2d/scene/cases.rs` 复用 CO-06 离屏夹具和既有 Inspector 滚轮路由。禁用、重新启用和移除超限曲线前揭示来源状态区；删除组沿用恢复帧的滚动位置。切换到组以操作启用按钮后，恢复来源的滚动位置。
- `crates/me-editor/src/headless_composite_collider_2d/scene.rs` 将状态和适用原因的逐行排版矩形与有效裁剪矩形写入同帧回执，逐行比对并确认文字为展示节点。回执关联来源 #102、组 #100、发布序号、代次、Scene 轮廓、点／射线和退役句柄。
- `crates/me-editor/src/workspace.rs` 允许离屏探针针对当前已发布的预览布局并滚动，将曲线移除留给下一次常规布局发布。恢复仍在删除组之前执行，保留夹具原有步骤及 66→67 的恢复断言。

## 检查与证据

证据根目录为共享仓根下的 `tmp/docs-artifacts/composite-collider-2d/task_d3bfd352/`。

- 原始对照取自上游 `task_23766bd4/run-e11fac31/editor/editor-scene-receipt.json`。四张旧帧的来源状态标签纵坐标均为 `717 px`，有效裁剪矩形均为空。
- 对三处 Rust 源文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 的语法解析和 `git diff --check`，退出码均为 `0`。
- 首轮单包检查退出 `101`。共享缓存中的 `autocfg` 依赖文件写入失败，Windows 路径错误码 `3`。保留 `cargo-check.log` 和 `cargo-check.exit`。
- 同命令通过受管队列重跑，退出 `0`，编译耗时 22.86 秒。仅有既有 `polygon_vertices.rs` 未读取字段警告。见 `cargo-check-retry.log` 和 `cargo-check-retry.exit`。
- 首轮 `composite_scene_capture` 退出 `101`。`tracing-subscriber` 编译时找不到 `tracing`（`E0463`），未启动抓帧。见 `cargo-test.log` 和 `cargo-test.exit`。
- 同配置重试退出 `101`，到达 Editor 测试二进制编译。基线已有两处长度不匹配（`E0308`）：`inspector_particle_2d_collision_tests.rs:72` 和 `inspector_particle_2d_sub_emitter_tests.rs:172` 仍使用 9 项折叠数组，噪声变更引入了第 10 项。见 `cargo-test-retry.log` 和 `cargo-test-retry.exit`。需由粒子任务修复这两处用例。
- 第三轮在这两处测试字面量末尾临时补 `false`，以相同配置只跑 `composite_scene_capture`，退出 `0`。1 个 Rust 用例通过，5 项 Scene 检查通过，0 项失败，运行用时 9.23 秒。临时输入及原文件 SHA-256 留在 `particle-test-only-inputs.json`，运行后恢复原始字节并复核两份哈希。见 `cargo-test-isolated.log` 和 `cargo-test-isolated.exit`。
- `python -B "$proof/audit-co06.py" "$proof/debug-scene-isolated"` 退出 `0`，检查四帧 PNG 尺寸和 SHA-256、200 px Inspector、文字与有效裁剪矩形、轮廓、点／射线和旧句柄。见 `audit-co06-debug.log` 与 `audit-co06-debug.exit`。

原帧以 `debug-scene-isolated/scene/` 为相对目录，Inspector 实测矩形为 `[680,69,200,547]`，四帧均为 `880×640`。各状态和原因的文字矩形都与各自有效裁剪矩形一致。

| 原帧 | 来源 #102 的状态与原因 | 同帧发布及验证 |
| --- | --- | --- |
| `co06-disabled.png` | Independent fallback · Group disabled | 32。组轮廓撤下，显示独立回退线，点／射线命中 #102。 |
| `co06-reenabled.png` | Consumed by group | 48。组 #100 第 2 代外环，点／射线命中 #100。 |
| `co06-deleted.png` | Independent fallback · Group missing | 68。保留组 #100 的稳定引用，独立回退线与点／射线均对应 #102。 |
| `co06-recovered.png` | Consumed by group | 66→67 首次发布，组 #100 第 3 代外环，点／射线命中 #100；#102／#103 的原句柄均已退役。 |

`debug-scene-isolated/editor-scene-receipt.json` SHA-256 为 `269c05fe26cd3ab9912af97962cb6051adc9a76d1bfb6d647085b834b7dacf93`。夹具 SHA-256 为 `a276e2735d5b4b41f1ade6260f43251eeb1063e24f44443c282cdf43e3a415d0`；与上游 Release 夹具的文本差异只有序列化版本从 47 升至 48。

## 复跑

若基线仍有上述粒子测试编译错误，复跑 Debug 用前述临时补齐步骤隔离，并在结束后还原两处粒子文件。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/composite-collider-2d/task_d3bfd352'
cargo check --locked --offline -p me-editor --message-format=short
$scriptDebug = "profile.dev.package.me-script.debug='line-directives-only'"
$env:ME_EDITOR_COMPOSITE_SCENE_CAPTURE_DIR = "$proof/debug-rerun"
cargo test --locked --offline -q -p me-editor --bin me-editor --config $scriptDebug headless_composite_collider_2d::scene::composite_scene_capture -- --exact --nocapture
Remove-Item Env:ME_EDITOR_COMPOSITE_SCENE_CAPTURE_DIR
python -B "$proof/audit-co06.py" "$proof/debug-rerun"
```

## 待批次验证

QA 在含本任务的候选提交上复用共享 `target/`，冻结单个 Release Editor 并记录候选提交与二进制 SHA-256。在共享仓根使用新取证目录运行以下命令，核对四张原帧和发布回执后送视觉复审。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/composite-collider-2d/task_d3bfd352'
cargo build --locked --offline --release -p me-editor --bin me-editor --message-format=short
if ($LASTEXITCODE -ne 0) { throw 'Release Editor build failed' }
$candidate = "tmp/shared-release-candidates/$(git rev-parse --short=12 HEAD)"
New-Item -ItemType Directory -Force $candidate | Out-Null
$frozenEditor = Join-Path $candidate 'me-editor.exe'
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release/me-editor.exe') $frozenEditor
Get-FileHash $frozenEditor -Algorithm SHA256
& $frozenEditor --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/task_d3bfd352/release-scene --composite-collider-scene-only
python -B "$proof/audit-co06.py" "$proof/release-scene"
```

上游冻结 Editor `fff4dcb` 的回执只用于对照。Release Editor 构建和视觉签收按批次执行。
