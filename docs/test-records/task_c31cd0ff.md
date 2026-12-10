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

## 前置修复合入后的回放

- 验证提交为 `d6a9ac370c82cb15c3b4f54eef69f6aa822549c7`。`git merge-base --is-ancestor <提交> HEAD` 核对 `d5f817a`、`d53acb2`、`8352b6d`、`d17fa99` 和 `d8d7e2c` 均已包含，退出码均为 0。
- 在干净工作树运行回放。`me-script` 和 `me-scene` 均由根 `Cargo.toml` 的本地路径解析，来自同一提交。`git rev-parse HEAD:crates/me-script HEAD:crates/me-scene` 返回 `8519ebaa532a17ec32596ee191a432a388f373ac` 和 `852f06ddd6b7cc753bbac38a0ab1007913043de5`。
- 使用 PATH 中的受管 Cargo 和共享 `G:\work\github\MEgine\target`。

```powershell
$dir = 'tmp/docs-artifacts/task_c31cd0ff/post-integration'
New-Item -ItemType Directory -Force $dir | Out-Null
cargo test -q -p me-editor relative_joint_legacy_normalization_replay -- --nocapture *> "$dir/replay.log"
$LASTEXITCODE
Get-FileHash "$dir/replay.log" -Algorithm SHA256
```

- 退出码 `101`。通过 0，失败 0，未执行 1。编译进入 `me-ui-bridge`，本日志未重现前两轮的 `me-scene` 诊断。测试程序未启动，本次没有生成回放夹具。
- 首错为 `crates/me-ui-bridge/src/canvas.rs:21` 的 E0432，`canvas_script_layout` 未在 crate 根解析。`canvas_font.rs:317`、`canvas_content_fit.rs:205` 同报 E0433。`canvas.rs:262` 报 E0422，脚本导出为 `CanvasLayoutRects`，调用仍使用 `ScriptCanvasLayoutRects`。`canvas.rs:511` 报 E0308，`resolve_groups` 需要 `&mut World`，调用传入 `&World`。五项均需在 Canvas 集成线上处理。
- 日志 `tmp/docs-artifacts/task_c31cd0ff/post-integration/replay.log`，SHA-256 `00c27e50879585a7b86fa38eabc027be64e55552228b1fc29a9bf4932b7afd33`。
- 已审查定向断言。负 `Max Force` 预期回显 `0` 且只列 `Max Force`。多字段旧档预期只列 `Linear Offset`、`Angular Offset`、`Max Force`、`Correction Factor`，对应回显逐项与归档值比较。有效旧档预期回显 `3` 且无提示。Canvas 集成修复合入后，用上面的命令在同一提交验证三组断言。二进制旧档独立回放和完整双宽度交互列入批次。

## 合入前的检查和阻塞记录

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
