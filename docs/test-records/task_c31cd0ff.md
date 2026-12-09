# task_c31cd0ff 2D 相对关节旧档数值归一提示

## 变更与验证范围

- `crates/me-scene/src/format.rs`、`format/binary.rs`、`format/upgrade.rs` 和 `format/relative_joint_2d.rs` 负责读取 RON 或二进制场景，并按场景实体 ID 返回实际归一的字段。
- `crates/me-editor/src/scene_document.rs`、`physics_2d.rs` 和 `physics_2d/relative_form.rs` 将本次加载的字段清单显示在关节状态区。
- `crates/me-editor/src/scene_document/tests.rs` 经场景打开入口回放两次。覆盖旧 RON 的负 Max Force、多字段归一和有效旧档，并在 360 px、200 px Inspector 核对提示、回显、撤销记录和源文件内容。

## 复现

```powershell
New-Item -ItemType Directory -Force tmp/docs-artifacts/task_c31cd0ff | Out-Null
cargo test -q -p me-editor relative_joint_legacy_normalization_replay -- --nocapture 2>&1 |
    Tee-Object -FilePath tmp/docs-artifacts/task_c31cd0ff/replay.log
$LASTEXITCODE
```

日志在 `tmp/docs-artifacts/task_c31cd0ff/replay.log`。回放夹具由测试写入同目录下的 `replay-*`。

## 实际结果与待测

- `git diff --check` 退出码 0。
- 修改的 8 个 Rust 文件经 `rustfmt --edition 2024 --config skip_children=true --emit stdout <修改的 Rust 文件>` 解析，退出码 0。
- 首轮定向命令退出码 101。编译 `me-scene` 时，已加载的依赖缺少当前源码中定义的 `RelativeJoint2D`、`ConstantForce2D` 和 `ParticleSystem2D::ring_buffer`，共报告 25 个错误。回放未开始。首轮日志为 `tmp/docs-artifacts/task_c31cd0ff/replay-first.log`，SHA-256 为 `67dabcf931aced4836e34c17f26d924e6d650edfbff358c236937884a6ac4720`。
- 受管重试退出码 101。更新物理和特效 crate 的入口文件时间戳后，首轮缺符号错误消失，`me-scene` 编译剩余三项错误。测试仍未开始。
- `crates/me-scene/src/format/legacy/v14/particle_v17.rs:64` 报 E0063。旧粒子转换缺少 `ParticleSystem2D::ring_buffer` 初始化。该初始化来自上游提交 `da21229`，本任务的候选提交未改该文件。
- `crates/me-scene/src/script_host.rs:388` 报 E0407 和 E0425。已加载的 `me-script` 依赖缺少当前源码已有的 `overlap_point_2d` 和 `ScriptOverlapPointQuery2D`。
- 重试日志为 `tmp/docs-artifacts/task_c31cd0ff/replay.log`，SHA-256 为 `1938bd4ed1146ff2a5cd4cf7d65b9d5b85d04fca95ff85396f63f05d31511f95`。
- 待验证项包括本单旧 RON 定向回放、二进制旧档独立回放及完整双宽度交互。处理编译阻塞后先执行本单定向命令。

受管重试复现命令如下。文件内容保持原样。

```powershell
$replayCommand = @'
$stamp = [DateTime]::UtcNow
foreach ($file in 'crates/me-physics/src/lib.rs', 'crates/me-vfx/src/lib.rs') {
    (Get-Item -LiteralPath $file).LastWriteTimeUtc = $stamp
}
cargo test -q -p me-editor relative_joint_legacy_normalization_replay -- --nocapture
exit $LASTEXITCODE
'@
$encodedReplay = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($replayCommand))
crew-build -- pwsh -NoProfile -EncodedCommand $encodedReplay 2>&1 |
    Tee-Object -FilePath tmp/docs-artifacts/task_c31cd0ff/replay.log
$LASTEXITCODE
```
