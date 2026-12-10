# task_c1be1fc1 CPU 2D 粒子预热

## 变更范围

- `crates/me-vfx/src/{config,runtime,simulation}.rs` 共享固定步、会话生命周期及裁剪诊断。F0 保留粒龄、发射相位、实际 seed 和出生序号。
- `crates/me-scene/src/format*`、`prefab_particle_fields.rs` 和 `prefab_diff/fields.rs` 保存作者布尔值，迁移旧档，接入 Prefab 覆盖。BIN 写入版本为 `MSCENE72`。
- `crates/me-editor/src/inspector_particle_2d*`、`particle_prefab.rs` 和 `particle_preview*` 接入 Inspector、事务及预览详情。证据入口位于 `headless_particles_2d/`。
- `crates/me-scene/src/particle_prewarm_evidence.rs` 提供 Editor Game 与 Player 共用夹具和真值断言。Player 入口位于 `crates/me-player/src/{args,headless_capture}.rs`。

## 快速检查

| 命令 | 范围 | 结果 |
| --- | --- | --- |
| `git diff --check` | 工作树差异 | 通过，退出码 0 |
| `git diff --cached --check` | 提交差异 | 通过，退出码 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` | 33 个修改或新增的 Rust 文件 | 解析通过，退出码均为 0 |
| `cargo test -q -p me-vfx prewarm` | 首帧、重复 Play、重启、取种、截止步数、相位和容量隔离 | 受管检查排队 |
| `cargo test -q -p me-scene prewarm` | 旧档默认、RON/BIN、Prefab | 受管检查排队 |
| `cargo test -q -p me-editor prewarm` | Inspector 撤销重做和独立预览 | 受管检查排队 |
| `cargo check -q -p me-editor --message-format=short` | Editor 类型检查 | 受管检查排队 |
| `cargo check -q -p me-player --message-format=short` | Player 类型检查 | 受管检查排队 |

受管命令使用主工作区共享 `target/`。排队中的命令尚无退出码，未计为通过。

## 批次验证

在仓库根目录运行。`$editor` 与 `$player` 指向用同一集成候选构建的二进制。

```powershell
$out = 'tmp/docs-artifacts/task_c1be1fc1'
& $editor --nographics --verify-particles-2d-prewarm "$out/ppw"
if ($LASTEXITCODE -ne 0) { throw "Editor PPW exit $LASTEXITCODE" }
& $player --project "$out/ppw/project" --scene 'assets/ParticlePrewarmReplay.mscene.ron' --headless-capture "$out/ppw/player-f2.png" --frames 2 --particle-2d-prewarm-report "$out/ppw/player-ppw.json"
if ($LASTEXITCODE -ne 0) { throw "Player PPW exit $LASTEXITCODE" }
$editorFrames = (Get-Content -Raw "$out/ppw/editor-ppw.json" | ConvertFrom-Json).frames
$playerFrames = (Get-Content -Raw "$out/ppw/player-ppw.json" | ConvertFrom-Json).frames
if (($editorFrames | ConvertTo-Json -Depth 12 -Compress) -cne ($playerFrames | ConvertTo-Json -Depth 12 -Compress)) { throw 'PPW-08 frame mismatch' }
& $editor --nographics --verify-particles-2d-narrow "$out/ue"
if ($LASTEXITCODE -ne 0) { throw "Editor PPW-UE exit $LASTEXITCODE" }
```

- 核对 PPW-01 的 F0／F1／F2 存活数 `4／5／4`。F0 逐粒序号和年龄为 `2:2, 3:1, 4:1, 5:0`。
- 待执行 Editor／Player 双端对拍、Inspector 离屏布局与输入验证、保存重开和裁剪日志次数检查。证据写入 `$out/ppw/` 和 `$out/ue/`。
- 当前 CPU `ParticleSystem2D` 构建无 GPU 后端选择入口。预热 GPU 回退条件随 GPU 入口启用后验证。
