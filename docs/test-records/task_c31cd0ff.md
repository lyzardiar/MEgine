# task_c31cd0ff 2D 相对关节旧档数值归一提示

## 变更与验证范围

- `crates/me-scene/src/format.rs`、`format/binary.rs`、`format/upgrade.rs` 和 `format/relative_joint_2d.rs` 负责读取 RON 或二进制场景，并按场景实体 ID 返回实际归一的字段。
- `crates/me-editor/src/scene_document.rs`、`physics_2d.rs` 和 `physics_2d/relative_form.rs` 将本次加载的字段清单显示在关节状态区。
- `crates/me-editor/src/scene_document/tests.rs` 经场景打开入口回放两次。覆盖旧 RON 的负 Max Force、多字段归一和有效旧档，并在 360 px、200 px Inspector 核对提示、回显、撤销记录和源文件内容。

## 集成验证结果

- 验证代码提交 `8870ae6371489bfc248c1fd709fe038e34dabb24`。该提交包含两处编辑器测试编译修复和回放断言修正，`me-script` 与 `me-scene` 均取自该提交，Git 树与下文 `6bc5b48` 的记录一致。使用 PATH 中的受管 Cargo 和共享 `G:\work\github\MEgine\target`。
- 定向无头回放退出码 0。通过 1、失败 0、未执行 0。399 项被过滤，超出本次定向范围。测试耗时 0.13 秒。
- 三个 RON 旧档各打开两次，在 360 px 和 200 px 的 Inspector 树上核对提示和回显。负 Max Force 归零，提示只列 `Max Force`。多字段旧档只列 `Linear Offset`、`Angular Offset`、`Max Force`、`Correction Factor`，归档值与对应回显一致。有效旧档回显 Max Force 为 `3`，无归一提示。断言确认撤销／重做栈为空、场景保持未修改、源文件字节保持一致。
- 证据归档根为 `G:\work\github\MEgine\tmp\docs-artifacts\task_c31cd0ff\`。通过日志为 `post-canvas-8870ae6/replay.log`，SHA-256 `98df72382c60b71b5b625d08553596fb5a95e13a4026a1b3e0cd116b921859a8`。三个旧档夹具位于 `replay-1796869724494143800/assets/`。下文三份 Canvas 合入后的失败日志也已保留在该根目录。
- 待批次验证二进制旧档及双宽度完整交互。本次覆盖场景打开入口和 Inspector 树，二进制迁移及完整交互尚无本单的运行判定。
- 回放通过后，对齐主线 `61474a3` 的等价 `bevy_ecs` 导入写法以消除合入冲突。回放结果对应上述验证代码提交。

## 复现

```powershell
$dir = "tmp/docs-artifacts/task_c31cd0ff/post-canvas-$(git rev-parse --short HEAD)"
New-Item -ItemType Directory -Force $dir | Out-Null
cargo test -q -p me-editor relative_joint_legacy_normalization_replay -- --nocapture *> "$dir/replay.log"
$LASTEXITCODE
Get-FileHash "$dir/replay.log" -Algorithm SHA256
```

## Canvas 修复合入后的集成回放

- 首次回放在干净集成提交 `6bc5b482ee43287508968c3939eb3d336fc1337d` 执行，已包含 Canvas 修复 `501367456b7923b47c06e38b5a0db26be00647fd`。根 `Cargo.toml` 将 `me-script` 和 `me-scene` 解析到同一工作树。两包在该提交的 Git 树分别为 `907d528aaa3316aef71d7948e654cf99b04741d5` 和 `605fea0dce119ebc60b850cfdffcc13efed431a1`。
- 编译通过 `me-ui-bridge`，随后在 `crates/me-editor/src/headless_particles_2d_script_emit/shared.rs:72` 遇到 E0433，`Resource` 派生宏无法解析 `bevy_ecs`。退出码 101，通过 0、失败 0、未执行 1。日志 `tmp/docs-artifacts/task_c31cd0ff/post-canvas-6bc5b48/replay.log`，SHA-256 `e24ab4b0ea46151387ec95571acd15af19ce0a7662e7fa0d8a4a6f882b6e1e54`。
- 提交 `c05061b0c0c3e2f1c22617e09ed5e1a0d7c7c04a` 在该模块导入 `me_ecs` 已导出的 `bevy_ecs`，用于解析派生宏生成的路径。场景和脚本包的 Git 树与上一集成提交一致。
- 在 `c05061b` 复跑时已越过 E0433。`crates/me-editor/src/particle_preview_tests.rs:461` 的 `paused` 闭包参数报 E0282，退出码 101，通过 0、失败 0、未执行 1。日志 `tmp/docs-artifacts/task_c31cd0ff/post-canvas-c05061b/replay.log`，SHA-256 `ffc332a3a42be1afee76f7d92054d7de4104d2f2f2871190c4f67fcd2a59d9bd`。提交 `78ec1fcb3bb703ba16e655d790816e5b051116fb` 将该参数声明为 `bool`。
- 在 `78ec1fc` 编译成功并启动测试，退出码 101，通过 0、失败 1、未执行 0。负 Max Force 夹具通过。多字段夹具的提示与 Max Force 回显通过，线性偏移定位断言失败。旧档默认开启自动偏移，偏移值显示在 `P2Readonly` 控件。提交 `8870ae6371489bfc248c1fd709fe038e34dabb24` 修正三个偏移值断言的控件名。失败日志 `tmp/docs-artifacts/task_c31cd0ff/post-canvas-78ec1fc/replay.log`，SHA-256 `b6d328dc9eabaedcfc20690147961ad866f65738bbc1a1899e06d024d2c32ee9`。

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
