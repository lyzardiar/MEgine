# task_b5efec40 Inspector 共享控件候选验收

- 工作树候选源码：`91a47d2f21e7998b43556f29a6215b6ff6eb26fc`；包含整改提交 `da668dbd527b287541d705414c0c7ec9ddf2c937`。
- 核查时主工作区 `rewrite/v2` 为 `2d421ae0c49177977ebafa76242672263a151dce`，包含上述工作树提交。共享候选目录中均无对应 SHA。最新主干候选及 Editor 指纹尚未产生。
- 旧基线：`G:/work/github/MEgine/tmp/shared-release-candidates/c3a8a1b/candidate.json`；Editor SHA-256 `c9b5b9b50385339d677507963fd64475b25f21f79b97b3d32bc1f2e8190cd8b9`。该版本早于整改，仅作对照。
- 前帧及原始基线报告：`G:/work/github/MEgine/tmp/docs-artifacts/task_42fa76f2/`；包括 `transform-{368,200}.png`、`sprite-{368,200}.png`、`particles-{368,200}.png`、`particle-replay/summary.json` 和 `prefab-positive-control/summary.json`。

## 本次执行

| 项目 | 命令或结果 | 退出码 |
|---|---|---|
| 整改合入 | `git merge-base --is-ancestor da668dbd527b287541d705414c0c7ec9ddf2c937 HEAD` | 0 |
| 主干包含本工作树 | `git merge-base --is-ancestor 91a47d2f21e7998b43556f29a6215b6ff6eb26fc 2d421ae0c49177977ebafa76242672263a151dce` | 0 |
| Release 构建 | `cargo build --locked --release -p me-editor --bin me-editor --message-format=short`；受管队列排队期间发现主干前进，主动中断，未进入编译。日志 `tmp/docs-artifacts/task_b5efec40/release-build.log` | 中断，无构建退出码 |

未执行：INS-01 至 INS-07 的整改后布局树、交互回放、后帧及视觉判定；没有同 SHA Editor，不能用旧候选代替。此前上游记录的两处编译错误本次没有复现或确认修复。无本次测试失败判定。

## 后续复验

在包含最新主干的受管工作树先查找匹配源码、锁文件和 Windows x86_64 默认配置的共享候选；不存在时使用共享 target 执行 `cargo build --locked --release -p me-editor --bin me-editor --message-format=short`，冻结 `candidate.json` 和 Editor SHA-256。随后执行：

```powershell
cargo test --locked -q -p me-editor --bin me-editor inspector_shared_controls -- --nocapture
crew-build -- powershell -NoProfile -File scripts/replay-inspector-shared-controls.ps1 -Editor <候选Editor路径> -Output tmp/docs-artifacts/task_b5efec40/replay -ParticleReplay -PrefabReplay
```

抓帧为离屏、DPI 1.0、默认布局，三样本各使用 1600×900／368 px 与 873×900／200 px。记录各命令退出码、布局及交互结果、前后帧路径与哈希；脚本输出本身不能代替 INS-01 至 INS-07 的完整判定。

## 返工验收（固定候选 4dbf631）

- 核对时主干 `4dbf631a9a5afe836a0b227f6a5bfc8f9853eb14`；构建工作树 `744faf0b0a1598d2646b2317bc717a4449aa669c` 包含主干，与主干唯一差异是本记录文档。目标 `x86_64-pc-windows-msvc`，Release，默认特性；Cargo.lock SHA-256 `b065295885fb2c3b00681d8efdd04f0524c17174a3465f3c92655e441f1e7f4f`。
- `cargo build --locked --release -p me-editor --bin me-editor --message-format=short` 退出 **0**。冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/4dbf631/candidate.json`，Editor `G:/work/github/MEgine/tmp/shared-release-candidates/4dbf631/me-editor.exe`，SHA-256 `ddd72f75960b16ef01be73a3a321a438e87e215dfe4317e4d12a34fa96d9e195`。日志 `tmp/docs-artifacts/task_b5efec40/release-build.log`。
- `cargo test --locked -q -p me-editor --bin me-editor inspector_shared_controls -- --nocapture` 退出 **101**，未运行用例。`crates/me-audio/src/lib.rs:27` 的 `MixerCompressorDef` 未解析，`mixer_graph.rs:82,218`、`mixer_session.rs:140,146` 的 `compressor` 字段未解析；`crates/me-project/src/audio_mixer.rs:81,86` 源码包含这些定义，须排查实际依赖产物。日志 `tmp/docs-artifacts/task_b5efec40/shared-controls-test.log`。
- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/replay-inspector-shared-controls.ps1 -Editor G:/work/github/MEgine/tmp/shared-release-candidates/4dbf631/me-editor.exe -Output tmp/docs-artifacts/task_b5efec40/replay -ParticleReplay -PrefabReplay` 退出 **1**。首项 HeroSphere 368 px 报 `thread 'main' has overflowed its stack`，进程退出 **-1073741571**。首次未指定 ExecutionPolicy 的调用被本机策略拦截，退出 1。
- 对冻结候选单独运行其余五个抓帧，以及 `--nographics --verify-particles-2d-narrow <目录>`、`--nographics --verify-prefab-overrides <目录>`，均报主线程栈溢出，退出 **-1073741571**；各日志位于 `tmp/docs-artifacts/task_b5efec40/`。因此候选的六张后帧、布局树和交互报告均未产生，INS-01 至 INS-07 无法判通过。

## 栈大小诊断（非冻结候选验收）

对候选副本仅修改 PE32+ Optional Header 的 `SizeOfStackReserve`，从 1048576 改为 33554432 字节；诊断副本 SHA-256 `a3a1386578311660688f7ce6b4f18badc12724c15e3c9bfef0a5561ab948608f`，使用同一脚本、场景和 DPI 1.0 运行。脚本退出 **1**，因为 Prefab 回放失败。副本已清理，六张诊断后帧、日志及报告位于 `tmp/docs-artifacts/task_b5efec40/stack-probe/` 和 `stack-probe.log`；图像不是原始候选帧。

- 粒子报告 30 通过、0 失败；`particle-replay/summary.json` SHA-256 `979d21c063459d4b01650ec564f15c6ae1f43bbbd0648827ea4e99403c0d9145`。
- Prefab 报告 48 通过、2 失败：`PF-10.geometry_keyboard`、`PF-10` 均报 `Scale axis width below 58 px`；`narrow_and_play` 套件同报该错误。断言位置 `crates/me-editor/src/headless_prefab_overrides/inspector.rs:94`；报告 `prefab-positive-control/summary.json` SHA-256 `b0f932b9874b16552466c0cba5943edcab1943569c0a59b67b835c1c68dd87a8`。
- 后续修复主线程栈溢出和测试编译依赖后，须在未修改的候选重跑完整脚本和定向测试，再根据布局树、交互结果和原帧判定 INS-01 至 INS-07。
