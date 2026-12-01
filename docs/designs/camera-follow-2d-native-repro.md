# 2D 跟随相机原生夹具复现

`task_dc26b109` 交接 `task_f32fb2bd`，沿用 `docs/designs/camera-follow-2d-round1.md` 的 Case02、固定 Editor 和窗口条件。候选源码为 `feb9c189184781a14c4491ae06c2b050eabc9c2b`，Editor SHA-256 为 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`。

## 准备与启动

从仓库根运行。每次选用新目录，保存操作只写入该副本。PowerShell 启动回执为 RON。

```powershell
$run = 'tmp/docs-artifacts/camera-follow-native-local'
python -B scripts/prepare-camera-follow-2d-native.py "$run/authoring"
$editor = (Resolve-Path 'target/camera-follow-feb9c18/bin/me-editor.exe').Path
$project = (Resolve-Path "$run/authoring").Path
$report = Join-Path (Split-Path -Parent $project) 'authoring-startup.ron'
Push-Location $project
try {
    & $editor --project . --scene scenes/Case02_BoundsClampAndCenter.mscene.ron --hub-result $report
} finally {
    Pop-Location
}
```

生成器复制 `meproject.ron` 和 17 对资产及 `.meta`，检查 GUID、导入类型、引用路径与纹理切片。平铺项目的资产根即项目目录。`--mscene` 入口会在当前目录下创建 `assets/`，此后 `--project` 会优先挂载该目录。保留平铺场景引用时，即使把纹理和侧车复制进 `assets/Textures/`，固定候选仍要求引用带 `assets/` 前缀，并对原有 `Textures/FollowMarkers.png` 的 slice 1、2 报路径错误。新副本沿用平铺引用，原生 Vulkan 启动为 `Ready`，两条纹理解析告警均消失。

| Case02 引用 | 校验结果 |
| --- | --- |
| `Scripts/BoundsSweeper.js` | scene 与 Script 侧车的 GUID 均为 `c175a2db-78d2-588a-be1a-6a2a731b4634`。用原字节副本的原生 Play 命中 `onFixedUpdate` 第 9 行断点。 |
| `Textures/FollowMarkers.png` | scene 与 Sprite 侧车的 GUID 均为 `9ac5f3fa-b1c4-5840-9616-10ac983c5f17`。源 PNG 为 64×32，引用的 slice 1 `Reticle` 和 slice 2 `Ruler` 由同一侧车定义。 |

## 原生 Play 位移

另用 `python -B scripts/prepare-camera-follow-2d-native.py "$run/play" --position-probe` 生成探针副本，按上面的方式启动 `play` 项目并追加 `--dap-port 47427`。Play 前用 DAP 附加 `127.0.0.1:47427`，在 `fixture-receipt.json` 的 `position_probe.breakpoint_line` 配置条件断点 `step === 1 || step === 11 || step === 25`。点工具栏 Play，在每次停住后读取 `step`、`qaTarget[0..2]`、`qaCamera[0..2]`，再继续。探针在原 `setPosition` 前记录两个变换，只修改副本脚本并保留原 GUID 和位置写入表达式。样本反映本次脚本写入前已完成的固定步。

| 断点 `step` | `Target_A` XYZ | `Camera` XYZ |
| --- | --- | --- |
| 1 | `(0, -5, 0)` | `(0, 1, 10)` |
| 11 | `(8, 1.5, 0)` | `(3.6177709102630615, 1, 10)` |
| 25 | `(12, 5.920000076293945, 0)` | `(7, 1, 10)` |

相机的 X 在第 25 个脚本步前达到边界 `12 − (320 ÷ 32 ÷ 2) = 7`，Y 保持锁中 `1`。执行采样的 DAP 客户端退出 `0`。三次采样见 `tmp/docs-artifacts/task-dc26-native/native-samples.json`，SHA-256 为 `6bd7934358df66d34dbcd098e67b7e2a98f0ca184148997735b6e8ac1c045b90`。
